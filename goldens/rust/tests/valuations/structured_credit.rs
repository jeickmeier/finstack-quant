//! Independent Decimal reference goldens for structured credit (ADR 0039/0014):
//! - Semiannual Z-spread on ACT/365F curve (Decision #17 Option A)
//! - CLO opening-balance coupon entitlement after WriteDown (Decision #15 Option A)
//! - ABS charge-off (fixed original par) & CMBS DSCR (Records 06/07)

use finstack_quant_cashflows::builder::{
    DefaultModelSpec, PrepaymentModelSpec, RateSpec, RecoveryModelSpec,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_goldens::data_path;
use finstack_quant_valuations::instruments::fixed_income::cmo::{
    AgencyCmo, CmoTranche, CmoTrancheType, CmoWaterfall, PacCollar, PacPayment, PacSchedule,
};
use finstack_quant_valuations::instruments::fixed_income::mbs_passthrough::{
    AgencyMbsPassthrough, AgencyProgram, PoolType,
};
use finstack_quant_valuations::instruments::fixed_income::structured_credit::{
    AssetPool, AssetType, DealType, DelinquencyModel, LossAllocationPolicy, LossRecognition,
    PoolAsset, StandardDealParams, StructuredCredit, Tranche, TrancheStructure,
    calculate_tranche_z_spread,
};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use serde::Deserialize;
use time::macros::date;

#[derive(Deserialize)]
struct Refs {
    cmo_pac_support_3m_deal: CmoPacDealRef,
    cmo_semiannual_zspread_act365f: ZSpreadRef,
    clo_writedown_opening_entitlement: CloEntitlementRef,
    abs_cmbs_metrics: AbsCmbsRef,
}

#[derive(Deserialize)]
struct PacTargetRef {
    date: Date,
    principal: f64,
}

#[derive(Deserialize)]
struct CmoTrancheFlowRef {
    interest: f64,
    principal: f64,
}

#[derive(Deserialize)]
struct CmoPacDealRef {
    as_of: Date,
    flat_rate: f64,
    pac_targets: Vec<PacTargetRef>,
    pac_pv: f64,
    support_pv: f64,
    pac_flows: Vec<CmoTrancheFlowRef>,
    support_flows: Vec<CmoTrancheFlowRef>,
}

#[derive(Deserialize)]
struct FlowRef {
    date: Date,
    amount: f64,
    df: f64,
}

#[derive(Deserialize)]
struct ZSpreadRef {
    as_of: Date,
    flows: Vec<FlowRef>,
    par_pv: f64,
    spread_at_par_pv: f64,
    target_95pct_pv: f64,
    spread_at_95pct_pv: f64,
}

#[derive(Deserialize)]
struct CloEntitlementRef {
    coupon_a: f64,
    coupon_b_opening_balance: f64,
}

#[derive(Deserialize)]
struct AbsRef {
    original_balance: f64,
    current_balance: f64,
    cumulative_defaults: f64,
    delinquent_balance: f64,
    charge_off_pct: f64,
    delinquency_pct: f64,
}

#[derive(Deserialize)]
struct CmbsRef {
    loan_balance: f64,
    coupon: f64,
    noi: f64,
    dscr: f64,
}

#[derive(Deserialize)]
struct AbsCmbsRef {
    abs: AbsRef,
    cmbs: CmbsRef,
}

fn load_refs() -> Refs {
    let json =
        std::fs::read_to_string(data_path("valuations/structured_credit_refs.json")).expect("file");
    serde_json::from_str(&json).expect("valid fixture")
}

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("money")
}

