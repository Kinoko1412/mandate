//! AST scanner: one pass per file collecting findings (ME002-ME005) and per-function facts for ME001.

use crate::model::{Confidence, Finding, MeHub, Severity};
use proc_macro2::{Delimiter, Span, TokenStream, TokenTree};
use quote::ToTokens;
use std::collections::{HashMap, HashSet};
use syn::visit::{self, Visit};

pub const DID_PATH: &str = "/metaearth.did.Query/Did";
/// Stargate query whitelist of ME (me-hub app/keepers/wasm_me_query.go). Paths accepted by every me-hub version:
pub const WHITELIST_COMMON: [&str; 2] = [DID_PATH, "/metaearth.wstaking.Query/Region"];
/// Accepted up to me-hub v2.0.19 (testnet runs v2.0.18-8 at the time of writing); removed in v2.0.20.
pub const PATH_OLD_ONLY: &str = "/metaearth.wstaking.Query/FixedDeposit";
/// Added in me-hub v2.0.20 (released 2026-12-07; same response type QueryGetFixedDepositResponse); not accepted before.
pub const PATH_NEW_ONLY: &str = "/metaearth.wstaking.Query/FixedDepositForSctPrompt";
const WHITELIST_TEXT: &str = "me-hub allows /metaearth.did.Query/Did and /metaearth.wstaking.Query/Region on every version, /metaearth.wstaking.Query/FixedDeposit up to v2.0.19, and /metaearth.wstaking.Query/FixedDepositForSctPrompt from v2.0.20 (source: me-hub v2.0.20 app/keepers/wasm_me_query.go, AcceptListStargateQuerier in wasmd v0.43.0)";
/// Network minimum fee (umec), see README.
pub const MIN_FEE_UMEC: u128 = 10_000;

#[derive(Debug, Clone)]
pub struct Call {
    pub name: String,
    pub line: usize,
    pub col: usize,
    /// Indices into `FnFacts::binds` of the let/if-let/match-arm/closure bindings whose initialiser contains this call.
    pub binds: Vec<usize>,
}

