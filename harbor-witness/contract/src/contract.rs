#[cfg(not(feature = "library"))]
use cosmwasm_std::entry_point;
use cosmwasm_std::{
    to_json_binary, Addr, BankMsg, Binary, Coin, Deps, DepsMut, Env, MessageInfo, Order, Response, StdResult, Uint128,
};
use cw_storage_plus::Bound;

use crate::did::{kyc_level_num, query_did, status_is_active};
use crate::error::ContractError;
use crate::msg::{
    ConfigResponse, EventResponse, EventsResponse, ExecuteMsg, InstantiateMsg, LicenseResponse, QueryMsg, ScoreResponse,
    WitnessesResponse,
};
#[cfg(feature = "test-only-witness")]
use crate::msg::TestOnlySubject;
use crate::scoring::{individual_points, infer_seniority, score};
use crate::state::{
    Commit, CommitStatus, Config, Event, License, COMMITS, CONFIG, DEFAULT_REFUND_GRACE_SECONDS, EVENTS, LICENSES, MAX_COMMITS_PER_EVENT,
    MAX_REFUND_GRACE_SECONDS, NEXT_EVENT_ID, PHOTOS,
};
#[cfg(feature = "test-only-witness")]
use crate::state::{MAX_TEST_ONLY, TEST_ONLY_NOTICE};

const MAX_WINDOW_SECONDS: u64 = 7 * 86_400;

