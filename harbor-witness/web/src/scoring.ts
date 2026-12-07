// Port of contract/src/scoring.rs. Integer math only; must give the same numbers as the contract.
export type Commit = {
  did: string; witness: string; test_only: boolean; bearing_deg: number; pitch_deg: number;
  committed_at: number; region_id: string; kyc_level: number;
  issued_ymd_inferred: string | null; seniority_days_inferred: number | null; points: number;
  photo_sha256: string; geocell: string; status: 'valid' | 'forfeited';
};
export type Score = {
  witnesses: number; effective_witnesses: number; headcount_points: number; quality_points: number;
  bearing_points: number; region_points: number; timing_points: number; total: number; reasons: string[];
};

const kycPoints = (l: number) => (l === 1 ? 5 : l === 2 ? 10 : 0);
export const seniorityPoints = (d: number | null) => (d === null || d < 30 ? 0 : d < 180 ? 3 : d < 365 ? 6 : 10);
export const individualPoints = (kyc: number, d: number | null) => 10 + kycPoints(kyc) + seniorityPoints(d);
const headcount = (n: number) => [0, 15, 30, 45, 55, 60][Math.min(n, 5)];

const dim = (y: number, m: number) =>
  [31, (y % 4 === 0 && y % 100 !== 0) || y % 400 === 0 ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][m - 1];

/** INFERENCE: 13 digits starting with yymmdd. Returns null when the format check fails (no bonus). */
export function inferSeniority(did: string, nowSecs: number): { ymd: string | null; days: number | null } {
  if (!/^\d{13}$/.test(did)) return { ymd: null, days: null };
  const yy = +did.slice(0, 2), mm = +did.slice(2, 4), dd = +did.slice(4, 6), y = 2000 + yy;
  if (yy < 24 || mm < 1 || mm > 12 || dd < 1 || dd > dim(y, mm)) return { ymd: null, days: null };
  const issued = Math.floor(Date.UTC(y, mm - 1, dd) / 86_400_000);
  const now = Math.floor(nowSecs / 86_400);
  return { ymd: did.slice(0, 6), days: issued > now ? null : now - issued };
}

export function score(all: Commit[]): Score {
  const v = all.filter((c) => c.status === 'valid');
  const n = v.length;
  const out: Score = { witnesses: n, effective_witnesses: 0, headcount_points: 0, quality_points: 0, bearing_points: 0, region_points: 0, timing_points: 0, total: 0, reasons: [] };
  if (n === 0) { out.reasons.push('no valid witness: score 0'); return out; }
  const counts = new Map<string, number>();
  for (const c of v) if (c.issued_ymd_inferred) counts.set(c.issued_ymd_inferred, (counts.get(c.issued_ymd_inferred) ?? 0) + 1);
  const maxGroup = Math.max(0, ...counts.values());
  let eff = n;
  if (n >= 2 && maxGroup * 2 > n) {
    eff = n - (maxGroup - 1);
    out.reasons.push(`${maxGroup} of ${n} witnesses have DIDs numbered with the same date (inferred): counted as one witness`);
  }
  out.effective_witnesses = eff;
  out.headcount_points = headcount(eff);
  out.quality_points = Math.min(20, Math.floor(Math.floor(v.reduce((s, c) => s + c.points, 0) / n) * 2 / 3));
  const sectors = new Set(v.map((c) => Math.floor((c.bearing_deg % 360) / 90)));
  out.bearing_points = sectors.size >= 3 ? 10 : sectors.size === 2 ? 5 : 0;
  if (n >= 2 && sectors.size <= 1) out.reasons.push('all witnesses face the same 90-degree sector: no viewpoint diversity');
  out.region_points = new Set(v.map((c) => c.region_id)).size >= 2 ? 5 : 0;
  if (n >= 2) {
    const ts = v.map((c) => c.committed_at);
    const spread = Math.max(...ts) - Math.min(...ts);
    out.timing_points = spread <= 600 ? 5 : spread <= 3600 ? 3 : 0;
  }
  out.total = Math.min(100, out.headcount_points + out.quality_points + out.bearing_points + out.region_points + out.timing_points);
  if (n === 1) out.reasons.push('single witness: corroboration is minimal');
  return out;
}
