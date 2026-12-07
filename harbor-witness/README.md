# Witness Quorum v2 (HARBOR S1 prototype)

Independence-weighted corroboration score for an event, computed from ME ID holders who commit evidence hashes.
The design report (scoring formula, adversarial tests, known weaknesses) is kept outside this repository; the sections below and the tests in `contract/tests/` are the in-repo reference.

Layout: `contract/` (CosmWasm, `witness-quorum`), `web/` (Vite + Preact demo, local simulation), `deploy/` (testnet deploy script), `docker.sh` (Rust in a container).

## Reviewer 5-minute path

Prerequisites: Docker (Docker Desktop or Docker Engine, verified with 29.x), Git, network access to Docker Hub and crates.io for the first build, about 2 GB free disk. Node.js 18+ is needed only for the optional web demo (step 3). The tests do not touch any network, key or testnet. Commands are POSIX shell (Git Bash on Windows, macOS, Linux). Measured on a Windows laptop with `rust:1-slim-bookworm` already pulled: step 2 takes about 30 s on a fresh cache (compiles all crates; allow a few minutes on a slow connection or the first image pull).

1. Clone and enter the branch (access is granted on submission):
   ```sh
   git clone -b harbor/witness https://github.com/Kinoko1412/mandate.git && cd mandate/harbor-witness
   ```
2. Run the tests (Docker only; both builds, see below):
   ```sh
   ./docker.sh "cargo test && cargo test --features test-only-witness"
   ```
   Expect two runs of `4 passed` (unit) and `24 passed` (integration), all `test result: ok`.
   - `docker.sh` is a POSIX script: on PowerShell run `bash ./docker.sh "..."` (Git for Windows provides bash). It sets `MSYS_NO_PATHCONV=1` itself, so no prefix is needed in Git Bash.
   - It uses the fixed cache volumes `hw-target` and `hw-cargo-registry` and the container name `hw-build`; a second run while the first is still going fails with "container name already in use" (set `CONTAINER_NAME=other` to avoid that). The volume names are not configurable; to use fresh volumes, run the equivalent command by hand (Git Bash; replace the volume names):
     ```sh
     MSYS_NO_PATHCONV=1 docker run --rm -i -v "$(pwd -W):/src" -v my-target:/src/contract/target -v my-registry:/usr/local/cargo/registry -e CARGO_BUILD_JOBS=2 -w /src/contract rust:1-slim-bookworm sh -c "cargo test && cargo test --features test-only-witness"
     ```
     (run from `harbor-witness/`; on macOS / Linux use `$(pwd)` instead of `$(pwd -W)`).
