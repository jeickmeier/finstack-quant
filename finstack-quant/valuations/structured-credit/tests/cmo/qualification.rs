//! Record 18 (Items #8 & #24) Agency CMO / PAC Qualification Benchmarks.
//!
//! Every numerical reference below is computed offline in 60-digit Python
//! Decimal from the contractual waterfall equations (ADR 0039):
//! - PAC catch-up via planned ending balances (Rec 18 Check #1)
//! - Explicit validation error on missing PAC schedule dates (Rec 18 item 4)
//! - Seasoned 18-month FNMA REMIC prospectus benchmark (PAC + Support + Accrual
//!   Z + IO) across lower collar (100 PSA), upper collar (300 PSA), and a
//!   varying-speed 300% -> 0% PSA prepayment vector
//! - Static Z-spread `oas_quote_compounding` override (`SEMI_ANNUAL` vs
//!   `Continuous`) over the curve's native day count (Rec 18 item 5)

use finstack_quant_cashflows::builder::PrepaymentModelSpec;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DateExt, DayCount, adjust, calendar_by_id_strict,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_fixed_income::mbs_passthrough::{
    AgencyMbsPassthrough, AgencyProgram, MbsPaymentRule, PoolType,
};
use finstack_quant_valuations_structured_credit::cmo::waterfall::execute_waterfall_with_principal_breakdown;
use finstack_quant_valuations_structured_credit::cmo::{
    AgencyCmo, CmoTranche, CmoTrancheType, CmoWaterfall, PacCollar, PacPayment, PacSchedule,
};
use time::macros::date;

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("valid USD money")
}

fn flat_curve(base: Date, rate: f64) -> MarketContext {
    let curve = DiscountCurve::from_zero_rates(
        "USD-OIS",
        base,
        &[(0.0, rate), (1.0, rate), (5.0, rate), (30.0, rate)],
        Compounding::Continuous,
        DayCount::Act365F,
        InterpStyle::MonotoneConvex,
        ExtrapolationPolicy::Extend,
    )
    .expect("discount curve");
    MarketContext::new().insert(curve).expect("market")
}

/// Record 18 Independent Check #1 — PAC planned ending-balance catch-up:
/// Opening PAC = 60, planned ending balances 50 (month 1) and 40 (month 2).
/// Collateral principal is 6 in month 1 (shortfall of 4) and 17 in month 2.
/// Month 1: PAC receives 6 (ending 54), Support receives 0.
/// Month 2: PAC receives 14 (catches up to planned ending 40), Support gets 3.
#[test]
fn pac_catch_up_uses_planned_ending_balance_and_sends_excess_to_support() {
    let d1 = date!(2024 - 02 - 25);
    let d2 = date!(2024 - 03 - 25);
    let pac_schedule = PacSchedule {
        payments: vec![
            PacPayment {
                date: d1,
                planned_ending_balance: 50.0,
            },
            PacPayment {
                date: d2,
                planned_ending_balance: 40.0,
            },
        ],
        collar: PacCollar::standard(),
    };
    let mut waterfall = CmoWaterfall::new(vec![
        CmoTranche {
            id: "PAC".into(),
            tranche_type: CmoTrancheType::Pac,
            original_face: usd(60.0),
            current_face: usd(60.0),
            coupon: 0.05,
            priority: 1,
            pac_schedule: Some(pac_schedule),
        },
        CmoTranche {
            id: "SUP".into(),
            tranche_type: CmoTrancheType::Support,
            original_face: usd(40.0),
            current_face: usd(40.0),
            coupon: 0.05,
            priority: 2,
            pac_schedule: None,
        },
    ]);

    let m1 = execute_waterfall_with_principal_breakdown(
        &mut waterfall,
        6.0,
        0.0,
        1.0,
        0.94,
        1.0 / 12.0,
        d1,
    )
    .expect("month 1");
    let pac1 = m1
        .allocations
        .iter()
        .find(|a| a.tranche_id == "PAC")
        .expect("PAC");
    let sup1 = m1
        .allocations
        .iter()
        .find(|a| a.tranche_id == "SUP")
        .expect("SUP");
    assert!((pac1.principal - 6.0).abs() < 1e-12);
    assert!((pac1.ending_balance - 54.0).abs() < 1e-12);
    assert!(sup1.principal.abs() < 1e-12);

    let m2 = execute_waterfall_with_principal_breakdown(
        &mut waterfall,
        17.0,
        0.0,
        1.0,
        0.77 / 0.94,
        1.0 / 12.0,
        d2,
    )
    .expect("month 2");
    let pac2 = m2
        .allocations
        .iter()
        .find(|a| a.tranche_id == "PAC")
        .expect("PAC");
    let sup2 = m2
        .allocations
        .iter()
        .find(|a| a.tranche_id == "SUP")
        .expect("SUP");
    assert!((pac2.principal - 14.0).abs() < 1e-12);
    assert!((pac2.ending_balance - 40.0).abs() < 1e-12);
    assert!((sup2.principal - 3.0).abs() < 1e-12);
    assert!((sup2.ending_balance - 37.0).abs() < 1e-12);
}

