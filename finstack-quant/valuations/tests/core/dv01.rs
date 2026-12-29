//! Unified DV01 over a built-in swap.

use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::{MarketContext, MarketContextState};
use finstack_quant_core::market_data::term_structures::{
    DiscountCurve, ForwardCurve, NelsonSiegelModel, OvernightProjection, ParametricCurve,
};
use finstack_quant_valuations::instruments::rates::irs::InterestRateSwap;
use finstack_quant_valuations::instruments::{Instrument, RatesCurveKind};
use finstack_quant_valuations::metrics::MetricId;
use time::macros::date;

use finstack_quant_valuations::metrics::sensitivities::dv01::{
    Dv01CalculatorConfig, UnifiedDv01Calculator,
};

/// A shared discount and projection ID receives one shock per direction.
#[test]
fn collect_curves_never_duplicates_a_dual_role_curve_id() {
    // The OIS projection uses the discount evaluator for overnight compounding.
    let mut swap = InterestRateSwap::example().expect("valid example swap");
    swap.float_leg.compounding =
        finstack_quant_cashflows::builder::FloatingLegCompounding::CompoundedInArrears {
            lookback_days: 0,
        };
    swap.float_leg.forward_curve_id = swap.fixed_leg.discount_curve_id.clone();

    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(date!(2024 - 01 - 02))
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (10.0, 0.70)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("valid discount curve");
    let market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let calc = UnifiedDv01Calculator::new(Dv01CalculatorConfig::parallel_combined());
    let curves = calc
        .collect_curves(&swap, &market)
        .expect("dual-role curve must still resolve for DV01");

    assert_eq!(
        curves,
        [(swap.fixed_leg.discount_curve_id, RatesCurveKind::Discount)]
    );
}

#[test]
fn seasoned_discount_key_rate_is_anchored_at_valuation() {
    use finstack_quant_core::math::interp::InterpStyle;
    use finstack_quant_valuations::instruments::rates::deposit::Deposit;

    let base = date!(2024 - 01 - 03);
    let valuation = date!(2025 - 01 - 02);
    let payment = date!(2026 - 01 - 02);
    let mut deposit = Deposit::example().expect("deposit");
    deposit.maturity = payment;
    deposit.calendar_id = None;
    let curve = DiscountCurve::builder(deposit.discount_curve_id.clone())
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.98), (2.0, 0.93), (3.0, 0.87)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let market = MarketContext::new().insert(curve).expect("market");
    let conditioned = market.condition(valuation).expect("condition at valuation");
    // The ACT/360 deposit pays USD 109,125. At the valuation date,
    // the remaining one-year discount factor is 0.93 / 0.98. The 1y
    // node bears the entire symmetric one-basis-point change.
    for market in [&market, &conditioned] {
        let result = deposit
            .price_with_metrics(
                market,
                valuation,
                &[MetricId::BucketedDv01],
                Default::default(),
            )
            .expect("key-rate DV01");
        assert!((result.value.amount() - 103557.3979591837).abs() < 1e-7);
        assert!(
            (result.get_measures()["bucketed_dv01::USD-OIS::1y"] - (-10.3557398132)).abs() < 1e-7
        );
    }
}

// USD/bp references calculated offline by discounting twenty quarterly
// projections and ten USD 200,000 fixed coupons. The OIS growth factors
// telescope between adjusted dates. For term SOFR the index interval is
// three months from spot and the coupon accrues on unadjusted ACT/360.
// The continuous zero curves receive symmetric 1 bp parallel or triangular
// shocks. DV01 shifts both roles together, PV01 shifts each physical curve.
struct SwapRisk {
    totals: [f64; 3],
    curves: &'static [(&'static str, f64, [f64; 11])],
}