#[test]
fn semiannual_zspread_matches_independent_act365f_reference() {
    let refs = load_refs().cmo_semiannual_zspread_act365f;
    let knots: Vec<(f64, f64)> = std::iter::once((0.0, 1.0))
        .chain(refs.flows.iter().map(|f| {
            let t = (f.date - refs.as_of).whole_days() as f64 / 365.0;
            (t, f.df)
        }))
        .collect();
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(refs.as_of)
        .knots(knots)
        .interp(InterpStyle::LogLinear)
        .day_count(DayCount::Act365F)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let flows: Vec<(Date, Money)> = refs.flows.iter().map(|f| (f.date, usd(f.amount))).collect();

    let zero_bp = calculate_tranche_z_spread(
        &flows,
        &curve,
        usd(refs.par_pv),
        refs.as_of,
        Compounding::SEMI_ANNUAL,
    )
    .expect("zero z-spread");
    assert!(
        (zero_bp - refs.spread_at_par_pv * 10_000.0).abs() < 1e-4,
        "par z-spread bp {zero_bp} vs {}",
        refs.spread_at_par_pv * 10_000.0
    );

    let low_bp = calculate_tranche_z_spread(
        &flows,
        &curve,
        usd(refs.target_95pct_pv),
        refs.as_of,
        Compounding::SEMI_ANNUAL,
    )
    .expect("95% z-spread");
    assert!(
        (low_bp - refs.spread_at_95pct_pv * 10_000.0).abs() < 1e-4,
        "95% z-spread bp {low_bp} vs {}",
        refs.spread_at_95pct_pv * 10_000.0
    );
}

#[test]
fn clo_writedown_accrues_coupon_on_opening_balance() {
    let refs = load_refs().clo_writedown_opening_entitlement;
    let close = date!(2024 - 01 - 01);
    let maturity = date!(2025 - 01 - 01);
    let mut pool = AssetPool::new("P", DealType::Clo, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "L1",
        usd(1_000_000.0),
        0.10,
        maturity,
        DayCount::Act360,
    ));
    let mk = |id: &str, a: f64, b: f64, sen: TrancheSeniority, bal: f64, rate: f64| {
        let mut t = Tranche::new(
            id,
            a,
            b,
            sen,
            usd(bal),
            RateSpec::Fixed {
                rate: finstack_quant_core::decimal::f64_to_decimal(rate).expect("rate"),
            },
            maturity,
        )
        .expect("tranche");
        t.day_count = DayCount::Act360;
        t
    };
    let mut deal = StructuredCredit::new_standard(
        DealType::Clo,
        StandardDealParams {
            id: "CLO-OPENING-COUPON".into(),
            pool,
            tranches: TrancheStructure::new(vec![
                mk("A", 0.0, 80.0, TrancheSeniority::Senior, 800_000.0, 0.05),
                mk(
                    "B",
                    80.0,
                    100.0,
                    TrancheSeniority::Mezzanine,
                    200_000.0,
                    0.08,
                ),
            ])
            .expect("tranches"),
            closing_date: close,
            maturity,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("weekends_only".into()),
        },
    )
    .expect("deal");
    deal.fees = None;
    deal.loss_allocation = Some(LossAllocationPolicy::WriteDown);
    deal.loss_recognition = Some(LossRecognition::AtDefault);
    deal.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.0).expect("cpr");
    deal.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.08).expect("cdr");
    deal.credit_model.recovery_spec = RecoveryModelSpec::constant(0.0, 0).expect("rec");

    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", close, 0.04, DayCount::Act365F).expect("curve"))
        .expect("market");
    let run = deal.run_simulation(&market, close).expect("sim");
    let a_first = run.tranches["A"].interest_flows[0].1.amount();
    let b_first = run.tranches["B"].interest_flows[0].1.amount();
    assert!(
        (a_first - refs.coupon_a).abs() < 1e-6,
        "A first coupon {a_first} vs {}",
        refs.coupon_a
    );
    // B took a writedown on period 1 yet coupon entitlement uses opening 200k.
    assert!(
        run.tranches["B"].writedown_flows[0].1.amount() > 10_000.0,
        "B must experience a writedown in period 1"
    );
    assert!(
        (b_first - refs.coupon_b_opening_balance).abs() < 1e-6,
        "B first coupon {b_first} vs opening-balance {}",
        refs.coupon_b_opening_balance
    );
}