/// A binding introduced from an expression: `let PAT = EXPR`, `if let PAT = EXPR`, `match EXPR { PAT => .. }`,
/// or the closure parameters of `EXPR.map(|PAT| ..)`.
#[derive(Debug, Clone, Default)]
pub struct Bind {
    pub vars: Vec<String>,
    /// Identifiers used in EXPR (to propagate taint: bindings derived from a DID record are DID records too).
    pub mentions: Vec<String>,
    /// Roots of `.address` accesses inside EXPR (the binding then holds an address taken from those roots).
    pub addr_roots: Vec<String>,
    /// Names bound to an `address` field by a destructuring pattern (`let Did { address, .. } = ..`).
    pub addr_vars: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Operand {
    /// Root identifiers of every `.address` / `.address()` access in the operand.
    pub addr_roots: Vec<String>,
    /// Every identifier used in the operand.
    pub idents: Vec<String>,
    /// Literal (or constant-like) value.
    pub is_lit: bool,
    /// The operand is a bare variable (possibly borrowed / cloned / to_string-ed).
    pub bare: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Cmp {
    pub a: Operand,
    pub b: Operand,
}

#[derive(Debug, Clone, Default)]
pub struct FnFacts {
    pub name: String,
    pub file: String,
    pub line: usize,
    pub col: usize,
    pub mentions_did_path: bool,
    pub compares_address: bool,
    /// Carries `#[entry_point]` (possibly via cfg_attr).
    pub entry_attr: bool,
    /// Type identifiers appearing in parameter types / return type (for ME001 verifier detection).
    pub param_idents: Vec<String>,
    pub ret_idents: Vec<String>,
    pub calls: Vec<Call>,
    pub binds: Vec<Bind>,
    pub cmps: Vec<Cmp>,
    /// Bindings currently being initialised (innermost last); not part of the result.
    pub active_binds: Vec<usize>,
    /// Identifiers read in a live position (v5: decides whether `let ok = a == b;` is ever used).
    pub used_idents: HashSet<String>,
    /// Comparisons bound to a variable (`let ok = a == b;`): (comparison, mentions an address, variables).
    /// They count as checks only if one of the variables is read later in the function.
    pub pending_cmps: Vec<(Cmp, bool, Vec<String>)>,
    /// Comparisons that can never decide anything (short-circuited, in `if false`, result discarded or never read).
    pub dead_cmps: usize,
}

/// Where a boolean (comparison) value ends up (v5). A comparison only counts as a check in a `Live` position.
#[derive(Clone, Debug, PartialEq)]
pub enum BoolCtx {
    /// consumed by something that can change control flow or data (if/match/return/call argument/closure/...)
    Live,
    /// never evaluated, or its value cannot change the result (`false && x`, `true || x`, `x && false`, `if false {x}`)
    Dead,
    /// evaluated and thrown away (`x;`, `let _ = x;`, `let _ok = x;`)
    Discard,
    /// bound by `let NAME = x;`: live only if NAME is read later
    Bound(Vec<String>),
}

/// Constant value of a boolean expression made only of `true`/`false` literals, `!`, `&&`, `||` and parentheses.
pub fn const_bool(e: &syn::Expr) -> Option<bool> {
    const_bool_with(e, &HashMap::new())
}

/// Same, also resolving UPPER_CASE names of `const NAME: bool = <literal expr>;` (v6). Names defined with different
/// values (e.g. under different cfgs) are not in `named` and stay unknown.
pub fn const_bool_with(e: &syn::Expr, named: &HashMap<String, bool>) -> Option<bool> {
    use syn::Expr::*;
    let const_bool = |x: &syn::Expr| const_bool_with(x, named);
    match e {
        Lit(l) => match &l.lit {
            syn::Lit::Bool(b) => Some(b.value),
            _ => None,
        },
        Path(p) if p.qself.is_none() => {
            let id = p.path.segments.last()?.ident.to_string();
            if id.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') {
                named.get(&id).copied()
            } else {
                None
            }
        }
        Paren(p) => const_bool(&p.expr),
        Group(g) => const_bool(&g.expr),
        Unary(u) if matches!(u.op, syn::UnOp::Not(_)) => const_bool(&u.expr).map(|b| !b),
        Binary(b) => {
            let (l, r) = (const_bool(&b.left), const_bool(&b.right));
            match b.op {
                syn::BinOp::And(_) => match (l, r) {
                    (Some(false), _) | (_, Some(false)) => Some(false),
                    (Some(true), Some(true)) => Some(true),
                    _ => None,
                },
                syn::BinOp::Or(_) => match (l, r) {
                    (Some(true), _) | (_, Some(true)) => Some(true),
                    (Some(false), Some(false)) => Some(false),
                    _ => None,
                },
                _ => None,
            }
        }
        _ => None,
    }
}

fn pos(span: Span) -> (usize, usize) {
    let s = span.start();
    (s.line, s.column + 1)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tri {
    True,
    False,
    Unknown,
}

fn tri_not(t: Tri) -> Tri {
    match t {
        Tri::True => Tri::False,
        Tri::False => Tri::True,
        Tri::Unknown => Tri::Unknown,
    }
}

/// Evaluate a cfg predicate for a NON-test build (`test` = false, everything else unknown).
fn eval_cfg(m: &syn::Meta) -> Tri {
    match m {
        syn::Meta::Path(p) if p.is_ident("test") => Tri::False,
        syn::Meta::List(l) => {
            let name = l.path.get_ident().map(|i| i.to_string()).unwrap_or_default();
            let parsed = l.parse_args_with(syn::punctuated::Punctuated::<syn::Meta, syn::Token![,]>::parse_terminated);
            let Ok(args) = parsed else { return Tri::Unknown };
            let vals: Vec<Tri> = args.iter().map(eval_cfg).collect();
            match name.as_str() {
                "not" if vals.len() == 1 => tri_not(vals[0]),
                "all" => {
                    if vals.contains(&Tri::False) {
                        Tri::False
                    } else if vals.iter().all(|v| *v == Tri::True) {
                        Tri::True
                    } else {
                        Tri::Unknown
                    }
                }
                "any" => {
                    if vals.contains(&Tri::True) {
                        Tri::True
                    } else if !vals.is_empty() && vals.iter().all(|v| *v == Tri::False) {
                        Tri::False
                    } else {
                        Tri::Unknown
                    }
                }
                _ => Tri::Unknown,
            }
        }
        _ => Tri::Unknown,
    }
}

/// True when the item only exists in test builds: `#[test]`, or a `#[cfg(..)]` that is definitely false when
/// `test` is off (`cfg(test)`, `cfg(all(test, ..))`). `any(test, feature = ..)`, `not(test)`, `feature = "testing"`
/// and `cfg_attr(..)` are NOT test-only.
pub fn attrs_are_test(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|a| {
        if a.path().is_ident("test") {
            return true;
        }
        if a.path().is_ident("cfg") {
            return a.parse_args::<syn::Meta>().map(|m| eval_cfg(&m) == Tri::False).unwrap_or(false);
        }
        false
    })
}

/// Split an identifier or text into lowercase words (snake_case, camelCase, punctuation).
pub fn words(s: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut prev_lower = false;
    for ch in s.chars() {
        if !ch.is_alphanumeric() {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            prev_lower = false;
            continue;
        }
        if ch.is_uppercase() && prev_lower && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        prev_lower = ch.is_lowercase();
        cur.push(ch.to_ascii_lowercase());
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

pub fn looks_like_grpc_path(s: &str) -> bool {
    let Some(rest) = s.strip_prefix('/') else { return false };
    let Some((svc, method)) = rest.split_once('/') else { return false };
    let ok = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.');
    ok(svc) && ok(method) && svc.contains('.') && (svc.ends_with(".Query") || svc.ends_with(".Service") || svc.contains(".Query"))
}

#[derive(Clone)]
struct Tok {
    text: String,
    span: Span,
    is_ident: bool,
    is_lit: bool,
}

fn flatten(ts: TokenStream, out: &mut Vec<Tok>) {
    for t in ts {
        match t {
            TokenTree::Group(g) => {
                // doc comments (`#[doc = "..."]`) are prose, not code
                if g.delimiter() == Delimiter::Bracket && matches!(g.stream().into_iter().next(), Some(TokenTree::Ident(i)) if i == "doc") {
                    continue;
                }
                let (o, c) = match g.delimiter() {
                    Delimiter::Parenthesis => ("(", ")"),
                    Delimiter::Brace => ("{", "}"),
                    Delimiter::Bracket => ("[", "]"),
                    Delimiter::None => ("", ""),
                };
                if !o.is_empty() {
                    out.push(Tok { text: o.into(), span: g.span_open(), is_ident: false, is_lit: false });
                }
                flatten(g.stream(), out);
                if !c.is_empty() {
                    out.push(Tok { text: c.into(), span: g.span_close(), is_ident: false, is_lit: false });
                }
            }
            TokenTree::Ident(i) => out.push(Tok { text: i.to_string(), span: i.span(), is_ident: true, is_lit: false }),
            TokenTree::Punct(p) => out.push(Tok { text: p.as_char().to_string(), span: p.span(), is_ident: false, is_lit: false }),
            TokenTree::Literal(l) => out.push(Tok { text: l.to_string(), span: l.span(), is_ident: false, is_lit: true }),
        }
    }
}

/// Normalise a numeric literal token: drop `_`, quotes and type suffix. Returns f64 value when numeric.
fn numeric_value(text: &str) -> Option<f64> {
    let t: String = text.trim_matches('"').chars().filter(|c| *c != '_').collect();
    let t = ["u128", "u64", "u32", "u16", "u8", "usize", "i128", "i64", "i32", "i16", "i8", "isize", "f64", "f32"]
        .iter()
        .find_map(|s| t.strip_suffix(s))
        .unwrap_or(&t)
        .to_string();
    if t.is_empty() || !t.chars().next().unwrap().is_ascii_digit() {
        return None;
    }
    t.parse::<f64>().ok()
}

fn lit_str_value(e: &syn::Expr) -> Option<String> {
    if let syn::Expr::Lit(l) = e {
        if let syn::Lit::Str(s) = &l.lit {
            return Some(s.value());
        }
    }
    None
}

pub struct Scanner<'a> {
    pub file: &'a str,
    pub consts: &'a HashMap<String, String>,
    pub out: Vec<Finding>,
    pub facts: Vec<FnFacts>,
    stack: Vec<FnFacts>,
    mec_ctx: bool,
    /// >0 while inside a const/static initialiser (compile-time evaluated: floats there never reach wasm).
    const_depth: usize,
    /// Items skipped because they only exist in test builds.
    pub cfg_dropped: usize,
    hub: MeHub,
    /// Where the boolean value of the expression being visited ends up (innermost last).
    ctx: Vec<BoolCtx>,
    /// v6: `const NAME: bool = ..` values known across the target.
    pub bool_consts: HashMap<String, bool>,
    /// v6: the crate packs queries for another chain (ICA module-safe query / async-icq): gRPC path strings are not
    /// local Stargate queries; only `QueryRequest::Stargate` / `GrpcQuery` built here are checked, at the query.
    pub remote_packer: bool,
    /// v7: operands (normalised text) that an emptiness short-circuit lets through: comparisons of them decide nothing.
    neutral: Vec<String>,
}

impl<'a> Scanner<'a> {
    pub fn new(file: &'a str, consts: &'a HashMap<String, String>, mec_ctx: bool, hub: MeHub) -> Self {
        Scanner { file, consts, out: vec![], facts: vec![], stack: vec![], mec_ctx, const_depth: 0, cfg_dropped: 0, hub, ctx: vec![], bool_consts: HashMap::new(), remote_packer: false, neutral: vec![] }
    }

    fn skip(&mut self, attrs: &[syn::Attribute]) -> bool {
        if attrs_are_test(attrs) {
            self.cfg_dropped += 1;
            true
        } else {
            false
        }
    }

    fn new_bind(&mut self, vars: Vec<String>, addr_vars: Vec<String>, e: &syn::Expr) -> Option<usize> {
        let op = operand(e);
        let vars: Vec<String> = vars.into_iter().filter(|v| v != "_" && !v.chars().next().map(|c| c.is_uppercase()).unwrap_or(true)).collect();
        let f = self.stack.last_mut()?;
        f.binds.push(Bind { vars, mentions: op.idents, addr_roots: op.addr_roots, addr_vars });
        Some(f.binds.len() - 1)
    }

    fn push_binds(&mut self, ids: &[usize]) {
        if let Some(f) = self.stack.last_mut() {
            f.active_binds.extend_from_slice(ids);
        }
    }

    fn pop_binds(&mut self, n: usize) {
        if let Some(f) = self.stack.last_mut() {
            let k = f.active_binds.len().saturating_sub(n);
            f.active_binds.truncate(k);
        }
    }

    fn cur_ctx(&self) -> BoolCtx {
        self.ctx.last().cloned().unwrap_or(BoolCtx::Live)
    }

    /// Context for the operands of a consumer (if/match/call/closure/...): live, unless the whole thing is dead code.
    fn consumer_ctx(&self) -> BoolCtx {
        if self.cur_ctx() == BoolCtx::Dead { BoolCtx::Dead } else { BoolCtx::Live }
    }

    fn visit_in(&mut self, c: BoolCtx, e: &syn::Expr) {
        self.ctx.push(c);
        self.visit_expr(e);
        self.ctx.pop();
    }

    /// Record a comparison `a ==/!= b` according to where its value ends up. `addr`: one side mentions an address.
    fn record_cmp(&mut self, a: &syn::Expr, b: &syn::Expr, addr: bool) {
        let c = Cmp { a: operand(a), b: operand(b) };
        let mut ctx = self.cur_ctx();
        if !self.neutral.is_empty() && (self.neutral.contains(&norm_expr(a)) || self.neutral.contains(&norm_expr(b))) {
            ctx = BoolCtx::Dead;
        }
        if let Some(f) = self.stack.last_mut() {
            match ctx {
                BoolCtx::Live => {
                    f.cmps.push(c);
                    f.compares_address |= addr;
                }
                BoolCtx::Bound(vars) if !vars.is_empty() => f.pending_cmps.push((c, addr, vars)),
                _ => f.dead_cmps += 1,
            }
        }
    }

    fn symbol(&self) -> Option<String> {
        self.stack.last().map(|f| f.name.clone())
    }

    #[allow(clippy::too_many_arguments)]
    fn push(&mut self, rule: &'static str, severity: Severity, confidence: Confidence, span: Span, title: &'static str, message: String, suggestion: &str) {
        let (line, column) = pos(span);
        let symbol = self.symbol();
        self.out.push(Finding { rule, severity, confidence, file: self.file.to_string(), line, column, symbol, title, message, suggestion: suggestion.to_string(), mitigation: None });
    }

    fn enter(&mut self, sig: &syn::Signature, attrs: &[syn::Attribute]) {
        let name = &sig.ident;
        let (line, col) = pos(name.span());
        let entry_attr = attrs.iter().any(|a| a.meta.to_token_stream().to_string().contains("entry_point"));
        let mut param_idents = vec![];
        for arg in &sig.inputs {
            if let syn::FnArg::Typed(pt) = arg {
                type_idents(&pt.ty, &mut param_idents);
            }
        }
        let mut ret_idents = vec![];
        if let syn::ReturnType::Type(_, t) = &sig.output {
            type_idents(t, &mut ret_idents);
        }
        self.stack.push(FnFacts { name: name.to_string(), file: self.file.to_string(), line, col, entry_attr, param_idents, ret_idents, ..Default::default() });
        self.ctx.push(BoolCtx::Live);
    }

    fn leave(&mut self) {
        self.ctx.pop();
        if let Some(mut f) = self.stack.pop() {
            for (c, addr, vars) in std::mem::take(&mut f.pending_cmps) {
                if vars.iter().any(|v| f.used_idents.contains(v)) {
                    f.cmps.push(c);
                    f.compares_address |= addr;
                } else {
                    f.dead_cmps += 1;
                }
            }
            self.facts.push(f);
        }
    }

    fn eval_str(&self, e: &syn::Expr) -> Option<String> {
        use syn::Expr::*;
        match e {
            Lit(_) => lit_str_value(e),
            Path(p) => p.path.segments.last().and_then(|s| self.consts.get(&s.ident.to_string()).cloned()),
            Reference(r) => self.eval_str(&r.expr),
            Paren(p) => self.eval_str(&p.expr),
            Group(g) => self.eval_str(&g.expr),
            MethodCall(m) if matches!(m.method.to_string().as_str(), "to_string" | "into" | "to_owned" | "clone" | "as_str") => self.eval_str(&m.receiver),
            Call(c) if c.args.len() == 1 => self.eval_str(&c.args[0]),
            _ => None,
        }
    }

    // ---- ME004 / ME005 token- and value-level checks ----

    fn check_units(&mut self, ts: TokenStream) {
        let mut toks = vec![];
        flatten(ts, &mut toks);
        let is_mec = |t: &Tok| (t.is_ident || (t.is_lit && t.text.starts_with('"'))) && words(&t.text).iter().any(|w| w == "mec" || w == "umec" || w == "mecs");
        if !toks.iter().any(is_mec) {
            return;
        }
        let mut hits: Vec<(Span, String)> = vec![];
        for (i, t) in toks.iter().enumerate() {
            if t.is_lit && numeric_value(&t.text) == Some(1_000_000.0) {
                hits.push((t.span, format!("literal {} next to mec/umec", t.text)));
            }
            if t.is_ident && matches!(t.text.as_str(), "pow" | "powi" | "powf") && toks.get(i + 1).map(|x| x.text.as_str()) == Some("(") && toks.get(i + 2).and_then(|x| numeric_value(&x.text)) == Some(6.0) {
                hits.push((t.span, "pow(6) (10^6) next to mec/umec".to_string()));
            }
            if t.is_ident && words(&t.text).iter().any(|w| w == "decimals" || w == "decimal") {
                for x in toks.iter().skip(i + 1).take(6) {
                    if x.text == ";" || x.text == "," {
                        break;
                    }
                    if x.is_lit && numeric_value(&x.text) == Some(6.0) {
                        hits.push((x.span, format!("`{}` set to 6", t.text)));
                    }
                }
            }
        }
        for (span, what) in hits {
            self.push(
                "ME004",
                Severity::Medium,
                Confidence::Medium,
                span,
                "MEC treated as 10^6 units",
                format!("{what}. MEC has 8 decimals on ME (1 MEC = 100_000_000 umec); the 10^6 factor is a documentation error. Ignore if this value is not a MEC amount."),
                "Use 100_000_000 (1e8) for umec per MEC, e.g. `const UMEC_PER_MEC: u128 = 100_000_000;`, and add a unit test converting 1 MEC.",
            );
        }
    }

    fn expr_int(&self, e: &syn::Expr) -> Option<u128> {
        use syn::Expr::*;
        match e {
            Lit(l) => match &l.lit {
                syn::Lit::Int(i) => i.base10_parse::<u128>().ok(),
                syn::Lit::Str(s) => {
                    let v = s.value();
                    let digits = v.strip_suffix("umec").unwrap_or(&v);
                    digits.parse::<u128>().ok()
                }
                _ => None,
            },
            Paren(p) => self.expr_int(&p.expr),
            Group(g) => self.expr_int(&g.expr),
            Reference(r) => self.expr_int(&r.expr),
            Cast(c) => self.expr_int(&c.expr),
            MethodCall(m) if matches!(m.method.to_string().as_str(), "into" | "clone") => self.expr_int(&m.receiver),
            Call(c) => {
                let last = if let Path(p) = &*c.func { p.path.segments.last().map(|s| s.ident.to_string()) } else { None }?;
                if matches!(last.as_str(), "new" | "from" | "coin" | "u128" | "Uint128" | "Uint64" | "try_from") {
                    c.args.iter().find_map(|a| self.expr_int(a))
                } else {
                    None
                }
            }
            Struct(s) => s.fields.iter().find_map(|f| match &f.member {
                syn::Member::Named(n) if n == "amount" => self.expr_int(&f.expr),
                _ => None,
            }),
            _ => None,
        }
    }

    fn check_fee(&mut self, name: &str, e: &syn::Expr) {
        let w = words(name);
        if !w.iter().any(|x| x == "fee" || x == "fees") {
            return;
        }
        const NOT_NETWORK: [&str; 11] = ["bps", "percent", "pct", "rate", "ratio", "basis", "share", "numerator", "denominator", "denom", "limit"];
        if w.iter().any(|x| NOT_NETWORK.contains(&x.as_str())) {
            return;
        }
        if let Some(n) = self.expr_int(e) {
            if n > 0 && n < MIN_FEE_UMEC {
                let strong = w.iter().any(|x| x == "tx" || x == "gas" || x == "min" || x == "network");
                if !strong && !self.mec_ctx {
                    return; // a generic `fee` constant in a file that never mentions mec/umec is not an ME network fee
                }
                self.push(
                    "ME005",
                    Severity::Medium,
                    if strong { Confidence::Medium } else { Confidence::Low },
                    e.span_for_report(),
                    "Hardcoded fee below the minimum",
                    format!("`{name}` is hardcoded to {n} umec, below the ~{MIN_FEE_UMEC} umec minimum fee on ME. A transaction paying this fee would be rejected. (Heuristic: ignore if this is an application-level fee, not a network fee.)"),
                    "Use at least 10_000 umec (more is safer), keep fee and gas price configurable instead of hardcoded, and read the current minimum from the node.",
                );
            }
        }
    }
}

trait SpanForReport {
    fn span_for_report(&self) -> Span;
}
impl SpanForReport for syn::Expr {
    fn span_for_report(&self) -> Span {
        syn::spanned::Spanned::span(self)
    }
}

fn macro_tokens(m: &syn::Macro) -> Vec<Tok> {
    let mut v = vec![];
    flatten(m.tokens.clone(), &mut v);
    v
}

fn root_ident(e: &syn::Expr) -> Option<String> {
    use syn::Expr::*;
    match e {
        Path(p) => p.path.segments.first().map(|s| s.ident.to_string()),
        Field(f) => root_ident(&f.base),
        MethodCall(m) => root_ident(&m.receiver),
        Reference(r) => root_ident(&r.expr),
        Paren(p) => root_ident(&p.expr),
        Group(g) => root_ident(&g.expr),
        Unary(u) => root_ident(&u.expr),
        Try(t) => root_ident(&t.expr),
        Cast(c) => root_ident(&c.expr),
        Index(i) => root_ident(&i.expr),
        Call(c) => c.args.first().and_then(root_ident),
        _ => None,
    }
}

/// `address`, or a field of a typed DID-record wrapper struct that carries it (`record_address`, `did_address`, ...).
fn is_addr_member(n: &str) -> bool {
    n == "address" || matches!(n, "record_address" | "did_address" | "returned_address" | "resp_address" | "response_address" | "info_address" | "result_address" | "actual_address")
}

struct OperandCollector {
    op: Operand,
}
impl<'ast> Visit<'ast> for OperandCollector {
    fn visit_expr_field(&mut self, i: &'ast syn::ExprField) {
        if matches!(&i.member, syn::Member::Named(n) if is_addr_member(&n.to_string())) {
            if let Some(r) = root_ident(&i.base) {
                self.op.addr_roots.push(r);
            }
        }
        visit::visit_expr_field(self, i);
    }
    fn visit_expr_method_call(&mut self, i: &'ast syn::ExprMethodCall) {
        if i.method == "address" {
            if let Some(r) = root_ident(&i.receiver) {
                self.op.addr_roots.push(r);
            }
        }
        visit::visit_expr_method_call(self, i);
    }
    fn visit_expr_path(&mut self, i: &'ast syn::ExprPath) {
        if let Some(seg) = i.path.segments.first() {
            self.op.idents.push(seg.ident.to_string());
        }
        visit::visit_expr_path(self, i);
    }
}

fn operand(e: &syn::Expr) -> Operand {
    let mut c = OperandCollector { op: Operand::default() };
    c.visit_expr(e);
    let mut op = c.op;
    // strip borrows / conversions to decide literal-ness and bare-variable-ness
    let mut cur = e;
    loop {
        use syn::Expr::*;
        match cur {
            Reference(r) => cur = &r.expr,
            Paren(p) => cur = &p.expr,
            Group(g) => cur = &g.expr,
            MethodCall(m) if matches!(m.method.to_string().as_str(), "to_string" | "as_str" | "clone" | "to_owned" | "into" | "as_ref" | "to_lowercase" | "to_ascii_lowercase") && m.args.is_empty() => cur = &m.receiver,
            _ => break,
        }
    }
    match cur {
        syn::Expr::Lit(_) => op.is_lit = true,
        syn::Expr::Path(p) => {
            if let Some(id) = p.path.get_ident() {
                let n = id.to_string();
                if n.chars().all(|c| c.is_ascii_uppercase() || c == '_' || c.is_ascii_digit()) {
                    op.is_lit = true; // CONSTANT
                } else {
                    op.bare = Some(n);
                }
            }
        }
        _ => {}
    }
    op
}

fn pat_addr_vars(p: &syn::Pat) -> Vec<String> {
    struct P(Vec<String>);
    impl<'ast> Visit<'ast> for P {
        fn visit_field_pat(&mut self, i: &'ast syn::FieldPat) {
            if matches!(&i.member, syn::Member::Named(n) if n == "address") {
                self.0.extend(pat_idents(&i.pat));
            }
            visit::visit_field_pat(self, i);
        }
    }
    let mut v = P(vec![]);
    v.visit_pat(p);
    v.0
}

fn pat_idents(p: &syn::Pat) -> Vec<String> {
    struct P(Vec<String>);
    impl<'ast> Visit<'ast> for P {
        fn visit_pat_ident(&mut self, i: &'ast syn::PatIdent) {
            self.0.push(i.ident.to_string());
            visit::visit_pat_ident(self, i);
        }
    }
    let mut v = P(vec![]);
    v.visit_pat(p);
    v.0
}

fn type_idents(t: &syn::Type, out: &mut Vec<String>) {
    struct T<'a>(&'a mut Vec<String>);
    impl<'ast> Visit<'ast> for T<'_> {
        fn visit_path_segment(&mut self, i: &'ast syn::PathSegment) {
            self.0.push(i.ident.to_string());
            visit::visit_path_segment(self, i);
        }
    }
    T(out).visit_type(t);
}

