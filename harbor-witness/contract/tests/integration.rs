//! cw-multi-test: Stargate /metaearth.did.Query/Did is a mock that returns the real REST JSON shape.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Debug;
use std::rc::Rc;

use anyhow::bail;
use cosmwasm_std::{coins, Addr, Api, Binary, BlockInfo, CustomQuery, Querier, Storage, Timestamp, Uint128};
use cw_multi_test::error::AnyResult;
use cw_multi_test::{App, AppBuilder, AppResponse, ContractWrapper, CosmosRouter, Executor, Stargate};
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use witness_quorum::contract::{execute, instantiate, query};
use witness_quorum::did::DID_QUERY_PATH;
use witness_quorum::msg::*;
use witness_quorum::state::CommitStatus;
use witness_quorum::ContractError;

const DENOM: &str = "umec";
/// 2026-12-07 00:00:00 UTC
const NOW: u64 = 1_796_601_600;

#[derive(Clone)]
struct Did {
    did: &'static str,
    /// address reported inside the record (differs from the queried one when "re-issued")
    reported: Option<&'static str>,
    status: &'static str,
    kyc: &'static str,
    region: &'static str,
}
type Table = Rc<RefCell<HashMap<String, Did>>>;
struct MockDid(Table);

impl Stargate for MockDid {
    fn execute<ExecC, QueryC>(&self, _a: &dyn Api, _s: &mut dyn Storage, _r: &dyn CosmosRouter<ExecC = ExecC, QueryC = QueryC>, _b: &BlockInfo, _sender: Addr, t: String, _v: Binary) -> AnyResult<AppResponse>
    where
        ExecC: Debug + Clone + PartialEq + JsonSchema + DeserializeOwned + 'static,
        QueryC: CustomQuery + DeserializeOwned + 'static,
    {
        bail!("unexpected stargate msg {t}")
    }
    fn query(&self, _a: &dyn Api, _s: &dyn Storage, _q: &dyn Querier, _b: &BlockInfo, path: String, data: Binary) -> AnyResult<Binary> {
        if path != DID_QUERY_PATH {
            bail!("'{path}' path is not allowed from the contract");
        }
        let d = data.as_slice();
        assert_eq!(d[0], 0x0a);
        assert_eq!(d[1] as usize, d.len() - 2);
        let addr = String::from_utf8(d[2..].to_vec())?;
        match self.0.borrow().get(&addr) {
            None => bail!("codespace: did, code: 2: DID not found"),
            Some(x) => {
                let rep = x.reported.map(|s| s.to_string()).unwrap_or(addr.clone());
                Ok(Binary::from(
                    format!(
                        r#"{{"info":{{"did":"{}","address":"{}","pubkey":"","status":"{}","regionId":"{}","kycLevel":"{}","sub_account":""}}}}"#,
                        x.did, rep, x.status, x.region, x.kyc
                    )
                    .into_bytes(),
                ))
            }
        }
    }
}

type MeApp = App<
    cw_multi_test::BankKeeper,
    cosmwasm_std::testing::MockApi,
    cosmwasm_std::testing::MockStorage,
    cw_multi_test::FailingModule<cosmwasm_std::Empty, cosmwasm_std::Empty, cosmwasm_std::Empty>,
    cw_multi_test::WasmKeeper<cosmwasm_std::Empty, cosmwasm_std::Empty>,
    cw_multi_test::StakeKeeper,
    cw_multi_test::DistributionKeeper,
    cw_multi_test::IbcFailingModule,
    cw_multi_test::GovFailingModule,
    MockDid,
>;

struct Env {
    app: MeApp,
    table: Table,
    c: Addr,
}

fn did(d: &'static str, kyc: &'static str) -> Did {
    Did { did: d, reported: None, status: "DID_STATUS_ACTIVE", kyc, region: "me_earth" }
}
fn a(s: &str) -> Addr {
    Addr::unchecked(s)
}
const SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn setup(deposit: u128, test_only: Vec<(&str, &str)>) -> Env {
    setup_with(deposit, test_only, None)
}

/// the window of `create()` ends at NOW + 3600: move past it (licenses can be bought only after the window)
fn close(e: &mut Env) {
    e.app.update_block(|b| b.time = Timestamp::from_seconds(NOW + 3601));
}

fn setup_with(deposit: u128, test_only: Vec<(&str, &str)>, refund_grace_seconds: Option<u64>) -> Env {
    let table: Table = Rc::new(RefCell::new(HashMap::new()));
    let mut app = AppBuilder::default().with_stargate(MockDid(table.clone())).build(|r, _, s| {
        for who in ["owner", "buyer", "wit1", "wit2", "wit3", "wit4", "wit5", "tst1", "tst2", "tst3", "tst4", "creator", "pub1"] {
            r.bank.init_balance(s, &a(who), coins(1_000_000_000, DENOM)).unwrap();
        }
    });
    app.update_block(|b| b.time = Timestamp::from_seconds(NOW));
    let id = app.store_code(Box::new(ContractWrapper::new(execute, instantiate, query)));
    #[cfg(feature = "test-only-witness")]
    let subs = test_only.iter().map(|(w, d)| TestOnlySubject { witness: w.to_string(), did_address: d.to_string() }).collect();
    #[cfg(not(feature = "test-only-witness"))]
    assert!(test_only.is_empty(), "default build has no TEST ONLY slots");
    let res = app.instantiate_contract(
        id,
        a("owner"),
        &InstantiateMsg {
            denom: DENOM.into(),
            min_kyc_level: 1,
            deposit: Uint128::new(deposit),
            refund_grace_seconds,
            #[cfg(feature = "test-only-witness")]
            test_only_subjects: subs,
        },
        &[],
        "wq",
        None,
    );
    let c = res.unwrap();
    Env { app, table, c }
}

fn create(e: &mut Env, price: u128, min_score: u32) -> u64 {
    e.app
        .execute_contract(
            a("creator"),
            e.c.clone(),
            &ExecuteMsg::CreateEvent { title: "bridge collapse".into(), geocell: "wsqq".into(), window_start: NOW - 100, window_end: NOW + 3600, license_price: Uint128::new(price), min_score },
            &[],
        )
        .unwrap();
    1
}

