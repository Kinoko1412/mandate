// Verifies the TS port against the numbers returned by the real contract on testnet (deploy/out/results.json) and the Rust tests.
import { readFileSync } from 'node:fs';
import { score } from './scoring.ts';
import type { Commit } from './scoring.ts';
import { EVENTS } from './data.ts';
const r = JSON.parse(readFileSync(new URL('../../deploy/out/results.json', import.meta.url), 'utf8'));
const ev = EVENTS.find((e) => e.onchain)!;
const ok = (name: string, a: unknown, b: unknown) => { const pass = JSON.stringify(a) === JSON.stringify(b); console.log(pass ? 'PASS' : 'FAIL', name, pass ? '' : JSON.stringify({ a, b })); if (!pass) process.exitCode = 1; };
const pick = (s: any) => ({ w: s.witnesses, e: s.effective_witnesses, h: s.headcount_points, q: s.quality_points, b: s.bearing_points, r: s.region_points, t: s.timing_points, total: s.total });
ok('on-chain real', pick(score(ev.commits.filter((c) => !c.test_only))), pick(r.score.real));
ok('on-chain test_only', pick(score(ev.commits.filter((c) => c.test_only))), pick(r.score.test_only));
ok('on-chain combined', pick(score(ev.commits)), pick(r.score.combined));
// witness points stored on chain
const chain: Commit[] = r.witnesses.commits;
const byDid = (a: any, b: any) => (a.did < b.did ? -1 : 1);
ok('points', [...ev.commits].sort(byDid).map((c) => c.points), [...chain].sort(byDid).map((c: any) => c.points));
ok('act2 total (Rust test: 30)', score(EVENTS[1].commits).total, 30);
ok('act3 total (Rust test: 95)', score(EVENTS[2].commits).total, 95);
// N15 Q3: buying is possible only after the event window has closed
import { buyState } from './license.ts';
ok('buy: window open -> disabled', buyState({ sellable: true, windowClosed: false, bought: false, score: 95, min: 60 }).enabled, false);
ok('buy: window open -> reason shown', buyState({ sellable: true, windowClosed: false, bought: false, score: 95, min: 60 }).reason.includes('window'), true);
ok('buy: closed + sellable -> enabled', buyState({ sellable: true, windowClosed: true, bought: false, score: 95, min: 60 }).enabled, true);
ok('buy: closed + low score -> disabled', buyState({ sellable: false, windowClosed: true, bought: false, score: 30, min: 60 }).enabled, false);
ok('buy: bought -> disabled', buyState({ sellable: true, windowClosed: true, bought: true, score: 95, min: 60 }).enabled, false);