#[test]
fn abs_charge_off_and_cmbs_dscr_match_independent_references() {
    let refs = load_refs().abs_cmbs_metrics;
    let as_of = date!(2025 - 01 - 01);
    let maturity = date!(2030 - 01 - 01);
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("curve"))
        .expect("market");

    // ABS: charge-off divides by fixed original_balance (1m), delinquency by current_balance (600k).
    let mut abs_pool = AssetPool::new("ABS-P", DealType::Abs, Currency::USD);
    abs_pool.original_balance = Some(usd(refs.abs.original_balance));
    abs_pool.cumulative_defaults = usd(refs.abs.cumulative_defaults);
    let asset = PoolAsset::fixed_rate_bond(
        "A1",
        usd(refs.abs.current_balance),
        0.06,
        maturity,
        DayCount::Thirty360,
    );
    abs_pool.assets.push(asset);
    let mut abs = StructuredCredit::new_standard(
        DealType::Abs,
        StandardDealParams {
            id: "ABS-REF".into(),
            pool: abs_pool,
            tranches: TrancheStructure::new(vec![
                Tranche::new(
                    "SR",
                    0.0,
                    100.0,
                    TrancheSeniority::Senior,
                    usd(refs.abs.current_balance),
                    RateSpec::Fixed {
                        rate: finstack_quant_core::decimal::f64_to_decimal(0.05).expect("rate"),
                    },
                    maturity,
                )
                .expect("tranche"),
            ])
            .expect("tranches"),
            closing_date: as_of,
            maturity,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("abs");
    abs.credit_model.delinquency = Some(DelinquencyModel::new(vec![0.5], vec![0.2]));
    abs.pool.assets[0].delinquency_buckets = Some(vec![usd(refs.abs.delinquent_balance)]);
    let abs_res = abs
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::AbsChargeOff, MetricId::AbsDelinquency],
            Default::default(),
        )
        .expect("abs metrics");
    assert!((abs_res.get_measures()["abs_charge_off"] - refs.abs.charge_off_pct).abs() < 1e-12);
    assert!((abs_res.get_measures()["abs_delinquency"] - refs.abs.delinquency_pct).abs() < 1e-12);

    // CMBS: IO loan balance 1m @ 6%, NOI 150k => DSCR 2.5.
    let mut cmbs_pool = AssetPool::new("CMBS-P", DealType::Cmbs, Currency::USD);
    let mut loan = PoolAsset::fixed_rate_bond(
        "L1",
        usd(refs.cmbs.loan_balance),
        refs.cmbs.coupon,
        maturity,
        DayCount::Thirty360,
    );
    loan.asset_type = AssetType::CommercialMortgage { ltv: None };
    loan.io_months = Some(60);
    loan.noi = Some(usd(refs.cmbs.noi));
    cmbs_pool.assets.push(loan);
    let cmbs = StructuredCredit::new_standard(
        DealType::Cmbs,
        StandardDealParams {
            id: "CMBS-REF".into(),
            pool: cmbs_pool,
            tranches: TrancheStructure::new(vec![
                Tranche::new(
                    "SR",
                    0.0,
                    100.0,
                    TrancheSeniority::Senior,
                    usd(refs.cmbs.loan_balance),
                    RateSpec::Fixed {
                        rate: finstack_quant_core::decimal::f64_to_decimal(0.05).expect("rate"),
                    },
                    maturity,
                )
                .expect("tranche"),
            ])
            .expect("tranches"),
            closing_date: as_of,
            maturity,
            discount_curve_id: "USD-OIS".into(),
            calendar_id: Some("nyse".into()),
        },
    )
    .expect("cmbs");
    let cmbs_res = cmbs
        .price_with_metrics(&market, as_of, &[MetricId::CmbsDscr], Default::default())
        .expect("cmbs metrics");
    assert!((cmbs_res.get_measures()["cmbs_dscr"] - refs.cmbs.dscr).abs() < 1e-12);
}