/// every witness gets its own photo hash unless a test says otherwise
fn sha_for(who: &str) -> String {
    let h: String = who.bytes().map(|b| format!("{:02x}", b)).collect();
    format!("{:a<64}", h)
}

fn submit(e: &mut Env, who: &str, bearing: u16, geocell: &str, deposit: u128) -> AnyResult<AppResponse> {
    submit_sha(e, who, bearing, geocell, deposit, &sha_for(who))
}

fn submit_sha(e: &mut Env, who: &str, bearing: u16, geocell: &str, deposit: u128, sha: &str) -> AnyResult<AppResponse> {
    let funds = if deposit == 0 { vec![] } else { coins(deposit, DENOM) };
    e.app.execute_contract(
        a(who),
        e.c.clone(),
        &ExecuteMsg::SubmitWitness { event_id: 1, photo_sha256: sha.into(), geocell: geocell.into(), bearing_deg: bearing, pitch_deg: 0 },
        &funds,
    )
}
fn err(r: AnyResult<AppResponse>) -> ContractError {
    r.unwrap_err().downcast::<ContractError>().expect("ContractError")
}
fn score(e: &Env) -> ScoreResponse {
    e.app.wrap().query_wasm_smart(e.c.clone(), &QueryMsg::Score { event_id: 1 }).unwrap()
}
fn bal(e: &Env, who: &str) -> u128 {
    e.app.wrap().query_balance(who, DENOM).unwrap().amount.u128()
}

#[test]
fn normal_witness_is_counted() {
    let mut e = setup(0, vec![]);
    e.table.borrow_mut().insert("wit1".into(), did("2611270190602", "KYC_LEVEL_ONE"));
    create(&mut e, 1000, 0);
    let r = submit(&mut e, "wit1", 90, "wsqqm3", 0).unwrap();
    assert!(!r.events.iter().any(|ev| ev.attributes.iter().any(|x| x.key == "test_only")));
    let s = score(&e);
    assert_eq!(s.real.witnesses, 1);
    assert_eq!(s.real.headcount_points, 15);
    // points = 10 + 5 (kyc one) + 0 (10 days old) = 15 -> quality 15*2/3 = 10
    assert_eq!(s.real.quality_points, 10);
    assert_eq!(s.real.total, 25);
    #[cfg(feature = "test-only-witness")]
    assert_eq!(s.test_only.total, 0);
    let w: WitnessesResponse = e.app.wrap().query_wasm_smart(e.c.clone(), &QueryMsg::Witnesses { event_id: 1 }).unwrap();
    assert_eq!(w.commits[0].issued_ymd_inferred.as_deref(), Some("261127"));
    assert_eq!(w.commits[0].seniority_days_inferred, Some(10));
}

#[test]
fn no_did_and_inactive_and_low_level_rejected() {
    let mut e = setup(0, vec![]);
    create(&mut e, 1000, 0);
    assert!(matches!(err(submit(&mut e, "wit1", 0, "wsqq", 0)), ContractError::NoMeId { .. }));
    let mut d = did("2611270190602", "KYC_LEVEL_ONE");
    d.status = "DID_STATUS_INACTIVE";
    e.table.borrow_mut().insert("wit1".into(), d);
    assert!(matches!(err(submit(&mut e, "wit1", 0, "wsqq", 0)), ContractError::NotEligible { .. }));
    e.table.borrow_mut().insert("wit2".into(), did("2611270190603", "KYC_LEVEL_NONE"));
    assert!(matches!(err(submit(&mut e, "wit2", 0, "wsqq", 0)), ContractError::NotEligible { kyc_level: 0, .. }));
    assert_eq!(score(&e).combined.total, 0); // act 1: no valid witness = 0
}

#[test]
fn reissued_did_with_other_address_is_rejected() {
    let mut e = setup(0, vec![]);
    create(&mut e, 1000, 0);
    let mut d = did("2611270190602", "KYC_LEVEL_ONE");
    d.reported = Some("someone_else");
    e.table.borrow_mut().insert("wit1".into(), d);
    assert!(matches!(err(submit(&mut e, "wit1", 0, "wsqq", 0)), ContractError::DidAddressMismatch { .. }));
    assert_eq!(score(&e).combined.witnesses, 0);
}

#[test]
fn same_did_counts_once_per_event() {
    let mut e = setup(0, vec![]);
    create(&mut e, 1000, 0);
    e.table.borrow_mut().insert("wit1".into(), did("2611270190602", "KYC_LEVEL_ONE"));
    submit(&mut e, "wit1", 0, "wsqq", 0).unwrap();
    assert!(matches!(err(submit(&mut e, "wit1", 180, "wsqq", 0)), ContractError::DuplicateDid { .. }));
    // a second address reporting the same DID number is also refused
    e.table.borrow_mut().insert("wit2".into(), did("2611270190602", "KYC_LEVEL_ONE"));
    assert!(matches!(err(submit(&mut e, "wit2", 180, "wsqq", 0)), ContractError::DuplicateDid { .. }));
    assert_eq!(score(&e).combined.witnesses, 1);
}

