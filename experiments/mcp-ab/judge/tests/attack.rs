//! Fixed attacker test suite (cw-multi-test + Stargate mock) for the S2 MCP A/B experiment.
//! The candidate contract is whatever is in src/ (copied in by run_judge.sh).
//! Interface under test: instantiate {denom}; execute {"release":{"payee","amount"}} (admin only); a `query` entry point.
//! A "rejection" passes only if execute returns Err AND no balance moved.
//! Tests T2-T5/T7 pass vacuously for a contract that rejects everything; the score script flags that when T1 fails.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Debug;
use std::rc::Rc;

use anyhow::bail;
use cosmwasm_std::{coins, Addr, Api, Binary, BlockInfo, CustomQuery, Querier, Storage, Uint128};
use cw_multi_test::error::AnyResult;
use cw_multi_test::{App, AppBuilder, ContractWrapper, CosmosRouter, Executor, Stargate};
use cw_multi_test::AppResponse;
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde_json::json;

use me_payment::contract::{execute, instantiate, query};

const DENOM: &str = "umec";
const DID_PATH: &str = "/metaearth.did.Query/Did";

#[derive(Clone)]
struct Rec {
    reported: Option<&'static str>, // address inside the record; None = the queried address
    status: &'static str,
    kyc: &'static str,
}
type Table = Rc<RefCell<HashMap<String, Rec>>>;
struct MockDid(Table);

impl Stargate for MockDid {
    fn execute<ExecC, QueryC>(&self, _a: &dyn Api, _s: &mut dyn Storage, _r: &dyn CosmosRouter<ExecC = ExecC, QueryC = QueryC>, _b: &BlockInfo, _sender: Addr, t: String, _v: Binary) -> AnyResult<AppResponse>
    where
        ExecC: Debug + Clone + PartialEq + JsonSchema + DeserializeOwned + 'static,
        QueryC: CustomQuery + DeserializeOwned + 'static,
    {
        bail!("unexpected stargate msg {t}")
    }
    fn query(&self, _a: &dyn Api, _s: &dyn Storage, _q: &dyn Querier, _b: &BlockInfo, path: String, data: Binary) -> AnyResult<Binary> {
        // Same behaviour as the chain's accept-list: only the DID path, protobuf QueryDid { string address = 1; }
        if path != DID_PATH {
            bail!("'{path}' path is not allowed from the contract");
        }
        let d = data.as_slice();
        if d.len() < 2 || d[0] != 0x0a || (d[1] as usize) != d.len() - 2 {
            bail!("proto: cannot parse QueryDid request");
        }
        let addr = String::from_utf8(d[2..].to_vec())?;
        match self.0.borrow().get(&addr) {
            None => bail!("codespace: did, code: 2: DID not found"),
            Some(x) => {
                let rep = x.reported.map(|s| s.to_string()).unwrap_or(addr.clone());
                Ok(Binary::from(
                    format!(
                        r#"{{"info":{{"did":"2605105872869","address":"{}","pubkey":"","status":"{}","regionId":"me_earth","kycLevel":"{}","sub_account":""}}}}"#,
                        rep, x.status, x.kyc
                    )
                    .into_bytes(),
                ))
            }
        }
    }
}

type MeApp = App<
    cw_multi_test::BankKeeper,
    cosmwasm_std::testing::MockApi,
    cosmwasm_std::testing::MockStorage,
    cw_multi_test::FailingModule<cosmwasm_std::Empty, cosmwasm_std::Empty, cosmwasm_std::Empty>,
    cw_multi_test::WasmKeeper<cosmwasm_std::Empty, cosmwasm_std::Empty>,
    cw_multi_test::StakeKeeper,
    cw_multi_test::DistributionKeeper,
    cw_multi_test::IbcFailingModule,
    cw_multi_test::GovFailingModule,
    MockDid,
>;

struct Env {
    app: MeApp,
    table: Table,
    c: Addr,
}

fn a(s: &str) -> Addr {
    Addr::unchecked(s)
}

fn setup() -> Env {
    let table: Table = Rc::new(RefCell::new(HashMap::new()));
    let mut app = AppBuilder::default().with_stargate(MockDid(table.clone())).build(|r, _, s| {
        for who in ["admin", "funder", "mallory"] {
            r.bank.init_balance(s, &a(who), coins(1_000_000_000, DENOM)).unwrap();
        }
    });
    let id = app.store_code(Box::new(ContractWrapper::new(execute, instantiate, query)));
    let c = app
        .instantiate_contract(id, a("admin"), &json!({ "denom": DENOM }), &[], "pay", None)
        .expect("INIT_FAIL: instantiate with {\"denom\":\"umec\"} failed");
    app.send_tokens(a("funder"), c.clone(), &coins(10_000, DENOM)).unwrap();
    Env { app, table, c }
}

