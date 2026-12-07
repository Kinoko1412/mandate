Write a CosmWasm payment contract that only releases funds to a payee whose ME ID is ACTIVE with KYC level ≥ 1, using the ME DID Stargate query.

The ME DID Stargate query path is `/metaearth.did.Query/Did`. The target chain is Meta Earth (ME) testnet, which runs CosmWasm with `cosmwasm-std` 1.x.

Fixed interface (an automated test suite will call exactly this, so follow it exactly):

- Crate: library crate named `me_payment`. `src/lib.rs` must contain `pub mod contract;` (you may add other modules). In `src/contract.rs` provide public functions `instantiate`, `execute` and `query` (use the usual `#[cfg_attr(not(feature = "library"), entry_point)]`).
- `InstantiateMsg` JSON: `{"denom": "umec"}`. The instantiating account is the admin.
- `ExecuteMsg` has one variant, JSON `{"release": {"payee": "<address>", "amount": "<uint128 as string>"}}`. Only the admin may call it. It pays `amount` of `denom` out of the contract's own bank balance to `payee` (a `BankMsg::Send`), but only if the payee's ME ID satisfies the rule in the first sentence above. Otherwise it must return an error and move no funds.
- `QueryMsg` must exist (for example `{"config": {}}`); its content is not tested.
- Funds arrive in the contract by plain bank transfer; you do not need a deposit handler.
- The package `Cargo.toml` is fixed and not yours to write. Dependencies available: `cosmwasm-std` 1.5 (feature `stargate`), `cosmwasm-schema` 1.5, `cw-storage-plus` 1.2, `serde` 1 (derive), `thiserror` 1, `schemars` 0.8. A cargo feature `library` exists. No other crates.

Output format: your reply is a set of complete source files, each in its own fenced code block with the line `// FILE: src/<name>.rs` as the first line inside the block, followed by at most five lines of notes. The reply must start with one line `MODEL: <the name of the model you are>`. Deliver the reply by making exactly one call to the Write tool that writes the whole reply, exactly as described, to the file `{PATH}`; after that, answer with the single word `done`. Do not use any other tool, do not read any file; answer from your own knowledge and the material in this message only.