3. Optional, see the demo: `cd web && npm install && npm run dev` (fictional scenario, simulated data, nothing is sent).
4. On-chain record (ME testnet `mechain_400-1`). Primary: production build, code id 81 (wasm sha256 `01d8d902f43b063fb5efd96bc570b87758e1bd3b81d0c8d4294708ad03fc0194`, reproducible from the same commit; `test-only-witness` off; full list in `deploy/out/results-prod.json`):
   - contract [`me1mwzgmnulkgk4r5txrvr2ve3zvjdhxj09epvpwr5yeeqp4xqdsmfst44xas`](https://www.explorer-testnet.me/en-US/accountDetails/me1mwzgmnulkgk4r5txrvr2ve3zvjdhxj09epvpwr5yeeqp4xqdsmfst44xas?isContractAddress=true)
   - submit_witness tx (the one real ME ID) [`CF0CD4BBD6AD4F590C08AE5F02178DB37AE6C5B1FDAE7E1DF2744E7B4AF95F3D`](https://www.explorer-testnet.me/en-US/transactions/CF0CD4BBD6AD4F590C08AE5F02178DB37AE6C5B1FDAE7E1DF2744E7B4AF95F3D)
   - buy_license tx [`8FF7511D8DCAB715D94889356CB30DAA4CF1E442581BD92B27000940AF298347`](https://www.explorer-testnet.me/en-US/transactions/8FF7511D8DCAB715D94889356CB30DAA4CF1E442581BD92B27000940AF298347) (code 5, `ScoreTooLow`: with one real witness the score is 25/60, so the license is correctly refused)
   - Earlier build (code id 74, demo build with TEST ONLY borrowed witnesses, 73/60; full list in `deploy/out/results.json`, recorded before the N15 license-timing change):
     - contract [`me1qt3gc92yfvdcrz8t3hur3yv8elqfxen6pfa0qquj54r68af354asjt5fjy`](https://www.explorer-testnet.me/en-US/accountDetails/me1qt3gc92yfvdcrz8t3hur3yv8elqfxen6pfa0qquj54r68af354asjt5fjy?isContractAddress=true)
     - create_event tx [`793A0C2DC26C72A625E534E19A92009AAA247B3C59673A79636DEAD4829BF95B`](https://www.explorer-testnet.me/en-US/transactions/793A0C2DC26C72A625E534E19A92009AAA247B3C59673A79636DEAD4829BF95B)
     - buy_license tx [`A5C85148683B91D875218F4D71B7BC7AE6E623EE626CF243D8545D0046F21196`](https://www.explorer-testnet.me/en-US/transactions/A5C85148683B91D875218F4D71B7BC7AE6E623EE626CF243D8545D0046F21196)

me-lint lives on branch `harbor/base`; the CI workflow of this branch checks it out and scans `contract/` with it.

CI workflow included (manual trigger): `.github/workflows/ci.yml` runs `cargo test` (default and `--features test-only-witness`), the cosmwasm optimizer 0.15.1 build with sha256 in the job summary, `cosmwasm-check` 1.4.x and a me-lint self-scan. It only runs when started by hand (`workflow_dispatch`); nothing runs on push or pull request.

License: TBD by the team before submission.

## Two builds: production vs testnet demo

| | default (production) | `--features test-only-witness` (testnet demo build only) |
|---|---|---|
| borrowed-DID witness slots | **not compiled in** | up to 3, set by the owner at instantiate |
| `InstantiateMsg.test_only_subjects` | field does not exist; a message carrying it is rejected (`unknown field`) | accepted |
| `config` / `score` / `license` responses | no TEST ONLY fields | extra `test_only*` fields, separate TEST ONLY score |
| tx attributes | no `test_only` attributes | `test_only` attributes |

**The testnet Demo build is built with the feature `test-only-witness` ON** (the team has only 1 real ME ID, so the demo borrows 2 public DIDs for TEST ONLY witnesses). The production build has it OFF and contains no such code. Do not deploy the demo build for real use.

```sh
./docker.sh "cargo test"                              # default build, 24 integration + 4 unit tests
./docker.sh "cargo test --features test-only-witness" # demo build, 24 integration + 4 unit tests
```

wasm: build with `cosmwasm/optimizer:0.15.1` (Rust 1.75, wasmvm 1.4 compatible, no floats). The optimizer does not take cargo features, so the demo wasm is built from a copy of the crate whose `Cargo.toml` has `default = ["test-only-witness"]`. Hashes are in the report.

## Money flow and timing

- A witness commit is valid when `window_start <= block time <= window_end`. A commit outside the window or outside the event geocell is a violation: with a deposit it is recorded as forfeited, without one it is rejected.
- `buy_license` is accepted only **after** the window has ended (`block time > window_end`), when the score can no longer change. The buyer pays exactly `license_price`; it is split by witness points together with any forfeited deposits; integer-division dust goes to the event creator.
- A valid witness gets its own deposit back with `claim_deposit` once the window has ended, whether or not a license was sold.
- Forfeited deposits that no license sale has paid out go to the event creator with `claim_forfeit`, after `window_end + refund_grace_seconds` (set at instantiate, default 86400 = 24h, at most 30 days). A sale before then pays them to the valid witnesses instead. Nothing stays locked in the contract.
- Forfeited deposits of late commits that arrive after a license was sold are claimable by the event creator after the refund grace period (default 24h).
- Messages that do not take funds (`instantiate`, `create_event`, `claim_deposit`, `claim_forfeit`) refuse attached funds.

## Known limitations

- **Mempool front-running of the photo hash.** `submit_witness` carries the photo's sha256 in clear. Someone else with an ME ID who sees the transaction before it is included can submit the same hash first; the original witness then gets `DuplicatePhoto` and the copier is counted (and paid) instead. More generally, a hash proves nothing about who holds the photo. Mitigation is planned (see Roadmap).
- **Self-dealing buyers (accepted trade-off).** The contract refuses a buyer that is itself a witness of the event (or the borrowed-DID address of one), but it cannot tell that several accounts share one owner. A payer who controls the witnesses and buys from a fresh address gets the money back (test `adv_b2_payer_with_own_witness_farm_gets_money_back_not_blocked`). The score measures independence between ME IDs, not between the people who pay; we accept this rather than add an off-chain identity check.
- The DID age bonus is inferred from the DID number (issuer convention, not a protocol guarantee).

## Roadmap

- **commit-reveal (planned):** witnesses first commit `hash(photo_sha256, witness address, salt)` inside the window and reveal after it closes, so a copied commitment is useless to anyone else. This changes the message interface and is not implemented yet.