#[test]
fn agency_cmo_pac_support_deal_matches_independent_reference() {
    let refs = load_refs().cmo_pac_support_3m_deal;
    let as_of = refs.as_of;
    let market = MarketContext::new()
        .insert(
            DiscountCurve::flat("USD-OIS", as_of, refs.flat_rate, DayCount::Act365F)
                .expect("curve"),
        )
        .expect("market");
    let pool = AgencyMbsPassthrough::builder()
        .id(InstrumentId::new("FN-3M-POOL"))
        .pool_id("FN3M".into())
        .agency(AgencyProgram::Fnma)
        .pool_type(PoolType::Generic)
        .original_face(usd(100_000.0))
        .current_face(usd(100_000.0))
        .wac(0.045)
        .coupon(0.04)
        .servicing_fee_bp(25.0)
        .guarantee_fee_bp(25.0)
        .wam_months(3)
        .issue_date(as_of)
        .issue_loan_age_months(0)
        .maturity(date!(2024 - 04 - 01))
        .payment_rule(
            finstack_quant_valuations::instruments::fixed_income::mbs_passthrough::MbsPaymentRule::for_agency(
                AgencyProgram::Fnma,
                "usny",
            )
            .expect("fnma payment rule"),
        )
        .prepayment_spec(PrepaymentModelSpec::psa(0.0).expect("0% PSA"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .day_count(DayCount::Thirty360)
        .build()
        .expect("pool");
    let mut planned_remaining = 60_000.0;
    let schedule = PacSchedule {
        payments: refs
            .pac_targets
            .iter()
            .map(|t| {
                planned_remaining = (planned_remaining - t.principal).max(0.0);
                PacPayment {
                    date: t.date,
                    planned_ending_balance: planned_remaining,
                }
            })
            .collect(),
        collar: PacCollar::standard(),
    };
    let pac = CmoTranche {
        id: "PAC".to_string(),
        tranche_type: CmoTrancheType::Pac,
        original_face: usd(60_000.0),
        current_face: usd(60_000.0),
        coupon: 0.035,
        priority: 1,
        pac_schedule: Some(schedule),
    };
    let support = CmoTranche {
        id: "SUP".to_string(),
        tranche_type: CmoTrancheType::Support,
        original_face: usd(40_000.0),
        current_face: usd(40_000.0),
        coupon: 0.04,
        priority: 2,
        pac_schedule: None,
    };
    let make_cmo = |ref_id: &str| {
        AgencyCmo::builder()
            .id(InstrumentId::new(format!("FNR-PAC-{ref_id}")))
            .deal_name("FNR 2024-PAC".into())
            .agency(AgencyProgram::Fnma)
            .issue_date(as_of)
            .waterfall(CmoWaterfall::new(vec![pac.clone(), support.clone()]))
            .reference_tranche_id(ref_id.to_string())
            .collateral(Box::new(pool.clone()))
            .discount_curve_id(CurveId::new("USD-OIS"))
            .build()
            .expect("cmo")
    };

    let pac_cmo = make_cmo("PAC");
    let sup_cmo = make_cmo("SUP");
    let pac_pv = pac_cmo.value(&market, as_of).expect("pac pv").amount();
    let sup_pv = sup_cmo.value(&market, as_of).expect("sup pv").amount();
    assert!(
        (pac_pv - refs.pac_pv).abs() < 1e-6,
        "PAC PV {pac_pv} vs {}",
        refs.pac_pv
    );
    assert!(
        (sup_pv - refs.support_pv).abs() < 1e-6,
        "Support PV {sup_pv} vs {}",
        refs.support_pv
    );

    // Check individual total cashflows against independent Decimal principal+interest
    let pac_total_ref: f64 = refs
        .pac_flows
        .iter()
        .map(|f| f.interest + f.principal)
        .sum();
    let sup_total_ref: f64 = refs
        .support_flows
        .iter()
        .map(|f| f.interest + f.principal)
        .sum();
    let pac_zero_pv = pac_cmo
        .value(
            &MarketContext::new()
                .insert(DiscountCurve::flat("USD-OIS", as_of, 0.0, DayCount::Act365F).expect("c"))
                .expect("m"),
            as_of,
        )
        .expect("pac zero pv")
        .amount();
    let sup_zero_pv = sup_cmo
        .value(
            &MarketContext::new()
                .insert(DiscountCurve::flat("USD-OIS", as_of, 0.0, DayCount::Act365F).expect("c"))
                .expect("m"),
            as_of,
        )
        .expect("sup zero pv")
        .amount();
    assert!((pac_zero_pv - pac_total_ref).abs() < 1e-6);
    assert!((sup_zero_pv - sup_total_ref).abs() < 1e-6);
}
