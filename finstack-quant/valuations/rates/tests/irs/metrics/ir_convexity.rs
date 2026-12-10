//! IR convexity and cross-gamma metric tests.
//!
//! `MetricId::IrConvexity` (parallel d²PV/dr²) and `MetricId::IrCrossGamma`
//! (mixed discount/forward second derivative) are registered but were
//! previously unexercised. Both must compute to finite values, and — because a
//! payer swap's PV is the exact negative of the otherwise-identical receiver
//! swap's PV — both second-order sensitivities must flip sign and match in
//! magnitude between the two sides.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_rates::irs::InterestRateSwap;
use time::macros::date;

fn build_market(rate: f64, base_date: Date) -> MarketContext {
    let disc_curve = DiscountCurve::builder("USD_OIS")
        .base_date(base_date)
        .day_count(DayCount::Act360)
        .knots([
            (0.0, 1.0),
            (1.0, (-rate).exp()),
            (5.0, (-rate * 5.0).exp()),
            (10.0, (-rate * 10.0).exp()),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let fwd_curve = ForwardCurve::flat("USD_LIBOR_3M", base_date, rate, DayCount::Act360).unwrap();
    MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve")
}

fn create_standard_swap(as_of: Date, end: Date, side: PayReceive) -> InterestRateSwap {
    InterestRateSwap {
        adjust_fixed_accrual_dates: false,
        adjust_float_accrual_dates: false,
        id: "IRS_CONVEXITY_TEST".into(),
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        side,
        fixed_leg: finstack_quant_valuations_rates::FixedLegSpec {
            discount_curve_id: "USD_OIS".into(),
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::None,

            payment_lag_days: 0,
            end_of_month: false,
            start: as_of,
            end,
        },
        float_leg: finstack_quant_valuations_rates::FloatLegSpec {
            discount_curve_id: "USD_OIS".into(),
            index_id: "USD_LIBOR_3M".into(),
            forward_curve_id: "USD_LIBOR_3M".into(),
            spread_bp: rust_decimal::Decimal::try_from(0.0).expect("valid"),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            fixing_calendar_id: None,
            stub: StubKind::None,
            reset_lag_days: 0,
            compounding: Default::default(),
            payment_lag_days: 0,
            end_of_month: false,
            start: as_of,
            end,
        },
        margin_spec: None,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    }
}

fn metric(
    swap: &InterestRateSwap,
    market: &MarketContext,
    as_of: Date,
    id: MetricId,
    key: &str,
) -> f64 {
    *swap
        .price_with_metrics(
            market,
            as_of,
            std::slice::from_ref(&id),
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .measures
        .get(key)
        .unwrap()
}

#[test]
fn ir_convexity_with_a_linked_projection_matches_a_single_discount_source_bump() {
    use finstack_quant_cashflows::builder::FloatingLegCompounding;
    use finstack_quant_core::market_data::bumps::{BumpSpec, MarketBump};
    use finstack_quant_core::market_data::context::MarketContextState;
    use finstack_quant_core::market_data::term_structures::OvernightProjection;

    let as_of = date!(2025 - 01 - 02);
    let mut swap = create_standard_swap(
        date!(2025 - 02 - 03),
        date!(2030 - 02 - 03),
        PayReceive::Receive,
    );
    let source = swap.fixed_leg.discount_curve_id.clone();
    swap.float_leg.index_id = "USD-SOFR".into();
    swap.float_leg.forward_curve_id = "USD-SOFR-ON".into();
    swap.float_leg.compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
    let mut state = MarketContextState::try_from(&build_market(0.04, as_of)).unwrap();
    state.overnight_projections.insert(
        source.clone(),
        OvernightProjection {
            index_id: swap.float_leg.index_id.clone(),
            projection_curve_id: swap.float_leg.forward_curve_id.clone(),
        },
    );
    let market = MarketContext::try_from(state).unwrap();

    let pv = swap.value_raw(&market, as_of).unwrap();
    let source_pv = |bp| {
        let shocked = market
            .bump([MarketBump::DiscountCurve {
                id: source.clone(),
                spec: BumpSpec::parallel_bp(bp),
            }])
            .unwrap();
        swap.value_raw(&shocked, as_of).unwrap()
    };
    let expected = (source_pv(1.0) + source_pv(-1.0) - 2.0 * pv) / (1e-4_f64).powi(2);
    let actual = metric(&swap, &market, as_of, MetricId::IrConvexity, "ir_convexity");
    assert_eq!(
        metric(
            &swap,
            &market,
            as_of,
            MetricId::IrCrossGamma,
            "ir_cross_gamma"
        ),
        0.0
    );
    assert!(expected.abs() > 1.0);
    assert!(
        (actual - expected).abs() <= 1e-8 * expected.abs(),
        "metric {actual}, single-source convexity {expected}"
    );

    // A separate collateral curve restores an independent second source.
    // Shock the projection's source directly in the reference calculation.
    let collateral = DiscountCurve::flat("USD-CSA", as_of, 0.03, DayCount::Act365F).unwrap();
    swap.fixed_leg.discount_curve_id = collateral.id().clone();
    swap.float_leg.discount_curve_id = collateral.id().clone();
    let market = market.insert(collateral).unwrap();
    let corner = |discount_bp, projection_bp| {
        let bumped = market
            .bump([
                MarketBump::DiscountCurve {
                    id: "USD-CSA".into(),
                    spec: BumpSpec::parallel_bp(discount_bp),
                },
                MarketBump::DiscountCurve {
                    id: source.clone(),
                    spec: BumpSpec::parallel_bp(projection_bp),
                },
            ])
            .unwrap();
        swap.value_raw(&bumped, as_of).unwrap()
    };
    let expected =
        (corner(1.0, 1.0) - corner(1.0, -1.0) - corner(-1.0, 1.0) + corner(-1.0, -1.0)) / 4.0;
    let actual = metric(
        &swap,
        &market,
        as_of,
        MetricId::IrCrossGamma,
        "ir_cross_gamma",
    ) * 1e-8;
    assert!(expected.abs() > 0.01);
    assert!((actual - expected).abs() < 1e-7);
}

#[test]
fn test_ir_convexity_finite_and_flips_with_side() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);
    let market = build_market(0.05, as_of);

    let recv = create_standard_swap(as_of, end, PayReceive::Receive);
    let pay = create_standard_swap(as_of, end, PayReceive::Pay);

    let conv_recv = metric(&recv, &market, as_of, MetricId::IrConvexity, "ir_convexity");
    let conv_pay = metric(&pay, &market, as_of, MetricId::IrConvexity, "ir_convexity");

    assert!(
        conv_recv.is_finite() && conv_pay.is_finite(),
        "IrConvexity should be finite (recv={conv_recv}, pay={conv_pay})"
    );
    // Payer PV = -Receiver PV, so the parallel second derivative flips sign and
    // matches in magnitude.
    assert!(
        (conv_recv + conv_pay).abs() <= 1e-6 + 1e-3 * conv_recv.abs(),
        "IrConvexity should flip sign between sides: recv={conv_recv}, pay={conv_pay}"
    );
}

#[test]
fn test_ir_cross_gamma_finite_and_flips_with_side() {
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);
    let market = build_market(0.05, as_of);

    let recv = create_standard_swap(as_of, end, PayReceive::Receive);
    let pay = create_standard_swap(as_of, end, PayReceive::Pay);

    let xg_recv = metric(
        &recv,
        &market,
        as_of,
        MetricId::IrCrossGamma,
        "ir_cross_gamma",
    );
    let xg_pay = metric(
        &pay,
        &market,
        as_of,
        MetricId::IrCrossGamma,
        "ir_cross_gamma",
    );

    assert!(
        xg_recv.is_finite() && xg_pay.is_finite(),
        "IrCrossGamma should be finite (recv={xg_recv}, pay={xg_pay})"
    );
    // Mixed discount/forward second derivative also flips sign with the side.
    assert!(
        (xg_recv + xg_pay).abs() <= 1e-6 + 1e-3 * xg_recv.abs(),
        "IrCrossGamma should flip sign between sides: recv={xg_recv}, pay={xg_pay}"
    );
}

