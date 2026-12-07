## Reference material (general documentation)

### CosmWasm Stargate queries (cosmwasm-std 1.5, feature `stargate`)
A contract can ask the chain's gRPC query router through `QueryRequest::Stargate { path, data }` (deprecated attribute in newer versions: use `#[allow(deprecated)]`).
- `path` is the full gRPC method name, e.g. `/cosmos.bank.v1beta1.Query/Balance`.
- `data` is the protobuf-encoded request message as `Binary`.
- The raw querier returns `SystemResult<ContractResult<Binary>>`: the outer `Err` means the system could not process the query, the inner `Err` means the chain's handler returned an error (for example "not found"). On success the `Binary` is the response; many Cosmos chains return the response as JSON (proto field names, enums as strings) for accept-listed Stargate queries.
- Build the request with `to_json_vec(&QueryRequest::Stargate {..})` and call `deps.querier.raw_query(&bytes)`, or use `deps.querier.query::<T>(&request)` for a typed JSON response.
- protobuf encoding of a message with one string field number 1: byte `0x0a`, then the string length as a varint, then the UTF-8 bytes.
- Parse JSON with `cosmwasm_std::from_json`. Avoid `serde(untagged)`, `serde(flatten)`, `deserialize_any`, and any f32/f64 type: the chain's wasm VM (wasmvm 1.4.1) rejects floating-point instructions at upload.

### ME DID query (Meta Earth)
- Path `/metaearth.did.Query/Did`. Request protobuf `QueryDid { string address = 1; }`.
- Response is JSON, example:
```json
{"info":{"did":"2605105872869","address":"me1qzxz57yv6sekvkaahgh6tj6cwqc4ntc6xakplw","pubkey":"{\"@type\": \"/cosmos.crypto.secp256k1.PubKey\",\"key\": \"\"}","status":"DID_STATUS_ACTIVE","regionId":"me_earth","kycLevel":"KYC_LEVEL_TWO","sub_account":""}}
```
- `status` is a string enum (`DID_STATUS_ACTIVE` is the live state; other values mean not active). `kycLevel` is a string enum: `KYC_LEVEL_ONE`, `KYC_LEVEL_TWO` (higher level = more verification); an unverified account has no level.
- If the queried address has no ME ID, the query returns an error ("DID not found").
- 1 MEC = 10^8 umec; native denom `umec`.