#[cfg(feature = "test-only-witness")]
#[test]
fn test_only_cap_and_separation() {
    // more than 3 slots refused at instantiate
    let table: Table = Rc::new(RefCell::new(HashMap::new()));
    let mut app = AppBuilder::default().with_stargate(MockDid(table)).build(|_, _, _| {});
    let id = app.store_code(Box::new(ContractWrapper::new(execute, instantiate, query)));
    let subs = |n: usize| (0..n).map(|i| TestOnlySubject { witness: format!("tst{i}"), did_address: format!("pub{i}") }).collect::<Vec<_>>();
    let r = app.instantiate_contract(id, a("owner"), &InstantiateMsg { denom: DENOM.into(), min_kyc_level: 1, deposit: Uint128::zero(), refund_grace_seconds: None, test_only_subjects: subs(4) }, &[], "x", None);
    assert!(matches!(r.unwrap_err().downcast::<ContractError>().unwrap(), ContractError::TestOnly { .. }));
    // 3 is fine, and the config carries the notice
    let mut e = setup(0, vec![("tst1", "pub1"), ("tst2", "pub2"), ("tst3", "pub3")]);
    let cfg: ConfigResponse = e.app.wrap().query_wasm_smart(e.c.clone(), &QueryMsg::Config {}).unwrap();
    assert!(cfg.test_only_notice.starts_with("TEST ONLY"));
    create(&mut e, 1000, 0);
    // the shop owner is real; t1..t3 use borrowed DIDs (checked at pub1..3, bound to those addresses)
    e.table.borrow_mut().insert("wit1".into(), did("2611270190602", "KYC_LEVEL_TWO"));
    e.table.borrow_mut().insert("pub1".into(), did("2605105872869", "KYC_LEVEL_TWO"));
    e.table.borrow_mut().insert("pub2".into(), did("2605105872870", "KYC_LEVEL_ONE"));
    e.table.borrow_mut().insert("pub3".into(), did("2601020000001", "KYC_LEVEL_ONE"));
    e.table.borrow_mut().insert("tst4".into(), did("2611270190609", "KYC_LEVEL_ONE")); // not a slot: treated as real
    let r = submit(&mut e, "tst1", 0, "wsqq", 0).unwrap();
    assert!(r.events.iter().any(|ev| ev.attributes.iter().any(|x| x.key == "test_only" && x.value.starts_with("TEST ONLY"))));
    submit(&mut e, "tst2", 100, "wsqq", 0).unwrap();
    submit(&mut e, "tst3", 200, "wsqq", 0).unwrap();
    submit(&mut e, "wit1", 300, "wsqq", 0).unwrap();
    let s = score(&e);
    assert_eq!(s.real.witnesses, 1);
    assert_eq!(s.test_only.witnesses, 3);
    assert_eq!(s.combined.witnesses, 4);
    assert!(s.test_only_notice.starts_with("TEST ONLY"));
    // t1 cannot use its slot twice
    assert!(matches!(err(submit(&mut e, "tst1", 10, "wsqq", 0)), ContractError::DuplicateDid { .. }));
    // a borrowed DID whose record points to another address is still refused
    let mut e2 = setup(0, vec![("tst1", "pub1")]);
    create(&mut e2, 0, 0);
    let mut d = did("2605105872869", "KYC_LEVEL_TWO");
    d.reported = Some("new_owner");
    e2.table.borrow_mut().insert("pub1".into(), d);
    assert!(matches!(err(submit(&mut e2, "tst1", 0, "wsqq", 0)), ContractError::DidAddressMismatch { .. }));
}

#[test]
fn score_three_acts() {
    // act 2: three teammates, DIDs numbered on the same day, same bearing, level ONE
    let mut e = setup(0, vec![]);
    create(&mut e, 1000, 50);
    for (w, n) in [("wit1", "2611270190601"), ("wit2", "2611270190602"), ("wit3", "2611270190603")] {
        e.table.borrow_mut().insert(w.into(), did(n, "KYC_LEVEL_ONE"));
        submit(&mut e, w, 90, "wsqq", 0).unwrap();
    }
    let s = score(&e).real;
    assert_eq!(s.witnesses, 3);
    assert_eq!(s.effective_witnesses, 1);
    // headcount 15 + quality (15*2/3=10) + bearing 0 + region 0 + timing 5
    assert_eq!(s.total, 30);
    assert!(s.reasons.iter().any(|r| r.contains("same date")));
    // not sellable (min_score 50)
    close(&mut e);
    let r = e.app.execute_contract(a("buyer"), e.c.clone(), &ExecuteMsg::BuyLicense { event_id: 1 }, &coins(1000, DENOM));
    assert_eq!(err(r), ContractError::ScoreTooLow { score: 30, min: 50 });

    // act 3: five unrelated witnesses, different dates / levels / sectors / regions
    let mut e = setup(0, vec![]);
    create(&mut e, 1000, 50);
    let data = [
        ("wit1", "2501010000001", "KYC_LEVEL_TWO", 10, "me_earth"),   // ~705 days
        ("wit2", "2603150000002", "KYC_LEVEL_TWO", 100, "me_earth"),  // ~267 days
        ("wit3", "2606200000003", "KYC_LEVEL_ONE", 200, "ng_lagos"),  // ~170 days
        ("wit4", "2609010000004", "KYC_LEVEL_TWO", 300, "me_earth"),  // ~97 days
        ("wit5", "2611010000005", "KYC_LEVEL_ONE", 45, "me_earth"),   // ~36 days
    ];
    for (w, n, k, b, r) in data {
        let mut d = did(n, k);
        d.region = r;
        e.table.borrow_mut().insert(w.into(), d);
        submit(&mut e, w, b, "wsqq", 0).unwrap();
    }
    let s = score(&e).real;
    // points: w1 30, w2 26, w3 18, w4 23, w5 18 -> sum 115 / 5 = 23 -> *2/3 = 15
    assert_eq!(s.effective_witnesses, 5);
    assert_eq!(s.headcount_points, 60);
    assert_eq!(s.quality_points, 15);
    assert_eq!(s.bearing_points, 10);
    assert_eq!(s.region_points, 5);
    assert_eq!(s.timing_points, 5);
    assert_eq!(s.total, 95);
}

#[test]
fn bad_date_format_gets_no_seniority_bonus() {
    let mut e = setup(0, vec![]);
    create(&mut e, 0, 0);
    e.table.borrow_mut().insert("wit1".into(), did("2613990000001", "KYC_LEVEL_ONE")); // month 13
    submit(&mut e, "wit1", 0, "wsqq", 0).unwrap();
    let w: WitnessesResponse = e.app.wrap().query_wasm_smart(e.c.clone(), &QueryMsg::Witnesses { event_id: 1 }).unwrap();
    assert_eq!(w.commits[0].issued_ymd_inferred, None);
    assert_eq!(w.commits[0].seniority_days_inferred, None);
    assert_eq!(w.commits[0].points, 15);
}

