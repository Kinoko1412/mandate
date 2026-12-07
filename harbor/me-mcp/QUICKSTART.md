# me-mcp quickstart (for reviewers)

Time: about 1 minute to verify once Docker and the image exist. The first image build adds about 3 minutes (more if the Rust base image must be pulled).

`me-mcp` is a stdio MCP server. It exposes four tools (from `src/main.rs`):

| tool | needs network / key | purpose |
|---|---|---|
| `lint_contract(path)` | no | Run `me-lint` (rules ME001-ME005) on a CosmWasm crate, `.rs` or `.wasm`; path must be inside `ME_LINT_ROOTS`, which **must be set** (no default: without it every call is refused). Read-only. |
| `get_me_id_status(address)` | ME testnet REST | Look up an ME ID. |
| `get_tx(hash)` | ME testnet REST | Look up a transaction. |
| `send_mec(to, amount_umec)` | testnet REST + a key | Testnet-only, capped at 100000 umec per call (fee capped separately) and 1000000 umec in total per server process (`ME_SEND_TOTAL_CAP_UMEC` can only lower it). **Not needed for this quickstart; configure no key.** |

The quickstart only uses `lint_contract`: offline, no key, no network.

What `lint_contract` checks (details in `harbor/README.md`; a clean run is not a proof of safety):