/// Record 18 item 4: missing PAC target date must fail loudly rather than
/// silently substituting zero target principal.
#[test]
fn pac_missing_schedule_date_returns_validation_error() {
    let pac_schedule = PacSchedule {
        payments: vec![PacPayment {
            date: date!(2024 - 02 - 25),
            planned_ending_balance: 50.0,
        }],
        collar: PacCollar::standard(),
    };
    let mut waterfall = CmoWaterfall::new(vec![
        CmoTranche {
            id: "PAC".into(),
            tranche_type: CmoTrancheType::Pac,
            original_face: usd(60.0),
            current_face: usd(60.0),
            coupon: 0.05,
            priority: 1,
            pac_schedule: Some(pac_schedule),
        },
        CmoTranche {
            id: "SUP".into(),
            tranche_type: CmoTrancheType::Support,
            original_face: usd(40.0),
            current_face: usd(40.0),
            coupon: 0.05,
            priority: 2,
            pac_schedule: None,
        },
    ]);

    let err = execute_waterfall_with_principal_breakdown(
        &mut waterfall,
        10.0,
        0.0,
        1.0,
        0.9,
        1.0 / 12.0,
        date!(2024 - 03 - 25),
    )
    .expect_err("missing PAC payment date must error");
    assert!(
        matches!(err, finstack_quant_core::Error::Validation(_)),
        "expected validation error, got {err:?}"
    );
}

fn build_fnma_remic(
    prepayment_spec: PrepaymentModelSpec,
    reference_tranche_id: &str,
) -> (AgencyCmo, PacSchedule) {
    let issue_date = date!(2024 - 01 - 01);
    let maturity = date!(2027 - 01 - 01);
    let wam: u32 = 36;
    let wala: u32 = 18;
    let cal = calendar_by_id_strict("usny").expect("USNY calendar");
    let pay_dates: Vec<Date> = (0..wam)
        .map(|k| {
            let unadj = date!(2024 - 02 - 01)
                .add_months(i32::try_from(k).expect("month"))
                .expect("month")
                + time::Duration::days(24);
            adjust(unadj, BusinessDayConvention::Following, cal).expect("adjusted pay date")
        })
        .collect();
    let pac_schedule = PacSchedule::generate(
        100_000_000.0,
        60_000_000.0,
        &pay_dates,
        0.06,
        wala,
        PacCollar::new(1.0, 3.0),
    )
    .expect("valid PAC schedule");

    let collateral = AgencyMbsPassthrough::builder()
        .id(InstrumentId::new("FNMA-SEASONED-18M"))
        .pool_id("FNMA-QUAL-001".into())
        .agency(AgencyProgram::Fnma)
        .pool_type(PoolType::Generic)
        .original_face(usd(100_000_000.0))
        .current_face(usd(100_000_000.0))
        .wac(0.06)
        .coupon(0.055)
        .servicing_fee_bp(25.0)
        .guarantee_fee_bp(25.0)
        .wam_months(wam)
        .issue_date(issue_date)
        .issue_loan_age_months(wala)
        .maturity(maturity)
        .day_count(DayCount::Thirty360)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .payment_rule(MbsPaymentRule::for_agency(AgencyProgram::Fnma, "usny").expect("FNMA rule"))
        .prepayment_spec(prepayment_spec)
        .build()
        .expect("seasoned FNMA collateral");

    let waterfall = CmoWaterfall::new(vec![
        CmoTranche {
            id: "PAC".into(),
            tranche_type: CmoTrancheType::Pac,
            original_face: usd(60_000_000.0),
            current_face: usd(60_000_000.0),
            coupon: 0.05,
            priority: 1,
            pac_schedule: Some(pac_schedule.clone()),
        },
        CmoTranche {
            id: "IO".into(),
            tranche_type: CmoTrancheType::InterestOnly,
            original_face: usd(100_000_000.0),
            current_face: usd(100_000_000.0),
            coupon: 0.0025,
            priority: 1,
            pac_schedule: None,
        },
        CmoTranche {
            id: "SUP".into(),
            tranche_type: CmoTrancheType::Support,
            original_face: usd(30_000_000.0),
            current_face: usd(30_000_000.0),
            coupon: 0.055,
            priority: 2,
            pac_schedule: None,
        },
        CmoTranche {
            id: "Z".into(),
            tranche_type: CmoTrancheType::Accrual,
            original_face: usd(10_000_000.0),
            current_face: usd(10_000_000.0),
            coupon: 0.055,
            priority: 3,
            pac_schedule: None,
        },
    ]);

    let cmo = AgencyCmo::builder()
        .id(InstrumentId::new(format!(
            "FNR-QUAL-{reference_tranche_id}"
        )))
        .deal_name("FNR 2024-QUAL".into())
        .agency(AgencyProgram::Fnma)
        .issue_date(issue_date)
        .waterfall(waterfall)
        .reference_tranche_id(reference_tranche_id.to_string())
        .collateral(Box::new(collateral))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .build()
        .expect("FNMA REMIC CMO");

    (cmo, pac_schedule)
}

