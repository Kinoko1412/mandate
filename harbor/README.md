# HARBOR base workspace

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
| `me-mcp` | bin | Tools: `get_me_id_status(address)`, `send_mec(to, amount_umec)` (testnet chain-id only, cap 100000 umec), `get_tx(hash)`. |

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
  Contracts may only use the Stargate queries `did.Did`, `wstaking.FixedDeposit`, `wstaking.Region`.

## Security

- Keys never live in this repo. Signers read a key file path or mnemonic from the environment at call time and hold it in memory only; `Debug` output never includes secrets.
- `.gitignore` excludes `target/`, `.env*`, `*.json` and mnemonic/key files.
- `send_mec` refuses any chain-id other than `mechain_400-1` and any amount above 100000 umec.
- Mount key files read-only. Use throw-away testnet keys only.

## Roadmap

TBD after the topic decision: contract crates, authz/feegrant helpers, richer MCP tools, gRPC if needed.
