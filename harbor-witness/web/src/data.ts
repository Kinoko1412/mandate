import { individualPoints, inferSeniority } from './scoring.ts';
import type { Commit } from './scoring.ts';

export type EventRec = { id: number; title: string; geocell: string; window: string; price: number; min_score: number; note: string; onchain?: boolean; simulated?: boolean; commits: Commit[] };

export const NOW = Date.UTC(2026, 11, 7, 8, 20) / 1000;
const sha = (c: string) => c.repeat(64);

let seq = 0;
export function mk(did: string, o: Partial<Commit> & { test_only?: boolean; kyc?: number; region?: string } = {}): Commit {
  const s = inferSeniority(did, NOW);
  const kyc = o.kyc ?? 1;
  seq += 1;
  return {
    did, witness: o.witness ?? `me1witness${seq}`, test_only: o.test_only ?? false, bearing_deg: o.bearing_deg ?? 0, pitch_deg: o.pitch_deg ?? 0,
    committed_at: o.committed_at ?? NOW + seq * 20, region_id: o.region ?? 'me_earth', kyc_level: kyc,
    issued_ymd_inferred: s.ymd, seniority_days_inferred: s.days, points: individualPoints(kyc, s.days),
    photo_sha256: o.photo_sha256 ?? sha('abcdef'[seq % 6]), geocell: o.geocell ?? 'wsqqm3', status: 'valid',
  };
}

// The first event mirrors the real run on testnet (code_id 74); the other three are local simulations of the demo acts.
export const EVENTS: EventRec[] = [
  { id: 1, simulated: true, title: 'Act 1 - viral clip "filmed today at PU-X", nobody corroborates', geocell: 'wsqq', window: '1h', price: 3000, min_score: 60,
    note: 'Fictional: a viral clip claims to be "filmed today at polling station PU-X". The contract does NOT detect old footage. Inside this event window only the uploader submits (one valid witness: 25 points) or nobody does (0 points). Either way the score stays below the threshold of 60: UNCORROBORATED. Compare with Act 3. Try it: pick any ME ID below and press Simulate commit.', commits: [] },
  { id: 2, simulated: true, title: 'Act 2 - one camp stages "witnesses"', geocell: 'wsqq', window: '1h', price: 3000, min_score: 60,
    note: 'Fictional: three accounts from one party office, DID numbers carry the same date, all filming the same ballot table from the same side: counted as ONE effective witness.',
    commits: [mk('2611270190601', { bearing_deg: 20 }), mk('2611270190602', { bearing_deg: 40 }), mk('2611270190603', { bearing_deg: 60 })] },
  { id: 3, simulated: true, title: 'Act 3 - unrelated voters, many angles', geocell: 'wsqq', window: '1h', price: 3000, min_score: 60,
    note: 'Fictional: five unrelated voters and observers film the vote count from four directions in two regions: high score, the license can be bought.',
    commits: [
      mk('2501010000001', { kyc: 2, bearing_deg: 10 }), mk('2603150000002', { kyc: 2, bearing_deg: 100 }),
      mk('2606200000003', { kyc: 1, bearing_deg: 200, region: 'ng_lagos' }), mk('2609010000004', { kyc: 2, bearing_deg: 300 }),
      mk('2611010000005', { kyc: 1, bearing_deg: 45 })] },
  { id: 4, title: 'ON-CHAIN run, earlier build (testnet, code 74): 1 real + 2 TEST ONLY', geocell: 'wsqq', window: '1h', price: 3000, min_score: 60, onchain: true,
    note: 'Fictional polling-station scenario, real contract run: shop owner DID 2611270190602 plus two borrowed public DIDs (TEST ONLY). Score and payout verified on testnet.',
    commits: [
      mk('2611270190602', { witness: 'me1hxf7...nrglaw7c', kyc: 1, bearing_deg: 10, committed_at: NOW }),
      mk('2603021194382', { witness: 'me1hjgw8...ggvj70w5rq7', test_only: true, kyc: 2, bearing_deg: 130, committed_at: NOW + 10 }),
      mk('2602273538161', { witness: 'me1kv3fd...wnnslyap443a', test_only: true, kyc: 1, bearing_deg: 250, committed_at: NOW + 20 })] },
];

// Simulated ME ID directory for the submit form (the real contract asks the chain).
export const DIRECTORY: { did: string; label: string; kyc: number; test_only: boolean; region: string }[] = [
  { did: '2611270190602', label: 'shop owner (real)', kyc: 1, test_only: false, region: 'me_earth' },
  { did: '2603021194382', label: 'borrowed public DID A (TEST ONLY)', kyc: 2, test_only: true, region: 'me_earth' },
  { did: '2602273538161', label: 'borrowed public DID B (TEST ONLY)', kyc: 1, test_only: true, region: 'me_earth' },
  { did: '2501010000001', label: 'simulated veteran, KYC two', kyc: 2, test_only: false, region: 'me_earth' },
  { did: '2606200000003', label: 'simulated, Lagos', kyc: 1, test_only: false, region: 'ng_lagos' },
  { did: '', label: 'no ME ID (AI-image account)', kyc: 0, test_only: false, region: '' },
];

export const ONCHAIN_BUY_TX = 'A5C85148683B91D875218F4D71B7BC7AE6E623EE626CF243D8545D0046F21196';
export const TX_URL = 'https://beta-hub-1317.explorer-testnet.me/cosmos/tx/v1beta1/txs/' + ONCHAIN_BUY_TX;