fn invalid<T>(msg: &str) -> Result<T, ContractError> {
    Err(ContractError::Invalid { msg: msg.to_string() })
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn instantiate(deps: DepsMut, _env: Env, info: MessageInfo, msg: InstantiateMsg) -> Result<Response, ContractError> {
    if msg.denom.is_empty() {
        return invalid("denom is empty");
    }
    if msg.min_kyc_level > 2 {
        return invalid("min_kyc_level must be 0..=2");
    }
    if !info.funds.is_empty() {
        // nothing records instantiate funds, so no code path could ever pay them out
        return invalid("instantiate takes no funds");
    }
    let refund_grace_seconds = msg.refund_grace_seconds.unwrap_or(DEFAULT_REFUND_GRACE_SECONDS);
    if refund_grace_seconds > MAX_REFUND_GRACE_SECONDS {
        return invalid("refund_grace_seconds must be at most 30 days");
    }
    #[cfg(feature = "test-only-witness")]
    let slots = {
        if msg.test_only_subjects.len() > MAX_TEST_ONLY {
            return Err(ContractError::TestOnly { msg: format!("at most {MAX_TEST_ONLY} test_only_subjects") });
        }
        let mut slots: Vec<TestOnlySubject> = vec![];
        for s in &msg.test_only_subjects {
            let w = deps.api.addr_validate(&s.witness)?;
            let d = deps.api.addr_validate(&s.did_address)?;
            if w == d {
                return Err(ContractError::TestOnly { msg: "witness and did_address must differ (a borrowed DID)".into() });
            }
            if slots.iter().any(|x| x.witness == w.as_str() || x.did_address == d.as_str()) {
                return Err(ContractError::TestOnly { msg: "duplicate witness or did_address".into() });
            }
            slots.push(TestOnlySubject { witness: w.to_string(), did_address: d.to_string() });
        }
        slots
    };
    CONFIG.save(
        deps.storage,
        &Config {
            owner: info.sender.clone(),
            denom: msg.denom,
            min_kyc_level: msg.min_kyc_level,
            deposit: msg.deposit,
            refund_grace_seconds,
            #[cfg(feature = "test-only-witness")]
            test_only: slots.clone(),
        },
    )?;
    NEXT_EVENT_ID.save(deps.storage, &1)?;
    #[allow(unused_mut)]
    let mut res = Response::new().add_attribute("action", "instantiate").add_attribute("owner", info.sender);
    #[cfg(feature = "test-only-witness")]
    {
        if !slots.is_empty() {
            res = res.add_attribute("test_only", TEST_ONLY_NOTICE);
        }
    }
    Ok(res)
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn execute(deps: DepsMut, env: Env, info: MessageInfo, msg: ExecuteMsg) -> Result<Response, ContractError> {
    match msg {
        ExecuteMsg::CreateEvent { title, geocell, window_start, window_end, license_price, min_score } => {
            create_event(deps, env, info, title, geocell, window_start, window_end, license_price, min_score)
        }
        ExecuteMsg::SubmitWitness { event_id, photo_sha256, geocell, bearing_deg, pitch_deg } => {
            submit_witness(deps, env, info, event_id, photo_sha256, geocell, bearing_deg, pitch_deg)
        }
        ExecuteMsg::BuyLicense { event_id } => buy_license(deps, env, info, event_id),
        ExecuteMsg::ClaimDeposit { event_id } => claim_deposit(deps, env, info, event_id),
        ExecuteMsg::ClaimForfeit { event_id } => claim_forfeit(deps, env, info, event_id),
    }
}

fn valid_geocell(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && s.bytes().all(|c| c.is_ascii_digit() || c.is_ascii_lowercase())
}

fn exact_funds(info: &MessageInfo, denom: &str, amount: Uint128) -> Result<(), Uint128> {
    let got = if info.funds.is_empty() {
        Uint128::zero()
    } else if info.funds.len() == 1 && info.funds[0].denom == denom {
        info.funds[0].amount
    } else {
        // wrong denom or several coins: report as an impossible amount
        return Err(Uint128::MAX);
    };
    if got == amount {
        Ok(())
    } else {
        Err(got)
    }
}

#[allow(clippy::too_many_arguments)]
fn create_event(
    deps: DepsMut,
    env: Env,
    info: MessageInfo,
    title: String,
    geocell: String,
    window_start: u64,
    window_end: u64,
    license_price: Uint128,
    min_score: u32,
) -> Result<Response, ContractError> {
    if !info.funds.is_empty() {
        return invalid("create_event takes no funds");
    }
    if title.is_empty() || title.len() > 80 {
        return invalid("title must be 1..=80 bytes");
    }
    if !valid_geocell(&geocell, 8) {
        return invalid("geocell must be 1..=8 chars of [0-9a-z]");
    }
    if window_end <= window_start || window_end - window_start > MAX_WINDOW_SECONDS {
        return invalid("window must satisfy 0 < end - start <= 7 days");
    }
    if window_end <= env.block.time.seconds() {
        return invalid("window_end must be in the future");
    }
    if min_score > 100 {
        return invalid("min_score must be 0..=100");
    }
    let id = NEXT_EVENT_ID.load(deps.storage)?;
    NEXT_EVENT_ID.save(deps.storage, &(id + 1))?;
    let ev = Event {
        id,
        creator: info.sender.clone(),
        title,
        geocell,
        window_start,
        window_end,
        license_price,
        min_score,
        created_at: env.block.time.seconds(),
        pool_forfeit: Uint128::zero(),
        licenses_sold: 0,
    };
    EVENTS.save(deps.storage, id, &ev)?;
    Ok(Response::new()
        .add_attribute("action", "create_event")
        .add_attribute("event_id", id.to_string())
        .add_attribute("creator", info.sender)
        .add_attribute("geocell", ev.geocell))
}

#[allow(clippy::too_many_arguments)]
fn submit_witness(
    deps: DepsMut,
    env: Env,
    info: MessageInfo,
    event_id: u64,
    photo_sha256: String,
    geocell: String,
    bearing_deg: u16,
    pitch_deg: i16,
) -> Result<Response, ContractError> {
    let cfg = CONFIG.load(deps.storage)?;
    let mut ev = EVENTS.may_load(deps.storage, event_id)?.ok_or(ContractError::EventNotFound { id: event_id })?;

    // input validation (plain errors, not forfeitable)
    if photo_sha256.len() != 64 || !photo_sha256.bytes().all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c)) {
        return invalid("photo_sha256 must be 64 lowercase hex chars");
    }
    if !valid_geocell(&geocell, 12) {
        return invalid("geocell must be 1..=12 chars of [0-9a-z]");
    }
    if bearing_deg >= 360 || !(-90..=90).contains(&pitch_deg) {
        return invalid("bearing_deg must be 0..=359 and pitch_deg -90..=90");
    }

    // which address is checked at ME ID? (TEST ONLY build: slots check a borrowed public address)
    #[cfg(feature = "test-only-witness")]
    let (test_only, did_address): (bool, Addr) = match cfg.test_only.iter().find(|s| s.witness == info.sender.as_str()) {
        Some(s) => (true, deps.api.addr_validate(&s.did_address)?),
        None => (false, info.sender.clone()),
    };
    #[cfg(not(feature = "test-only-witness"))]
    let did_address: Addr = info.sender.clone();

    let (did_info, err) = query_did(&deps.querier, did_address.as_str())?;
    let did_info = did_info.ok_or(ContractError::NoMeId { reason: err.unwrap_or_default() })?;
    // DID re-issuance guard: the address inside the record must be the one we asked about
    if did_info.address != did_address.as_str() {
        return Err(ContractError::DidAddressMismatch {
            did: did_info.did,
            bound: did_info.address,
            expected: did_address.to_string(),
        });
    }
    let lvl = kyc_level_num(&did_info.kyc_level);
    if !status_is_active(&did_info.status) || lvl < cfg.min_kyc_level {
        return Err(ContractError::NotEligible { status: did_info.status, kyc_level: lvl, min: cfg.min_kyc_level });
    }

    // one DID counts once per event
    if COMMITS.has(deps.storage, (event_id, did_info.did.as_str())) {
        return Err(ContractError::DuplicateDid { did: did_info.did, event_id });
    }
    // the same photo hash cannot be submitted twice for one event, even by different DIDs
    if PHOTOS.has(deps.storage, (event_id, photo_sha256.as_str())) {
        return Err(ContractError::DuplicatePhoto { sha: photo_sha256, event_id });
    }
    let count = COMMITS.prefix(event_id).keys(deps.storage, None, None, Order::Ascending).count() as u32;
    if count >= MAX_COMMITS_PER_EVENT {
        return Err(ContractError::EventFull { event_id, max: MAX_COMMITS_PER_EVENT });
    }

    // deposit
    if let Err(got) = exact_funds(&info, &cfg.denom, cfg.deposit) {
        return Err(ContractError::WrongDeposit { expected: cfg.deposit, got });
    }

    // objective violations
    let now = env.block.time.seconds();
    let violation: Option<String> = if now < ev.window_start || now > ev.window_end {
        Some("outside_time_window".to_string())
    } else if !geocell.starts_with(&ev.geocell) {
        Some("geocell_outside_event".to_string())
    } else {
        None
    };
    if let Some(v) = &violation {
        if cfg.deposit.is_zero() {
            return Err(ContractError::Violation { reason: v.clone() });
        }
    }

    let (ymd, sen_days) = infer_seniority(&did_info.did, now);
    let status = if violation.is_some() { CommitStatus::Forfeited } else { CommitStatus::Valid };
    let commit = Commit {
        event_id,
        witness: info.sender.clone(),
        did: did_info.did.clone(),
        did_address: did_address.to_string(),
        #[cfg(feature = "test-only-witness")]
        test_only,
        photo_sha256,
        geocell,
        bearing_deg,
        pitch_deg,
        committed_at: now,
        region_id: did_info.region_id,
        kyc_level: lvl,
        issued_ymd_inferred: ymd,
        seniority_days_inferred: sen_days,
        points: individual_points(lvl, sen_days),
        deposit: cfg.deposit,
        deposit_claimed: false,
        status,
        violation: violation.clone(),
    };
    COMMITS.save(deps.storage, (event_id, did_info.did.as_str()), &commit)?;
    PHOTOS.save(deps.storage, (event_id, commit.photo_sha256.as_str()), &did_info.did)?;

    #[allow(unused_mut)]
    let mut res = Response::new()
        .add_attribute("action", "submit_witness")
        .add_attribute("event_id", event_id.to_string())
        .add_attribute("witness", info.sender)
        .add_attribute("did", did_info.did)
        .add_attribute("points", commit.points.to_string())
        .add_attribute("seniority_inferred", "true");
    if let Some(v) = violation {
        ev.pool_forfeit += cfg.deposit;
        EVENTS.save(deps.storage, event_id, &ev)?;
        res = res.add_attribute("violation", v).add_attribute("forfeited", cfg.deposit);
    }
    #[cfg(feature = "test-only-witness")]
    {
        if test_only {
            res = res.add_attribute("test_only", "TEST ONLY: borrowed public DID, not an independent human");
        }
    }
    Ok(res)
}