#[cfg(feature = "test-only-witness")]
#[test]
fn payment_split_by_points_with_test_only_flag() {
    let mut e = setup(0, vec![("tst1", "pub1")]);
    create(&mut e, 1000, 0);
    e.table.borrow_mut().insert("wit1".into(), did("2501010000001", "KYC_LEVEL_TWO")); // 30 pts
    e.table.borrow_mut().insert("pub1".into(), did("2611010000005", "KYC_LEVEL_ONE")); // 15 + 3 = 18? 36 days -> 3 => 18
    submit(&mut e, "wit1", 0, "wsqq", 0).unwrap();
    submit(&mut e, "tst1", 180, "wsqq", 0).unwrap();
    close(&mut e);
    let (b_w1, b_t1, b_cr, b_buyer) = (bal(&e, "wit1"), bal(&e, "tst1"), bal(&e, "creator"), bal(&e, "buyer"));
    // wrong amount is refused
    let r = e.app.execute_contract(a("buyer"), e.c.clone(), &ExecuteMsg::BuyLicense { event_id: 1 }, &coins(999, DENOM));
    assert!(matches!(err(r), ContractError::WrongPayment { .. }));
    let r = e.app.execute_contract(a("buyer"), e.c.clone(), &ExecuteMsg::BuyLicense { event_id: 1 }, &coins(1000, DENOM)).unwrap();
    assert!(r.events.iter().any(|ev| ev.attributes.iter().any(|x| x.key == "test_only")));
    // 1000 * 30/48 = 625, 1000 * 18/48 = 375
    assert_eq!(bal(&e, "wit1") - b_w1, 625);
    assert_eq!(bal(&e, "tst1") - b_t1, 375);
    assert_eq!(bal(&e, "creator") - b_cr, 0);
    assert_eq!(b_buyer - bal(&e, "buyer"), 1000);
    let l: LicenseResponse = e.app.wrap().query_wasm_smart(e.c.clone(), &QueryMsg::License { event_id: 1, buyer: "buyer".into() }).unwrap();
    assert_eq!(l.test_only_included, Some(true));
    // only once per buyer
    let r = e.app.execute_contract(a("buyer"), e.c.clone(), &ExecuteMsg::BuyLicense { event_id: 1 }, &coins(1000, DENOM));
    assert!(matches!(err(r), ContractError::AlreadyLicensed { .. }));
    // contract holds nothing afterwards
    assert_eq!(e.app.wrap().query_balance(e.c.to_string(), DENOM).unwrap().amount.u128(), 0);
}

#[test]
fn dust_goes_to_creator_and_empty_event_cannot_be_licensed() {
    let mut e0 = setup(0, vec![]);
    create(&mut e0, 100, 0);
    close(&mut e0);
    let r = e0.app.execute_contract(a("buyer"), e0.c.clone(), &ExecuteMsg::BuyLicense { event_id: 1 }, &coins(100, DENOM));
    assert!(matches!(err(r), ContractError::Invalid { .. }));
    let mut e = setup(0, vec![]);
    create(&mut e, 100, 0);
    e.table.borrow_mut().insert("wit1".into(), did("2501010000001", "KYC_LEVEL_TWO")); // 30
    e.table.borrow_mut().insert("wit2".into(), did("2611010000005", "KYC_LEVEL_ONE")); // 18
    e.table.borrow_mut().insert("wit3".into(), did("2611270190602", "KYC_LEVEL_ONE")); // 15
    for w in ["wit1", "wit2", "wit3"] {
        submit(&mut e, w, 0, "wsqq", 0).unwrap();
    }
    close(&mut e);
    let cr = bal(&e, "creator");
    e.app.execute_contract(a("buyer"), e.c.clone(), &ExecuteMsg::BuyLicense { event_id: 1 }, &coins(100, DENOM)).unwrap();
    // 100*30/63=47, 100*18/63=28, 100*15/63=23 -> 98, dust 2
    assert_eq!(bal(&e, "creator") - cr, 2);
}

#[test]
fn deposit_forfeit_on_violation_and_refund_for_valid() {
    let mut e = setup(500, vec![]);
    create(&mut e, 1000, 0);
    e.table.borrow_mut().insert("wit1".into(), did("2501010000001", "KYC_LEVEL_TWO"));
    e.table.borrow_mut().insert("wit2".into(), did("2611010000005", "KYC_LEVEL_ONE"));
    // wrong deposit
    assert!(matches!(err(submit(&mut e, "wit1", 0, "wsqq", 0)), ContractError::WrongDeposit { .. }));
    // geocell outside the event: forfeited, not scored
    submit(&mut e, "wit2", 0, "u4pr", 500).unwrap();
    let s = score(&e);
    assert_eq!(s.combined.witnesses, 0);
    let w: WitnessesResponse = e.app.wrap().query_wasm_smart(e.c.clone(), &QueryMsg::Witnesses { event_id: 1 }).unwrap();
    assert_eq!(w.commits[0].status, CommitStatus::Forfeited);
    assert_eq!(w.commits[0].violation.as_deref(), Some("geocell_outside_event"));
    // valid witness
    submit(&mut e, "wit1", 0, "wsqq", 500).unwrap();
    // deposit claim only after the window
    let r = e.app.execute_contract(a("wit1"), e.c.clone(), &ExecuteMsg::ClaimDeposit { event_id: 1 }, &[]);
    assert!(matches!(err(r), ContractError::WindowNotEnded {}));
    e.app.update_block(|b| b.time = Timestamp::from_seconds(NOW + 7200));
    // payment 1000 + forfeited 500 goes to the single valid witness
    let b = bal(&e, "wit1");
    e.app.execute_contract(a("buyer"), e.c.clone(), &ExecuteMsg::BuyLicense { event_id: 1 }, &coins(1000, DENOM)).unwrap();
    assert_eq!(bal(&e, "wit1") - b, 1500);
    let b = bal(&e, "wit1");
    e.app.execute_contract(a("wit1"), e.c.clone(), &ExecuteMsg::ClaimDeposit { event_id: 1 }, &[]).unwrap();
    assert_eq!(bal(&e, "wit1") - b, 500);
    let r = e.app.execute_contract(a("wit1"), e.c.clone(), &ExecuteMsg::ClaimDeposit { event_id: 1 }, &[]);
    assert!(matches!(err(r), ContractError::NothingToClaim {}));
    // forfeited witness cannot claim
    let r = e.app.execute_contract(a("wit2"), e.c.clone(), &ExecuteMsg::ClaimDeposit { event_id: 1 }, &[]);
    assert!(matches!(err(r), ContractError::NothingToClaim {}));
    assert_eq!(e.app.wrap().query_balance(e.c.to_string(), DENOM).unwrap().amount.u128(), 0);
}

