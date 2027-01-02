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
use finstack_quant_core::money::fx::{FxConversionPolicy, FxMatrix, FxQuery, SimpleFxProvider};
use finstack_quant_core::types::PriceId;
use finstack_quant_scenarios::{
    ExecutionContext, OperationSpec, ScenarioEngine, ScenarioMarketTarget, TenorMatchMode,
};
use finstack_quant_scenarios::{FxCrossOutcome, ShockMagnitude};
use std::sync::Arc;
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
    for pct in [-50.0, -100.0, 0.0] {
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

fn price_context(market: &mut MarketContext) -> ExecutionContext<'_> {
    ExecutionContext {
        market,
        model: None,
        instruments: None,
        calendar: None,
        as_of: date!(2025 - 01 - 15),
    }
}

/// SCENARIOS-004. In the point-date scope the independent reverse is
/// 0.6/(11/10) = 6/11, not the reciprocal of 2.2. The 1e-15 absolute
/// allowance covers binary64 conversion and division of decimal inputs.
#[test]
fn fx_delivery_retains_directed_quotes_across_policies() {
    use Currency::{EUR, JPY, USD};
    use FxConversionPolicy::{CashflowDate, PeriodEnd};
    let on = date!(2025 - 01 - 15);
    let fx = FxMatrix::new(Arc::new(SimpleFxProvider::new()), None);
    fx.set_quotes(&[(EUR, USD, 1.2), (USD, JPY, 150.0)])
        .expect("global");
    fx.set_quote_on(EUR, USD, on, PeriodEnd, 2.0)
        .expect("direct");
    fx.set_quote_on(USD, EUR, on, PeriodEnd, 0.6)
        .expect("independent reverse");
    let mut market = MarketContext::new().insert_fx(fx);
    let report = ScenarioEngine::default()
        .apply(
            &scenario(vec![OperationSpec::MarketFxPct {
                base: EUR,
                quote: USD,
                policy: PeriodEnd,
                pct: 10.0,
            }]),
            &mut price_context(&mut market),
        )
        .expect("pair shock");
    let ShockMagnitude::Fx(delivery) = &report.applied_shocks[0].shock else {
        panic!("expected FX delivery");
    };
    assert_eq!(
        (
            delivery.on,
            delivery.policy,
            delivery.before,
            delivery.after
        ),
        (on, PeriodEnd, 2.0, 2.2)
    );
    assert!(delivery.comparisons.is_empty());
    let matrix = market.fx_required().expect("committed matrix");
    for (from, to, policy, expected) in [
        (EUR, USD, PeriodEnd, 2.2),
        (USD, EUR, PeriodEnd, 0.5454545454545454),
        (EUR, USD, CashflowDate, 1.32),
        (USD, JPY, PeriodEnd, 150.0),
    ] {
        let observed = matrix
            .rate(FxQuery::new(from, to, on, policy))
            .expect("published rate")
            .rate;
        assert!((observed - expected).abs() < 1e-15);
    }
}