fn check_registered_swap_risk(
    swap: &InterestRateSwap,
    market: &MarketContext,
    as_of: Date,
    expected: SwapRisk,
) {
    let metrics = [MetricId::Dv01, MetricId::Pv01, MetricId::BucketedDv01];
    let result = swap
        .price_with_metrics(market, as_of, &metrics, Default::default())
        .expect("price all registered rate sensitivities");
    let mut keys: std::collections::BTreeSet<_> =
        result.get_measures().keys().map(|id| id.as_str()).collect();
    let mut check = |key: &str, expected: f64| {
        assert!(keys.remove(key), "missing {key}");
        let actual = result.get_measures()[key];
        assert!(
            (actual - expected).abs() < 1e-5,
            "{key}: {actual} vs {expected} USD/bp"
        );
    };
    let [dv01, pv01, bucketed] = expected.totals;
    check("dv01", dv01);
    check("pv01", pv01);
    check("bucketed_dv01", bucketed);
    const LABELS: [&str; 11] = [
        "3m", "6m", "1y", "2y", "3y", "5y", "7y", "10y", "15y", "20y", "30y",
    ];
    for &(id, parallel, buckets) in expected.curves {
        check(&format!("pv01::{id}"), parallel);
        for (label, value) in LABELS.into_iter().zip(buckets) {
            check(&format!("bucketed_dv01::{id}::{label}"), value);
        }
    }
    assert!(keys.is_empty(), "unexpected risk measures {keys:?}");
}

#[test]
fn irs_rate_risk_named_overnight_projection_uses_its_source() {
    let base = date!(2023 - 12 - 15);
    let as_of = date!(2023 - 12 - 20);
    let mut swap = InterestRateSwap::example().expect("swap");
    swap.float_leg.compounding =
        finstack_quant_cashflows::builder::FloatingLegCompounding::CompoundedInArrears {
            lookback_days: 0,
        };
    swap.float_leg.index_id = "USD-SOFR-OIS".into();
    swap.float_leg.forward_curve_id = "SOFR-PROJECTION".into();
    swap.float_leg.reset_lag_days = 0;
    swap.float_leg.fixing_calendar_id = Some("sofr".into());

    let source = swap.fixed_leg.discount_curve_id.clone();
    let discount =
        DiscountCurve::flat(source.as_str(), base, 0.035, DayCount::Act365F).expect("discount");
    let market = MarketContext::new().insert(discount).expect("market");
    let mut state = MarketContextState::try_from(&market).expect("snapshot");
    state.overnight_projections.insert(
        source.clone(),
        OvernightProjection {
            index_id: swap.float_leg.index_id.clone(),
            projection_curve_id: swap.float_leg.forward_curve_id.clone(),
        },
    );
    let market = MarketContext::try_from(state)
        .expect("restore named projection")
        .condition(as_of)
        .expect("condition linked curves");
    let forward_only = UnifiedDv01Calculator::new(Dv01CalculatorConfig::parallel_forward_only());
    assert_eq!(
        forward_only
            .collect_curves(&swap, &market)
            .expect("resolve forward role"),
        [(source, RatesCurveKind::Discount)]
    );
    check_registered_swap_risk(
        &swap,
        &market,
        as_of,
        SwapRisk {
            totals: [4683.38284191, 4683.38284191, 4683.38282674],
            curves: &[(
                "USD-OIS",
                4683.38284191,
                [
                    -35.57206744,
                    9.76870699,
                    33.52052669,
                    74.41135288,
                    177.00191012,
                    4335.68633752,
                    88.56605999,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                ],
            )],
        },
    );

    // With separate collateral the overnight source contributes only through projection.
    let collateral =
        DiscountCurve::flat("USD-COLLATERAL", as_of, 0.04, DayCount::Act365F).expect("collateral");
    swap.fixed_leg.discount_curve_id = collateral.id().clone();
    swap.float_leg.discount_curve_id = collateral.id().clone();
    let market = market
        .insert(collateral)
        .expect("separate collateral market");
    check_registered_swap_risk(
        &swap,
        &market,
        as_of,
        SwapRisk {
            totals: [4622.72273945, 4622.72255553, 4622.72255942],
            curves: &[
                (
                    "USD-COLLATERAL",
                    75.94288575,
                    [
                        -2.12393037,
                        2.24271240,
                        4.04349165,
                        8.94912095,
                        20.81300249,
                        41.07536406,
                        0.94312417,
                        0.0,
                        0.0,
                        0.0,
                        0.0,
                    ],
                ),
                (
                    "USD-OIS",
                    4546.77966978,
                    [
                        -33.09558664,
                        8.57266403,
                        33.42812991,
                        73.90810841,
                        174.93090149,
                        4203.61697222,
                        85.41848464,
                        0.0,
                        0.0,
                        0.0,
                        0.0,
                    ],
                ),
            ],
        },
    );
}