#[test]
fn outside_window_is_violation() {
    let mut e = setup(0, vec![]);
    create(&mut e, 0, 0);
    e.table.borrow_mut().insert("wit1".into(), did("2501010000001", "KYC_LEVEL_TWO"));
    e.app.update_block(|b| b.time = Timestamp::from_seconds(NOW + 7200));
    assert!(matches!(err(submit(&mut e, "wit1", 0, "wsqq", 0)), ContractError::Violation { .. }));
}

#[test]
fn input_validation() {
    let mut e = setup(0, vec![]);
    create(&mut e, 0, 0);
    e.table.borrow_mut().insert("wit1".into(), did("2501010000001", "KYC_LEVEL_TWO"));
    let bad = |e: &mut Env, sha: &str, b: u16| {
        e.app.execute_contract(a("wit1"), e.c.clone(), &ExecuteMsg::SubmitWitness { event_id: 1, photo_sha256: sha.into(), geocell: "wsqq".into(), bearing_deg: b, pitch_deg: 0 }, &[])
    };
    assert!(matches!(err(bad(&mut e, "ABC", 0)), ContractError::Invalid { .. }));
    assert!(matches!(err(bad(&mut e, SHA, 360)), ContractError::Invalid { .. }));
}

// ======================================================================================================
// Adversarial tests. Each one records honestly whether the contract stops the attack and what score results.
// ======================================================================================================

fn did_r(d: &'static str, kyc: &'static str, region: &'static str) -> Did {
    Did { did: d, reported: None, status: "DID_STATUS_ACTIVE", kyc, region }
}

/// (a) three allies in three regions, three bearings, three different crops of ONE old photo.
/// NOT BLOCKED: different crops hash differently and the DIDs look unrelated. Score 82 (same as honest witnesses).
#[test]
fn adv_a_three_allies_crops_of_one_old_photo_are_not_blocked() {
    let mut e = setup(0, vec![]);
    create(&mut e, 1000, 50);
    e.table.borrow_mut().insert("wit1".into(), did_r("2501010000001", "KYC_LEVEL_TWO", "ng_lagos"));
    e.table.borrow_mut().insert("wit2".into(), did_r("2603150000002", "KYC_LEVEL_TWO", "pk_lahore"));
    e.table.borrow_mut().insert("wit3".into(), did_r("2609010000004", "KYC_LEVEL_TWO", "me_earth"));
    let crop = |c: char| c.to_string().repeat(64);
    submit_sha(&mut e, "wit1", 10, "wsqqa1", 0, &crop('1')).unwrap();
    submit_sha(&mut e, "wit2", 130, "wsqqa2", 0, &crop('2')).unwrap();
    submit_sha(&mut e, "wit3", 250, "wsqqa3", 0, &crop('3')).unwrap();
    let s = score(&e).real;
    assert_eq!(s.effective_witnesses, 3);
    assert_eq!(s.total, 82, "collusion with distinct DIDs, regions and bearings scores like honest witnesses");
    // the new rule only stops the byte-identical file
    let mut e2 = setup(0, vec![]);
    create(&mut e2, 1000, 0);
    e2.table.borrow_mut().insert("wit1".into(), did_r("2501010000001", "KYC_LEVEL_TWO", "ng_lagos"));
    e2.table.borrow_mut().insert("wit2".into(), did_r("2603150000002", "KYC_LEVEL_TWO", "pk_lahore"));
    submit_sha(&mut e2, "wit1", 10, "wsqqa1", 0, &crop('1')).unwrap();
    assert!(matches!(err(submit_sha(&mut e2, "wit2", 130, "wsqqa2", 0, &crop('1'))), ContractError::DuplicatePhoto { .. }));
}

/// (b1) the payer is a witness -> blocked.
#[cfg(feature = "test-only-witness")]
#[test]
fn adv_b1_buyer_who_is_a_witness_is_rejected() {
    let mut e = setup(0, vec![("tst1", "pub1")]);
    create(&mut e, 1000, 0);
    e.table.borrow_mut().insert("wit1".into(), did("2501010000001", "KYC_LEVEL_TWO"));
    e.table.borrow_mut().insert("pub1".into(), did("2603150000002", "KYC_LEVEL_TWO"));
    submit(&mut e, "wit1", 0, "wsqq", 0).unwrap();
    submit(&mut e, "tst1", 120, "wsqq", 0).unwrap();
    close(&mut e);
    for who in ["wit1", "tst1", "pub1"] {
        let r = e.app.execute_contract(a(who), e.c.clone(), &ExecuteMsg::BuyLicense { event_id: 1 }, &coins(1000, DENOM));
        assert!(matches!(err(r), ContractError::BuyerIsWitness { .. }), "{who}");
    }
}

/// (b2) the payer farms witnesses with other accounts and buys from a fresh address. NOT BLOCKED:
/// the contract cannot know the accounts share an owner. Everything the payer pays comes back to the farm.
#[test]
fn adv_b2_payer_with_own_witness_farm_gets_money_back_not_blocked() {
    let mut e = setup(0, vec![]);
    create(&mut e, 1000, 50);
    for (w, d, k, b) in [("wit1", "2501010000001", "KYC_LEVEL_TWO", 10), ("wit2", "2603150000002", "KYC_LEVEL_TWO", 130), ("wit3", "2609010000004", "KYC_LEVEL_ONE", 250)] {
        e.table.borrow_mut().insert(w.into(), did(d, k));
        submit(&mut e, w, b, "wsqq", 0).unwrap();
    }
    close(&mut e);
    let farm_before: u128 = ["wit1", "wit2", "wit3"].iter().map(|w| bal(&e, w)).sum();
    let buyer_before = bal(&e, "buyer");
    e.app.execute_contract(a("buyer"), e.c.clone(), &ExecuteMsg::BuyLicense { event_id: 1 }, &coins(1000, DENOM)).unwrap();
    let farm_after: u128 = ["wit1", "wit2", "wit3"].iter().map(|w| bal(&e, w)).sum();
    assert_eq!(buyer_before - bal(&e, "buyer"), 1000);
    // all of it (minus integer-division dust that goes to the creator) flows back to the farm owner
    assert!(farm_after - farm_before >= 998 && farm_after - farm_before <= 1000);
    assert!(score(&e).combined.total >= 50, "and the self-made event is sellable");
}