#[test]
fn cross_gamma_matches_raw_corners_for_both_discount_representations() {
    use finstack_quant_core::market_data::bumps::{BumpSpec, MarketBump, MarketDataTarget};
    use finstack_quant_core::market_data::term_structures::{NelsonSiegelModel, ParametricCurve};

    let as_of = date!(2023 - 12 - 20);
    let mut swap = InterestRateSwap::example().unwrap();
    let disc = swap.fixed_leg.discount_curve_id.clone();
    let fwd = swap.float_leg.forward_curve_id.clone();
    let dc = DayCount::Act365F;
    let market = MarketContext::new()
        .insert(ForwardCurve::flat(fwd.clone(), as_of, 0.045, dc).unwrap())
        .unwrap();
    let nodal = DiscountCurve::flat(&disc, as_of, 0.04, dc).unwrap();
    let ns = ParametricCurve::builder(disc.clone())
        .base_date(as_of)
        .day_count(dc)
        .model(NelsonSiegelModel::ns(0.04, 0.0, 0.0, 2.0).unwrap())
        .build()
        .unwrap();
    let markets = [
        (
            market.clone().insert(nodal).unwrap(),
            MarketDataTarget::DiscountCurve(disc.clone()),
        ),
        (
            market.insert(ns).unwrap(),
            MarketDataTarget::ParametricCurve(disc),
        ),
    ];
    for width in [1.0, 2.5] {
        swap.metric_pricing_overrides = swap.metric_pricing_overrides.with_rate_bump_bp(width);
        let mut nodal_corners: Option<[f64; 4]> = None;
        for (market, target) in &markets {
            let corner = |d, f| {
                let bumped = market
                    .bump([
                        target.clone().into_bump(BumpSpec::parallel_bp(d)),
                        MarketBump::ForwardCurve {
                            id: fwd.clone(),
                            spec: BumpSpec::parallel_bp(f),
                        },
                    ])
                    .unwrap();
                swap.value_raw(&bumped, as_of).unwrap()
            };
            let pvs = [
                corner(width, width),
                corner(width, -width),
                corner(-width, width),
                corner(-width, -width),
            ];
            if let Some(reference) = nodal_corners {
                for (actual, expected) in pvs.into_iter().zip(reference) {
                    assert!((actual - expected).abs() < 1e-7);
                }
            } else {
                nodal_corners = Some(pvs);
            }
            let [pp, pm, mp, mm] = pvs;
            let expected = (pp - pm - mp + mm) / (4.0 * width * width);
            let actual = metric(
                &swap,
                market,
                as_of,
                MetricId::IrCrossGamma,
                "ir_cross_gamma",
            ) * 1e-8;
            assert!(expected.abs() > 1.0);
            assert!(
                (actual - expected).abs() < 1e-7,
                "{target:?}: {actual} vs {expected}"
            );
            if width == 1.0 {
                assert!((actual + 1.17652466).abs() < 1e-7);
            }
            let mut receiver = swap.clone();
            receiver.side = PayReceive::Receive;
            let reverse = metric(
                &receiver,
                market,
                as_of,
                MetricId::IrCrossGamma,
                "ir_cross_gamma",
            ) * 1e-8;
            assert!((reverse + expected).abs() < 1e-7);
        }
    }
}

#[test]
fn cross_gamma_rejects_missing_curve_roles() {
    let as_of = date!(2023 - 12 - 20);
    let swap = InterestRateSwap::example().unwrap();
    let discount_only = MarketContext::new()
        .insert(
            DiscountCurve::flat(
                &swap.fixed_leg.discount_curve_id,
                as_of,
                0.04,
                DayCount::Act365F,
            )
            .unwrap(),
        )
        .unwrap();
    let forward_only = MarketContext::new()
        .insert(
            ForwardCurve::flat(
                swap.float_leg.forward_curve_id.clone(),
                as_of,
                0.045,
                DayCount::Act365F,
            )
            .unwrap(),
        )
        .unwrap();
    for market in [discount_only, forward_only] {
        assert!(
            swap.price_with_metrics(
                &market,
                as_of,
                &[MetricId::IrCrossGamma],
                Default::default()
            )
            .is_err()
        );
    }
}