/// Scale the 180 vs 198 example by 1e-12. An absolute floor of 1 in the
/// denominator would mask the full 1/11 discrepancy. The independent reverse
/// pivot product is 1/(1.98e-10). Bounds allow binary rounding at each leg.
#[test]
fn fx_diagnostics_compare_both_supplied_directions_in_the_winning_scope() {
    use Currency::{EUR, JPY, USD};
    let on = date!(2025 - 01 - 15);
    let policy = FxConversionPolicy::PeriodEnd;
    let fx = FxMatrix::new(Arc::new(SimpleFxProvider::new()), Some(USD));
    fx.set_quotes(&[(EUR, USD, 1.2), (USD, JPY, 1.5e-10), (EUR, JPY, 0.01)])
        .expect("global");
    fx.set_quote_on(EUR, JPY, on, policy, 1.8e-10)
        .expect("direct");
    fx.set_quote_on(JPY, EUR, on, policy, 5e9)
        .expect("independent reverse");
    let mut market = MarketContext::new().insert_fx(fx);
    let report = ScenarioEngine::default()
        .apply(
            &scenario(vec![OperationSpec::MarketFxPct {
                base: EUR,
                quote: USD,
                policy,
                pct: 10.0,
            }]),
            &mut price_context(&mut market),
        )
        .expect("pair shock");
    let ShockMagnitude::Fx(delivery) = &report.applied_shocks[0].shock else {
        panic!("expected FX delivery");
    };
    assert_eq!(report.warnings.len(), 2);
    let [forward, reverse] = delivery.comparisons.as_slice() else {
        panic!("two directed comparisons");
    };
    assert_eq!(
        (forward.from, forward.to, forward.direct),
        (EUR, JPY, 1.8e-10)
    );
    assert_eq!((reverse.from, reverse.to, reverse.direct), (JPY, EUR, 5e9));
    let FxCrossOutcome::Compared {
        implied,
        relative_difference,
    } = forward.outcome
    else {
        panic!("forward comparison");
    };
    assert!((implied - 1.98e-10).abs() < 1e-25);
    assert!((relative_difference - 0.09090909090909091).abs() < 1e-15);
    let FxCrossOutcome::Compared {
        implied,
        relative_difference,
    } = reverse.outcome
    else {
        panic!("reverse comparison");
    };
    assert!((implied - 5050505050.505051).abs() < 3e-6);
    assert!((relative_difference - 0.01).abs() < 1e-15);

    // A transported report may not omit one directed outcome, even
    // when its overall action counts and market manifest are intact.
    let mut payload = serde_json::to_value(&report).expect("report");
    payload["applied_shocks"][0]["shock"]["comparisons"]
        .as_array_mut()
        .expect("checks")
        .pop();
    assert!(
        serde_json::from_value::<finstack_quant_scenarios::ApplicationReport>(payload).is_err()
    );
}

#[test]
fn direct_cross_missing_leg_or_overflow_produces_one_unavailable_outcome() {
    use Currency::{EUR, JPY, USD};
    for legs in [
        vec![(EUR, USD, 1.2)],
        vec![(EUR, USD, 1e200), (USD, JPY, 1e200)],
    ] {
        let fx = FxMatrix::new(Arc::new(SimpleFxProvider::new()), Some(USD));
        fx.set_quotes(&legs).expect("legs");
        fx.set_quotes(&[(EUR, JPY, 180.0)])
            .expect("one explicit direct");
        let mut market = MarketContext::new().insert_fx(fx);
        let report = ScenarioEngine::default()
            .apply(
                &scenario(vec![OperationSpec::MarketFxPct {
                    base: EUR,
                    quote: JPY,
                    policy: FxConversionPolicy::PeriodEnd,
                    pct: -5.0,
                }]),
                &mut price_context(&mut market),
            )
            .expect("pivot comparison is advisory");
        let ShockMagnitude::Fx(delivery) = &report.applied_shocks[0].shock else {
            panic!("expected FX delivery");
        };
        let [cross] = delivery.comparisons.as_slice() else {
            panic!("generated reverse is not a supplied quote");
        };
        assert_eq!((cross.from, cross.to, cross.direct), (EUR, JPY, 171.0));
        assert!(matches!(&cross.outcome,FxCrossOutcome::Unavailable{reason} if !reason.is_empty()));
        assert!(report.warnings.is_empty());
    }
}

#[test]
fn fx_zero_requires_a_quote_and_a_subnormal_percent_cannot_turn_into_identity() {
    use Currency::{EUR, JPY, USD};
    for (quote, pct) in [(JPY, 0.0), (USD, 5e-324)] {
        let fx = FxMatrix::new(Arc::new(SimpleFxProvider::new()), None);
        fx.set_quotes(&[(EUR, USD, 1.2)]).expect("rate");
        let mut market = MarketContext::new().insert_fx(fx);
        market.insert_equity_quote("A", 100.0, USD).expect("spot");
        ScenarioEngine::default()
            .apply(
                &scenario(vec![
                    OperationSpec::EquityPricePct {
                        ids: vec!["A".into()],
                        pct: -100.0,
                    },
                    OperationSpec::MarketFxPct {
                        base: EUR,
                        quote,
                        policy: FxConversionPolicy::PeriodEnd,
                        pct,
                    },
                ]),
                &mut price_context(&mut market),
            )
            .expect_err("invalid reference or lost percentage");
        assert_eq!(
            market.get_price("A").expect("untouched").get_equity_quote(),
            Some(100.0)
        );
    }
}