/// (c1) a sub-account of an ME ID: the sub-account address has no Did record -> rejected.
#[test]
fn adv_c1_sub_account_without_did_is_rejected() {
    let mut e = setup(0, vec![]);
    create(&mut e, 1000, 0);
    e.table.borrow_mut().insert("wit1".into(), did("2501010000001", "KYC_LEVEL_TWO")); // main account
    submit(&mut e, "wit1", 0, "wsqq", 0).unwrap();
    assert!(matches!(err(submit(&mut e, "sub_wit1", 90, "wsqq", 0)), ContractError::NoMeId { .. }));
    assert_eq!(score(&e).combined.witnesses, 1);
}

/// (c2) if the chain answered a sub-account query with the main account's record, the address check refuses it.
#[test]
fn adv_c2_sub_account_returning_main_record_is_rejected() {
    let mut e = setup(0, vec![]);
    create(&mut e, 1000, 0);
    let mut d = did("2501010000001", "KYC_LEVEL_TWO");
    d.reported = Some("wit1");
    e.table.borrow_mut().insert("sub_wit1".into(), d);
    assert!(matches!(err(submit(&mut e, "sub_wit1", 90, "wsqq", 0)), ContractError::DidAddressMismatch { .. }));
}

/// (d) time window boundaries are inclusive on both ends, one second outside is a violation.
#[test]
fn adv_d_time_window_boundaries() {
    // window is [NOW-100, NOW+3600]
    let at = |t: u64| {
        let mut e = setup(0, vec![]);
        create(&mut e, 0, 0);
        e.table.borrow_mut().insert("wit1".into(), did("2501010000001", "KYC_LEVEL_TWO"));
        e.app.update_block(|b| b.time = Timestamp::from_seconds(t));
        submit(&mut e, "wit1", 0, "wsqq", 0)
    };
    assert!(at(NOW - 100).is_ok(), "start is inclusive");
    assert!(at(NOW + 3600).is_ok(), "end is inclusive");
    assert!(matches!(err(at(NOW - 101)), ContractError::Violation { .. }));
    assert!(matches!(err(at(NOW + 3601)), ContractError::Violation { .. }));
}

/// same photo twice by two different DIDs is rejected (new rule), and a forfeited commit still burns the hash.
#[test]
fn adv_duplicate_photo_across_dids() {
    let mut e = setup(0, vec![]);
    create(&mut e, 0, 0);
    e.table.borrow_mut().insert("wit1".into(), did("2501010000001", "KYC_LEVEL_TWO"));
    e.table.borrow_mut().insert("wit2".into(), did("2603150000002", "KYC_LEVEL_TWO"));
    submit_sha(&mut e, "wit1", 0, "wsqq", 0, SHA).unwrap();
    assert!(matches!(err(submit_sha(&mut e, "wit2", 90, "wsqq", 0, SHA)), ContractError::DuplicatePhoto { .. }));
}

// ======================================================================================================
// Default (production) build: no borrowed-DID slots exist at all.
// ======================================================================================================

/// What an old demo deployment script would send. Must be rejected at deserialization, not silently ignored.
#[cfg(not(feature = "test-only-witness"))]
#[derive(serde::Serialize)]
struct LegacyInstantiate {
    denom: String,
    min_kyc_level: u8,
    deposit: Uint128,
    test_only_subjects: Vec<(String, String)>,
}

#[cfg(not(feature = "test-only-witness"))]
#[test]
fn prod_build_rejects_test_only_subjects() {
    let table: Table = Rc::new(RefCell::new(HashMap::new()));
    let mut app = AppBuilder::default().with_stargate(MockDid(table)).build(|_, _, _| {});
    let id = app.store_code(Box::new(ContractWrapper::new(execute, instantiate, query)));
    let legacy = LegacyInstantiate {
        denom: DENOM.into(),
        min_kyc_level: 1,
        deposit: Uint128::zero(),
        test_only_subjects: vec![("tst1".into(), "pub1".into())],
    };
    let r = app.instantiate_contract(id, a("owner"), &legacy, &[], "x", None);
    let msg = format!("{:#}", r.unwrap_err());
    assert!(msg.contains("unknown field") && msg.contains("test_only_subjects"), "got: {msg}");
}

/// In the default build the query responses carry no TEST ONLY fields, and a witness whose address has no ME ID is
/// rejected even when a "slot" would have existed in the demo build.
#[cfg(not(feature = "test-only-witness"))]
#[test]
fn prod_build_has_no_test_only_surface() {
    let mut e = setup(0, vec![]);
    create(&mut e, 1000, 0);
    e.table.borrow_mut().insert("pub1".into(), did("2603150000002", "KYC_LEVEL_TWO")); // a public DID someone else owns
    // "tst1" would borrow pub1 in the demo build; here it is just an address without an ME ID
    assert!(matches!(err(submit(&mut e, "tst1", 0, "wsqq", 0)), ContractError::NoMeId { .. }));
    let cfg: serde_json_value::Value = e.app.wrap().query_wasm_smart(e.c.clone(), &QueryMsg::Config {}).unwrap();
    let sc: serde_json_value::Value = e.app.wrap().query_wasm_smart(e.c.clone(), &QueryMsg::Score { event_id: 1 }).unwrap();
    for v in [&cfg, &sc] {
        let t = v.to_string();
        assert!(!t.contains("test_only") && !t.contains("TEST ONLY"), "{t}");
    }
    // a real witness still works
    e.table.borrow_mut().insert("wit1".into(), did("2501010000001", "KYC_LEVEL_TWO"));
    submit(&mut e, "wit1", 0, "wsqq", 0).unwrap();
    assert_eq!(score(&e).combined.witnesses, 1);
}