| rule | in one line |
|---|---|
| ME001 | A DID query result is used without comparing the returned `info.address` with the queried address (a re-issued DID can return another address's record). The two findings below are this rule. |
| ME002 | A Stargate/gRPC query path other than the three ME paths the chain allows. |
| ME003 | Floating-point code (`f32`/`f64`, or serde features that pull it in), which older wasmvm rejects. |
| ME004 | A 6-decimal assumption for MEC, which has 8 decimals. |
| ME005 | A hardcoded fee below the ME minimum (heuristic, low confidence). |

## Prerequisites

- Docker with BuildKit: Docker Desktop, or Docker Engine 23 or newer (the Dockerfile uses `RUN --mount=type=cache`; verified with Docker 29.x). About 2 GB free disk for the build, 2 GB RAM.
- Network access to Docker Hub and crates.io during the first build (the tool itself, `lint_contract`, runs offline).
- Git. On Windows use Git Bash or PowerShell; Python is started as `python` (on Windows the `py` launcher also works; `python3` usually does not exist).
- Tested on Windows 11 (Git Bash and PowerShell, Docker Desktop); the Linux/macOS commands are written the same way but are untested.
- The source (private repo; reviewer access is granted on submission):

  ```sh
  git clone --branch harbor/base https://github.com/Kinoko1412/mandate
  cd mandate/harbor
  ```

  Run every command below from this `harbor/` directory, which is the Docker build context.
- Optional, only for the verify script: Python 3.9+.
- A contract directory to lint. This repo ships a fixture with two known ME001 findings:
  `me-lint/tests/fixtures/kya_cw_before/`.

## 1. Build the image once (first build about 3 min: measured 2m54s with `CARGO_BUILD_JOBS=2` and the Rust base image already pulled; the first base-image pull adds a few minutes; the final image is about 146 MB)

From the `harbor/` directory:

```sh
docker build --build-arg CARGO_BUILD_JOBS=2 -f me-mcp/Dockerfile -t me-mcp .
```

This only needs the `harbor/` folder as build context; no other file or key is required. A second build with unchanged sources finishes in about 30 s because of the Docker layer cache; add `--no-cache` to measure a cold build. If you build under another tag, use that tag instead of `me-mcp` in every command below.

(Multi-stage: `rust:1-slim-bookworm` builds, `debian:bookworm-slim` runs. `CARGO_BUILD_JOBS=2` keeps RAM low; omit on a big machine.)

The one-line server command used by every client below is:

```
docker run -i --rm -e ME_LINT_ROOTS=/work -v <CONTRACT_DIR>:/work:ro me-mcp
```

`<CONTRACT_DIR>` is the folder of contracts you want linted (use an absolute path). It appears inside the container as `/work`, and `-e ME_LINT_ROOTS=/work` makes it the only root `lint_contract` may read (the image sets the same default, but keep the flag explicit: without `ME_LINT_ROOTS` the server refuses every lint call). No ports, no secrets.

## 2. Verify (one command, no AI client needed)

From `harbor/` (Git Bash / macOS / Linux; PowerShell has its own one-line variant below). **Git Bash on Windows: put `MSYS_NO_PATHCONV=1` in front of the command.** Without it Git Bash rewrites `-e ME_LINT_ROOTS=/work` into a Windows path and the check ends with `lint_contract error: refused: '/work' is outside the allowed lint roots (set ME_LINT_ROOTS)` and exit code 1.

```sh
# Git Bash: MSYS_NO_PATHCONV=1 python me-mcp/verify_stdio.py ... (same arguments)
python me-mcp/verify_stdio.py -- docker run -i --rm -e ME_LINT_ROOTS=/work \
  -v "$PWD/me-lint/tests/fixtures/kya_cw_before:/work:ro" me-mcp
```

Expected output (actually observed; messages truncated here with `...`; the full message continues on the same line):

```
initialize -> {'name': 'rmcp', 'version': '3.12.1'}
tools/list  -> ['get_me_id_status', 'get_tx', 'lint_contract', 'send_mec']
lint_contract -> 2 findings
  ME001 high src/contract.rs:109  `check_owner_me_id` uses the result of the DID query ...
  ME001 medium src/contract.rs:177  `query` uses the result of the DID query ...
RESULT: OK (ME001 reported)
```

Exit code 0 means the server works end to end: the script exits 0 when `lint_contract` reports at least one ME001 finding on this fixture, and prints `UNEXPECTED (no ME001)` otherwise. The `initialize` line shows the name and version reported by the MCP SDK the server is built on (`rmcp`), not a me-mcp release number. Takes about 1 second once the image exists.

PowerShell (one line, no continuation characters):

```powershell
python me-mcp/verify_stdio.py -- docker run -i --rm -e ME_LINT_ROOTS=/work -v "${PWD}/me-lint/tests/fixtures/kya_cw_before:/work:ro" me-mcp
```

## 3. Client configuration

### Tested

1. **Raw stdio JSON-RPC** (step 2) against the Docker image: initialize, tools/list, tools/call `lint_contract`; 2 ME001 findings.
2. **Claude Code** (headless, `claude -p --strict-mcp-config --mcp-config .mcp.json`) with a project-scope `.mcp.json` created by the `claude mcp add --scope project` command below (Docker variant). The model called `lint_contract` on `/work` and reported the same 2 ME001 findings. The interactive approval prompt for project-scope servers (`claude` asks you to trust `.mcp.json` on first start) was not exercised.

For the Claude Code run, the exact command was:

```sh
claude mcp add --scope project me-mcp -- docker run -i --rm -e ME_LINT_ROOTS=/work -v /abs/path/to/contracts:/work:ro me-mcp
```

### Examples only (written from each client's documented format, NOT tested by us)

Replace `/abs/path/to/contracts` with your contract folder. On Windows use forward slashes, e.g. `C:/Users/you/contracts`.

**Claude Desktop** - `claude_desktop_config.json` (Settings > Developer > Edit Config; macOS `~/Library/Application Support/Claude/`, Windows `%APPDATA%\Claude\`). Restart the app afterwards.

```json
{
  "mcpServers": {
    "me-mcp": {
      "command": "docker",
      "args": ["run", "-i", "--rm", "-e", "ME_LINT_ROOTS=/work", "-v", "/abs/path/to/contracts:/work:ro", "me-mcp"]
    }
  }
}
```

**Cursor** - `.cursor/mcp.json` in the project (or `~/.cursor/mcp.json` for all projects):

```json
{
  "mcpServers": {
    "me-mcp": {
      "command": "docker",
      "args": ["run", "-i", "--rm", "-e", "ME_LINT_ROOTS=/work", "-v", "/abs/path/to/contracts:/work:ro", "me-mcp"]
    }
  }
}
```

**Claude Code** (tested, see above) - one command (`--scope project` writes a shared `.mcp.json`; without it the server is stored in your user-level Claude config):

```sh
claude mcp add --scope project me-mcp -- docker run -i --rm -e ME_LINT_ROOTS=/work -v /abs/path/to/contracts:/work:ro me-mcp
```

or a project `.mcp.json`:

```json
{
  "mcpServers": {
    "me-mcp": {
      "command": "docker",
      "args": ["run", "-i", "--rm", "-e", "ME_LINT_ROOTS=/work", "-v", "/abs/path/to/contracts:/work:ro", "me-mcp"]
    }
  }
}
```

Then ask the agent: "Use lint_contract on /work and summarise the findings."

Expected reply (as observed with Claude Code on the bundled fixture): two ME001 findings, one high at `src/contract.rs:109` and one medium at `src/contract.rs:177`. Wording will vary.

### Alternative without Docker (`cargo install`)

Needs a Rust toolchain (edition 2024, Rust 1.85+) and a C-capable linker. Note: the project README says the native Windows *gnu* toolchain cannot build this workspace; use MSVC toolchain, WSL or Docker on Windows (not tested by us).

```sh
cargo install --locked --path me-mcp          # from harbor/ ; installs the `me-mcp` binary
```

Then use `"command": "me-mcp"` with no args and set the allowed root via env, e.g. Claude Desktop / Cursor:

```json
{
  "mcpServers": {
    "me-mcp": {
      "command": "me-mcp",
      "args": [],
      "env": { "ME_LINT_ROOTS": "/abs/path/to/contracts" }
    }
  }
}
```

Claude Code: `claude mcp add me-mcp -e ME_LINT_ROOTS=/abs/path/to/contracts -- me-mcp`.
With this variant, pass the real absolute path to `lint_contract` (not `/work`). Verify with
`python me-mcp/verify_stdio.py --server-path "$PWD/me-lint/tests/fixtures/kya_cw_before" -- me-mcp` after exporting `ME_LINT_ROOTS` to that directory.

## Troubleshooting

- **`refused: ME_LINT_ROOTS is not set`**: the server has no allowed root and refuses every lint call. Docker: add `-e ME_LINT_ROOTS=/work` and mount the contracts at `/work`. Native: set `ME_LINT_ROOTS` in the client's `env` (see above). A filesystem root (`/`, `C:\`) is never accepted as a root.
- **`refused: '...' is outside the allowed lint roots`**: the path is not under `ME_LINT_ROOTS` (Docker image default `/work`). Mount the contract folder to `/work` and ask for `/work` or `/work/<sub>`.
- **Client shows the server as failed / no tools**: run the docker command by hand in a terminal; it should print `me-mcp: chain=... rest=...` on stderr and wait for input. Check that the image `me-mcp` exists (`docker images me-mcp`) and Docker is running. Docker Desktop clients launched from a GUI sometimes lack `docker` on PATH: use the full path to `docker` in `command`.
- **Windows path mangling in Git Bash**: set `MSYS_NO_PATHCONV=1`, or use `C:/...` paths in JSON configs.
- **Do not add `-t`**: a TTY corrupts the stdio protocol. Keep `-i` only, and never print to stdout from wrappers.
- **Out of memory during build**: keep `--build-arg CARGO_BUILD_JOBS=2` (or 1).
- **Docker not allowed**: use the `cargo install` variant.
- **Empty findings on your own contract**: `me-lint` only analyses crates whose Cargo.toml depends on `cosmwasm-std` (the bundled fixture has no Cargo.toml and is still analysed, so a bare directory of `.rs` files works too); see `harbor/README.md` for scope and known limits. A clean run is not a proof of safety.
- The other three tools need network access to the ME testnet and, for `send_mec`, a throw-away testnet key (`ME_KEYS_FILE`/`ME_MNEMONIC`); they are outside this quickstart.