/// Items #8 & #24: External-style seasoned FNMA REMIC prospectus benchmark
/// (PAC 60M / Support 30M / Accrual Z 10M / IO 100M) across collar endpoints
/// (100 PSA & 300 PSA) and a varying-speed 300% -> 0% PSA vector.
///
/// Offline 60-digit Python Decimal reference values (flat 4.5% Act/365F curve,
/// USNY Following payment dates):
/// - 100 PSA: PAC PV=60,077,772.322770 (WAL 0.9766650486), SUP PV=30,523,114.689727,
///   Z PV=10,141,515.599155, IO PV=358,710.708997
/// - 300 PSA: PAC PV=60,077,772.322770 (identical on collar!), SUP PV=30,391,053.980995,
///   Z PV=10,166,223.657169, IO PV=323,728.874082
/// - Varying 300%->0% PSA: PAC PV=60,085,873.789879 (WAL 1.0074409005),
///   SUP PV=30,432,503.091186, Z PV=10,164,911.303274, IO PV=340,142.879696
#[test]
fn fnma_remic_pac_support_z_io_seasoned_and_varying_speed_qualification() {
    let as_of = date!(2024 - 01 - 01);
    let market = flat_curve(as_of, 0.045);

    // Varying-speed CPR vector: 300% PSA for collateral ages 19..=30 (months 1..=12),
    // then 0% PSA thereafter. Note PrepaymentModelSpec::vector indexes by loan age
    // (1-based: wala=18 -> ages 19..=54), so populate ages 1..=54 explicitly.
    let mut varying_cprs = Vec::with_capacity(60);
    for age in 1..=60_u32 {
        if age <= 30 {
            let cpr = (0.06 * f64::from(age) / 30.0 * 3.0).min(0.18);
            varying_cprs.push(cpr);
        } else {
            varying_cprs.push(0.0);
        }
    }
    let varying_spec = PrepaymentModelSpec::vector(varying_cprs).expect("valid varying vector");

    let scenarios = [
        (
            "100 PSA",
            PrepaymentModelSpec::psa(1.0).expect("100 PSA"),
            [
                ("PAC", 60_077_772.322_770),
                ("SUP", 30_523_114.689_727),
                ("Z", 10_141_515.599_155),
                ("IO", 358_710.708_997),
            ],
        ),
        (
            "300 PSA",
            PrepaymentModelSpec::psa(3.0).expect("300 PSA"),
            [
                ("PAC", 60_077_772.322_770),
                ("SUP", 30_391_053.980_995),
                ("Z", 10_166_223.657_169),
                ("IO", 323_728.874_082),
            ],
        ),
        (
            "Varying 300->0 PSA",
            varying_spec,
            [
                ("PAC", 60_085_873.789_879),
                ("SUP", 30_432_503.091_186),
                ("Z", 10_164_911.303_274),
                ("IO", 340_142.879_696),
            ],
        ),
    ];

    for (label, spec, expected_tranches) in scenarios {
        for (tranche_id, expected_pv) in expected_tranches {
            let (cmo, _) = build_fnma_remic(spec.clone(), tranche_id);
            let pv = cmo
                .value(&market, as_of)
                .unwrap_or_else(|e| panic!("{label}/{tranche_id} failed: {e:?}"))
                .amount();
            assert!(
                (pv - expected_pv).abs() < 1e-3,
                "{label}/{tranche_id} PV: got {pv}, expected {expected_pv}"
            );
        }
    }
}

/// Record 18 item 5: CMO static Z-spread honors `oas_quote_compounding`
/// (`Compounding::SEMI_ANNUAL` default vs `Compounding::Continuous` override).
#[test]
fn cmo_zspread_honors_oas_quote_compounding_override() {
    let as_of = date!(2024 - 01 - 01);
    let market = flat_curve(as_of, 0.045);

    let (mut cmo_semi, _) =
        build_fnma_remic(PrepaymentModelSpec::psa(1.0).expect("100 PSA"), "PAC");
    cmo_semi
        .instrument_pricing_overrides
        .market_quotes
        .quoted_clean_price_pct = Some(100.0);

    let res_semi = cmo_semi
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ZSpread],
            PricingOptions::default(),
        )
        .expect("default semiannual Z-spread");
    let z_semi = res_semi.get_measures()[&MetricId::ZSpread];

    let mut cmo_cont = cmo_semi;
    cmo_cont
        .instrument_pricing_overrides
        .model_config
        .oas_quote_compounding = Some(Compounding::Continuous);
    let res_cont = cmo_cont
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ZSpread],
            PricingOptions::default(),
        )
        .expect("continuous Z-spread override");
    let z_cont = res_cont.get_measures()[&MetricId::ZSpread];

    // Offline 60-digit Python Decimal references at par (accrued = 0 on 2024-01-01):
    assert!(
        (z_semi - 0.001_390_291_329_571_0).abs() < 1e-8,
        "semiannual Z-spread: {z_semi}"
    );
    assert!(
        (z_cont - 0.001_358_897_312_497_0).abs() < 1e-8,
        "continuous Z-spread: {z_cont}"
    );
}