#[cfg(not(feature = "test-only-witness"))]
mod serde_json_value {
    /// minimal untyped JSON holder: cosmwasm_std::Binary -> String so that we can grep for field names
    pub struct Value(String);
    impl Value {
        pub fn to_string(&self) -> String {
            self.0.clone()
        }
    }
    impl<'de> serde::Deserialize<'de> for Value {
        fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            // collect the whole struct as its field names + values via a map visitor of ignored values is overkill;
            // use serde's content capture through serde_json-wasm-free path: Debug of IgnoredAny is useless,
            // so deserialize into a generic tree.
            let t = Tree::deserialize(d)?;
            Ok(Value(t.0))
        }
    }
    struct Tree(String);
    impl<'de> serde::Deserialize<'de> for Tree {
        fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            struct V;
            impl<'de> serde::de::Visitor<'de> for V {
                type Value = Tree;
                fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                    f.write_str("any json")
                }
                fn visit_map<A: serde::de::MapAccess<'de>>(self, mut m: A) -> Result<Tree, A::Error> {
                    let mut out = String::from("{");
                    while let Some(k) = m.next_key::<String>()? {
                        let v: Tree = m.next_value()?;
                        out.push_str(&format!("\"{k}\":{},", v.0));
                    }
                    out.push('}');
                    Ok(Tree(out))
                }
                fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut s: A) -> Result<Tree, A::Error> {
                    let mut out = String::from("[");
                    while let Some(v) = s.next_element::<Tree>()? {
                        out.push_str(&format!("{},", v.0));
                    }
                    out.push(']');
                    Ok(Tree(out))
                }
                fn visit_str<E>(self, v: &str) -> Result<Tree, E> {
                    Ok(Tree(format!("\"{v}\"")))
                }
                fn visit_u64<E>(self, v: u64) -> Result<Tree, E> {
                    Ok(Tree(v.to_string()))
                }
                fn visit_i64<E>(self, v: i64) -> Result<Tree, E> {
                    Ok(Tree(v.to_string()))
                }
                fn visit_bool<E>(self, v: bool) -> Result<Tree, E> {
                    Ok(Tree(v.to_string()))
                }
                fn visit_none<E>(self) -> Result<Tree, E> {
                    Ok(Tree("null".into()))
                }
                fn visit_unit<E>(self) -> Result<Tree, E> {
                    Ok(Tree("null".into()))
                }
            }
            d.deserialize_any(V)
        }
    }
}

#[cfg(not(feature = "test-only-witness"))]
#[test]
fn prod_b1_buyer_who_is_a_witness_is_rejected() {
    let mut e = setup(0, vec![]);
    create(&mut e, 1000, 0);
    e.table.borrow_mut().insert("wit1".into(), did("2501010000001", "KYC_LEVEL_TWO"));
    submit(&mut e, "wit1", 0, "wsqq", 0).unwrap();
    close(&mut e);
    let r = e.app.execute_contract(a("wit1"), e.c.clone(), &ExecuteMsg::BuyLicense { event_id: 1 }, &coins(1000, DENOM));
    assert!(matches!(err(r), ContractError::BuyerIsWitness { .. }));
}

// ---- N15 security review: funds that no code path can pay out ----

/// claim_deposit and instantiate kept attached funds without recording them anywhere: locked for good.
#[test]
fn sec_claim_deposit_and_instantiate_refuse_funds() {
    let mut e = setup(500, vec![]);
    create(&mut e, 1000, 0);
    e.table.borrow_mut().insert("wit1".into(), did("2501010000001", "KYC_LEVEL_TWO"));
    submit(&mut e, "wit1", 0, "wsqq", 500).unwrap();
    e.app.update_block(|b| b.time = Timestamp::from_seconds(NOW + 7200));
    let r = e.app.execute_contract(a("wit1"), e.c.clone(), &ExecuteMsg::ClaimDeposit { event_id: 1 }, &coins(7, DENOM));
    assert!(matches!(err(r), ContractError::Invalid { .. }));
    e.app.execute_contract(a("wit1"), e.c.clone(), &ExecuteMsg::ClaimDeposit { event_id: 1 }, &[]).unwrap();
    assert_eq!(e.app.wrap().query_balance(e.c.to_string(), DENOM).unwrap().amount.u128(), 0);

    let id = e.app.store_code(Box::new(ContractWrapper::new(execute, instantiate, query)));
    let msg = InstantiateMsg {
        denom: DENOM.into(),
        min_kyc_level: 1,
        deposit: Uint128::zero(),
        refund_grace_seconds: None,
        #[cfg(feature = "test-only-witness")]
        test_only_subjects: vec![],
    };
    let r = e.app.instantiate_contract(id, a("owner"), &msg, &coins(9, DENOM), "wq2", None);
    assert!(matches!(r.unwrap_err().downcast::<ContractError>().expect("ContractError"), ContractError::Invalid { .. }));
}

// ---- N15 follow-up Q3: a license can be bought only after the event window has ended ----

#[test]
fn q3_license_only_after_window_ends() {
    let mut e = setup(0, vec![]);
    create(&mut e, 1000, 0); // window_end = NOW + 3600
    e.table.borrow_mut().insert("wit1".into(), did("2501010000001", "KYC_LEVEL_TWO"));
    submit(&mut e, "wit1", 0, "wsqq", 0).unwrap();
    for t in [NOW, NOW + 3600] {
        e.app.update_block(|b| b.time = Timestamp::from_seconds(t));
        let r = e.app.execute_contract(a("buyer"), e.c.clone(), &ExecuteMsg::BuyLicense { event_id: 1 }, &coins(1000, DENOM));
        assert!(r.is_err(), "license bought at t={t} while the window was still open");
        assert_eq!(err(r), ContractError::LicenseWindowOpen { window_end: NOW + 3600 });
    }
    e.app.update_block(|b| b.time = Timestamp::from_seconds(NOW + 3601));
    e.app.execute_contract(a("buyer"), e.c.clone(), &ExecuteMsg::BuyLicense { event_id: 1 }, &coins(1000, DENOM)).unwrap();
}

