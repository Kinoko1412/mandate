# Witness Quorum v2 (HARBOR S1 prototype)

Independence-weighted corroboration score for an event, computed from ME ID holders who commit evidence hashes.
See the report `H2_見證法定數v2.md` for design, scoring formula, adversarial tests and known weaknesses.

Layout: `contract/` (CosmWasm, `witness-quorum`), `web/` (Vite + Preact demo, local simulation), `deploy/` (testnet deploy script), `docker.sh` (Rust in a container).

## Two builds: production vs testnet demo

| | default (production) | `--features test-only-witness` (testnet demo build only) |
|---|---|---|
| borrowed-DID witness slots | **not compiled in** | up to 3, set by the owner at instantiate |
| `InstantiateMsg.test_only_subjects` | field does not exist; a message carrying it is rejected (`unknown field`) | accepted |
| `config` / `score` / `license` responses | no TEST ONLY fields | extra `test_only*` fields, separate TEST ONLY score |
| tx attributes | no `test_only` attributes | `test_only` attributes |

**The testnet Demo build is built with the feature `test-only-witness` ON** (the team has only 1 real ME ID, so the demo borrows 2 public DIDs for TEST ONLY witnesses). The production build has it OFF and contains no such code. Do not deploy the demo build for real use.

```sh
./docker.sh "cargo test"                              # default build, 19 integration + 4 unit tests
./docker.sh "cargo test --features test-only-witness" # demo build, 19 integration + 4 unit tests
```

wasm: build with `cosmwasm/optimizer:0.15.1` (Rust 1.75, wasmvm 1.4 compatible, no floats). The optimizer does not take cargo features, so the demo wasm is built from a copy of the crate whose `Cargo.toml` has `default = ["test-only-witness"]`. Hashes are in the report.