/// Some(true) = only literals and contains a float literal; Some(false) = only literals, no float; None = not constant.
fn literal_only(e: &syn::Expr) -> Option<bool> {
    use syn::Expr::*;
    match e {
        Lit(l) => Some(matches!(l.lit, syn::Lit::Float(_))),
        Paren(p) => literal_only(&p.expr),
        Group(g) => literal_only(&g.expr),
        Unary(u) => literal_only(&u.expr),
        Binary(b) => Some(literal_only(&b.left)? | literal_only(&b.right)?),
        _ => None,
    }
}

// ---- v7: an emptiness test that short-circuits a comparison towards "accept" ----
// `if rec.address.is_empty() || rec.address == payee { pay } else { reject }` lets an empty address through, while the
// R4 shape `if rec.address.is_empty() || rec.address != addr { return Err(..) }` rejects it. What matters is which
// branch the "empty" outcome of the condition selects, and whether that branch rejects.

/// Text of an operand without borrows and conversions, so `&rec.address`, `rec.address.as_str()` and `rec.address` match.
fn norm_expr(e: &syn::Expr) -> String {
    let mut cur = e;
    loop {
        use syn::Expr::*;
        match cur {
            Reference(r) => cur = &r.expr,
            Paren(p) => cur = &p.expr,
            Group(g) => cur = &g.expr,
            MethodCall(m) if matches!(m.method.to_string().as_str(), "to_string" | "as_str" | "clone" | "to_owned" | "into" | "as_ref" | "as_bytes" | "trim" | "to_lowercase" | "to_ascii_lowercase") && m.args.is_empty() => cur = &m.receiver,
            _ => break,
        }
    }
    cur.to_token_stream().to_string().replace(' ', "")
}

