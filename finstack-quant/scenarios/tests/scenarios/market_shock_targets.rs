//! Which market entries a shock moves: colliding ids, absent targets, fixings and pillars.

use crate::common::scenario;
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
use finstack_quant_scenarios::{
    ExecutionContext, OperationSpec, ScenarioEngine, ScenarioMarketTarget, TenorMatchMode,
};
use time::macros::date;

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
