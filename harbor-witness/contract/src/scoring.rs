//! Integer-only scoring (no floats: wasmvm 1.4.1 rejects them).
//!
//! Individual points (fixed at commit time, max 30):  10 base + KYC (ONE 5 / TWO 10) + seniority
//! (<30d 0, <180d 3, <365d 6, >=365d 10; seniority is INFERRED from the DID number, 0 if the format check fails).
//!
//! Event score (max 100):
//!   headcount  0/15/30/45/55/60 for 0/1/2/3/4/>=5 *effective* witnesses
//!              (if more than half of the witnesses share one inferred issue date, that cohort counts as one witness)
//!   quality    avg individual points * 2 / 3            (max 20)
//!   bearing    distinct 90-degree sectors: >=2 -> 5, >=3 -> 10
//!   region     >=2 distinct regionId -> 5
//!   timing     n>=2: commit spread <=10min -> 5, <=1h -> 3

use crate::state::{Commit, CommitStatus};
use cosmwasm_schema::cw_serde;

#[cw_serde]
#[derive(Default)]
pub struct ScoreBreakdown {
    pub witnesses: u32,
    pub effective_witnesses: u32,
    pub headcount_points: u32,
    pub quality_points: u32,
    pub bearing_points: u32,
    pub region_points: u32,
    pub timing_points: u32,
    pub total: u32,
    pub reasons: Vec<String>,
}

pub fn kyc_points(level: u8) -> u32 {
    match level {
        1 => 5,
        2 => 10,
        _ => 0,
    }
}

pub fn seniority_points(days: Option<u64>) -> u32 {
    match days {
        None => 0,
        Some(d) if d < 30 => 0,
        Some(d) if d < 180 => 3,
        Some(d) if d < 365 => 6,
        Some(_) => 10,
    }
}

pub fn individual_points(kyc_level: u8, seniority_days: Option<u64>) -> u32 {
    10 + kyc_points(kyc_level) + seniority_points(seniority_days)
}

pub fn headcount_points(effective: u32) -> u32 {
    match effective {
        0 => 0,
        1 => 15,
        2 => 30,
        3 => 45,
        4 => 55,
        _ => 60,
    }
}

// ---- date inference from the DID number -------------------------------------------------------

fn is_leap(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            if is_leap(y) {
                29
            } else {
                28
            }
        }
    }
}

/// days since 1970-01-01 (Howard Hinnant's days_from_civil)
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// INFERENCE, not a protocol guarantee: ME's back office numbers DIDs as 13 digits starting with yymmdd.
/// Anything that does not pass the format check returns None (no bonus).
pub fn parse_did_issue_date(did: &str) -> Option<(i64, i64, i64)> {
    let b = did.as_bytes();
    if b.len() != 13 || !b.iter().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let n = |i: usize| ((b[i] - b'0') * 10 + (b[i + 1] - b'0')) as i64;
    let (yy, mm, dd) = (n(0), n(2), n(4));
    let y = 2000 + yy;
    if yy < 24 || !(1..=12).contains(&mm) || dd < 1 || dd > days_in_month(y, mm) {
        return None;
    }
    Some((y, mm, dd))
}

/// returns ("yymmdd" string, age in days at `now_secs`); None if the format fails or the date is in the future
pub fn infer_seniority(did: &str, now_secs: u64) -> (Option<String>, Option<u64>) {
    match parse_did_issue_date(did) {
        None => (None, None),
        Some((y, m, d)) => {
            let ymd = did[0..6].to_string();
            let issued_days = days_from_civil(y, m, d);
            let now_days = (now_secs / 86_400) as i64;
            if issued_days > now_days {
                (Some(ymd), None)
            } else {
                (Some(ymd), Some((now_days - issued_days) as u64))
            }
        }
    }
}

// ---- event score ------------------------------------------------------------------------------

pub fn score(commits: &[&Commit]) -> ScoreBreakdown {
    let valid: Vec<&&Commit> = commits.iter().filter(|c| c.status == CommitStatus::Valid).collect();
    let n = valid.len() as u32;
    let mut out = ScoreBreakdown { witnesses: n, ..Default::default() };
    if n == 0 {
        out.reasons.push("no valid witness: score 0".to_string());
        return out;
    }

    // cohort: most common inferred issue date
    let mut dates: Vec<&str> = valid.iter().filter_map(|c| c.issued_ymd_inferred.as_deref()).collect();
    dates.sort_unstable();
    let mut max_group = 0u32;
    let mut i = 0;
    while i < dates.len() {
        let mut j = i;
        while j < dates.len() && dates[j] == dates[i] {
            j += 1;
        }
        max_group = max_group.max((j - i) as u32);
        i = j;
    }
    let mut effective = n;
    if n >= 2 && max_group * 2 > n {
        effective = n - (max_group - 1);
        out.reasons.push(format!("{max_group} of {n} witnesses have DIDs numbered with the same date (inferred): counted as one witness"));
    }
    out.effective_witnesses = effective;
    out.headcount_points = headcount_points(effective);

    let sum: u32 = valid.iter().map(|c| c.points).sum();
    out.quality_points = (sum / n * 2 / 3).min(20);

    let mut sectors = [false; 4];
    for c in &valid {
        sectors[((c.bearing_deg % 360) / 90) as usize] = true;
    }
    let sec = sectors.iter().filter(|s| **s).count();
    out.bearing_points = match sec {
        0 | 1 => 0,
        2 => 5,
        _ => 10,
    };
    if n >= 2 && sec <= 1 {
        out.reasons.push("all witnesses face the same 90-degree sector: no viewpoint diversity".to_string());
    }

    let mut regions: Vec<&str> = valid.iter().map(|c| c.region_id.as_str()).collect();
    regions.sort_unstable();
    regions.dedup();
    out.region_points = if regions.len() >= 2 { 5 } else { 0 };

    if n >= 2 {
        let min_t = valid.iter().map(|c| c.committed_at).min().unwrap_or(0);
        let max_t = valid.iter().map(|c| c.committed_at).max().unwrap_or(0);
        let spread = max_t - min_t;
        out.timing_points = if spread <= 600 {
            5
        } else if spread <= 3600 {
            3
        } else {
            0
        };
    }

    out.total = (out.headcount_points + out.quality_points + out.bearing_points + out.region_points + out.timing_points).min(100);
    if n == 1 {
        out.reasons.push("single witness: corroboration is minimal".to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_parsing() {
        assert_eq!(parse_did_issue_date("2611270190602"), Some((2026, 11, 27)));
        assert_eq!(parse_did_issue_date("2605105872869"), Some((2026, 5, 10)));
        assert_eq!(parse_did_issue_date("261327019060"), None); // 12 digits
        assert_eq!(parse_did_issue_date("2613270190602"), None); // month 13
        assert_eq!(parse_did_issue_date("2602300190602"), None); // Feb 30
        assert_eq!(parse_did_issue_date("26112701906a2"), None);
        assert_eq!(parse_did_issue_date("1011270190602"), None); // year 2010: implausible
    }

    #[test]
    fn seniority_from_date() {
        // 2026-12-07 00:00:00 UTC = 1796601600
        let now = 1_796_601_600u64;
        assert_eq!(days_from_civil(2026, 12, 7) as u64 * 86_400, now);
        assert_eq!(infer_seniority("2611270190602", now), (Some("261127".into()), Some(10)));
        assert_eq!(infer_seniority("2701010000000", now), (Some("270101".into()), None)); // future
        assert_eq!(infer_seniority("garbage", now), (None, None));
    }
}
