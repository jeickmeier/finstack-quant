//! Available-funds cap with net-WAC carryover: the coupon the cap withholds
//! accrues and is repaid from excess interest ahead of equity. The
//! 2026-09-17 audit found no carryover mechanism at all.

use finstack_quant_cashflows::builder::RateSpec;
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::results::structured_credit::TrancheSeniority;
use finstack_quant_valuations_structured_credit::structured_credit::{
    AfcSpec, AssetPool, DealType, PoolAsset, SimulationRun, StructuredCredit, Tranche,
    TrancheStructure, WaterfallRules,
};
use time::Month;

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_calendar_date(y, Month::try_from(m).expect("month"), day).expect("date")
}

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("money")
}

fn close() -> Date {
    d(2024, 1, 1)
}

fn maturity() -> Date {
    d(2029, 1, 1)
}

fn market() -> MarketContext {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(close())
        .knots(vec![(0.0, 1.0), (5.0, 0.90)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
}

/// Pool of 1M at 5% (30/360 bullet); SR 800k fixed at 6% capped at the
/// 5% collateral WAC; EQ 200k. The pool's 4,166.67 of monthly interest
/// covers the capped coupon and leaves excess for the carryover.
fn deal(carryover: bool) -> StructuredCredit {
    let mut pool = AssetPool::new("POOL", DealType::Abs, Currency::USD);
    pool.assets.push(PoolAsset::fixed_rate_bond(
        "A1",
        usd(1_000_000.0),
        0.05,
        maturity(),
        DayCount::Thirty360,
    ));
    let tranches = TrancheStructure::new(vec![
        Tranche::new(
            "SR",
            0.0,
            80.0,
            TrancheSeniority::Senior,
            usd(800_000.0),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(6, 2),
            },
            maturity(),
        )
        .expect("SR"),
        Tranche::new(
            "EQ",
            80.0,
            100.0,
            TrancheSeniority::Equity,
            usd(200_000.0),
            RateSpec::Fixed {
                rate: rust_decimal::Decimal::new(0, 1),
            },
            maturity(),
        )
        .expect("EQ"),
    ])
    .expect("structure");
    let mut sc = StructuredCredit::new_standard(
        finstack_quant_valuations_structured_credit::structured_credit::DealType::Abs,
        finstack_quant_valuations_structured_credit::structured_credit::StandardDealParams {
            id: "ABS-AFC".into(),
            pool,
            tranches,
            closing_date: close(),
            maturity: maturity(),
            discount_curve_id: "USD-OIS".into(),
            calendar_id: None,
        },
    )
    .expect("valid structured-credit dates")
    .with_calendar_id("nyse");
    sc.credit_model.prepayment_spec = PrepaymentModelSpec::constant_cpr(0.0).expect("valid model");
    sc.credit_model.default_spec = DefaultModelSpec::constant_cdr(0.0).expect("valid model");
    sc.credit_model.recovery_spec = RecoveryModelSpec::constant(0.40, 0).expect("valid model");
    sc.waterfall_rules = Some(WaterfallRules {
        afc: Some(AfcSpec {
            capped_tranches: vec!["SR".to_string()],
            net_wac_fee_bp: None,
            carryover,
        }),
        ..Default::default()
    });
    sc
}

fn simulate(deal: &StructuredCredit) -> SimulationRun {
    deal.run_simulation(&market(), close()).expect("simulation")
}

/// The 1% the cap withholds in period one (on the note's own accrual)
/// is repaid in period two from the excess interest ahead of equity, so the
/// senior receives its capped coupon plus the prior carryover and equity the
/// remainder; without the carryover the senior only ever sees the capped
/// coupon.
#[test]
fn withheld_interest_accrues_as_a_carryover_and_is_repaid_from_excess_before_equity() {
    let with = simulate(&deal(true));
    let without = simulate(&deal(false));
    // Independent ACT/360 schedule for Jan–Mar 2024 (31, 29 and 31 days).
    // A 5% cap leaves 1% to repay from the next 30/360 pool coupon.
    // The USD cent bound allows fractional-cent accruals.
    let rows = [
        (d(2024, 2, 1), 3_444.444_444, 722.222_222, 3_444.444_444),
        (d(2024, 3, 1), 3_911.111_111, 255.555_556, 3_222.222_222),
        (d(2024, 4, 1), 4_088.888_889, 77.777_778, 3_444.444_444),
    ];
    for (i, (payment, sr, eq, capped)) in rows.into_iter().enumerate() {
        for (run, id, expected) in [
            (&with, "SR", sr),
            (&with, "EQ", eq),
            (&without, "SR", capped),
        ] {
            let (date, amount) = run.tranches[id].interest_flows[i];
            assert_eq!(date, payment);
            assert!(
                (amount.amount() - expected).abs() < 0.01,
                "{id} at {date}: {amount:?}"
            );
        }
    }
    // Five years span 1,827 days. December 2028's withheld coupon has
    // no later period in which to be repaid.
    assert!((with.tranches["SR"].total_interest.amount() - 242_911.111_111).abs() < 0.01);
    assert!((without.tranches["SR"].total_interest.amount() - 203_000.0).abs() < 0.01);
    assert_eq!(with.tranches["SR"].total_deferred.amount(), 0.0);
}

/// On Feb 2024 the pool pays 4,166.67 (30/360 at 5%). Senior 800k at 6%
/// uncapped ACT/360 owes 4,133.33 (IC = 1.008), while capped at the 5% WAC it
/// owes 3,444.44 (IC = 1.2097). A 1.10 IC trigger with `TrapExcessSpread` must
/// match the AFC-capped waterfall diagnostic and leave equity untrapped.
#[test]
fn ic_trigger_matches_afc_capped_waterfall_diagnostics() {
    use finstack_quant_valuations_structured_credit::structured_credit::{
        CoverageTestSpec, CoverageTrigger, TriggerConsequence,
    };

    let mut sc_diag = deal(false);
    let mut wf = sc_diag.create_waterfall().expect("base waterfall");
    let mut ic_spec = CoverageTestSpec::ic("SR", 1.10);
    ic_spec.id = "sr_ic_diag".to_string();
    wf.insert_coverage_test(ic_spec);
    sc_diag.waterfall = Some(wf);

    let diag_run = sc_diag
        .run_simulation(&market(), close())
        .expect("diagnostic simulation");
    let diag = diag_run.diagnostics.periods[0]
        .coverage_tests
        .iter()
        .find(|t| t.test_id == "sr_ic_diag")
        .expect("IC diagnostic");
    assert!(diag.passing, "AFC-capped waterfall IC diagnostic must pass");
    assert!(
        (diag.ratio.expect("finite ratio") - 1.209_677_419_354_838_7).abs() < 1e-4,
        "unexpected IC ratio: {:?}",
        diag.ratio
    );

    let mut sc_trigger = deal(false);
    sc_trigger.tranches.tranches[0].ic_trigger = Some(CoverageTrigger::new(
        1.10,
        TriggerConsequence::TrapExcessSpread,
    ));
    let trigger_run = sc_trigger
        .run_simulation(&market(), close())
        .expect("trigger simulation");
    // If triggers::advance had used the uncapped coupon (1.008 < 1.10), it
    // would have trapped excess spread and left equity with zero cash.
    assert!(
        (trigger_run.tranches["EQ"].interest_flows[0].1.amount() - 722.222_222).abs() < 0.01,
        "AFC-capped IC trigger must not trap excess spread; EQ got {:?}",
        trigger_run.tranches["EQ"].interest_flows[0].1
    );
}
