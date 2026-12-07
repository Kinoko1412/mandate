import { useEffect, useRef, useState } from 'preact/hooks';
import { DIRECTORY, EVENTS, NOW, ONCHAIN_BUY_TX, TX_URL, mk } from './data.ts';
import type { EventRec } from './data.ts';
import { score } from './scoring.ts';
import { buyState } from './license.ts';
import { maskDid, maskText } from './mask.ts';
import type { Commit, Score } from './scoring.ts';

async function sha256Hex(file: File): Promise<string> {
  const buf = await crypto.subtle.digest('SHA-256', await file.arrayBuffer());
  return [...new Uint8Array(buf)].map((b) => b.toString(16).padStart(2, '0')).join('');
}

function useCountUp(target: number): number {
  const [v, setV] = useState(0);
  const from = useRef(0);
  useEffect(() => {
    const start = performance.now(), a = from.current;
    let raf = 0;
    const tick = (t: number) => {
      const p = Math.min(1, (t - start) / 900);
      const val = Math.round(a + (target - a) * (1 - Math.pow(1 - p, 3)));
      setV(val); from.current = val;
      if (p < 1) raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [target]);
  return v;
}

function Gauge({ label, s, tag }: { label: string; s: Score; tag?: string }) {
  const v = useCountUp(s.total);
  return (
    <div class={'gauge' + (tag ? ' testonly' : '')}>
      <div class="gl">{label}{tag && <span class="chip">{tag}</span>}</div>
      <div class="gv">{v}<small>/100</small></div>
      <div class="bar"><i style={{ width: `${s.total}%` }} /></div>
      <div class="sub">{s.witnesses} witness{s.witnesses === 1 ? '' : 'es'} ({s.effective_witnesses} effective)</div>
    </div>
  );
}

function Radar({ ev }: { ev: EventRec }) {
  const R = 120, c = 150;
  const pos = (deg: number, r = R) => { const a = ((deg + 180) % 360) * Math.PI / 180; return [c + r * Math.sin(a), c - r * Math.cos(a)]; };
  return (
    <svg viewBox="0 0 300 300" class="radar" key={ev.id + ':' + ev.commits.length}>
      <circle cx={c} cy={c} r={R} class="ring" /><circle cx={c} cy={c} r={R / 2} class="ring" />
      {['N', 'E', 'S', 'W'].map((t, i) => <text x={c + (i % 2 ? (i === 1 ? 142 : -142) : 0)} y={c + (i % 2 ? 4 : (i === 0 ? -134 : 144))} class="cardinal" text-anchor="middle">{t}</text>)}
      <rect x={c - 22} y={c - 22} width="44" height="44" rx="6" class="cell" />
      <text x={c} y={c + 4} text-anchor="middle" class="cellt">{ev.geocell}</text>
      {ev.commits.map((w, i) => {
        const [x, y] = pos(w.bearing_deg);
        return (
          <g class={'wit ' + (w.test_only ? 'to' : 'real')} style={{ animationDelay: `${i * 420}ms` }}>
            <line x1={x} y1={y} x2={c} y2={c} />
            <circle cx={x} cy={y} r="11" />
            <text x={x} y={y + 3.5} text-anchor="middle">{w.test_only ? 'T' : 'R'}</text>
          </g>
        );
      })}
    </svg>
  );
}

export function App() {
  const [events, setEvents] = useState<EventRec[]>(EVENTS);
  const [sel, setSel] = useState(3);
  const ev = events.find((e) => e.id === sel)!;
  const real = ev.commits.filter((c) => !c.test_only), test = ev.commits.filter((c) => c.test_only);
  const sReal = score(real), sTest = score(test), sAll = score(ev.commits);
  const hasTest = test.length > 0;

  const [file, setFile] = useState<File | null>(null);
  const [hash, setHash] = useState('');
  const [didIdx, setDidIdx] = useState(0);
  const [geocell, setGeocell] = useState('wsqqm3');
  const [bearing, setBearing] = useState(120);
  const [pitch, setPitch] = useState(0);
  const [outside, setOutside] = useState(false);
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const [bnOpen, setBnOpen] = useState(() => !matchMedia('(max-width: 600px)').matches);
  const fileRef = useRef<HTMLInputElement>(null);
  const msgRef = useRef<HTMLParagraphElement>(null);
  const [bought, setBought] = useState<Record<number, boolean>>({});
  // event window per event (simulated clock). The on-chain run is a finished record, so its window is closed.
  const [closed, setClosed] = useState<Record<number, boolean>>(() => Object.fromEntries(EVENTS.filter((e) => e.onchain).map((e) => [e.id, true])));

  useEffect(() => { setMsg(null); setOutside(false); }, [sel]);
  useEffect(() => { if (msg) msgRef.current?.scrollIntoView({ block: 'nearest', behavior: 'smooth' }); }, [msg]);
  const onFile = async (f: File | null) => { setFile(f); setHash(f ? await sha256Hex(f) : ''); };

  const execMsg = { submit_witness: { event_id: ev.id, photo_sha256: hash || '<choose a photo>', geocell, bearing_deg: bearing, pitch_deg: pitch } };

  function submit() {
    const d = DIRECTORY[didIdx];
    if (!hash) return setMsg({ ok: false, text: 'Choose a photo first: its sha256 is computed in this browser; the photo never leaves it.' });
    if (outside || closed[ev.id]) return setMsg({ ok: false, text: 'Flagged outside_time_window: the block time is outside the event window. With a deposit the commit is recorded as forfeited, without a deposit it is rejected (Violation). Either way it is not counted.' });
    if (!d.did) return setMsg({ ok: false, text: 'Rejected (NoMeId): this account has no ME ID, so the commit does not count. Score unchanged.' });
    if (ev.commits.some((c) => c.did === d.did)) return setMsg({ ok: false, text: `Rejected (DuplicateDid): DID ${maskDid(d.did)} already witnessed this event.` });
    if (!geocell.startsWith(ev.geocell)) return setMsg({ ok: false, text: 'Objective violation (geocell_outside_event): with a deposit this would be forfeited.' });
    const c: Commit = mk(d.did, { kyc: d.kyc, test_only: d.test_only, region: d.region, bearing_deg: bearing, pitch_deg: pitch, geocell, photo_sha256: hash, committed_at: NOW + 30 * (ev.commits.length + 1), witness: 'me1you...' });
    setEvents(events.map((e) => (e.id === ev.id ? { ...e, commits: [...e.commits, c] } : e)));
    setMsg({ ok: true, text: `Accepted: DID ${maskDid(d.did)} (${d.label}), ${c.points} points (its share when payout is split)${d.test_only ? ' - TEST ONLY' : ''}. The corroboration score is in the right-hand panel (below on a phone). Local simulation, no transaction was sent.` });
  }

  const totalPts = ev.commits.reduce((s, c) => s + c.points, 0);
  const sellable = sAll.witnesses > 0 && sAll.total >= ev.min_score;
  const buy = buyState({ sellable, windowClosed: !!closed[ev.id], bought: !!bought[ev.id], score: sAll.total, min: ev.min_score });

  return (
    <div class="app">
      <header>
        <h1>Witness Quorum <span>v2</span></h1>
        <p class="howto"><b>What this is:</b> a demo of how many unrelated, ME-verified people photographing the same event raise a trust score. <b>What to do:</b> 1) read Act 1 and its score, 2) press Simulate commit below (pick any photo), 3) compare with Act 3; there, close the event window, then buy the license. Nothing is sent anywhere.</p>
        <details class="gloss"><summary>Terms in plain words</summary>
          <p><b>commit</b>: one witness's signed claim "I photographed this event". <b>geocell</b>: a short code for the map square. <b>Bearing / Pitch</b>: the compass direction and tilt of the camera. <b>sha256</b>: a fingerprint of the photo, made in your browser; the photo is not uploaded. <b>ME ID / DID</b>: the number of a person's identity on Meta Earth. <b>umec</b>: the smallest unit of the MEC token (test money here). <b>corroborated</b>: enough independent witnesses to reach the score threshold.</p>
        </details>
        <details class="bn" open={bnOpen} onToggle={(e) => setBnOpen((e.target as HTMLDetailsElement).open)}>
          <summary>FICTIONAL DEMO SCENARIO &middot; TEST ONLY build (tap to read both notices)</summary>
          <div class="fict">FICTIONAL DEMO SCENARIO: an invented election-day polling-station vote-count dispute. No real election, place or person.</div>
          <div class="banner">TEST ONLY (testnet demo build only; the production build has no such slots): the team holds 1 real ME ID. Witnesses marked T use borrowed public DIDs and are not independent humans. Their score is shown separately.</div>
        </details>
      </header>
      <main>
        <aside>
          <h2>Events</h2>
          {events.map((e) => {
            const s = score(e.commits);
            return (
              <button class={'ev' + (e.id === sel ? ' on' : '')} onClick={() => setSel(e.id)}>
                <b>{e.title}</b>
                <span>cell {e.geocell} | {e.commits.length} commit(s) | score {s.total}/{e.min_score}</span>
                {e.commits.some((c) => c.test_only) && <em class="chip">TEST ONLY</em>}
                {e.onchain && <em class="chip chain">on testnet</em>}
                {e.simulated && <em class="chip sim">SIMULATED</em>}
              </button>
            );
          })}
        </aside>
        <section class="mid">
          <div class="card">
            <h2>{ev.title} {ev.simulated && <span class="chip sim">SIMULATED</span>}</h2>
            <p class="note">{maskText(ev.note)}</p>
            <Radar ev={ev} />
            <div class="legend"><i class="r" /> R = ME ID witness{ev.simulated ? ' (simulated in this act; the team holds only 1 real ME ID)' : ''} <i class="t" /> T = TEST ONLY (borrowed DID). Dot position = where the camera stood, line = viewing direction.</div>
          </div>
          <div class="card">
            <h2>Submit a witness commit</h2>
            {ev.id === 2 && <label class="chk"><input type="checkbox" checked={outside} onChange={(e) => setOutside((e.target as HTMLInputElement).checked)} /> Commit time is outside the event window (small example: shows outside_time_window)</label> }
            {ev.id === 2 && <p class="fine">Optional: tick the box, then press Simulate commit. It shows what happens to a commit that arrives after the one-hour event window closes: it is flagged and does not count towards the score.</p>}
            <label>Photo (a fingerprint is made in your browser; the photo is not uploaded)
              <input ref={fileRef} type="file" accept="image/*" hidden onChange={(e) => onFile((e.target as HTMLInputElement).files?.[0] ?? null)} />
              <span class="filepick"><button type="button" class="primary" onClick={() => fileRef.current?.click()}>Choose photo</button> <span>{file ? file.name : 'No photo chosen (required)'}</span></span>
            </label>
            <code class="hash">{hash || (file ? 'hashing...' : 'sha256: -')}</code>
            <div class="row">
              <label>Witness ME ID (simulated lookup)
                <select value={didIdx} onChange={(e) => setDidIdx(+(e.target as HTMLSelectElement).value)}>
                  {DIRECTORY.map((d, i) => <option value={i}>{d.did ? maskDid(d.did) : '(none)'} - {d.label}</option>)}
                </select>
              </label>
              <label>Geocell<input value={geocell} onInput={(e) => setGeocell((e.target as HTMLInputElement).value.toLowerCase())} /></label>
              <label>Bearing<input type="number" min="0" max="359" value={bearing} onInput={(e) => setBearing(+(e.target as HTMLInputElement).value)} /></label>
              <label>Pitch<input type="number" min="-90" max="90" value={pitch} onInput={(e) => setPitch(+(e.target as HTMLInputElement).value)} /></label>
            </div>
            {ev.onchain && <p class="fine">This is the recorded testnet run. The form below is a local simulation only and sends nothing; the recorded transaction is linked in the On-chain record card.</p>}
            <pre class="json">{JSON.stringify(execMsg, null, 1)}</pre>
            <button class="primary" onClick={submit}>Simulate commit</button>
            {msg && <p ref={msgRef} class={'msg ' + (msg.ok ? 'ok' : 'bad')}>{msg.text}</p>}
          </div>
        </section>
        <section class="right">
          <div class="card">
            <h2>Independent corroboration score {ev.simulated && <span class="chip sim">SIMULATED</span>}</h2>
            {sAll.total < ev.min_score ? <div class="uncorr">UNCORROBORATED<small>score {sAll.total} &lt; threshold {ev.min_score}</small></div> : <div class="corr">CORROBORATED<small>score {sAll.total} &gt;= threshold {ev.min_score}</small></div>}
            <Gauge label={ev.simulated ? 'Non-test witnesses (simulated in this act)' : 'Real witnesses'} s={sReal} />
            {hasTest && <Gauge label="TEST ONLY witnesses" s={sTest} tag="TEST ONLY" />}
            <Gauge label={hasTest ? 'Combined (includes TEST ONLY)' : 'Combined'} s={sAll} tag={hasTest ? 'TEST ONLY' : undefined} />
            <table class="bd">
              <tbody>
                <tr><td>Headcount ({sAll.effective_witnesses} effective)</td><td>{sAll.headcount_points} / 60</td></tr>
                <tr><td>Quality (level + DID age*)</td><td>{sAll.quality_points} / 20</td></tr>
                <tr><td>Viewpoint diversity</td><td>{sAll.bearing_points} / 10</td></tr>
                <tr><td>Region diversity</td><td>{sAll.region_points} / 5</td></tr>
                <tr><td>Time tightness</td><td>{sAll.timing_points} / 5</td></tr>
              </tbody>
            </table>
            {sAll.reasons.map((r) => <p class="reason">{r}</p>)}
            <p class="fine">* DID age is inferred from the first 6 digits (yymmdd) of the DID number. This is an issuer convention, not a protocol guarantee; a failed format check gives no bonus.</p>
          </div>
          {ev.simulated && (() => {
            const ids = ev.id === 3 ? [1, 2, 3] : [ev.id, 3];
            const other = ev.id === 3 ? 'Acts 1 and 2' : 'Act 3';
            return (
            <div class="card cmp"><h2>Compare with {other} <span class="chip sim">SIMULATED</span></h2>
              {ids.map((id) => { const e = events.find((x) => x.id === id)!; const t = score(e.commits).total; const ok = t >= e.min_score;
                return <p>Act {id}{id === ev.id ? ' (this act)' : ''} &middot; simulated, {e.commits.length} witness{e.commits.length === 1 ? '' : 'es'} &middot; <b>{t}/{e.min_score}</b>: {ok ? <b class="good">CORROBORATED</b> : <b class="bad">UNCORROBORATED</b>}</p>; })}
              <p class="fine">Earlier build, on-chain run (testnet, code 74): 1 real + 2 TEST ONLY &rarr; <b>73/60</b>. Production build (code 81), 1 real witness: <b>25/60</b>, license refused. buy_license tx: <a href={TX_URL} target="_blank" rel="noreferrer">{ONCHAIN_BUY_TX.slice(0, 8)}&hellip;</a></p>
              <details><summary>full hash</summary><code class="hash">{ONCHAIN_BUY_TX}</code></details>
            </div>); })()}
          {ev.onchain && (
            <div class="card cmp"><h2>On-chain record <span class="chip chain">on testnet</span></h2>
              <p class="fine">The recorded testnet run of the earlier build (code 74): 1 real + 2 TEST ONLY witnesses, score 73/60. The production build (code 81) scored 25/60 with 1 real witness. buy_license tx: <a href={TX_URL} target="_blank" rel="noreferrer">{ONCHAIN_BUY_TX.slice(0, 8)}&hellip;</a></p>
              <details><summary>full hash</summary><code class="hash">{ONCHAIN_BUY_TX}</code></details>
            </div>)}
          <div class="card">
            <h2>License and payout</h2>
            <p>Price {ev.price} umec | min score {ev.min_score}</p>
            <p class="fine">Event window ({ev.window}): <b>{closed[ev.id] ? 'closed' : 'open'}</b>{ev.simulated ? ' (simulated clock)' : ''}</p>
            {!closed[ev.id] && <button type="button" onClick={() => setClosed({ ...closed, [ev.id]: true })}>Close the event window (simulated)</button>}
            <button class="primary" disabled={!buy.enabled} onClick={() => setBought({ ...bought, [ev.id]: true })}>
              {buy.label}
            </button>
            {buy.reason && <p class="fine">{buy.reason}</p>}
            {bought[ev.id] && (
              <table class="bd">
                <tbody>
                  {ev.commits.map((c) => (
                    <tr><td>{maskDid(c.did)}{c.test_only && <span class="chip">TEST ONLY</span>}</td><td>{Math.floor(ev.price * c.points / totalPts)} umec</td></tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
        </section>
      </main>
    </div>
  );
}
