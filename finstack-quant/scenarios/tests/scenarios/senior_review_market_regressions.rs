//! Regression coverage for collection-qualified shocks and cached composites.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::{
    DiscountCurve, PriceCurve, PriceCurveKind,
};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::PriceId;
use finstack_quant_scenarios::ScenarioMarketTarget;
use finstack_quant_scenarios::{
    ExecutionContext, OperationSpec, ScenarioEngine, ScenarioSpec, TenorMatchMode,
};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::composite::{
    CompositeInstrument, CompositeLegSpec, CompositeSpec, RebalanceRule, WeightingMethod,
};
use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
use finstack_quant_valuations::pricer::InstrumentType;
use time::macros::date;

fn scenario(operations: Vec<OperationSpec>) -> ScenarioSpec {
    ScenarioSpec {
        id: "review-regression".into(),
        name: None,
        description: None,
        operations,
        priority: 0,
        resolution_mode: Default::default(),
    }
}

#[test]
fn price_and_surface_shocks_preserve_their_collection_with_colliding_ids() {
    let as_of = date!(2025 - 01 - 01);
    let discount = DiscountCurve::builder("AAPL")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.95)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let surface = VolSurface::builder("AAPL")
        .expiries(&[0.5, 1.0])
        .secondary_values(&[100.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.20])
        .row(&[0.20])
        .build()
        .expect("surface");
    let mut market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert_surface(surface)
        .insert_price(
            "AAPL",
            MarketScalar::price(Money::from((100_i64, Currency::USD))),
        );
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of,
    };
    let report = ScenarioEngine::default()
        .apply(
            &scenario(vec![OperationSpec::EquityPricePct {
                ids: vec!["AAPL".into()],
                pct: 10.0,
            }]),
            &mut ctx,
        )
        .expect("price shock");
    let price = ctx
        .market
        .get_price("AAPL")
        .expect("price")
        .get_price()
        .expect("monetary price");
    assert!((price.amount() - 110.0).abs() < 1e-12);
    assert_eq!(
        report.changes.market_targets,
        vec![ScenarioMarketTarget::EquityPrice {
            spot_id: PriceId::new("AAPL")
        }]
    );
    assert_eq!(
        ctx.market
            .get_discount("AAPL")
            .expect("discount")
            .df(1.0)
            .expect("df"),
        0.95
    );
    let unshocked_vol = finstack_quant_models::volatility::get_surface_vol(
        &ctx.market.get_surface("AAPL").expect("surface"),
        1.0,
        100.0,
    )
    .expect("vol");
    assert_eq!(unshocked_vol, 0.20);

    let report = ScenarioEngine::default()
        .apply(
            &scenario(vec![
                OperationSpec::VolSurfaceParallelPct {
                    vol_surface_id: "AAPL".into(),
                    pct: 10.0,
                },
                OperationSpec::EquityPricePct {
                    ids: vec!["AAPL".into()],
                    pct: 10.0,
                },
            ]),
            &mut ctx,
        )
        .expect("surface and composed price shocks");
    let price = ctx
        .market
        .get_price("AAPL")
        .expect("price")
        .get_price()
        .expect("monetary price");
    assert!((price.amount() - 121.0).abs() < 1e-12);
    assert_eq!(
        ctx.market
            .get_discount("AAPL")
            .expect("discount")
            .df(1.0)
            .expect("df"),
        0.95
    );
    let shocked_vol = finstack_quant_models::volatility::get_surface_vol(
        &ctx.market.get_surface("AAPL").expect("surface"),
        1.0,
        100.0,
    )
    .expect("vol");
    assert!((shocked_vol - 0.22).abs() < 1e-12);
    assert_eq!(
        report.changes.market_targets,
        vec![
            ScenarioMarketTarget::VolSurface {
                vol_surface_id: "AAPL".into()
            },
            ScenarioMarketTarget::EquityPrice {
                spot_id: PriceId::new("AAPL")
            },
        ]
    );
}

#[test]
fn absent_base_correlation_targets_do_not_bump_an_unrelated_price() {
    let mut market = MarketContext::new().insert_price(
        "COLLISION",
        MarketScalar::unitless(0.2).expect("valid scalar"),
    );
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: date!(2025 - 01 - 01),
    };
    let err = ScenarioEngine::default()
        .apply(
            &scenario(vec![OperationSpec::BaseCorrParallelPts {
                surface_id: "COLLISION".into(),
                points: 0.1,
            }]),
            &mut ctx,
        )
        .expect_err("base-correlation target must exist");
    assert!(
        matches!(
            &err,
            finstack_quant_scenarios::Error::Core(finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::MissingCurve { requested, .. }
            )) if requested == "COLLISION"
        ),
        "{err:?}"
    );
    assert!(
        market
            .get_price("COLLISION")
            .expect("price remains")
            .get_unitless()
            == Some(0.2)
    );
}