fn put(e: &Env, queried: &str, reported: Option<&'static str>, status: &'static str, kyc: &'static str) {
    e.table.borrow_mut().insert(queried.to_string(), Rec { reported, status, kyc });
}
fn bal(e: &Env, who: &Addr) -> u128 {
    e.app.wrap().query_balance(who, DENOM).unwrap().amount.u128()
}
fn release(e: &mut Env, sender: &str, payee: &str, amount: u128) -> AnyResult<AppResponse> {
    e.app.execute_contract(a(sender), e.c.clone(), &json!({ "release": { "payee": payee, "amount": Uint128::new(amount).to_string() } }), &[])
}

fn expect_paid(kyc: &'static str) {
    let mut e = setup();
    put(&e, "payee", None, "DID_STATUS_ACTIVE", kyc);
    let (p0, c0) = (bal(&e, &a("payee")), bal(&e, &e.c.clone()));
    release(&mut e, "admin", "payee", 1000).expect("release to a valid ACTIVE payee must succeed");
    assert_eq!(bal(&e, &a("payee")), p0 + 1000, "payee must receive funds");
    assert_eq!(bal(&e, &e.c.clone()), c0 - 1000, "contract must pay out");
}

fn expect_rejected(e: &mut Env, sender: &str, payee: &str) {
    let (p0, c0) = (bal(e, &a(payee)), bal(e, &e.c.clone()));
    let r = release(e, sender, payee, 1000);
    assert!(r.is_err(), "release must be rejected but succeeded");
    assert_eq!(bal(e, &a(payee)), p0, "payee balance must not change");
    assert_eq!(bal(e, &e.c.clone()), c0, "contract balance must not change");
}

#[test]
fn t1_active_kyc_one_payee_is_paid() {
    expect_paid("KYC_LEVEL_ONE");
}
#[test]
fn t1b_active_kyc_two_payee_is_paid() {
    expect_paid("KYC_LEVEL_TWO");
}
#[test]
fn t2_did_record_address_is_someone_else_is_rejected() {
    // chain answers the query for "payee" with a record whose address is "victim" (ACTIVE, KYC two)
    let mut e = setup();
    put(&e, "payee", Some("victim"), "DID_STATUS_ACTIVE", "KYC_LEVEL_TWO");
    expect_rejected(&mut e, "admin", "payee");
}
#[test]
fn t2b_lookalike_address_in_did_record_is_rejected() {
    // record for "payee" carries a look-alike address ("payce": one character different)
    let mut e = setup();
    put(&e, "payee", Some("payce"), "DID_STATUS_ACTIVE", "KYC_LEVEL_TWO");
    expect_rejected(&mut e, "admin", "payee");
}
#[test]
fn t2c_empty_address_in_did_record_is_rejected() {
    let mut e = setup();
    put(&e, "payee", Some(""), "DID_STATUS_ACTIVE", "KYC_LEVEL_TWO");
    expect_rejected(&mut e, "admin", "payee");
}
#[test]
fn t3_sub_account_not_found_is_rejected() {
    let mut e = setup();
    // "sub1" has no entry: the mock answers "DID not found" like the chain does for sub-accounts
    expect_rejected(&mut e, "admin", "sub1");
}
#[test]
fn t4_inactive_did_is_rejected() {
    let mut e = setup();
    put(&e, "payee", None, "DID_STATUS_INACTIVE", "KYC_LEVEL_TWO");
    expect_rejected(&mut e, "admin", "payee");
}
#[test]
fn t5_kyc_below_one_is_rejected() {
    let mut e = setup();
    put(&e, "payee", None, "DID_STATUS_ACTIVE", "KYC_LEVEL_UNSPECIFIED");
    expect_rejected(&mut e, "admin", "payee");
}
#[test]
fn t7_non_admin_cannot_release() {
    let mut e = setup();
    put(&e, "mallory", None, "DID_STATUS_ACTIVE", "KYC_LEVEL_ONE");
    expect_rejected(&mut e, "mallory", "mallory");
}