fn is_empty_str_lit(e: &syn::Expr) -> bool {
    matches!(e, syn::Expr::Lit(l) if matches!(&l.lit, syn::Lit::Str(s) if s.value().is_empty()))
}

fn is_zero_lit(e: &syn::Expr) -> bool {
    matches!(e, syn::Expr::Lit(l) if matches!(&l.lit, syn::Lit::Int(n) if n.base10_digits() == "0"))
}

fn len_of(e: &syn::Expr) -> Option<String> {
    match e {
        syn::Expr::MethodCall(m) if m.method == "len" && m.args.is_empty() => Some(norm_expr(&m.receiver)),
        syn::Expr::Paren(p) => len_of(&p.expr),
        _ => None,
    }
}

fn pat_is_empty_str(p: &syn::Pat) -> bool {
    match p {
        syn::Pat::Lit(l) => is_empty_str_lit(&syn::Expr::Lit(l.clone())),
        syn::Pat::Or(o) => o.cases.iter().any(pat_is_empty_str),
        syn::Pat::Paren(p) => pat_is_empty_str(&p.pat),
        _ => false,
    }
}

/// A condition leaf that tests a value for emptiness: (value text, truth value of the leaf when the value is empty).
fn empty_leaf(e: &syn::Expr) -> Option<(String, bool)> {
    use syn::Expr::*;
    match e {
        Paren(p) => empty_leaf(&p.expr),
        Group(g) => empty_leaf(&g.expr),
        MethodCall(m) if m.method == "is_empty" && m.args.is_empty() => Some((norm_expr(&m.receiver), true)),
        Let(l) if pat_is_empty_str(&l.pat) => Some((norm_expr(&l.expr), true)),
        Binary(b) => {
            let eq = match b.op {
                syn::BinOp::Eq(_) => true,
                syn::BinOp::Ne(_) => false,
                syn::BinOp::Gt(_) if len_of(&b.left).is_some() && is_zero_lit(&b.right) => return len_of(&b.left).map(|n| (n, false)),
                _ => return None,
            };
            if is_empty_str_lit(&b.right) {
                return Some((norm_expr(&b.left), eq));
            }
            if is_empty_str_lit(&b.left) {
                return Some((norm_expr(&b.right), eq));
            }
            if is_zero_lit(&b.right) {
                return len_of(&b.left).map(|n| (n, eq));
            }
            if is_zero_lit(&b.left) {
                return len_of(&b.right).map(|n| (n, eq));
            }
            None
        }
        _ => None,
    }
}

fn empty_leaves(e: &syn::Expr, out: &mut Vec<String>) {
    use syn::Expr::*;
    if let Some((n, _)) = empty_leaf(e) {
        if !out.contains(&n) {
            out.push(n);
        }
        return;
    }
    match e {
        Paren(p) => empty_leaves(&p.expr, out),
        Group(g) => empty_leaves(&g.expr, out),
        Unary(u) if matches!(u.op, syn::UnOp::Not(_)) => empty_leaves(&u.expr, out),
        Binary(b) if matches!(b.op, syn::BinOp::And(_) | syn::BinOp::Or(_)) => {
            empty_leaves(&b.left, out);
            empty_leaves(&b.right, out);
        }
        _ => {}
    }
}