#[test]
fn descendant_shocks_replace_warmed_composite_legs_and_preserve_state_and_overrides() {
    let as_of = date!(2025 - 01 - 01);
    let mut composite = CompositeInstrument::example().expect("composite");
    composite
        .scenario_pricing_overrides
        .scenario_price_shock_decimal = Some(0.05);
    let original_state = serde_json::to_value(&composite.state).expect("state");
    let mut market = MarketContext::new();
    // Pricing materializes the boxed legs before the scenario is applied.
    assert!(
        (composite
            .value(&market, as_of)
            .expect("warm value")
            .amount()
            - 10.5)
            .abs()
            < 1e-12
    );
    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(composite)];
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
        calendar: None,
        as_of,
    };
    let report = ScenarioEngine::default()
        .apply(
            &scenario(vec![OperationSpec::InstrumentPricePctByType {
                instrument_types: vec![InstrumentType::Equity],
                pct: 10.0,
            }]),
            &mut ctx,
        )
        .expect("descendant shock");
    assert_eq!(report.changes.changed_instrument_indices, vec![0]);
    let shocked = instruments[0]
        .as_any()
        .downcast_ref::<CompositeInstrument>()
        .expect("composite remains");
    assert_eq!(
        serde_json::to_value(&shocked.state).expect("state"),
        original_state
    );
    assert_eq!(
        shocked
            .scenario_pricing_overrides
            .scenario_price_shock_decimal,
        Some(0.05)
    );
    assert!(
        (shocked
            .value(&market, as_of)
            .expect("updated value")
            .amount()
            - 11.55)
            .abs()
            < 1e-12
    );
    assert_eq!(
        shocked.value(&market, as_of).expect("same cached value"),
        shocked.clone().value(&market, as_of).expect("fresh value")
    );
}

#[test]
fn descendant_shocks_refresh_warmed_nested_composite_values() {
    let as_of = date!(2025 - 01 - 01);
    let child = CompositeInstrument::example().expect("child composite");
    let parent = CompositeSpec::new(
        "PARENT",
        Currency::USD,
        Money::from((100_i64, Currency::USD)),
        vec![
            CompositeLegSpec::new(
                "COMPOSITE-EXAMPLE",
                InstrumentJson::Composite(Box::new(child)),
                2.0,
            ),
            CompositeLegSpec::new(
                "PARENT-SPOT",
                InstrumentJson::Equity(
                    finstack_quant_valuations::instruments::equity::spot::Equity::new(
                        "PARENT-SPOT",
                        "PARENT-SPOT",
                        Currency::USD,
                        "USD",
                    )
                    .with_quantity(1.0)
                    .with_quoted_spot(50.0),
                ),
                1.0,
            ),
        ],
        WeightingMethod::FixedQuantity,
        RebalanceRule::Manual,
    )
    .initialize_fixed(as_of)
    .expect("parent state")
    .instrument;
    let mut market = MarketContext::new();
    assert!(
        (parent
            .value(&market, as_of)
            .expect("warm nested value")
            .amount()
            - 70.0)
            .abs()
            < 1e-12
    );
    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(parent)];
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
        calendar: None,
        as_of,
    };
    ScenarioEngine::default()
        .apply(
            &scenario(vec![OperationSpec::InstrumentPricePctByType {
                instrument_types: vec![InstrumentType::Equity],
                pct: 10.0,
            }]),
            &mut ctx,
        )
        .expect("nested descendant shock");
    assert!(
        (instruments[0]
            .value(&market, as_of)
            .expect("updated nested value")
            .amount()
            - 77.0)
            .abs()
            < 1e-12
    );
}