fn event_commits(deps: Deps, event_id: u64) -> StdResult<Vec<Commit>> {
    COMMITS.prefix(event_id).range(deps.storage, None, None, Order::Ascending).map(|r| r.map(|(_, c)| c)).collect()
}

fn buy_license(deps: DepsMut, env: Env, info: MessageInfo, event_id: u64) -> Result<Response, ContractError> {
    let cfg = CONFIG.load(deps.storage)?;
    let mut ev = EVENTS.may_load(deps.storage, event_id)?.ok_or(ContractError::EventNotFound { id: event_id })?;
    // the score is final only when no more valid commits can arrive (commits are valid up to and including window_end)
    if env.block.time.seconds() <= ev.window_end {
        return Err(ContractError::LicenseWindowOpen { window_end: ev.window_end });
    }
    if LICENSES.has(deps.storage, (event_id, &info.sender)) {
        return Err(ContractError::AlreadyLicensed { event_id });
    }
    if let Err(got) = exact_funds(&info, &cfg.denom, ev.license_price) {
        return Err(ContractError::WrongPayment { expected: ev.license_price, got });
    }
    let commits = event_commits(deps.as_ref(), event_id)?;
    // cheap anti-self-dealing: the payer cannot be a witness (or the address a witness borrowed its DID from)
    if commits.iter().any(|c| c.witness == info.sender || c.did_address == info.sender.as_str()) {
        return Err(ContractError::BuyerIsWitness { event_id });
    }
    let valid: Vec<&Commit> = commits.iter().filter(|c| c.status == CommitStatus::Valid).collect();
    let sc = score(&valid);
    if valid.is_empty() {
        return invalid("no valid witness: nothing to license");
    }
    if sc.total < ev.min_score {
        return Err(ContractError::ScoreTooLow { score: sc.total, min: ev.min_score });
    }

    let pool = ev.license_price + ev.pool_forfeit;
    let total_points: u128 = valid.iter().map(|c| c.points as u128).sum();
    let mut paid = Uint128::zero();
    let mut res = Response::new();
    for c in &valid {
        let share = pool.multiply_ratio(c.points as u128, total_points);
        if !share.is_zero() {
            paid += share;
            res = res.add_message(BankMsg::Send { to_address: c.witness.to_string(), amount: vec![Coin { denom: cfg.denom.clone(), amount: share }] });
        }
    }
    let dust = pool - paid;
    if !dust.is_zero() {
        res = res.add_message(BankMsg::Send { to_address: ev.creator.to_string(), amount: vec![Coin { denom: cfg.denom.clone(), amount: dust }] });
    }
    #[cfg(feature = "test-only-witness")]
    let test_included = valid.iter().any(|c| c.test_only);
    ev.pool_forfeit = Uint128::zero();
    ev.licenses_sold += 1;
    EVENTS.save(deps.storage, event_id, &ev)?;
    LICENSES.save(deps.storage, (event_id, &info.sender), &License {
            paid: ev.license_price,
            score: sc.total,
            #[cfg(feature = "test-only-witness")]
            test_only_included: test_included,
        },
    )?;
    res = res
        .add_attribute("action", "buy_license")
        .add_attribute("event_id", event_id.to_string())
        .add_attribute("buyer", info.sender)
        .add_attribute("score", sc.total.to_string())
        .add_attribute("distributed", paid)
        .add_attribute("dust_to_creator", dust);
    #[cfg(feature = "test-only-witness")]
    {
        if test_included {
            res = res.add_attribute("test_only", "TEST ONLY: the score includes borrowed public DIDs");
        }
    }
    Ok(res)
}

