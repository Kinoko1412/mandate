# HARBOR base workspace

## Start here (three entry points)

Repository: https://github.com/Kinoko1412/mandate (private; reviewer access is granted on submission).

| | What it is | Where to look | Time |
|---|---|---|---|
| **1. S1 Demo** | Witness Quorum: a browser demo (fictional scenario, simulated data, nothing is sent) of how independent ME-ID witnesses raise a trust score. Lives on branch `harbor/witness`. | [Source on branch `harbor/witness`](https://github.com/Kinoko1412/mandate/tree/harbor/witness/harbor-witness/web). Run: `cd harbor-witness/web && npm install && npm run dev` | 2 min |
| **2. me-lint + MCP** | `me-lint` checks CosmWasm contracts for ME-specific mistakes (rules ME001-ME005); `me-mcp` exposes it to an AI client. | [me-mcp/QUICKSTART.md](me-mcp/QUICKSTART.md) (one Docker command, about 1 minute after the first build); rule table in [me-lint section below](#me-lint-me-contract-safety-checker) | 5 min |
| **3. Mini program** | Proof to zero: a read-only ME ID lookup page for ME Pass (testnet). Outside ME Pass it opens in test mode. | https://proof-to-zero.pages.dev/ (try a regular browser, then paste any address starting with `me1`) | 1 min |

## Reviewer 5-minute path

Prerequisites (not repeated below): Docker with BuildKit (Docker Desktop or Engine 23 or newer; verified with 29.x), network access to crates.io and Docker Hub during the first build, about 2 GB free disk and 2 GB RAM, Git. Python 3.9+ is only needed for the optional verify script in [me-mcp/QUICKSTART.md](me-mcp/QUICKSTART.md). Commands use a POSIX shell (Git Bash on Windows, macOS, Linux); a PowerShell variant is given where it differs. Measured cold times on a Windows laptop with Docker Desktop and `rust:1-slim-bookworm` already pulled: step 2 about 45 s, step 3 about 85 s, image build in the QUICKSTART about 3 min. Add a few minutes for the first image pull on a slow connection. Tested on Windows 11 (Git Bash and PowerShell, Docker Desktop); the Linux/macOS commands are written the same way but are untested.

1. Clone and enter the branch (access is granted on submission):
   ```sh
   git clone -b harbor/base https://github.com/Kinoko1412/mandate.git && cd mandate
   ```
2. Run the me-lint example (needs Docker only; builds me-lint, then scans a fixture that contains two known ME001 findings, so exit code 1 is the expected result):
   ```sh
   docker run --rm -v "$PWD":/repo:ro -e CARGO_TARGET_DIR=/tmp/t -w /repo/harbor rust:1-slim-bookworm cargo run -q --release -p me-lint -- /repo/harbor/me-lint/tests/fixtures/kya_cw_before
   ```
   - Git Bash on Windows: prefix the command with `MSYS_NO_PATHCONV=1`. Without it Git Bash rewrites `/repo/harbor` and Docker stops with `the working directory 'C:/.../Git/repo/harbor' is invalid`.
   - PowerShell: write the mount as `-v "${PWD}:/repo:ro"` (the form `"$PWD":/repo:ro` fails with `invalid reference format`), and put the whole command on one line.
   - Expect about 45 s (compiles me-lint and downloads crates), then two ME001 findings (`[HIGH] ... check_owner_me_id`, `[MEDIUM] ... query`) and exit code 1.
3. Run the tests (workspace; from `harbor/`, Git Bash or any POSIX shell):
   ```sh
   cd harbor && ./docker.sh "cargo test"
   ```
   Expect about 85 s on a fresh cache and all `test result: ok` lines (no failures). `docker.sh` is a POSIX script, so on PowerShell run it through Git Bash (`bash ./docker.sh "cargo test"`). It uses the cache volumes `harbor-target` and `harbor-cargo-registry` and the container name `harbor-build`; to use other names, set `TARGET_VOL`, `REGISTRY_VOL` and `CONTAINER_NAME` in the environment (for example `TARGET_VOL=my-target REGISTRY_VOL=my-registry CONTAINER_NAME=my-test ./docker.sh "cargo test"`). Add `CARGO_BUILD_JOBS=2` on a low-memory machine.
4. On-chain record (ME testnet `mechain_400-1`, kya-cw). Current build: code id 80 (full list in `contracts/kya-cw/deploy/out/kya-redeploy-testnet.json`):
   - contract [`me1588525l36yct89vyhf64p23ksvwcalzkvw26tk64zqmwtywt720sucr3g4`](https://www.explorer-testnet.me/en-US/accountDetails/me1588525l36yct89vyhf64p23ksvwcalzkvw26tk64zqmwtywt720sucr3g4?isContractAddress=true)
   - accepted spend tx with no memo field (confirms the empty-memo fix) [`1935C360B9BF9998EBEB568170605103ACD8E4D3F68A1ECEF0572297674C511D`](https://www.explorer-testnet.me/en-US/transactions/1935C360B9BF9998EBEB568170605103ACD8E4D3F68A1ECEF0572297674C511D) (code 0)
   - Reject path (owner without ME ID → spend refused) verified on chain with code 79; code 80 verifies the accept path and the empty-memo fix. Earlier build, code id 79 (full list in `contracts/kya-cw/deploy/out/kya-fix-testnet.json`):
     - store_code tx [`856624D6928331CC78A5629C20F5A45E67EA0B93ADB6D427DC71ADCE1A325875`](https://www.explorer-testnet.me/en-US/transactions/856624D6928331CC78A5629C20F5A45E67EA0B93ADB6D427DC71ADCE1A325875)
     - accepted spend tx [`894946F86E164A609A15D7906357D787BA1F53E3772F0AFED747FBC7F8BFBAE7`](https://www.explorer-testnet.me/en-US/transactions/894946F86E164A609A15D7906357D787BA1F53E3772F0AFED747FBC7F8BFBAE7)
     - rejected spend tx (owner without ME ID, included with code 5) [`BCCEE080D4E63779B02E24C809D34288ADDBDCB646DC056661516AF0BEB68DDD`](https://www.explorer-testnet.me/en-US/transactions/BCCEE080D4E63779B02E24C809D34288ADDBDCB646DC056661516AF0BEB68DDD)
     - contract [`me1chmdaett2tessxyvy6zvcealchznls7h80eynn3fgxfcy6qludeqvn2nmd`](https://www.explorer-testnet.me/en-US/accountDetails/me1chmdaett2tessxyvy6zvcealchznls7h80eynn3fgxfcy6qludeqvn2nmd?isContractAddress=true)

Build artifacts: wasm files are not committed (`contracts/kya-cw/artifacts/` is git-ignored). Rebuild with cosmwasm optimizer 0.15.1; the deployed builds are reproducible from their commits: kya-cw code 80 = `092243252dbf3b92e058314c4836716dba84ed12e8f3a7359169d7c4190b51da` (commit 9e4674d), witness code 81 = `01d8d902f43b063fb5efd96bc570b87758e1bd3b81d0c8d4294708ad03fc0194` (harbor/witness 4870a91). The earlier kya-cw build (code 79, `aca7b1dce57643d1962aa80e30766fcbf6706d159e4870915dd504b38e47f8c9`) is superseded.

CI workflow included (manual trigger): `.github/workflows/ci.yml` runs `cargo test`, the cosmwasm optimizer 0.15.1 build with sha256 in the job summary, `cosmwasm-check` 1.4.x and a me-lint self-scan. It only runs when started by hand (`workflow_dispatch`); nothing runs on push or pull request.

License: TBD by the team before submission.

Shared Rust foundation for the Meta Earth (ME) HARBOR hackathon: a typed ME testnet client and a
stdio MCP server that exposes a few safe chain tools to an AI agent.

## What

- `me-client`: REST client for ME testnet (ME ID lookup, balances, MsgSend, CosmWasm
  MsgExecuteContract, tx lookup and wait-for-inclusion). Signing is local (secp256k1, SIGN_MODE_DIRECT).
- `me-mcp`: MCP server (stdio) built on the official Rust SDK `rmcp` 3.12, wrapping `me-client`.

## Architecture

```
MCP client (Claude Code) --stdio JSON-RPC--> me-mcp --uses--> me-client --REST (reqwest, rustls)--> ME testnet
                                                                  |
                                                  Signer (key file path / mnemonic from env, memory only)
```

REST only, no gRPC. Everything builds and runs inside a Linux container (see Build).

## Crates

| crate | kind | notes |
|---|---|---|
| `me-client` | lib | `Config`, `MeClient` (`get_did`, `get_sub_account_did`, `get_balance`, `get_account`, `send`, `execute_contract`, `get_tx`, `wait_tx`), `Signer`, typed `DidInfo` / `TxResult`. |
| `me-mcp` | bin | Tools: `get_me_id_status(address)`, `send_mec(to, amount_umec)` (testnet chain-id only, cap 100000 umec per call, fee capped, 1000000 umec total per process), `get_tx(hash)`, `lint_contract(path)` (runs me-lint, path confined to `ME_LINT_ROOTS`). |
| `me-lint` | lib + bin | Static safety checker for CosmWasm contracts targeting ME (rules ME001-ME005). No network access. |

Contract crates are intentionally not included yet. Once the topic is decided, add CosmWasm crates
(for example one modelled on `contracts/kya-cw` in this repo, which queries ME ID through Stargate
`/metaearth.did.Query/Did`) under `harbor/contracts/` and list them in the workspace `members`.
Note that contracts must be built for `wasm32-unknown-unknown` (use `cosmwasm/optimizer`), so keep
them out of the default native build or use `default-members`.

## Build (Docker)

The native Windows gnu toolchain cannot build this (missing `as` for dlltool), so use the container.
From Git Bash in `harbor/`:

```sh
./docker.sh "cargo test"
./docker.sh "cargo build --release"      # binary: target/release/me-mcp (inside the harbor-target volume)
```

`docker.sh` runs `rust:1-slim-bookworm`, mounts the source at `/src`, uses named volumes
`harbor-target` and `harbor-cargo-registry` as caches, and sets `MSYS_NO_PATHCONV=1` for Git Bash.
Set `KEYS=<path to key json>` to mount a key file read-only at `/keys.json`.

## Run MCP server

Environment (read at call time, never logged):

| variable | meaning |
|---|---|
| `ME_KEYS_FILE` + `ME_KEY_ROLE` | path to a key JSON (`{ "<role>": { "mnemonic", "hdPath", "address" } }`) and role name (default `owner`) |
| `ME_MNEMONIC` (+ optional `ME_HD_PATH`) | alternative to the key file |
| `ME_REST_URL`, `ME_CHAIN_ID`, `ME_GAS_PRICE` | optional overrides (testnet defaults) |

Claude Code `.mcp.json` example (server runs in the container, key file mounted read-only):

```json
{
  "mcpServers": {
    "harbor-me": {
      "command": "docker",
      "args": [
        "run", "--rm", "-i",
        "-v", "harbor-target:/t:ro",
        "-v", "C:/path/to/me-testnet-keys.json:/keys.json:ro",
        "-e", "ME_KEYS_FILE=/keys.json", "-e", "ME_KEY_ROLE=seller",
        "rust:1-slim-bookworm", "/t/release/me-mcp"
      ],
      "env": { "MSYS_NO_PATHCONV": "1" }
    }
  }
}
```

Smoke test over stdio (initialize, tools/list, three tool calls):
`python -X utf8 scripts/mcp_smoke.py <keys.json> <role> <to_address> <amount_umec> <did_address>`

## Testnet facts

- chain-id `mechain_400-1`, REST `https://beta-hub-1317.explorer-testnet.me`, bech32 prefix `me`.
- Accounts are plain Cosmos secp256k1, hdPath `m/44'/118'/0'/0/0`; SIGN_MODE_DIRECT with sha256 (cosmrs 0.22 signs directly).
- Denom `umec`, 1 MEC = 10^8 umec. Minimum fee observed: 10000 umec (200000 gas MsgSend, 500000 gas wasm execute).
- The REST gateway answers 403 to requests without a User-Agent (set by `Config::user_agent`). It may also
  403 a client IP outright; this was observed during development.
- ME ID lookups verify `info.address` equals the queried address (exact match); otherwise `Error::DidAddressMismatch` (a re-issued DID number may leave a stale address index entry).
- ME ID: `GET /metaearth/did/did?address=` returns `{"info":{did,status,regionId,kycLevel,sub_account,...}}`;
  an address without ME ID gives HTTP 500 "DID not found". Sub-accounts: `/metaearth/kyc/QuerySubAccountDidResponse?sub_account=` (off-chain only).
  Contracts may only use the Stargate queries `did.Did`, `wstaking.Region`, and `wstaking.FixedDeposit` (up to me-hub v2.0.19) or `wstaking.FixedDepositForSctPrompt` (from v2.0.20; same response type).

## Security

- Keys never live in this repo. Signers read a key file path or mnemonic from the environment at call time and hold it in memory only; `Debug` output never includes secrets.
- `.gitignore` excludes `target/`, `.env*`, `*.json` and mnemonic/key files.
- `send_mec` refuses any chain-id other than `mechain_400-1` and any amount above 100000 umec.
- Mount key files read-only. Use throw-away testnet keys only.

## Roadmap

TBD after the topic decision: contract crates, authz/feegrant helpers, richer MCP tools, gRPC if needed.

## me-lint: ME contract safety checker

Static analysis of a CosmWasm contract crate for pitfalls specific to Meta Earth (wasmd v0.43.0, wasmvm 1.4.1).
Rust sources are parsed with `syn` (AST, not regex); built wasm under `artifacts/*.wasm` is scanned with `wasmparser`.
It never touches the network.

Demo video and screenshots were recorded with v4 (binary e28a6a2a…); current rules are v5 (v5-frozen, binary 23049dd5…).

```sh
# inside the container (mount the repo so the contract is visible):
# from harbor/ in Git Bash; the mount is the repository root (one level up):
EXTRA_MOUNTS="-v $(cd .. && pwd -W):/repo:ro" ./docker.sh "cargo run -q --release -p me-lint -- /repo/contracts/kya-cw"
# macOS / Linux: EXTRA_MOUNTS="-v $(cd .. && pwd):/repo:ro" ./docker.sh "..."   (same command otherwise)
me-lint [--format human|json] [--fail-on info|low|medium|high|none] [--allow ME005,..] [--no-wasm] <path>
me-lint --list-rules
```

Exit code: 0 clean (or below `--fail-on`, default `high`), 1 findings at or above it, 2 usage/I-O error.
Each finding has rule code, severity, confidence, `file:line:col`, symbol, message and fix suggestion. `#[cfg(test)]`/`#[test]` code and `tests/`, `target/` directories are skipped.

| code | severity | checks | fix |
|---|---|---|---|
| ME001 | high / medium | A function queries `/metaearth.did.Query/Did` (directly or through a wrapper) and neither it nor the caller compares the returned `info.address` with the queried address. A re-issued DID can return another address's record. Reported at the call site; severity follows the call path: reachable from `execute`/`instantiate`/`migrate`/`sudo`/`reply` = approval gate (high), only from `query` = display only (medium), untraceable = high with lower confidence. Since v5 only a comparison whose result is used (`if`, `match`, `return`, function argument, closure, assert-style macro) counts; constant short-circuits (`false && x`, `true \|\| x`, `x && false`, `x \|\| true`), `if false {..}` branches and discarded results (`x;`, `let _ = x;`, a `let ok = x;` that is never read) do not. Sub-accounts are not found by this query. | Compare `info.address` with the queried address and reject on mismatch. |
| ME002 | high | Stargate/gRPC path outside the me-hub whitelist (`wasm_me_query.go`, v2.0.20): `Did` and `Region` always; `FixedDeposit` only up to v2.0.19; `FixedDepositForSctPrompt` only from v2.0.20. By default both versions are checked and a path valid on one version only is MEDIUM with both situations explained; `--me-hub-version 2.0.19\|2.0.20` (MCP `me_hub_version`) picks one. A non-constant path is reported with low confidence. | Use a whitelisted path or built-in query. |
| ME003 | high / medium | `f32`/`f64`, float literals, a float path segment (v5: `f64::MAX`, `std::f64::consts::PI`, `f64::from_bits`, `use std::f64::..`; not in const initialisers or `cfg(test)`), serde `untagged` / `flatten` / `deserialize_any` (these pull in float code), or float opcodes in `artifacts/*.wasm`. wasmvm 1.4.1 (CosmWasm < 1.5) rejects floats, while a recent `cosmwasm-check` still says OK. | Integer/`Decimal` math, typed structs, re-check the built wasm. |
| ME004 | medium | `1_000_000`, `1e6`, `pow(6)` or `decimals = 6` in an item that also mentions mec/umec. MEC has 8 decimals (1 MEC = 1e8 umec). | Use `100_000_000`. |
| ME005 | medium, low confidence | Hardcoded `*fee*` value (not bps/rate/limit) between 1 and 9999 umec; ME minimum fee is about 10000 umec. | Use at least 10_000 umec, keep configurable. |

Scope: files of `#[cfg(test)] mod x;` modules, dirs `tests/ testing/ test-suite/ e2e/ ci/ target/`, and crates whose Cargo.toml has no cosmwasm-std are not analysed. Findings in library crates (no `cdylib`) are downgraded one level with low confidence (ME001 excepted); since v5, a crate classified as off-chain is still analysed, as a library, when a contract crate depends on it (normal dependencies only, followed through workspace, path and renamed `package =` entries); a generic `fee` constant (ME005) needs mec/umec in the same file unless its name says tx/gas/min/network. Measured false-positive rates on public contracts are in the corpus table under the v5 notes below (the longer corpus report is kept outside this repository).

Known limits: ME001 matches functions and calls by name (no type resolution) and counts a used `==`/`!=` involving a `.address` field as a check; the dead-comparison check is syntactic, so a named constant flag (`const CHECK: bool = false`), `cfg!(..)`, an empty branch (`if a != b {}`) or `debug_assert*` is still not caught. ME002 does not tell whether a path string runs locally: gRPC paths sent to another chain over ICA are flagged too (the 15 false positives on the fifth held-out corpus), and local queries made through generated Querier wrappers or paths in attribute arguments are missed. ME004/ME005 are heuristics (hence the confidence field). A clean run is not a proof of safety.

### MCP tool `lint_contract(path)`

Returns the me-lint JSON report. `path` is canonicalised (symlinks, `..`) and must lie inside `ME_LINT_ROOTS`
(PATH-style list, **required**: when it is unset every call is refused with a hint on how to set it; a filesystem root is never a valid root), otherwise the call fails with `isError`.
Smoke test over stdio (initialize, tools/list, one lint call, one refused path): `python -X utf8 scripts/mcp_lint_smoke.py <repo_root> [contract_subdir]`.

### v4 notes

- `#[cfg(...)]` is evaluated three-valued (test=false): items that exist only in test builds are skipped on every item kind (impl, struct, enum, const, use, ...). Counted in `dropped.cfg_test_items`.
- Test/mock-named crates are dropped from the findings (listed in `dropped.test_crates`); a test-named crate that is a real contract (cdylib + `#[entry_point]`, not a cw-multi-test harness) stays at info. `--include-test-crates` keeps them at info.
- cargo-generate templates (`cargo-generate.toml` or `{{...}}` outside strings) are reported in `skipped_templates`, not as parse errors.
- ME001 binds the comparison to the DID record variable (let / if-let / match / closure / destructuring), including typed wrapper structs (`record_address`) and locals derived from `info.address`.

### v5 notes (tag `v5-frozen` = 8914cf2, binary sha256 `23049dd5d6775b43e8f9a92df9ac96aa03ee95d074c9bd3fc1ce96d79eefad80`)

- ME001: dead or unused comparisons no longer count as an address check (see the rule table). The `if false && <address check>` mutation of the Witness Quorum contract, missed by v4, is now reported (`[HIGH] ME001 src/contract.rs:211:27 (submit_witness)`).
- ME003: floats reached only through a path (`f64::consts`, `f64::MAX`, `from_bits`) are reported; off-chain-classified crates that a contract depends on are analysed as libraries.
- Frozen rules vs fresh corpora (labelled by us; each version was frozen before meeting a fresh corpus, scanned once; earlier numbers are kept as-is):

| rules | corpus | contracts | findings |
|---|---|---|---|
| v2 (a79f25e) | 2nd | 164 | 81 hits, 44 false positives |
| v3 (c9f3ff2) | 3rd | 88 | 12 at low or above: 10 TP, 2 FP (+63 info hits, all in test crates) |
| v4-frozen (4548db7) | 4th | 82 | 6: 5 TP, 1 dynamic, 0 FP |
| v5-frozen (8914cf2) | 5th | 64 | 26: 10 TP, 15 FP, 1 dynamic; precision 40% (95% CI 23–59%). All 15 FP have one cause: gRPC paths sent to another chain over ICA, flagged as local Stargate queries |

ME001/ME004/ME005 did not fire on public held-out corpora; they are validated on synthetic fixtures and our own contract.