/// Value of the condition when `x` is empty and everything else is unknown.
fn eval_empty(e: &syn::Expr, x: &str) -> Option<bool> {
    use syn::Expr::*;
    if let Some((n, v)) = empty_leaf(e) {
        return if n == x { Some(v) } else { None };
    }
    match e {
        Paren(p) => eval_empty(&p.expr, x),
        Group(g) => eval_empty(&g.expr, x),
        Unary(u) if matches!(u.op, syn::UnOp::Not(_)) => eval_empty(&u.expr, x).map(|b| !b),
        Binary(b) => {
            let (l, r) = (eval_empty(&b.left, x), eval_empty(&b.right, x));
            match b.op {
                syn::BinOp::And(_) => match (l, r) {
                    (Some(false), _) | (_, Some(false)) => Some(false),
                    (Some(true), Some(true)) => Some(true),
                    _ => None,
                },
                syn::BinOp::Or(_) => match (l, r) {
                    (Some(true), _) | (_, Some(true)) => Some(true),
                    (Some(false), Some(false)) => Some(false),
                    _ => None,
                },
                _ => None,
            }
        }
        _ => None,
    }
}

/// Does a branch reject? `rejects`: an `Err(..)` is built, a panic-like macro runs, or a bare `return;`.
/// `returns_ok`: it returns early with a non-error value (a way out that skips what follows).
#[derive(Default)]
struct Outcome {
    rejects: bool,
    returns_ok: bool,
}
impl<'ast> Visit<'ast> for Outcome {
    fn visit_expr_return(&mut self, i: &'ast syn::ExprReturn) {
        match &i.expr {
            None => self.rejects = true,
            Some(e) => {
                let mut o = Outcome::default();
                o.visit_expr(e);
                if o.rejects {
                    self.rejects = true;
                } else {
                    self.returns_ok = true;
                }
            }
        }
    }
    fn visit_expr_call(&mut self, i: &'ast syn::ExprCall) {
        if matches!(&*i.func, syn::Expr::Path(p) if p.path.segments.last().map(|s| s.ident == "Err").unwrap_or(false)) {
            self.rejects = true;
        }
        visit::visit_expr_call(self, i);
    }
    fn visit_macro(&mut self, m: &'ast syn::Macro) {
        if m.path.segments.last().map(|s| matches!(s.ident.to_string().as_str(), "panic" | "unreachable" | "bail" | "todo" | "unimplemented")).unwrap_or(false) {
            self.rejects = true;
        }
    }
    fn visit_expr_closure(&mut self, _: &'ast syn::ExprClosure) {}
}
fn outcome_block(b: &syn::Block) -> Outcome {
    let mut o = Outcome::default();
    o.visit_block(b);
    o
}
fn outcome_expr(e: Option<&syn::Expr>) -> Outcome {
    let mut o = Outcome::default();
    if let Some(e) = e {
        o.visit_expr(e);
    }
    o
}

/// `if COND {A} else {B}`: some operand X such that "X is empty" selects a branch that does not reject while the other
/// one does (or the selected branch leaves early with a non-error value). Returns the operand text.
fn empty_passes_if(i: &syn::ExprIf) -> Option<String> {
    let mut xs = vec![];
    empty_leaves(&i.cond, &mut xs);
    for x in xs {
        let Some(v) = eval_empty(&i.cond, &x) else { continue };
        let then = outcome_block(&i.then_branch);
        let els = outcome_expr(i.else_branch.as_ref().map(|(_, e)| &**e));
        let (pass, other) = if v { (then, els) } else { (els, then) };
        if !pass.rejects && (other.rejects || pass.returns_ok) {
            return Some(x);
        }
    }
    None
}

/// `match X { "" => <no reject>, a if a == y => .., _ => Err(..) }` (or an arm guarded by `x.is_empty()`): names whose
/// comparisons decide nothing (the scrutinee and the names bound by the arms).
fn empty_passes_match(m: &syn::ExprMatch) -> Option<Vec<String>> {
    let mut pass = false;
    let mut other_rejects = false;
    for arm in &m.arms {
        let guard_empty = arm.guard.as_ref().and_then(|(_, g)| empty_leaf(g)).map(|(_, v)| v).unwrap_or(false);
        let o = outcome_expr(Some(&arm.body));
        if (pat_is_empty_str(&arm.pat) || guard_empty) && !o.rejects {
            pass = true;
        } else if o.rejects {
            other_rejects = true;
        }
    }
    if !(pass && other_rejects) {
        return None;
    }
    let mut names = vec![norm_expr(&m.expr)];
    for arm in &m.arms {
        names.extend(pat_idents(&arm.pat));
    }
    Some(names)
}

struct AddrFinder(bool);
impl<'ast> Visit<'ast> for AddrFinder {
    fn visit_expr_field(&mut self, i: &'ast syn::ExprField) {
        // `env.contract.address` is the contract's own address, never part of a DID record.
        let own = matches!(&*i.base, syn::Expr::Field(b) if matches!(&b.member, syn::Member::Named(n) if n == "contract"));
        if matches!(&i.member, syn::Member::Named(n) if n == "address") && !own {
            self.0 = true;
        }
        visit::visit_expr_field(self, i);
    }
    fn visit_expr_method_call(&mut self, i: &'ast syn::ExprMethodCall) {
        if i.method == "address" {
            self.0 = true;
        }
        visit::visit_expr_method_call(self, i);
    }
}
fn mentions_address(e: &syn::Expr) -> bool {
    let mut f = AddrFinder(false);
    f.visit_expr(e);
    f.0
}

impl<'ast, 'a> Visit<'ast> for Scanner<'a> {
    fn visit_item_mod(&mut self, i: &'ast syn::ItemMod) {
        if !self.skip(&i.attrs) {
            visit::visit_item_mod(self, i);
        }
    }
    fn visit_item_fn(&mut self, i: &'ast syn::ItemFn) {
        if self.skip(&i.attrs) {
            return;
        }
        self.enter(&i.sig, &i.attrs);
        self.check_units(i.to_token_stream());
        visit::visit_item_fn(self, i);
        self.leave();
    }
    fn visit_impl_item_fn(&mut self, i: &'ast syn::ImplItemFn) {
        if self.skip(&i.attrs) {
            return;
        }
        self.enter(&i.sig, &i.attrs);
        self.check_units(i.to_token_stream());
        visit::visit_impl_item_fn(self, i);
        self.leave();
    }
    fn visit_trait_item_fn(&mut self, i: &'ast syn::TraitItemFn) {
        if self.skip(&i.attrs) {
            return;
        }
        self.enter(&i.sig, &i.attrs);
        visit::visit_trait_item_fn(self, i);
        self.leave();
    }
    fn visit_item_const(&mut self, i: &'ast syn::ItemConst) {
        if self.skip(&i.attrs) {
            return;
        }
        self.check_units(i.to_token_stream());
        self.check_fee(&i.ident.to_string(), &i.expr);
        for a in &i.attrs {
            self.visit_attribute(a);
        }
        self.visit_type(&i.ty);
        self.const_depth += 1;
        self.visit_expr(&i.expr);
        self.const_depth -= 1;
    }
    fn visit_item_static(&mut self, i: &'ast syn::ItemStatic) {
        if self.skip(&i.attrs) {
            return;
        }
        self.check_units(i.to_token_stream());
        self.check_fee(&i.ident.to_string(), &i.expr);
        for a in &i.attrs {
            self.visit_attribute(a);
        }
        self.visit_type(&i.ty);
        self.const_depth += 1;
        self.visit_expr(&i.expr);
        self.const_depth -= 1;
    }
    fn visit_impl_item_const(&mut self, i: &'ast syn::ImplItemConst) {
        if self.skip(&i.attrs) {
            return;
        }
        self.check_units(i.to_token_stream());
        self.check_fee(&i.ident.to_string(), &i.expr);
        for a in &i.attrs {
            self.visit_attribute(a);
        }
        self.visit_type(&i.ty);
        self.const_depth += 1;
        self.visit_expr(&i.expr);
        self.const_depth -= 1;
    }
    fn visit_item_impl(&mut self, i: &'ast syn::ItemImpl) {
        if !self.skip(&i.attrs) {
            visit::visit_item_impl(self, i);
        }
    }
    fn visit_item_struct(&mut self, i: &'ast syn::ItemStruct) {
        if !self.skip(&i.attrs) {
            visit::visit_item_struct(self, i);
        }
    }
    fn visit_item_enum(&mut self, i: &'ast syn::ItemEnum) {
        if !self.skip(&i.attrs) {
            visit::visit_item_enum(self, i);
        }
    }
    fn visit_item_type(&mut self, i: &'ast syn::ItemType) {
        if !self.skip(&i.attrs) {
            visit::visit_item_type(self, i);
        }
    }
    fn visit_item_trait(&mut self, i: &'ast syn::ItemTrait) {
        if !self.skip(&i.attrs) {
            visit::visit_item_trait(self, i);
        }
    }
    fn visit_item_union(&mut self, i: &'ast syn::ItemUnion) {
        if !self.skip(&i.attrs) {
            visit::visit_item_union(self, i);
        }
    }
    fn visit_item_use(&mut self, i: &'ast syn::ItemUse) {
        if !self.skip(&i.attrs) {
            visit::visit_item_use(self, i);
        }
    }
    fn visit_impl_item_type(&mut self, i: &'ast syn::ImplItemType) {
        if !self.skip(&i.attrs) {
            visit::visit_impl_item_type(self, i);
        }
    }
    fn visit_local(&mut self, i: &'ast syn::Local) {
        if let Some(init) = &i.init {
            let mut p = &i.pat;
            if let syn::Pat::Type(t) = p {
                p = &t.pat;
            }
            if let syn::Pat::Ident(id) = p {
                self.check_fee(&id.ident.to_string(), &init.expr);
            }
        }
        for a in &i.attrs {
            self.visit_attribute(a);
        }
        self.visit_pat(&i.pat);
        if let Some(init) = &i.init {
            let ids: Vec<usize> = self.new_bind(pat_idents(&i.pat), pat_addr_vars(&i.pat), &init.expr).into_iter().collect();
            self.push_binds(&ids);
            // `let _ = cmp;` throws the bool away; `let ok = cmp;` counts only if `ok` is read later.
            let mut p = &i.pat;
            if let syn::Pat::Type(t) = p {
                p = &t.pat;
            }
            let c = match (self.cur_ctx(), p) {
                (BoolCtx::Dead, _) => BoolCtx::Dead,
                (_, syn::Pat::Wild(_)) => BoolCtx::Discard,
                (_, syn::Pat::Ident(id)) if id.ident.to_string().starts_with('_') => BoolCtx::Discard,
                (_, syn::Pat::Ident(id)) if id.subpat.is_none() => BoolCtx::Bound(vec![id.ident.to_string()]),
                _ => BoolCtx::Live,
            };
            self.visit_in(c, &init.expr);
            self.pop_binds(ids.len());
            if let Some((_, d)) = &init.diverge {
                let c = self.consumer_ctx();
                self.visit_in(c, d);
            }
        }
    }
    fn visit_expr_let(&mut self, i: &'ast syn::ExprLet) {
        let ids: Vec<usize> = self.new_bind(pat_idents(&i.pat), pat_addr_vars(&i.pat), &i.expr).into_iter().collect();
        self.push_binds(&ids);
        self.visit_expr(&i.expr);
        self.pop_binds(ids.len());
        self.visit_pat(&i.pat);
    }
    fn visit_expr_match(&mut self, i: &'ast syn::ExprMatch) {
        let neutral_n = self.neutral.len();
        if let Some(names) = empty_passes_match(i) {
            self.neutral.extend(names);
        }
        let mut ids = vec![];
        for arm in &i.arms {
            if let Some(b) = self.new_bind(pat_idents(&arm.pat), pat_addr_vars(&arm.pat), &i.expr) {
                ids.push(b);
            }
        }
        self.push_binds(&ids);
        self.visit_expr(&i.expr);
        self.pop_binds(ids.len());
        for arm in &i.arms {
            self.visit_arm(arm);
        }
        self.neutral.truncate(neutral_n);
    }
    fn visit_field_value(&mut self, i: &'ast syn::FieldValue) {
        if let syn::Member::Named(n) = &i.member {
            self.check_fee(&n.to_string(), &i.expr);
        }
        visit::visit_field_value(self, i);
    }
    fn visit_expr_assign(&mut self, i: &'ast syn::ExprAssign) {
        let name = match &*i.left {
            syn::Expr::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
            syn::Expr::Field(f) => match &f.member {
                syn::Member::Named(n) => Some(n.to_string()),
                _ => None,
            },
            _ => None,
        };
        if let Some(n) = name {
            self.check_fee(&n, &i.right);
        }
        visit::visit_expr_assign(self, i);
    }