#[test]
fn irs_rate_risk_ns_and_nss_discount_curves_reprice_all_registered_metrics() {
    let as_of = date!(2023 - 12 - 20);
    let swap = InterestRateSwap::example().expect("swap");
    for (model, expected) in [
        (
            NelsonSiegelModel::ns(0.04, -0.012, 0.006, 2.0).expect("NS parameters"),
            SwapRisk {
                totals: [4567.64488538, 4567.64469843, 4567.64470354],
                curves: &[
                    (
                        "USD-OIS",
                        -42.20000092,
                        [
                            -2.74260273,
                            0.08242037,
                            -4.40908453,
                            -9.75621836,
                            -23.24148716,
                            -2.87044342,
                            0.73741565,
                            0.0,
                            0.0,
                            0.0,
                            0.0,
                        ],
                    ),
                    (
                        "USD-SOFR-3M",
                        4609.84469935,
                        [
                            -33.81429938,
                            7.16540292,
                            30.38892382,
                            82.88285262,
                            153.39805339,
                            4283.02865188,
                            86.79511846,
                            0.0,
                            0.0,
                            0.0,
                            0.0,
                        ],
                    ),
                ],
            },
        ),
        (
            NelsonSiegelModel::nss(0.04, -0.014, 0.006, 0.01, 2.0, 5.0).expect("NSS parameters"),
            SwapRisk {
                totals: [4554.87222875, 4554.87204290, 4554.87204799],
                curves: &[
                    (
                        "USD-OIS",
                        -42.12309040,
                        [
                            -2.74384532,
                            0.08230611,
                            -4.40993517,
                            -9.74616692,
                            -23.13601393,
                            -2.89974275,
                            0.73030833,
                            0.0,
                            0.0,
                            0.0,
                            0.0,
                        ],
                    ),
                    (
                        "USD-SOFR-3M",
                        4596.99513330,
                        [
                            -33.88303029,
                            7.14737315,
                            31.27606526,
                            86.75407579,
                            166.30731023,
                            4253.43476960,
                            85.95857391,
                            0.0,
                            0.0,
                            0.0,
                            0.0,
                        ],
                    ),
                ],
            },
        ),
    ] {
        let discount = ParametricCurve::builder(swap.fixed_leg.discount_curve_id.clone())
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .model(model)
            .build()
            .expect("analytic discount");
        let forward = ForwardCurve::flat(
            swap.float_leg.forward_curve_id.clone(),
            as_of,
            0.045,
            DayCount::Act365F,
        )
        .expect("independent projection");
        let market = MarketContext::new()
            .insert(discount)
            .expect("discount")
            .insert(forward)
            .expect("forward");
        check_registered_swap_risk(&swap, &market, as_of, expected);
    }
}

#[test]
fn missing_projection_fails_even_with_a_valid_discount_curve() {
    let mut swap = InterestRateSwap::example().expect("swap");
    swap.float_leg.forward_curve_id = "ABSENT-PROJECTION".into();
    let discount = DiscountCurve::flat(
        swap.fixed_leg.discount_curve_id.clone(),
        date!(2024 - 01 - 02),
        0.03,
        DayCount::Act365F,
    )
    .expect("discount");
    let market = MarketContext::new().insert(discount).expect("market");
    let calc = UnifiedDv01Calculator::new(Dv01CalculatorConfig::parallel_combined());
    let error = calc
        .collect_curves(&swap, &market)
        .expect_err("partial rate risk");
    assert!(error.to_string().contains("ABSENT-PROJECTION"), "{error}");
}
