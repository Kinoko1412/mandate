// Follow-up: (1) reconcile fee split from already-broadcast txs (read-only); (2) broadcast ONE failing spend on contract B (owner without ME ID), once, no retry.
const fs = require('fs');
const path = require('path');
const L = require('./lib');
const OUT = path.join(__dirname, 'out', 'kya-fix-testnet.json');
const R = JSON.parse(fs.readFileSync(OUT, 'utf8'));
(async () => {
  const owner = L.addressOf('owner'), seller = L.addressOf('seller');
  const rows = []; let cumOwner = 0, cumSeller = 0;
  const pick = { '3a deposit 3000 (A)': owner, '3b grant agent (A)': owner, '3c spend 1000 umec (A) -> expect ACCEPT': owner, '4b deposit 2000 (B)': seller, '4c grant agent (B)': seller };
  for (const s of R.steps) {
    if (!(s.step in pick)) continue;
    const creator = pick[s.step];
    const { json } = await L.http('GET', '/cosmos/tx/v1beta1/txs/' + s.hash);
    const t = json.tx_response;
    const fee = json.tx.auth_info.fee.amount[0].amount;
    const toCreator = [];
    for (const e of t.events) if (e.type === 'transfer') {
      const rec = e.attributes.find((a) => a.key === 'recipient')?.value; const amt = e.attributes.find((a) => a.key === 'amount')?.value;
      if (rec === creator && amt) toCreator.push(amt);
    }
    const feeEvt = t.events.find((e) => e.type === 'tx')?.attributes.find((a) => a.key === 'fee')?.value;
    const back = toCreator.length ? Number(toCreator[0].replace('umec', '')) : 0; // first transfer to creator = fee40 (ante runs before msgs)
    if (creator === owner) cumOwner += back; else cumSeller += back;
    rows.push({ step: s.step, hash: s.hash, fee, feeEvt, feeBackToCreator: back, cum: creator === owner ? cumOwner : cumSeller, creatorOf: creator === owner ? 'owner' : 'seller', allTransfersToCreator: toCreator });
    console.log(JSON.stringify(rows[rows.length - 1]));
  }
  R.feeSplitRecon = { rule: 'me-hub v2.0.18 app/ante/fee_deduct.go: fee split 10% dev / 20% val-or-proposer / 30% global pool / remainder (40%) to contract creator when tx has exactly one wasm Execute-type msg', rows, cumulativeBackOwner: cumOwner, cumulativeBackSeller: cumSeller };
  fs.writeFileSync(OUT, JSON.stringify(R, null, 2));

  // (2) one failing spend on B, gas fixed, no simulate
  const agent = await L.loadWallet('agent');
  const before = String(await L.getBalance(agent.address));
  const acc = await L.getAccount(agent.address);
  const msg = L.M.execute(agent.address, R.contractB, { spend: { to: seller, amount: '1000', memo: 'kya-fix rejected on chain' } });
  const r = await L.signAndBroadcast(agent, [msg], { gasLimit: 300000 });
  const { json } = await L.http('GET', '/cosmos/tx/v1beta1/txs/' + r.hash);
  const t = json.tx_response;
  R.rejectedTx = { hash: r.hash, code: t ? t.code : r.code, codespace: t && t.codespace, rawLog: t && String(t.raw_log).slice(0, 500), gasWanted: t && t.gas_wanted, gasUsed: t && t.gas_used, height: t && t.height };
  R.rejectedTxNote = r.checkTx ? 'rejected at CheckTx' : 'included in block with non-zero code';
  fs.writeFileSync(OUT, JSON.stringify(R, null, 2));
  console.log(JSON.stringify(R.rejectedTx), R.rejectedTxNote, 'agent bal', before, '->', String(await L.getBalance(agent.address)));
})().catch((e) => { console.error('FAILED', e.message); process.exit(1); });