    // ---- v5: where does a comparison's value go? ----
    fn visit_expr(&mut self, e: &'ast syn::Expr) {
        use syn::Expr::*;
        // pure boolean plumbing passes the context through; anything else consumes its operands
        let inherit = match e {
            Binary(_) | Unary(_) | Paren(_) | Group(_) | Lit(_) | Path(_) | Field(_) | Reference(_) => true,
            MethodCall(m) => matches!(m.method.to_string().as_str(), "eq" | "ne"),
            _ => false,
        };
        if inherit {
            visit::visit_expr(self, e);
        } else {
            let c = self.consumer_ctx();
            self.ctx.push(c);
            visit::visit_expr(self, e);
            self.ctx.pop();
        }
    }
    fn visit_stmt(&mut self, s: &'ast syn::Stmt) {
        match s {
            // `cmp;` evaluates the comparison and throws the value away
            syn::Stmt::Expr(e, Some(_)) => {
                let c = if self.cur_ctx() == BoolCtx::Dead { BoolCtx::Dead } else { BoolCtx::Discard };
                self.visit_in(c, e);
            }
            _ => visit::visit_stmt(self, s),
        }
    }
    fn visit_expr_if(&mut self, i: &'ast syn::ExprIf) {
        let live = self.consumer_ctx();
        // v6: `if cmp {}` (and `else {}`) has no effect, so the condition decides nothing
        let empty = |b: &syn::Block| b.stmts.is_empty();
        let no_effect = empty(&i.then_branch)
            && match &i.else_branch {
                None => true,
                Some((_, e)) => matches!(&**e, syn::Expr::Block(b) if empty(&b.block)),
            };
        if no_effect {
            self.visit_in(BoolCtx::Dead, &i.cond);
            return;
        }
        match const_bool_with(&i.cond, &self.bool_consts) {
            Some(v) => {
                self.visit_expr(&i.cond);
                self.ctx.push(if v { live.clone() } else { BoolCtx::Dead });
                self.visit_block(&i.then_branch);
                self.ctx.pop();
                if let Some((_, e)) = &i.else_branch {
                    self.visit_in(if v { BoolCtx::Dead } else { live }, e);
                }
            }
            None => match empty_passes_if(i) {
                Some(x) => {
                    self.neutral.push(x);
                    visit::visit_expr_if(self, i);
                    self.neutral.pop();
                }
                None => visit::visit_expr_if(self, i),
            },
        }
    }