#[test]
fn equity_rejects_unqualified_and_negative_quotes_before_scaling() {
    for quote in [
        MarketScalar::unitless(100.0).expect("scalar"),
        MarketScalar::unitless(200.0).expect("scalar"),
        MarketScalar::price(Money::from((-1_i64, Currency::USD))),
    ] {
        for pct in [0.0, -100.0] {
            let mut market = MarketContext::new().insert_price("AAPL", quote.clone());
            ScenarioEngine::default()
                .apply(
                    &scenario(vec![OperationSpec::EquityPricePct {
                        ids: vec!["AAPL".into()],
                        pct,
                    }]),
                    &mut price_context(&mut market),
                )
                .expect_err("invalid price basis even on an identity or wipeout");
            assert_eq!(market.get_price("AAPL").expect("retained"), &quote);
        }
    }
}

#[test]
fn equity_rejects_binary_range_loss_without_partial_publication() {
    for (price, pct) in [(5e-324, -50.0), (f64::MAX, 100.0)] {
        let mut market = MarketContext::new();
        market
            .insert_equity_quote("A", 100.0, Currency::USD)
            .expect("spot");
        market
            .insert_equity_quote("B", price, Currency::USD)
            .expect("spot");
        ScenarioEngine::default()
            .apply(
                &scenario(vec![OperationSpec::EquityPricePct {
                    ids: vec!["A".into(), "B".into()],
                    pct,
                }]),
                &mut price_context(&mut market),
            )
            .expect_err("nonzero spot must stay representable");
        assert_eq!(
            market.get_price("A").expect("retained").get_equity_quote(),
            Some(100.0)
        );
        assert_eq!(
            market.get_price("B").expect("retained").get_equity_quote(),
            Some(price)
        );
    }
}

#[test]
fn qualified_price_reaches_the_cash_equity_with_its_quote_currency() {
    use Currency::{EUR, USD};
    use finstack_quant_valuations::instruments::{Instrument, equity::spot::Equity};

    let on = date!(2025 - 01 - 15);
    let mut market = MarketContext::new();
    market
        .insert_equity_quote("XYZ", 100.0, EUR)
        .expect("quote");
    ScenarioEngine::default()
        .apply(
            &scenario(vec![OperationSpec::EquityPricePct {
                ids: vec!["XYZ".into()],
                pct: -20.0,
            }]),
            &mut price_context(&mut market),
        )
        .expect("shock");
    // One share drops from EUR 100 to EUR 80. At 1.25 USD per EUR
    // the same share costs USD 100. The stated prices and FX rate are exactly representable.
    let native = Equity::new("XYZ", "XYZ", EUR, "EUR")
        .with_spot_id("XYZ")
        .with_quantity(1.0);
    let translated = Equity::new("XYZ", "XYZ", USD, "USD")
        .with_spot_id("XYZ")
        .with_quantity(1.0);
    assert_eq!(
        native.value(&market, on).expect("native"),
        Money::from((80_i64, EUR))
    );
    assert_eq!(
        native.price_per_share(&market, on).expect("per share"),
        Money::from((80_i64, EUR))
    );
    assert!(translated.value(&market, on).is_err());
    let fx = FxMatrix::new(Arc::new(SimpleFxProvider::new()), None);
    fx.set_quotes(&[(EUR, USD, 1.25)]).expect("EUR/USD");
    let market = market.insert_fx(fx);
    assert_eq!(
        translated.value(&market, on).expect("translated"),
        Money::from((100_i64, USD))
    );
    assert_eq!(
        translated.price_per_share(&market, on).expect("per share"),
        Money::from((100_i64, USD))
    );
}

