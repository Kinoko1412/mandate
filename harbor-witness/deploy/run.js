// Full on-chain flow for Witness Quorum v2 (testnet). Wallets are read inside lib.js from the mounted key file; nothing secret is printed or written.
const fs = require('fs');
const L = require('./lib');
const WASM = '/work/contract/artifacts/witness_quorum.wasm';
const OUT = '/work/deploy/out/results.json';
const results = { steps: [] };
const sha = (c) => c.repeat(64);
const B = {
  borrowedA: 'me1qeajhthms2e0uhyy4mhjj40mcr5rjgfdn8phfk', // public DID 2603021194382 (TEST ONLY)
  borrowedB: 'me1tes4hhrew6uurw5e4dnnlydenre9y7g4x52c39', // public DID 2602273538161 (TEST ONLY)
};
// Block time (seconds) of the latest block: buy_license is accepted only when it is > window_end.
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
function save() { fs.writeFileSync(OUT, JSON.stringify(results, (k, v) => (typeof v === 'bigint' ? v.toString() : v), 2)); }
async function step(name, wallet, msg, extra = {}) {
  const r = await L.signAndBroadcast(wallet, [msg]);
  const ok = r.code === 0;
  const rec = { step: name, hash: r.hash, code: r.code, gas: String(r.gasUsed), ok, rawLog: ok ? undefined : String(r.rawLog).slice(0, 300), ...extra };
  results.steps.push(rec); save();
  console.log(name, r.hash, 'code', r.code, 'gas', String(r.gasUsed));
  if (!ok) throw new Error(name + ' failed: ' + String(r.rawLog).slice(0, 300));
  return r;
}
(async () => {
  const owner = await L.loadWallet('owner');
  const agent = await L.loadWallet('agent');
  const seller = await L.loadWallet('seller');
  const bal = async () => ({ owner: await L.getBalance(owner.address), agent: await L.getBalance(agent.address), seller: await L.getBalance(seller.address) });
  results.addresses = { owner: owner.address, agent_testonly: agent.address, seller_testonly: seller.address, ...B };
  results.balanceStart = await bal();

  const wasm = fs.readFileSync(WASM);
  let r;
  let codeId = process.env.RESUME_CODE_ID;
  if (codeId) { results.steps.push({ step: '1 store_code (done in an earlier run; hash from tx search)', hash: process.env.RESUME_STORE_HASH, code: 0, ok: true }); }
  else { r = await step('1 store_code', owner, L.M.storeCode(owner.address, wasm)); codeId = L.findEventAttr(r.events, 'store_code', 'code_id'); }
  results.codeId = codeId; console.log('code_id', codeId);

  const inst = { denom: 'umec', min_kyc_level: 1, deposit: '0', test_only_subjects: [
    { witness: agent.address, did_address: B.borrowedA }, { witness: seller.address, did_address: B.borrowedB } ] };
  r = await step('2 instantiate (TEST ONLY slots x2)', owner, L.M.instantiate(owner.address, codeId, inst, 'witness-quorum-v2-testonly-' + Date.now(), 0, ''));
  const c = L.findEventAttr(r.events, 'instantiate', '_contract_address');
  results.contract = c; console.log('contract', c); save();

  const now = Math.floor(Date.now() / 1000);
  // Licenses can be bought only after the window ends (N15 Q3), so the demo uses a short window.
  const windowSeconds = Number(process.env.WINDOW_SECONDS || 300);
  const windowEnd = now + windowSeconds;
  results.windowEnd = windowEnd;
  await step('3 create_event', owner, L.M.execute(owner.address, c, { create_event: { title: 'TEST ONLY demo: bridge incident', geocell: 'wsqq', window_start: now - 120, window_end: windowEnd, license_price: '3000', min_score: 60 } }));

  // Act 1: no witnesses yet -> the buyer cannot license (simulate fails, no tx is sent)
  try { await step('3b buy with 0 witnesses (expected to fail)', seller, L.M.execute(seller.address, c, { buy_license: { event_id: 1 } }, 3000)); }
  catch (e) { results.act1_buy_with_zero_witnesses = String(e.message).slice(0, 300); console.log('act1 refused:', results.act1_buy_with_zero_witnesses); save(); }
  results.scoreAct1 = await L.smartQuery(c, { score: { event_id: 1 } });

  await step('4 submit_witness REAL (shop owner DID 2611270190602)', owner, L.M.execute(owner.address, c, { submit_witness: { event_id: 1, photo_sha256: sha('a'), geocell: 'wsqqm3', bearing_deg: 10, pitch_deg: 0 } }));
  results.scoreAfterReal = await L.smartQuery(c, { score: { event_id: 1 } });
  await step('5 submit_witness TEST ONLY #1 (borrowed DID 2603021194382)', agent, L.M.execute(agent.address, c, { submit_witness: { event_id: 1, photo_sha256: sha('b'), geocell: 'wsqqm5', bearing_deg: 130, pitch_deg: 5 } }));
  await step('6 submit_witness TEST ONLY #2 (borrowed DID 2602273538161)', seller, L.M.execute(seller.address, c, { submit_witness: { event_id: 1, photo_sha256: sha('c'), geocell: 'wsqqm7', bearing_deg: 250, pitch_deg: -3 } }));
  results.score = await L.smartQuery(c, { score: { event_id: 1 } });
  results.witnesses = await L.smartQuery(c, { witnesses: { event_id: 1 } });
  console.log('score', JSON.stringify(results.score));
  save();

  // The buyer must not be a witness (BuyerIsWitness); owner, agent and seller all witnessed above.
  if (!process.env.BUYER_ROLE) {
    results.buy_skipped = 'set BUYER_ROLE to a key-file role that is not one of the three witnesses (owner/agent/seller)';
    save(); console.log('buy skipped:', results.buy_skipped); return;
  }
  const buyer = await L.loadWallet(process.env.BUYER_ROLE);
  results.addresses.buyer = buyer.address;
  results.chainTimeAtBuy = await waitWindowEnd(windowEnd);
  const before = await bal();
  await step('7 buy_license (buyer pays 3000 umec, split by points)', buyer, L.M.execute(buyer.address, c, { buy_license: { event_id: 1 } }, 3000));
  results.balanceAfter = await bal();
  results.balanceBeforeBuy = before;
  results.license = await L.smartQuery(c, { license: { event_id: 1, buyer: buyer.address } });
  save();
  console.log('done', JSON.stringify(results.license));
})().catch((e) => { results.error = String(e.message).slice(0, 400); save(); console.error('ERR', results.error); process.exit(1); });
