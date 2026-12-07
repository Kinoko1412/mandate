// kya-cw (fixed build) testnet deploy + smoke test.
// Run: NODE_PATH=<dir with cosmjs node_modules> node run.js [estimate|run]
// Keys are read inside lib.js only; nothing secret is printed or written. Results contain hashes, addresses, codes only.
const fs = require('fs');
const path = require('path');
const L = require('./lib');
const WASM = path.join(__dirname, '..', 'artifacts', 'kya_cw.wasm');
const OUT = path.join(__dirname, 'out', 'kya-fix-testnet.json');
const MODE = process.argv[2] || 'run';
const BUDGET_UMEC = 80000000; // 0.8 MEC
const R = { chain: L.CFG.chainId, steps: [] };
const save = () => { fs.mkdirSync(path.dirname(OUT), { recursive: true }); fs.writeFileSync(OUT, JSON.stringify(R, (k, v) => (typeof v === 'bigint' ? v.toString() : v), 2)); };

async function step(name, signer, msg, extra = {}) {
  const r = await L.signAndBroadcast(signer, [msg]);
  const ok = r.code === 0;
  const rec = { step: name, hash: r.hash, code: r.code, gas: r.gasUsed && String(r.gasUsed), height: r.height, ok, rawLog: ok ? undefined : String(r.rawLog).slice(0, 400), ...extra };
  R.steps.push(rec); save();
  console.log(name, r.hash, 'code', r.code, 'gas', String(r.gasUsed));
  if (!ok) throw new Error(name + ' failed: ' + String(r.rawLog).slice(0, 400));
  return r;
}

(async () => {
  const owner = await L.loadWallet('owner');
  const agent = await L.loadWallet('agent');
  const seller = await L.loadWallet('seller');
  R.addresses = { owner: owner.address, agent: agent.address, seller: seller.address };
  const wasm = fs.readFileSync(WASM);
  R.balanceBefore = { owner: String(await L.getBalance(owner.address)), agent: String(await L.getBalance(agent.address)), seller: String(await L.getBalance(seller.address)) };

  // --- estimate: store_code simulate ---
  const acc = await L.getAccount(owner.address);
  const sim = await L.simulate({ msgs: [L.M.storeCode(owner.address, wasm)], pubkey: owner.pubkey, sequence: acc.sequence });
  if (!sim.ok) throw new Error('store simulate failed: ' + sim.error);
  const storeGas = Math.ceil(sim.gasUsed * L.CFG.gasAdjust);
  const storeFee = Math.max(10000, Math.ceil(storeGas * L.CFG.gasPrice));
  const others = 6; // inst, deposit, grant (owner) + inst, deposit, grant (seller) ~10000 each + spend (agent)
  const est = storeFee + others * 10000 + 10000 + 3000 + 2000; // fees + deposits (deposits are recoverable)
  R.estimate = { storeGasUsed: sim.gasUsed, storeGasLimit: storeGas, storeFeeUmec: storeFee, totalUmecApprox: est };
  console.log('estimate', JSON.stringify(R.estimate));
  save();
  if (est > BUDGET_UMEC) { console.log('ESTIMATE OVER BUDGET, stopping'); process.exit(2); }
  if (MODE === 'estimate') return;

  const sha256 = require('crypto').createHash('sha256').update(wasm).digest('hex');
  R.wasmSha256 = sha256;
  const exp = Math.floor(Date.now() / 1000) + 3600;

  // (1) store_code
  let r = await step('1 store_code', owner, L.M.storeCode(owner.address, wasm));
  const codeId = L.findEventAttr(r.events, 'store_code', 'code_id');
  R.codeId = codeId; console.log('code_id', codeId);
  const onchain = await L.http('GET', `/cosmwasm/wasm/v1/code/${codeId}`);
  R.codeInfo = onchain.json.code_info && { code_id: onchain.json.code_info.code_id, creator: onchain.json.code_info.creator, data_hash: onchain.json.code_info.data_hash };

  // (2) instantiate A: owner = real owner (ACTIVE DID, KYC 1)
  const initMsg = { min_kyc_level: 1, denom: 'umec' };
  r = await step('2 instantiate A (owner with ME ID)', owner, L.M.instantiate(owner.address, codeId, initMsg, 'kya-fix-A-' + Date.now(), 0, ''));
  const A = L.findEventAttr(r.events, 'instantiate', '_contract_address'); R.contractA = A; console.log('A', A);

  // (3) fund, grant, spend -> accepted
  await step('3a deposit 3000 (A)', owner, L.M.execute(owner.address, A, { deposit: {} }, 3000));
  await step('3b grant agent (A)', owner, L.M.execute(owner.address, A, { grant: { agent: agent.address, per_tx_limit: '1000', period_limit: '3000', period_seconds: 3600, expires_at: exp, allowed_recipients: null } }));
  R.statusA_before = await L.smartQuery(A, { agent_status: { agent: agent.address } });
  r = await step('3c spend 1000 umec (A) -> expect ACCEPT', agent, L.M.execute(agent.address, A, { spend: { to: seller.address, amount: '1000', memo: 'kya-fix smoke' } }));
  R.statusA_after = await L.smartQuery(A, { agent_status: { agent: agent.address } });

  // (4) instantiate B: owner = seller, which has no ME ID (checked below via REST)
  const sd = await L.getDid(seller.address);
  R.sellerDid = sd.found ? { found: true } : { found: false, error: sd.error };
  if (sd.found) throw new Error('seller unexpectedly has a DID');
  r = await step('4a instantiate B (owner without ME ID)', seller, L.M.instantiate(seller.address, codeId, initMsg, 'kya-fix-B-' + Date.now(), 0, ''));
  const B = L.findEventAttr(r.events, 'instantiate', '_contract_address'); R.contractB = B; console.log('B', B);
  await step('4b deposit 2000 (B)', seller, L.M.execute(seller.address, B, { deposit: {} }, 2000));
  await step('4c grant agent (B)', seller, L.M.execute(seller.address, B, { grant: { agent: agent.address, per_tx_limit: '1000', period_limit: '2000', period_seconds: 3600, expires_at: exp, allowed_recipients: null } }));
  R.statusB = await L.smartQuery(B, { agent_status: { agent: agent.address } });
  // spend on B: simulate only; must be rejected, never broadcast
  const accA = await L.getAccount(agent.address);
  const simB = await L.simulate({ msgs: [L.M.execute(agent.address, B, { spend: { to: seller.address, amount: '1000', memo: 'kya-fix no-me-id' } })], pubkey: agent.pubkey, sequence: accA.sequence });
  R.spendB_simulate = { ok: simB.ok, error: simB.error && String(simB.error).slice(0, 500), note: 'simulate rejected, not broadcast' };
  console.log('spend B simulate ok=', simB.ok, String(simB.error).slice(0, 300));
  R.balanceAfter = { owner: String(await L.getBalance(owner.address)), agent: String(await L.getBalance(agent.address)), seller: String(await L.getBalance(seller.address)) };
  save();
})().catch((e) => { console.error('FAILED', e.message); R.failed = e.message; save(); process.exit(1); });