fn claim_deposit(deps: DepsMut, env: Env, info: MessageInfo, event_id: u64) -> Result<Response, ContractError> {
    let cfg = CONFIG.load(deps.storage)?;
    if !info.funds.is_empty() {
        return invalid("claim_deposit takes no funds");
    }
    let ev = EVENTS.may_load(deps.storage, event_id)?.ok_or(ContractError::EventNotFound { id: event_id })?;
    if env.block.time.seconds() <= ev.window_end {
        return Err(ContractError::WindowNotEnded {});
    }
    let mut total = Uint128::zero();
    for mut c in event_commits(deps.as_ref(), event_id)? {
        if c.witness == info.sender && c.status == CommitStatus::Valid && !c.deposit_claimed && !c.deposit.is_zero() {
            total += c.deposit;
            c.deposit_claimed = true;
            COMMITS.save(deps.storage, (event_id, c.did.as_str()), &c)?;
        }
    }
    if total.is_zero() {
        return Err(ContractError::NothingToClaim {});
    }
    Ok(Response::new()
        .add_attribute("action", "claim_deposit")
        .add_attribute("event_id", event_id.to_string())
        .add_attribute("amount", total)
        .add_message(BankMsg::Send { to_address: info.sender.to_string(), amount: vec![Coin { denom: cfg.denom, amount: total }] }))
}

