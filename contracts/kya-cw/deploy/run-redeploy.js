// kya-cw redeploy (fixed build, HEAD 9e4674d) testnet smoke test. Run: NODE_PATH=<cosmjs node_modules> node run-redeploy.js [estimate|run]
// Keys are read inside lib.js only; results contain hashes, addresses, codes, scores only.
const fs = require('fs');
const path = require('path');
const L = require('./lib');
const WASM = process.env.KYA_WASM || path.join(__dirname, '..', 'artifacts', 'kya_cw.wasm');
const OUT = path.join(__dirname, 'out', 'kya-redeploy-testnet.json');
const MODE = process.argv[2] || 'run';
const BUDGET_UMEC = 50000000; // 0.5 MEC hard stop
const R = { chain: L.CFG.chainId, steps: [] };
const save = () => { fs.mkdirSync(path.dirname(OUT), { recursive: true }); fs.writeFileSync(OUT, JSON.stringify(R, (k, v) => (typeof v === 'bigint' ? v.toString() : v), 2)); };

async function restCheck(hash) {
  const r = await L.http('GET', `/cosmos/tx/v1beta1/txs/${hash}`);
  const t = r.json.tx_response || {};
  return { code: t.code, height: t.height, gas: t.gas_used, rawLog: t.code ? String(t.raw_log).slice(0, 300) : undefined, attrs: undefined, _events: t.events };
}
async function step(name, signer, msg, opts = {}, expectFail = false) {
  const r = await L.signAndBroadcast(signer, [msg], opts);
  const ok = r.code === 0;
  let ev; const rec = { step: name, hash: r.hash, code: r.code, gas: r.gasUsed && String(r.gasUsed), height: r.height, ok, rawLog: ok ? undefined : String(r.rawLog).slice(0, 400) };
  if (r.hash) { const c = await restCheck(r.hash); rec.rest = { code: c.code, height: c.height, gas: c.gas, rawLog: c.rawLog }; ev = c._events; }
  R.steps.push(rec); save();
  console.log(name, r.hash, 'code', r.code, 'gas', String(r.gasUsed));
  if (!ok && !expectFail) throw new Error(name + ' failed: ' + String(r.rawLog).slice(0, 400));
  return { r, rec, ev };
}

(async () => {
  const owner = await L.loadWallet('owner');
  const agent = await L.loadWallet('agent');
  const seller = await L.loadWallet('seller');
  R.addresses = { owner: owner.address, agent: agent.address, seller: seller.address };
  const wasm = fs.readFileSync(WASM);
  R.wasmSha256 = require('crypto').createHash('sha256').update(wasm).digest('hex');
  R.balanceBefore = { owner: String(await L.getBalance(owner.address)), agent: String(await L.getBalance(agent.address)), seller: String(await L.getBalance(seller.address)) };

  const acc = await L.getAccount(owner.address);
  const sim = await L.simulate({ msgs: [L.M.storeCode(owner.address, wasm)], pubkey: owner.pubkey, sequence: acc.sequence });
  if (!sim.ok) throw new Error('store simulate failed: ' + sim.error);
  const storeGas = Math.ceil(sim.gasUsed * L.CFG.gasAdjust);
  const storeFee = Math.max(10000, Math.ceil(storeGas * L.CFG.gasPrice));
  const est = storeFee + 8 * 10000 + 3000 + 2000; // store + 2 inst + 2 deposit + 2 grant + spend + failed inst (min fee 10000 each) + deposits
  R.estimate = { storeGasUsed: sim.gasUsed, storeGasLimit: storeGas, storeFeeUmec: storeFee, totalUmecApprox: est };
  console.log('estimate', JSON.stringify(R.estimate)); save();
  if (est > BUDGET_UMEC) { console.log('ESTIMATE OVER 0.5 MEC, stopping'); process.exit(2); }
  if (MODE === 'estimate') return;

  const exp = Math.floor(Date.now() / 1000) + 3600;
  let { r } = await step('1 store_code', owner, L.M.storeCode(owner.address, wasm));
  const codeId = L.findEventAttr(r.events, 'store_code', 'code_id'); R.codeId = codeId; console.log('code_id', codeId);
  const onchain = await L.http('GET', `/cosmwasm/wasm/v1/code/${codeId}`);
  R.codeInfo = onchain.json.code_info && { code_id: onchain.json.code_info.code_id, data_hash: onchain.json.code_info.data_hash };

  const initMsg = { min_kyc_level: 1, denom: 'umec' };
  ({ r } = await step('2 instantiate A (owner with ME ID)', owner, L.M.instantiate(owner.address, codeId, initMsg, 'kya-redeploy-A-' + Date.now(), 0, '')));
  const A = L.findEventAttr(r.events, 'instantiate', '_contract_address'); R.contractA = A; console.log('A', A);
  const od = await L.getDid(owner.address); R.ownerDid = { found: od.found, status: od.info && od.info.status, kyc: od.info && od.info.kycLevel };

  await step('3a deposit 3000 (A)', owner, L.M.execute(owner.address, A, { deposit: {} }, 3000));
  await step('3b grant agent (A)', owner, L.M.execute(owner.address, A, { grant: { agent: agent.address, per_tx_limit: '1000', period_limit: '3000', period_seconds: 3600, expires_at: exp, allowed_recipients: null } }));
  R.statusA_before = await L.smartQuery(A, { agent_status: { agent: agent.address } });
  // F6: spend WITHOUT a memo field at all
  const spendMsg = { spend: { to: seller.address, amount: '1000' } };
  console.log('spend payload keys:', Object.keys(spendMsg.spend).join(','));
  const sp = await step('3c spend 1000 umec, NO memo (A) -> expect ACCEPT', agent, L.M.execute(agent.address, A, spendMsg));
  R.spendNoMemoAttrs = ((sp.ev || []).filter((e) => e.type === 'wasm').flatMap((e) => e.attributes.map((a) => a.key + '=' + a.value))).filter((s) => !s.startsWith('_contract_address'));
  R.statusA_after = await L.smartQuery(A, { agent_status: { agent: agent.address } });
  R.contractBalanceA = String((await L.http('GET', `/cosmos/bank/v1beta1/balances/${A}/by_denom?denom=umec`)).json.balance.amount);

  // owner without ME ID: seller. Fixed gas, no simulate, sent once.
  const sd = await L.getDid(seller.address);
  R.sellerDid = sd.found ? { found: true } : { found: false, error: String(sd.error).slice(0, 200) };
  if (sd.found) throw new Error('seller unexpectedly has a DID');
  const rb = await step('4 instantiate B (owner=seller, no ME ID; gas 300000, no simulate, once)', seller, L.M.instantiate(seller.address, codeId, initMsg, 'kya-redeploy-B-' + Date.now(), 0, ''), { gasLimit: 300000 }, true);
  const log = String(rb.r.rawLog || '');
  R.rejectCheck = { code: rb.r.code, rawLogHasDidCode111: /111/.test(log) && /did/i.test(log), rawLog: log.slice(0, 500) };
  R.balanceAfter = { owner: String(await L.getBalance(owner.address)), agent: String(await L.getBalance(agent.address)), seller: String(await L.getBalance(seller.address)) };
  save();
  if (!(rb.r.code !== 0 && R.rejectCheck.rawLogHasDidCode111)) { console.error('B REJECTION REASON NOT as expected; stopping'); process.exit(4); }
})().catch((e) => { console.error('FAILED', e.message); R.failed = e.message; save(); process.exit(1); });
