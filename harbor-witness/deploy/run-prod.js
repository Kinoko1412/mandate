// Witness Quorum PRODUCTION build (default features) testnet run. No TEST ONLY parameter, no borrowed DID.
// Run: NODE_PATH=<cosmjs node_modules> WITNESS_WASM=<path> BUYER_ROLE=seller node run-prod.js
// Keys are read inside lib.js only; the output contains hashes, addresses, codes, scores only.
const fs = require('fs');
const path = require('path');
const L = require('./lib');
const WASM = process.env.WITNESS_WASM || path.join(__dirname, '..', 'contract', 'artifacts', 'witness_quorum.wasm');
const OUT = path.join(__dirname, 'out', 'results-prod.json');
const R = { chain: L.CFG.chainId, steps: [] };
const BUYER_ROLE = process.env.BUYER_ROLE;
const WINDOW_SECONDS = Number(process.env.WINDOW_SECONDS || 300);
const save = () => { fs.mkdirSync(path.dirname(OUT), { recursive: true }); fs.writeFileSync(OUT, JSON.stringify(R, (k, v) => (typeof v === 'bigint' ? v.toString() : v), 2)); };
async function chainTime() {
  const r = await L.http('GET', '/cosmos/base/tendermint/v1beta1/blocks/latest');
  const t = r.json && r.json.block && r.json.block.header && r.json.block.header.time;
  if (!t) throw new Error('cannot read latest block time');
  return Math.floor(Date.parse(t) / 1000);
}
async function waitWindowEnd(windowEnd) {
  for (;;) {
    const t = await chainTime();
    if (t > windowEnd) return t;
    console.log('waiting for the event window to end:', windowEnd - t + 1, 's');
    await new Promise((res) => setTimeout(res, Math.min(30, Math.max(3, windowEnd - t + 2)) * 1000));
  }
}
async function step(name, wallet, msg, opts = {}, expectFail = false) {
  const r = await L.signAndBroadcast(wallet, [msg], opts);
  const ok = r.code === 0;
  const rec = { step: name, hash: r.hash, code: r.code, gas: r.gasUsed && String(r.gasUsed), height: r.height, ok, rawLog: ok ? undefined : String(r.rawLog).slice(0, 400) };
  if (r.hash) { const t = (await L.http('GET', `/cosmos/tx/v1beta1/txs/${r.hash}`)).json.tx_response || {}; rec.rest = { code: t.code, height: t.height, gas: t.gas_used }; }
  R.steps.push(rec); save();
  console.log(name, r.hash, 'code', r.code, 'gas', String(r.gasUsed));
  if (!ok && !expectFail) throw new Error(name + ' failed: ' + String(r.rawLog).slice(0, 400));
  return r;
}
(async () => {
  if (!BUYER_ROLE) throw new Error('set BUYER_ROLE (seller)');
  const owner = await L.loadWallet('owner');
  const buyer = await L.loadWallet(BUYER_ROLE);
  R.addresses = { owner: owner.address, buyer: buyer.address, buyerRole: BUYER_ROLE };
  const wasm = fs.readFileSync(WASM);
  R.wasmSha256 = require('crypto').createHash('sha256').update(wasm).digest('hex');
  R.balanceStart = { owner: String(await L.getBalance(owner.address)), buyer: String(await L.getBalance(buyer.address)) };
  const od = await L.getDid(owner.address); R.ownerDid = { found: od.found, status: od.info && od.info.status, kyc: od.info && od.info.kycLevel };
  if (!od.found) throw new Error('owner has no ME ID');

  // estimate (store simulate); stop if the whole run would exceed 0.5 MEC
  const acc = await L.getAccount(owner.address);
  const sim = await L.simulate({ msgs: [L.M.storeCode(owner.address, wasm)], pubkey: owner.pubkey, sequence: acc.sequence });
  if (!sim.ok) throw new Error('store simulate failed: ' + sim.error);
  const storeFee = Math.max(10000, Math.ceil(sim.gasUsed * L.CFG.gasAdjust * L.CFG.gasPrice));
  R.estimate = { storeGasUsed: sim.gasUsed, totalUmecApprox: storeFee + 5 * 10000 + 3000 };
  console.log('estimate', JSON.stringify(R.estimate)); save();
  if (R.estimate.totalUmecApprox > 50000000) { console.log('ESTIMATE OVER 0.5 MEC, stopping'); process.exit(2); }
  if (process.argv[2] === 'estimate') return;

  let r = await step('1 store_code (production build)', owner, L.M.storeCode(owner.address, wasm));
  const codeId = L.findEventAttr(r.events, 'store_code', 'code_id'); R.codeId = codeId; console.log('code_id', codeId);
  const ci = (await L.http('GET', `/cosmwasm/wasm/v1/code/${codeId}`)).json.code_info; R.codeInfo = ci && { code_id: ci.code_id, data_hash: ci.data_hash };

  r = await step('2 instantiate (production, no TEST ONLY fields)', owner, L.M.instantiate(owner.address, codeId, { denom: 'umec', min_kyc_level: 1, deposit: '0' }, 'witness-quorum-prod-' + Date.now(), 0, ''));
  const c = L.findEventAttr(r.events, 'instantiate', '_contract_address'); R.contract = c; console.log('contract', c); save();

  const now = Math.floor(Date.now() / 1000);
  const windowEnd = now + WINDOW_SECONDS; R.windowEnd = windowEnd;
  await step('3 create_event (min_score 60)', owner, L.M.execute(owner.address, c, { create_event: { title: 'prod smoke: bridge incident', geocell: 'wsqq', window_start: now - 120, window_end: windowEnd, license_price: '3000', min_score: 60 } }));
  await step('4 submit_witness (owner, real ME ID, sole witness)', owner, L.M.execute(owner.address, c, { submit_witness: { event_id: 1, photo_sha256: 'a'.repeat(64), geocell: 'wsqqm3', bearing_deg: 10, pitch_deg: 0 } }));
  R.score = await L.smartQuery(c, { score: { event_id: 1 } });
  R.witnesses = await L.smartQuery(c, { witnesses: { event_id: 1 } });
  console.log('score', JSON.stringify(R.score)); save();

  R.chainTimeAtBuy = await waitWindowEnd(windowEnd);
  // buy: first a simulate (shows the contract error), then one real broadcast with fixed gas to record the on-chain code
  const acc2 = await L.getAccount(buyer.address);
  const bs = await L.simulate({ msgs: [L.M.execute(buyer.address, c, { buy_license: { event_id: 1 } }, 3000)], pubkey: buyer.pubkey, sequence: acc2.sequence });
  R.buySimulate = { ok: bs.ok, error: bs.error && String(bs.error).slice(0, 500) };
  console.log('buy simulate ok=', bs.ok, String(bs.error).slice(0, 300));
  const rb = await step('5 buy_license (buyer=' + BUYER_ROLE + ', fixed gas 300000, once)', buyer, L.M.execute(buyer.address, c, { buy_license: { event_id: 1 } }, 3000), { gasLimit: 300000 }, true);
  R.buyResult = { code: rb.code, rawLog: rb.code ? String(rb.rawLog).slice(0, 500) : undefined };
  R.license = await L.smartQuery(c, { license: { event_id: 1, buyer: buyer.address } });
  R.scoreFinal = await L.smartQuery(c, { score: { event_id: 1 } });
  R.balanceEnd = { owner: String(await L.getBalance(owner.address)), buyer: String(await L.getBalance(buyer.address)) };
  save(); console.log('done');
})().catch((e) => { R.error = String(e.message).slice(0, 400); save(); console.error('ERR', R.error); process.exit(1); });