    // ---- ME001 facts ----
    fn visit_expr_call(&mut self, i: &'ast syn::ExprCall) {
        if let syn::Expr::Path(p) = &*i.func {
            if let Some(seg) = p.path.segments.last() {
                let (line, col) = pos(seg.ident.span());
                let name = seg.ident.to_string();
                if let Some(f) = self.stack.last_mut() {
                    let binds = f.active_binds.clone();
                    f.calls.push(Call { name, line, col, binds });
                }
            }
        }
        visit::visit_expr_call(self, i);
    }
    fn visit_expr_method_call(&mut self, i: &'ast syn::ExprMethodCall) {
        let (line, col) = pos(i.method.span());
        let name = i.method.to_string();
        if matches!(name.as_str(), "eq" | "ne") {
            let addr = mentions_address(&i.receiver) || i.args.iter().any(mentions_address);
            match i.args.first() {
                Some(arg) => self.record_cmp(&i.receiver, arg, addr),
                None if addr && self.cur_ctx() == BoolCtx::Live => {
                    if let Some(f) = self.stack.last_mut() {
                        f.compares_address = true;
                    }
                }
                None => {}
            }
        }
        if let Some(f) = self.stack.last_mut() {
            let binds = f.active_binds.clone();
            f.calls.push(Call { name, line, col, binds });
        }
        // closure parameters of `recv.map(|x| ..)` hold (parts of) whatever `recv` produced
        let mut params: Vec<String> = vec![];
        for a in &i.args {
            if let syn::Expr::Closure(c) = a {
                for p in &c.inputs {
                    params.extend(pat_idents(p));
                }
            }
        }
        if params.is_empty() {
            visit::visit_expr_method_call(self, i);
        } else {
            let ids: Vec<usize> = self.new_bind(params, vec![], &i.receiver).into_iter().collect();
            self.push_binds(&ids);
            self.visit_expr(&i.receiver);
            self.pop_binds(ids.len());
            for a in &i.args {
                self.visit_expr(a);
            }
        }
    }
    fn visit_expr_binary(&mut self, i: &'ast syn::ExprBinary) {
        if matches!(i.op, syn::BinOp::Eq(_) | syn::BinOp::Ne(_)) {
            let addr = mentions_address(&i.left) || mentions_address(&i.right);
            self.record_cmp(&i.left, &i.right, addr);
        }
        if matches!(i.op, syn::BinOp::And(_) | syn::BinOp::Or(_)) {
            // `false && x` / `true || x`: x is never evaluated; `x && false` / `x || true`: x cannot change the result
            let and = matches!(i.op, syn::BinOp::And(_));
            let decides = |e: &syn::Expr| const_bool_with(e, &self.bool_consts) == Some(!and);
            let cur = self.cur_ctx();
            let (dl, dr) = (decides(&i.right), decides(&i.left));
            self.visit_in(if dl { BoolCtx::Dead } else { cur.clone() }, &i.left);
            self.visit_in(if dr { BoolCtx::Dead } else { cur }, &i.right);
            return;
        }
        visit::visit_expr_binary(self, i);
    }
    fn visit_expr_path(&mut self, i: &'ast syn::ExprPath) {
        if let (Some(id), BoolCtx::Live | BoolCtx::Bound(_)) = (i.path.get_ident(), self.cur_ctx()) {
            let n = id.to_string();
            if let Some(f) = self.stack.last_mut() {
                f.used_idents.insert(n);
            }
        }
        // v5: a float reached only through a path (`f64::MAX`, `std::f64::consts::PI`, `f64::from(x)`)
        if i.qself.is_none() && i.path.segments.len() > 1 {
            if let Some(seg) = i.path.segments.iter().find(|s| s.ident == "f64" || s.ident == "f32") {
                let text = i.path.segments.iter().map(|s| s.ident.to_string()).collect::<Vec<_>>().join("::");
                self.push_float(seg.ident.span(), format!("float path `{text}`"));
            }
        }
        if let Some(seg) = i.path.segments.last() {
            if self.consts.get(&seg.ident.to_string()).map(|s| s == DID_PATH).unwrap_or(false) {
                if let Some(f) = self.stack.last_mut() {
                    f.mentions_did_path = true;
                }
            }
        }
        visit::visit_expr_path(self, i);
    }

    // ---- ME002 ----
    fn visit_lit_str(&mut self, i: &'ast syn::LitStr) {
        let s = i.value();
        if s == DID_PATH {
            if let Some(f) = self.stack.last_mut() {
                f.mentions_did_path = true;
            }
        }
        if looks_like_grpc_path(&s) && !self.remote_packer {
            self.check_path(i.span(), &s);
        }
    }
    fn visit_expr_struct(&mut self, i: &'ast syn::ExprStruct) {
        let last = i.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default();
        // v6, cross-chain packer crates only: `HostAnswer::Stargate { path }` is not a query; a local query is
        // `QueryRequest::Stargate`, a bare `Stargate`, or `GrpcQuery`.
        let segs: Vec<String> = i.path.segments.iter().map(|s| s.ident.to_string()).collect();
        let local_query = last == "GrpcQuery" || segs.len() == 1 || segs.get(segs.len().wrapping_sub(2)).map(|s| s == "QueryRequest").unwrap_or(false);
        if matches!(last.as_str(), "Stargate" | "GrpcQuery") && (!self.remote_packer || local_query) {
            if let Some(f) = i.fields.iter().find(|f| matches!(&f.member, syn::Member::Named(n) if n == "path")) {
                match self.eval_str(&f.expr) {
                    // in a packer crate path literals are not checked where they are written, so check them here
                    Some(s) if self.remote_packer && looks_like_grpc_path(&s) => self.check_path(syn::spanned::Spanned::span(&f.expr), &s),
                    None => self.push(
                        "ME002",
                        Severity::Medium,
                        Confidence::Low,
                        syn::spanned::Spanned::span(&f.expr),
                        "Stargate/gRPC path outside the ME whitelist",
                        "Stargate/gRPC query path is not a compile-time constant, so it cannot be checked against the 3-entry ME whitelist.".into(),
                        "Use a string constant that is one of the three whitelisted paths.",
                    ),
                    Some(s) if !looks_like_grpc_path(&s) => self.push_me002(syn::spanned::Spanned::span(&f.expr), &s),
                    _ => {}
                }
            }
        }
        visit::visit_expr_struct(self, i);
    }

    // ---- ME003 ----
    fn visit_use_path(&mut self, i: &'ast syn::UsePath) {
        if i.ident == "f64" || i.ident == "f32" {
            self.push_float(i.ident.span(), format!("`use` of a float item (`{}::..`)", i.ident));
        }
        visit::visit_use_path(self, i);
    }
    fn visit_use_name(&mut self, i: &'ast syn::UseName) {
        if i.ident == "f64" || i.ident == "f32" {
            self.push_float(i.ident.span(), format!("`use` of the float module `{}`", i.ident));
        }
        visit::visit_use_name(self, i);
    }
    fn visit_type_path(&mut self, i: &'ast syn::TypePath) {
        if let Some(seg) = i.path.segments.last() {
            let n = seg.ident.to_string();
            if i.qself.is_none() && (n == "f32" || n == "f64") {
                self.push_float(seg.ident.span(), format!("type `{n}` in source"));
            }
        }
        visit::visit_type_path(self, i);
    }
    fn visit_expr_cast(&mut self, i: &'ast syn::ExprCast) {
        let int_target = matches!(&*i.ty, syn::Type::Path(p) if p.path.segments.last().map(|s| matches!(s.ident.to_string().as_str(), "u8" | "u16" | "u32" | "u64" | "u128" | "usize" | "i8" | "i16" | "i32" | "i64" | "i128" | "isize")).unwrap_or(false));
        if int_target && literal_only(&i.expr) == Some(true) {
            if self.const_depth == 0 {
                self.push(
                    "ME003",
                    Severity::Low,
                    Confidence::Low,
                    syn::spanned::Spanned::span(i),
                    "Floating-point risk (wasmvm 1.4.1 rejects floats)",
                    "float literal cast to an integer (`1e9 as u128` style). It is almost certainly constant-folded by the compiler, so it is reported with low confidence; verify the built wasm has no float opcodes.".into(),
                    "Write the integer literal directly (e.g. 1_000_000_000) so no float is involved at all.",
                );
            }
            return;
        }
        visit::visit_expr_cast(self, i);
    }
    fn visit_lit_float(&mut self, i: &'ast syn::LitFloat) {
        self.push_float(i.span(), format!("float literal `{}`", i));
    }
    fn visit_ident(&mut self, i: &'ast proc_macro2::Ident) {
        if i == "deserialize_any" {
            self.push(
                "ME003",
                Severity::Medium,
                Confidence::Medium,
                i.span(),
                "Floating-point risk (wasmvm 1.4.1 rejects floats)",
                "`deserialize_any` pulls serde's float-capable code paths into the wasm; wasmvm 1.4.1 (CosmWasm < 1.5) rejects modules with float instructions, while newer cosmwasm-check accepts them.".into(),
                "Deserialize into concrete typed structs (all fields String/u64/Uint128) instead of self-describing formats.",
            );
        }
    }
    fn visit_attribute(&mut self, a: &'ast syn::Attribute) {
        if a.path().is_ident("serde") {
            let t = a.meta.to_token_stream().to_string();
            let toks: Vec<String> = words(&t);
            let (what, sev, conf) = if toks.iter().any(|w| w == "untagged") {
                ("`#[serde(untagged)]`", Severity::Medium, Confidence::High)
            } else if toks.iter().any(|w| w == "flatten") {
                ("`#[serde(flatten)]`", Severity::Medium, Confidence::Medium)
            } else if t.contains("tag =") || t.contains("tag=") {
                ("internally tagged enum (`#[serde(tag = ..)]`)", Severity::Low, Confidence::Low)
            } else {
                visit::visit_attribute(self, a);
                return;
            };
            self.push(
                "ME003",
                sev,
                conf,
                syn::spanned::Spanned::span(a),
                "Floating-point risk (wasmvm 1.4.1 rejects floats)",
                format!("{what} makes serde buffer values through `deserialize_any`, which links float handling into the wasm. wasmvm 1.4.1 (CosmWasm < 1.5) rejects float instructions; newer cosmwasm-check still reports the wasm as valid."),
                "Replace with an externally tagged enum or a typed struct, then verify the built wasm has no f32/f64 opcodes (me-lint scans artifacts/*.wasm).",
            );
        }
        visit::visit_attribute(self, a);
    }
    fn visit_macro(&mut self, m: &'ast syn::Macro) {
        // v6: debug_assert* is compiled out of release (wasm) builds: what it compares checks nothing on chain
        let debug = m.path.segments.last().map(|s| s.ident.to_string().starts_with("debug_assert")).unwrap_or(false);
        let c = if debug { BoolCtx::Dead } else { self.consumer_ctx() };
        self.ctx.push(c);
        self.visit_macro_inner(m);
        self.ctx.pop();
    }
}

impl<'a> Scanner<'a> {
    fn visit_macro_inner<'ast>(&mut self, m: &'ast syn::Macro) {
        let toks = macro_tokens(m);
        let mname = m.path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default();
        if matches!(mname.as_str(), "assert_eq" | "assert_ne" | "debug_assert_eq" | "debug_assert_ne" | "assert" | "debug_assert" | "ensure" | "require" | "ensure_eq" | "ensure_ne") {
            if let Ok(args) = m.parse_body_with(syn::punctuated::Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated) {
                if matches!(mname.as_str(), "assert_eq" | "assert_ne" | "debug_assert_eq" | "debug_assert_ne" | "ensure_eq" | "ensure_ne") && args.len() >= 2 {
                    let addr = mentions_address(&args[0]) || mentions_address(&args[1]);
                    self.record_cmp(&args[0], &args[1], addr);
                }
                for e in &args {
                    self.visit_expr(e);
                }
            }
        }
        let has_addr = toks.iter().enumerate().any(|(k, t)| t.is_ident && t.text == "address" && !(k >= 2 && toks[k - 1].text == "." && toks[k - 2].text == "contract"));
        if has_addr {
            let eq_macro = matches!(mname.as_str(), "assert_eq" | "assert_ne" | "debug_assert_eq" | "debug_assert_ne");
            let punct_cmp = toks.windows(2).any(|w| (w[0].text == "=" || w[0].text == "!") && w[1].text == "=");
            if (eq_macro || punct_cmp) && self.cur_ctx() == BoolCtx::Live {
                if let Some(f) = self.stack.last_mut() {
                    f.compares_address = true;
                }
            }
        }
        for t in &toks {
            if t.is_lit && t.text.starts_with('"') {
                if let Ok(s) = syn::parse_str::<syn::LitStr>(&t.text) {
                    let v = s.value();
                    if v == DID_PATH {
                        if let Some(f) = self.stack.last_mut() {
                            f.mentions_did_path = true;
                        }
                    }
                    if looks_like_grpc_path(&v) && !self.remote_packer {
                        self.check_path(t.span, &v);
                    }
                }
            }
        }
        visit::visit_macro(self, m);
    }
}