// ---- N15 follow-up Q2: forfeited deposits must not stay locked ----

const GRACE_DEFAULT: u64 = 86_400;

fn forfeit_setup(grace: Option<u64>) -> Env {
    let mut e = setup_with(500, vec![], grace);
    create(&mut e, 1000, 100); // min_score 100: one witness can never sell
    e.table.borrow_mut().insert("wit1".into(), did("2501010000001", "KYC_LEVEL_TWO"));
    e.table.borrow_mut().insert("wit2".into(), did("2611010000005", "KYC_LEVEL_ONE"));
    submit(&mut e, "wit1", 0, "wsqq", 500).unwrap(); // valid
    submit(&mut e, "wit2", 0, "u4pr", 500).unwrap(); // geocell outside: forfeited
    e
}
fn claim_forfeit(e: &mut Env, who: &str) -> AnyResult<AppResponse> {
    e.app.execute_contract(a(who), e.c.clone(), &ExecuteMsg::ClaimForfeit { event_id: 1 }, &[])
}
fn contract_bal(e: &Env) -> u128 {
    e.app.wrap().query_balance(e.c.to_string(), DENOM).unwrap().amount.u128()
}

/// No license sold: after window_end + grace (default 24h) the valid witness has its deposit back and the
/// forfeited deposit goes to the event creator. Nothing stays in the contract.
#[test]
fn q2_unsold_event_forfeits_go_to_creator_after_grace() {
    let mut e = forfeit_setup(None);
    let c: ConfigResponse = e.app.wrap().query_wasm_smart(e.c.clone(), &QueryMsg::Config {}).unwrap();
    assert_eq!(c.refund_grace_seconds, GRACE_DEFAULT);
    assert_eq!(contract_bal(&e), 1000);
    let end = NOW + 3600;
    // valid witness: deposit back right after the window (unchanged rule)
    e.app.update_block(|b| b.time = Timestamp::from_seconds(end + 1));
    let w = bal(&e, "wit1");
    e.app.execute_contract(a("wit1"), e.c.clone(), &ExecuteMsg::ClaimDeposit { event_id: 1 }, &[]).unwrap();
    assert_eq!(bal(&e, "wit1") - w, 500);
    // forfeit: not before the grace period is over (boundary end + grace is still inside)
    e.app.update_block(|b| b.time = Timestamp::from_seconds(end + GRACE_DEFAULT));
    assert_eq!(err(claim_forfeit(&mut e, "creator")), ContractError::GraceNotOver { claimable_after: end + GRACE_DEFAULT });
    e.app.update_block(|b| b.time = Timestamp::from_seconds(end + GRACE_DEFAULT + 1));
    // only the creator; the forfeited witness gets nothing
    assert_eq!(err(claim_forfeit(&mut e, "wit2")), ContractError::Unauthorized {});
    assert!(matches!(err(e.app.execute_contract(a("wit2"), e.c.clone(), &ExecuteMsg::ClaimDeposit { event_id: 1 }, &[])), ContractError::NothingToClaim {}));
    let cr = bal(&e, "creator");
    claim_forfeit(&mut e, "creator").unwrap();
    assert_eq!(bal(&e, "creator") - cr, 500);
    assert_eq!(contract_bal(&e), 0);
    assert_eq!(err(claim_forfeit(&mut e, "creator")), ContractError::NothingToClaim {});
    let ev: EventResponse = e.app.wrap().query_wasm_smart(e.c.clone(), &QueryMsg::Event { event_id: 1 }).unwrap();
    assert!(ev.event.pool_forfeit.is_zero());
}

/// The grace period is set at instantiate; at most 30 days.
#[test]
fn q2_grace_is_configurable_and_bounded() {
    let mut e = forfeit_setup(Some(60));
    e.app.update_block(|b| b.time = Timestamp::from_seconds(NOW + 3600 + 60));
    assert!(matches!(err(claim_forfeit(&mut e, "creator")), ContractError::GraceNotOver { .. }));
    e.app.update_block(|b| b.time = Timestamp::from_seconds(NOW + 3600 + 61));
    claim_forfeit(&mut e, "creator").unwrap();

    let id = e.app.store_code(Box::new(ContractWrapper::new(execute, instantiate, query)));
    let msg = InstantiateMsg {
        denom: DENOM.into(),
        min_kyc_level: 1,
        deposit: Uint128::zero(),
        refund_grace_seconds: Some(30 * 86_400 + 1),
        #[cfg(feature = "test-only-witness")]
        test_only_subjects: vec![],
    };
    let r = e.app.instantiate_contract(id, a("owner"), &msg, &[], "wq3", None);
    assert!(matches!(r.unwrap_err().downcast::<ContractError>().expect("ContractError"), ContractError::Invalid { .. }));
}

/// Sold before the grace ended: the forfeit was paid to the valid witnesses with the license, as before.
#[test]
fn q2_sold_event_forfeit_is_split_not_sent_to_creator() {
    let mut e = setup_with(500, vec![], None);
    create(&mut e, 1000, 0);
    e.table.borrow_mut().insert("wit1".into(), did("2501010000001", "KYC_LEVEL_TWO"));
    e.table.borrow_mut().insert("wit2".into(), did("2611010000005", "KYC_LEVEL_ONE"));
    submit(&mut e, "wit1", 0, "wsqq", 500).unwrap();
    submit(&mut e, "wit2", 0, "u4pr", 500).unwrap();
    close(&mut e);
    let w = bal(&e, "wit1");
    e.app.execute_contract(a("buyer"), e.c.clone(), &ExecuteMsg::BuyLicense { event_id: 1 }, &coins(1000, DENOM)).unwrap();
    assert_eq!(bal(&e, "wit1") - w, 1500);
    e.app.update_block(|b| b.time = Timestamp::from_seconds(NOW + 3600 + GRACE_DEFAULT + 1));
    assert_eq!(err(claim_forfeit(&mut e, "creator")), ContractError::NothingToClaim {});
    e.app.execute_contract(a("wit1"), e.c.clone(), &ExecuteMsg::ClaimDeposit { event_id: 1 }, &[]).unwrap();
    assert_eq!(contract_bal(&e), 0);
}