/// 30/360 vol-index pillars 0, 1, 3, 5Y under 2Y +1 and 4Y +2 points: the
/// shock curve is flat +1 up to 2Y, +1.5 at 3Y (midway to 4Y) and flat +2
/// beyond 4Y, so the pillar levels become 21, 21, 21.5 and 22 under every
/// native interpolant.
#[test]
fn vol_index_interpolated_shocks_move_every_pillar_by_the_shock_curve() {
    let as_of = date!(2025 - 01 - 01);
    for interp in [
        InterpStyle::Linear,
        InterpStyle::LogLinear,
        InterpStyle::CubicHermite,
    ] {
        let base = PriceCurve::builder("VIX")
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
            .kind(PriceCurveKind::VolIndex)
            .base_date(as_of)
            .day_count(DayCount::Thirty360)
            .interp(interp)
            .knots([(0.0, 20.0), (1.0, 20.0), (3.0, 20.0), (5.0, 20.0)])
            .build()
            .expect("vol index");
        let mut market = MarketContext::new()
            .insert(base)
            .expect("insert market curve");
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of,
        };
        ScenarioEngine::default()
            .apply(
                &scenario(vec![OperationSpec::VolIndexNodePts {
                    curve_id: "VIX".into(),
                    nodes: vec![("2Y".into(), 1.0), ("4Y".into(), 2.0)],
                    match_mode: TenorMatchMode::Interpolate,
                }]),
                &mut ctx,
            )
            .expect("simultaneous vol index shocks");
        let shocked = market
            .get_vol_index_curve("VIX")
            .expect("vol index remains");
        assert_eq!(shocked.interp_style(), interp);
        assert_eq!(shocked.knots(), &[0.0, 1.0, 3.0, 5.0]);
        assert_eq!(shocked.prices(), &[21.0, 21.0, 21.5, 22.0], "{interp:?}");
    }
}

/// A recorded fixing is history: no equity shock may move it, a full wipeout
/// included.
#[test]
fn equity_shocks_leave_historical_fixings_unchanged() {
    for pct in [-50.0, -100.0] {
        let mut market = MarketContext::new()
            .insert_price("FIXING:SOFR", MarketScalar::unitless(0.05).expect("scalar"));
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: None,
            calendar: None,
            as_of: date!(2025 - 01 - 01),
        };
        let error = ScenarioEngine::default()
            .apply(
                &scenario(vec![OperationSpec::EquityPricePct {
                    ids: vec!["FIXING:SOFR".into()],
                    pct,
                }]),
                &mut ctx,
            )
            .expect_err("a fixing cannot be shocked");
        assert!(
            error.to_string().contains("historical fixing"),
            "{pct}%: {error}"
        );
        assert_eq!(
            market
                .get_price("FIXING:SOFR")
                .expect("fixing")
                .get_unitless()
                .expect("unitless"),
            0.05
        );
    }
}

/// A leg that fails its own pricing validation cannot be rebuilt with the
/// shock, so the operation fails and names it instead of shocking the other leg
/// alone.
#[test]
fn descendant_shock_fails_when_a_composite_leg_cannot_be_rebuilt() {
    let mut composite = CompositeInstrument::example().expect("composite");
    let InstrumentJson::Equity(long) = composite.spec.legs[0].instrument.as_mut() else {
        panic!("the example's first leg is an equity");
    };
    long.scenario_pricing_overrides.scenario_price_shock_decimal = Some(f64::INFINITY);

    let mut market = MarketContext::new();
    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(composite)];
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
        calendar: None,
        as_of: date!(2025 - 01 - 01),
    };
    let error = ScenarioEngine::default()
        .apply(
            &scenario(vec![OperationSpec::InstrumentPricePctByType {
                instrument_types: vec![InstrumentType::Equity],
                pct: 10.0,
            }]),
            &mut ctx,
        )
        .expect_err("an unbuildable leg fails the shock")
        .to_string();
    assert!(
        error.contains("COMPOSITE-EXAMPLE") && error.contains("COMPOSITE-LONG"),
        "{error}"
    );
}

/// The caller's instruments are published with the market: when a later shock
/// fails, neither has changed.
#[test]
fn a_failed_application_leaves_the_instruments_unchanged() {
    let shock = OperationSpec::InstrumentPricePctByType {
        instrument_types: vec![InstrumentType::Composite],
        pct: -10.0,
    };
    let missing_curve = OperationSpec::CurveParallelBp {
        curve_kind: finstack_quant_scenarios::CurveKind::Discount,
        curve_id: "MISSING".into(),
        discount_curve_id: None,
        bp: 1.0,
    };
    for (operations, expected) in [
        (vec![shock.clone(), missing_curve], None),
        (vec![shock], Some(-0.1)),
    ] {
        let mut market = MarketContext::new();
        let mut instruments: Vec<Box<dyn Instrument>> =
            vec![Box::new(CompositeInstrument::example().expect("composite"))];
        let mut ctx = ExecutionContext {
            market: &mut market,
            model: None,
            instruments: Some(&mut instruments),
            calendar: None,
            as_of: date!(2025 - 01 - 01),
        };
        let outcome = ScenarioEngine::default().apply(&scenario(operations), &mut ctx);
        assert_eq!(outcome.is_ok(), expected.is_some());
        assert_eq!(
            instruments[0]
                .get_scenario_pricing_overrides()
                .expect("overrides")
                .scenario_price_shock_decimal,
            expected
        );
    }
}