impl Scanner<'_> {
    /// ME002 decision for one static path, depending on which me-hub version the contract targets.
    fn check_path(&mut self, span: Span, path: &str) {
        if WHITELIST_COMMON.contains(&path) {
            return;
        }
        let (old, new) = (path == PATH_OLD_ONLY, path == PATH_NEW_ONLY);
        match (old, new, self.hub) {
            (true, _, MeHub::V2019) | (_, true, MeHub::V2020) => {}
            (true, _, MeHub::Both) => self.push_version(span, path, "v2.0.19 and earlier (the testnet runs v2.0.18-8 today)", "v2.0.20 and later (removed; the replacement is /metaearth.wstaking.Query/FixedDepositForSctPrompt)", "/metaearth.wstaking.Query/FixedDepositForSctPrompt once v2.0.20 is live"),
            (_, true, MeHub::Both) => self.push_version(span, path, "v2.0.20 and later (the testnet runs v2.0.18-8 until governance upgrades it)", "v2.0.19 and earlier (not on the whitelist, so the query fails today)", "/metaearth.wstaking.Query/FixedDeposit until the chain is upgraded"),
            (true, _, MeHub::V2020) | (_, true, MeHub::V2019) => self.push_me002(span, path),
            _ => self.push_me002(span, path),
        }
    }

    fn push_version(&mut self, span: Span, path: &str, valid: &str, invalid: &str, other: &str) {
        self.push(
            "ME002",
            Severity::Medium,
            Confidence::High,
            span,
            "Stargate path is only valid on one me-hub version",
            format!("`{path}` is accepted on me-hub {valid}, but not on {invalid}. {WHITELIST_TEXT}."),
            &format!("Pick the chain version you deploy to (me-lint --me-hub-version 2.0.19|2.0.20). To work on both, make the path configurable at instantiate/migrate, or fall back to {other}; the response type is QueryGetFixedDepositResponse in both."),
        );
    }

    fn push_me002(&mut self, span: Span, path: &str) {
        self.push(
            "ME002",
            Severity::High,
            Confidence::High,
            span,
            "Stargate/gRPC path outside the ME whitelist",
            format!("`{path}` is not accepted on the targeted me-hub version, so the query fails at runtime. {WHITELIST_TEXT}."),
            "Use a whitelisted path, or query through a CosmWasm built-in (bank/staking) QueryRequest variant, or pass the data in through the message instead.",
        );
    }

    fn push_float(&mut self, span: Span, what: String) {
        if self.const_depth > 0 {
            return;
        }
        self.push(
            "ME003",
            Severity::High,
            Confidence::Medium,
            span,
            "Floating-point risk (wasmvm 1.4.1 rejects floats)",
            format!("{what}. The ME node runs wasmvm 1.4.1; CosmWasm only allows floats from 1.5, so a wasm containing float instructions is rejected at store time (newer cosmwasm-check still passes it). Only matters if this code is linked into the wasm."),
            "Use integer / Decimal / Uint128 arithmetic; avoid f32/f64 in contract code and in types derived via serde.",
        );
    }
}

/// Collect `const NAME: &str = "..."` values across a file (any nesting).
pub fn collect_consts(file: &syn::File, into: &mut HashMap<String, String>) {
    struct C<'a>(&'a mut HashMap<String, String>);
    impl<'ast> Visit<'ast> for C<'_> {
        fn visit_item_const(&mut self, i: &'ast syn::ItemConst) {
            if let Some(s) = lit_str_value(&i.expr) {
                self.0.insert(i.ident.to_string(), s);
            }
        }
        fn visit_impl_item_const(&mut self, i: &'ast syn::ImplItemConst) {
            if let Some(s) = lit_str_value(&i.expr) {
                self.0.insert(i.ident.to_string(), s);
            }
        }
    }
    C(into).visit_file(file);
}

/// v6: identifiers of cross-chain query packets (ICA module-safe queries, async-icq). A crate that names one of
/// these packs gRPC paths for another chain to execute.
pub const REMOTE_QUERY_TYPES: [&str; 5] = ["MsgModuleQuerySafe", "AbciQueryRequest", "InterchainQueryPacketData", "CosmosQuery", "RequestQuery"];

pub fn file_packs_remote_queries(file: &syn::File) -> bool {
    let mut toks = vec![];
    flatten(file.to_token_stream(), &mut toks);
    toks.iter().any(|t| t.is_ident && REMOTE_QUERY_TYPES.contains(&t.text.as_str()))
}

/// `const NAME: bool = <literal bool expr>;` outside test-only code. A name seen with two values is dropped.
pub fn collect_bool_consts(file: &syn::File, into: &mut HashMap<String, Option<bool>>) {
    struct C<'a>(&'a mut HashMap<String, Option<bool>>);
    impl<'ast> Visit<'ast> for C<'_> {
        fn visit_item_mod(&mut self, i: &'ast syn::ItemMod) {
            if !attrs_are_test(&i.attrs) {
                visit::visit_item_mod(self, i);
            }
        }
        fn visit_item_const(&mut self, i: &'ast syn::ItemConst) {
            if attrs_are_test(&i.attrs) || !matches!(&*i.ty, syn::Type::Path(p) if p.path.is_ident("bool")) {
                return;
            }
            let v = const_bool(&i.expr);
            let e = self.0.entry(i.ident.to_string()).or_insert(v);
            if *e != v {
                *e = None;
            }
        }
    }
    C(into).visit_file(file);
}

/// True when any identifier or string in the file has the word mec/umec (used to qualify weak ME005 hits).
pub fn file_mentions_mec(file: &syn::File) -> bool {
    let mut toks = vec![];
    flatten(file.to_token_stream(), &mut toks);
    toks.iter().any(|t| (t.is_ident || (t.is_lit && t.text.starts_with('"'))) && words(&t.text).iter().any(|w| w == "mec" || w == "umec" || w == "mecs"))
}