/// Forfeited deposits that no license sale paid out go to the event creator after window_end + grace.
/// (A sale before that pays them to the valid witnesses, as before; valid witnesses' own deposits are unaffected.)
fn claim_forfeit(deps: DepsMut, env: Env, info: MessageInfo, event_id: u64) -> Result<Response, ContractError> {
    if !info.funds.is_empty() {
        return invalid("claim_forfeit takes no funds");
    }
    let cfg = CONFIG.load(deps.storage)?;
    let mut ev = EVENTS.may_load(deps.storage, event_id)?.ok_or(ContractError::EventNotFound { id: event_id })?;
    if info.sender != ev.creator {
        return Err(ContractError::Unauthorized {});
    }
    let claimable_after = ev.window_end.saturating_add(cfg.refund_grace_seconds);
    if env.block.time.seconds() <= claimable_after {
        return Err(ContractError::GraceNotOver { claimable_after });
    }
    let amount = ev.pool_forfeit;
    if amount.is_zero() {
        return Err(ContractError::NothingToClaim {});
    }
    ev.pool_forfeit = Uint128::zero();
    EVENTS.save(deps.storage, event_id, &ev)?;
    Ok(Response::new()
        .add_attribute("action", "claim_forfeit")
        .add_attribute("event_id", event_id.to_string())
        .add_attribute("amount", amount)
        .add_message(BankMsg::Send { to_address: ev.creator.to_string(), amount: vec![Coin { denom: cfg.denom, amount }] }))
}

#[cfg_attr(not(feature = "library"), entry_point)]
pub fn query(deps: Deps, _env: Env, msg: QueryMsg) -> StdResult<Binary> {
    match msg {
        QueryMsg::Config {} => {
            let c = CONFIG.load(deps.storage)?;
            #[cfg(feature = "test-only-witness")]
            let notice = if c.test_only.is_empty() { String::new() } else { TEST_ONLY_NOTICE.to_string() };
            to_json_binary(&ConfigResponse {
                owner: c.owner.to_string(),
                denom: c.denom,
                min_kyc_level: c.min_kyc_level,
                deposit: c.deposit,
                refund_grace_seconds: c.refund_grace_seconds,
                #[cfg(feature = "test-only-witness")]
                test_only_subjects: c.test_only,
                #[cfg(feature = "test-only-witness")]
                test_only_notice: notice,
            })
        }
        QueryMsg::Events { start_after, limit } => {
            let limit = limit.unwrap_or(10).min(30) as usize;
            let min = start_after.map(Bound::exclusive);
            let events = EVENTS.range(deps.storage, min, None, Order::Ascending).take(limit).map(|r| r.map(|(_, e)| e)).collect::<StdResult<Vec<_>>>()?;
            to_json_binary(&EventsResponse { events })
        }
        QueryMsg::Event { event_id } => to_json_binary(&EventResponse { event: EVENTS.load(deps.storage, event_id)? }),
        QueryMsg::Witnesses { event_id } => to_json_binary(&WitnessesResponse { commits: event_commits(deps, event_id)? }),
        QueryMsg::Score { event_id } => {
            EVENTS.load(deps.storage, event_id)?;
            let commits = event_commits(deps, event_id)?;
            let valid: Vec<&Commit> = commits.iter().filter(|c| c.status == CommitStatus::Valid).collect();
            #[cfg(feature = "test-only-witness")]
            {
                let real: Vec<&Commit> = valid.iter().copied().filter(|c| !c.test_only).collect();
                let test: Vec<&Commit> = valid.iter().copied().filter(|c| c.test_only).collect();
                let notice = if test.is_empty() { String::new() } else { TEST_ONLY_NOTICE.to_string() };
                to_json_binary(&ScoreResponse { event_id, real: score(&real), test_only: score(&test), combined: score(&valid), test_only_notice: notice })
            }
            #[cfg(not(feature = "test-only-witness"))]
            {
                let all = score(&valid);
                to_json_binary(&ScoreResponse { event_id, real: all.clone(), combined: all })
            }
        }
        QueryMsg::License { event_id, buyer } => {
            let b = deps.api.addr_validate(&buyer)?;
            let l = LICENSES.may_load(deps.storage, (event_id, &b))?;
            to_json_binary(&LicenseResponse {
                paid: l.as_ref().map(|l| l.paid),
                score_at_purchase: l.as_ref().map(|l| l.score),
                #[cfg(feature = "test-only-witness")]
                test_only_included: l.as_ref().map(|l| l.test_only_included),
            })
        }
    }
}