/// SCENARIOS-004. The nearest binary64 percentage above -100 differs
/// from it by exactly 2^-46. On 100, this leaves the same value in EUR.
/// The CAD amount keeps every decimal place through the 11/10 multiplier.
#[test]
fn equity_delivers_exact_decimal_and_binary_boundary_quotes() {
    let mut market = MarketContext::new().insert_price(
        "X",
        MarketScalar::price(
            Money::from_decimal_str("123.4567", Currency::CAD).expect("decimal spot"),
        ),
    );
    market
        .insert_equity_quote("Y", 100.0, Currency::EUR)
        .expect("spot");
    let report = ScenarioEngine::default()
        .apply(
            &scenario(vec![
                OperationSpec::EquityPricePct {
                    ids: vec!["X".into()],
                    pct: 10.0,
                },
                OperationSpec::EquityPricePct {
                    ids: vec!["Y".into()],
                    pct: -99.99999999999999,
                },
                OperationSpec::EquityPricePct {
                    ids: vec!["X".into(), "Y".into()],
                    pct: -100.0,
                },
                OperationSpec::EquityPricePct {
                    ids: vec!["X".into()],
                    pct: 0.0,
                },
            ]),
            &mut price_context(&mut market),
        )
        .expect("checked quotes");
    let ShockMagnitude::Equity(money) = &report.applied_shocks[0].shock else {
        panic!("typed spot");
    };
    assert_eq!(
        money.after.get_price(),
        Some(Money::from_decimal_str("135.80237", Currency::CAD).expect("exact reference"))
    );
    let ShockMagnitude::Equity(numeric) = &report.applied_shocks[1].shock else {
        panic!("typed spot");
    };
    assert_eq!(
        numeric.after.get_equity_quote(),
        Some(1.4210854715202004e-14)
    );
    assert_eq!(numeric.after.get_price_currency(), Some(Currency::EUR));
    assert_eq!(
        market.get_price("X").expect("CAD").get_price(),
        Some(Money::from((0_i64, Currency::CAD)))
    );
    let y = market.get_price("Y").expect("EUR");
    assert_eq!(
        (y.get_equity_quote(), y.get_price_currency()),
        (Some(0.0), Some(Currency::EUR))
    );
    assert_eq!(
        (
            report.changed_actions,
            report.unchanged_actions,
            report.changed_effects
        ),
        (3, 1, 4)
    );
    let mut payload = serde_json::to_value(&report).expect("report");
    payload["applied_shocks"][1]["shock"]["after"]["equity_quote"]["currency"] =
        serde_json::json!("USD");
    assert!(
        serde_json::from_value::<finstack_quant_scenarios::ApplicationReport>(payload).is_err()
    );
}

/// A reverse period-end fixing wins over the global forward. At a
/// literal zero shock 1/1.25 and 1/100 give 0.008 EUR per JPY. The
/// supplied 0.01 reverse differs by 0.2, and no FX state changes.
#[test]
fn fx_zero_checks_the_reverse_pin_and_excludes_the_shadowed_global() {
    use Currency::{EUR, JPY, USD};
    let on = date!(2025 - 01 - 15);
    let policy = FxConversionPolicy::PeriodEnd;
    let fx = FxMatrix::new(Arc::new(SimpleFxProvider::new()), Some(USD));
    fx.set_quotes(&[(EUR, USD, 1.25), (USD, JPY, 100.0), (EUR, JPY, 125.0)])
        .expect("global");
    fx.set_quote_on(JPY, EUR, on, policy, 0.01)
        .expect("reverse pin");
    let mut market = MarketContext::new().insert_fx(fx);
    let report = ScenarioEngine::default()
        .apply(
            &scenario(vec![OperationSpec::MarketFxPct {
                base: EUR,
                quote: USD,
                policy,
                pct: 0.0,
            }]),
            &mut price_context(&mut market),
        )
        .expect("literal zero resolves the reference");
    let ShockMagnitude::Fx(delivery) = &report.applied_shocks[0].shock else {
        panic!("expected FX delivery");
    };
    assert_eq!((delivery.before, delivery.after), (1.25, 1.25));
    assert_eq!(
        (
            report.changed_actions,
            report.unchanged_actions,
            report.changed_effects
        ),
        (0, 1, 0)
    );
    assert!(!report.changes.refresh_reporting_fx);
    assert!(report.changes.market_targets.is_empty());
    assert_eq!(report.warnings.len(), 1);
    let [cross] = delivery.comparisons.as_slice() else {
        panic!("only the pinned reverse is supplied");
    };
    assert_eq!((cross.from, cross.to, cross.direct), (JPY, EUR, 0.01));
    let FxCrossOutcome::Compared {
        implied,
        relative_difference,
    } = cross.outcome
    else {
        panic!("available cross");
    };
    assert_eq!(implied, 0.008);
    assert!((relative_difference - 0.2).abs() < 1e-15);
    assert_eq!(
        market
            .fx_required()
            .expect("matrix")
            .rate(FxQuery::new(EUR, JPY, on, policy))
            .expect("inverse pin")
            .rate,
        100.0
    );
}
