//! Historical VaR over built-in instruments with independent numerical controls.

use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::equity::equity_option::{
    EquityOption, EquityOptionParams,
};
use finstack_quant_valuations::instruments::equity::spot::Equity;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::fx::fx_spot::FxSpot;
use finstack_quant_valuations::metrics::risk::var_calculator::calculate_var_with_dispatch;
use finstack_quant_valuations::metrics::risk::{
    MarketHistory, MarketScenario, RiskFactorShift, RiskFactorType, VarConfig, VarMethod,
};
use finstack_quant_valuations::pricer::PricingDispatch;
use finstack_quant_valuations::pricer::calculate_var;
use finstack_quant_valuations_test_support::volatility::act365f_clock;
use std::sync::Arc;
use time::macros::date;

fn sample_as_of() -> Date {
    date!(2024 - 01 - 01)
}

fn usd_ois_curve(as_of: Date) -> Result<DiscountCurve> {
    DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots(vec![(0.0, 1.0), (5.0, 0.85), (10.0, 0.70)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
}

fn usd_ois_market(as_of: Date) -> Result<MarketContext> {
    Ok(MarketContext::new()
        .insert(usd_ois_curve(as_of)?)
        .expect("insert market curve"))
}

fn standard_bond(id: &str, as_of: Date, maturity: Date) -> Bond {
    {
    let __issue = as_of;
    let __maturity = maturity;
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id((id).into())
            .notional(Money::new(100_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .expect("standard_bond should build successfully")
}

fn usd_ois_rate_scenario(date: Date, shift: f64) -> MarketScenario {
    MarketScenario::new(
        date,
        vec![RiskFactorShift {
            factor: RiskFactorType::DiscountRate {
                curve_id: CurveId::from("USD-OIS"),
                tenor_years: 5.0,
                grid_years: finstack_quant_valuations::metrics::STANDARD_BUCKETS_YEARS.to_vec(),
            },
            shift,
        }],
    )
}

/// Record 14 §6 & Decision #4 (Option A) independent bilinear joint-shock control:
/// 100 EUR equity at EUR/USD = 1.10; joint scenario +5% equity & +10% FX.
/// Exact USD P&L = 105 * 1.21 - 100 * 1.10 = 127.05 - 110.00 = +17.05 USD
/// (5.50 local + 11.00 translation + 0.55 cross-factor interaction).
/// A broken diagonal Greek sum would return +16.50 USD (missing the 0.55 cross term).
#[test]
fn eur_equity_plus_fx_bilinear_joint_scenario_matches_exact_full_and_directional_taylor()
-> Result<()> {
    let as_of = sample_as_of();
    let equity = Equity::new("EUR-EQ", "EUR-EQ", Currency::EUR, 1.0, "EUR-OIS")
        .with_quantity(1.0)
        .with_spot_id("EUR-SPOT");
    let fx_provider = SimpleFxProvider::new();
    fx_provider.set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])?;
    let market = usd_ois_market(as_of)?
        .insert_price("EUR-SPOT", MarketScalar::unitless(100.0)?)
        .insert_fx(FxMatrix::new(Arc::new(fx_provider), None));
    let scenario = MarketScenario::new(
        date!(2023 - 12 - 29),
        vec![
            RiskFactorShift {
                factor: RiskFactorType::EquitySpot {
                    ticker: "EUR-SPOT".to_string(),
                },
                shift: 0.05,
            },
            RiskFactorShift {
                factor: RiskFactorType::FxSpot {
                    base: Currency::EUR,
                    quote: Currency::USD,
                },
                shift: 0.10,
            },
        ],
    )
    .with_id("bilinear-01")
    .with_interval(date!(2023 - 12 - 28), date!(2023 - 12 - 29))
    .with_phase("close_eod")
    .with_provenance("independent_hand_control");
    let history = MarketHistory::new(as_of, vec![scenario]);

    for config in [
        VarConfig::new(0.95, VarMethod::FullRevaluation).with_reporting_currency(Currency::USD),
        VarConfig::new(0.95, VarMethod::TaylorApproximation)
            .with_taylor_step(0.25)
            .with_reporting_currency(Currency::USD),
        VarConfig::new(0.95, VarMethod::TaylorApproximation)
            .with_taylor_step(0.05)
            .with_reporting_currency(Currency::USD),
    ] {
        let result = calculate_var(&[&equity], &market, &history, as_of, &config, None, None)?;
        let pnl = result.pnl_distribution[0];
        assert!(
            (pnl - 17.05).abs() < 1e-10,
            "{:?} step={:?}: expected exact +17.05 USD (not diagonal +16.50), got {pnl}",
            config.method,
            config.taylor_step
        );
        assert_eq!(result.scenario_pnls.len(), 1);
        assert_eq!(result.scenario_pnls[0].id.as_deref(), Some("bilinear-01"));
        assert_eq!(result.scenario_pnls[0].date, date!(2023 - 12 - 29));
        let prov = result.provenance.expect("request provenance must be set");
        assert_eq!(prov.as_of, as_of);
        assert_eq!(prov.reporting_currency, Currency::USD);
        assert_eq!(prov.method, config.method);
        assert_eq!(prov.taylor_step, config.taylor_step);
    }
    Ok(())
}

#[test]
fn fx_spot_quote_override_handles_direct_and_reciprocal_shocks() -> Result<()> {
    let as_of = sample_as_of();
    let spot = FxSpot::builder()
        .id("EURUSD-OVERRIDE".into())
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .notional(Money::from((100_i64, Currency::EUR)))
        .contract_rate(1.10)
        .quoted_spot(1.10)
        .settlement_date(date!(2024 - 01 - 03))
        .base_calendar_id("target2".into())
        .quote_calendar_id("usny".into())
        .build()?;
    let fx_provider = SimpleFxProvider::new();
    fx_provider.set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])?;
    let market = usd_ois_market(as_of)?.insert_fx(FxMatrix::new(Arc::new(fx_provider), None));

    // Direct EUR/USD +10%: 100 * (1.21 - 1.10) = +11.00 USD
    let direct_history = MarketHistory::new(
        as_of,
        vec![
            MarketScenario::new(
                date!(2023 - 12 - 29),
                vec![RiskFactorShift {
                    factor: RiskFactorType::FxSpot {
                        base: Currency::EUR,
                        quote: Currency::USD,
                    },
                    shift: 0.10,
                }],
            )
            .with_id("direct"),
        ],
    );
    // Reciprocal USD/EUR +10%: EUR/USD = 1.10 / 1.10 = 1.00 -> 100 * (1.00 - 1.10) = -10.00 USD
    let recip_history = MarketHistory::new(
        as_of,
        vec![
            MarketScenario::new(
                date!(2023 - 12 - 29),
                vec![RiskFactorShift {
                    factor: RiskFactorType::FxSpot {
                        base: Currency::USD,
                        quote: Currency::EUR,
                    },
                    shift: 0.10,
                }],
            )
            .with_id("reciprocal"),
        ],
    );

    let full =
        VarConfig::new(0.95, VarMethod::FullRevaluation).with_reporting_currency(Currency::USD);
    let taylor = VarConfig::new(0.95, VarMethod::TaylorApproximation)
        .with_taylor_step(0.1)
        .with_reporting_currency(Currency::USD);

    for cfg in [&full, &taylor] {
        let direct = calculate_var(&[&spot], &market, &direct_history, as_of, cfg, None, None)?;
        assert!(
            (direct.pnl_distribution[0] - 11.0).abs() < 1e-10,
            "{:?} direct got {}",
            cfg.method,
            direct.pnl_distribution[0]
        );
    }
    let recip_full = calculate_var(&[&spot], &market, &recip_history, as_of, &full, None, None)?;
    assert!(
        (recip_full.pnl_distribution[0] - (-10.0)).abs() < 1e-10,
        "reciprocal full got {}",
        recip_full.pnl_distribution[0]
    );
    // For f(x) = 100 * 1.10 / (1 + 0.1x) at symmetric step h = 0.1:
    //   d+ = (110/1.01 - 110)/0.1 = -11/1.01, d- = (110 - 110/0.99)/0.1 = -11/0.99
    //   (d+ + d-)/2 + (d+ - d-)/(2*0.1) = -9.9 / (1.01 * 0.99) = -9.9 / 0.9999.
    let recip_taylor = calculate_var(
        &[&spot],
        &market,
        &recip_history,
        as_of,
        &taylor,
        None,
        None,
    )?;
    assert!(
        (recip_taylor.pnl_distribution[0] - (-9.9 / 0.9999)).abs() < 1e-10,
        "reciprocal taylor got {}",
        recip_taylor.pnl_distribution[0]
    );
    Ok(())
}

/// Triangulated EUR/USD + USD/JPY reporting cross-leg shock on a 100 EUR equity
/// reported in JPY. Base rate = 1.10 * 140.0 = 154.0 -> 15,400 JPY.
/// Joint scenario: EUR/USD +1% and USD/JPY +2% -> 1.111 * 142.8 = 158.6508 ->
/// exact full P&L = 100 * (158.6508 - 154.0) = +465.08 JPY.
/// Since f(x) = 15400 * (1 + 0.01x) * (1 + 0.02x) is quadratic, directional
/// Taylor gives the exact same +465.08 JPY (154 + 308 + 3.08 interaction).
#[test]
fn triangulated_fx_cross_leg_joint_scenario_matches_exact_full_and_directional_taylor() -> Result<()>
{
    let as_of = sample_as_of();
    let equity = Equity::new("EUR-EQ-JPY", "EUR-EQ-JPY", Currency::EUR, 1.0, "EUR-OIS")
        .with_quantity(1.0)
        .with_spot_id("EUR-SPOT");
    let fx_provider = SimpleFxProvider::new();
    fx_provider.set_quotes(&[
        (Currency::EUR, Currency::USD, 1.10),
        (Currency::USD, Currency::JPY, 140.0),
    ])?;
    let market = usd_ois_market(as_of)?
        .insert_price("EUR-SPOT", MarketScalar::unitless(100.0)?)
        .insert_fx(FxMatrix::new(Arc::new(fx_provider), Some(Currency::USD)));
    let history = MarketHistory::new(
        as_of,
        vec![
            MarketScenario::new(
                date!(2023 - 12 - 29),
                vec![
                    RiskFactorShift {
                        factor: RiskFactorType::FxSpot {
                            base: Currency::EUR,
                            quote: Currency::USD,
                        },
                        shift: 0.01,
                    },
                    RiskFactorShift {
                        factor: RiskFactorType::FxSpot {
                            base: Currency::USD,
                            quote: Currency::JPY,
                        },
                        shift: 0.02,
                    },
                ],
            )
            .with_id("tri-cross"),
        ],
    );
    for cfg in [
        VarConfig::new(0.95, VarMethod::FullRevaluation).with_reporting_currency(Currency::JPY),
        VarConfig::new(0.95, VarMethod::TaylorApproximation)
            .with_taylor_step(0.25)
            .with_reporting_currency(Currency::JPY),
    ] {
        let result = calculate_var(&[&equity], &market, &history, as_of, &cfg, None, None)?;
        assert!(
            (result.pnl_distribution[0] - 465.08).abs() < 1e-9,
            "{:?} got {}, expected 465.08 JPY",
            cfg.method,
            result.pnl_distribution[0]
        );
    }
    Ok(())
}

#[test]
fn taylor_equity_pnl_uses_market_spot_ids_and_aggregates_shared_spots() -> Result<()> {
    let as_of = sample_as_of();
    let a = Equity::new("position-a", "DISPLAY-A", Currency::USD, 1.0, "USD-OIS")
        .with_quantity(10.0)
        .with_spot_id("SPOT-A")
        .with_div_yield_id("DIV-A");
    let b = Equity::new("position-b", "DISPLAY-B", Currency::USD, 1.0, "USD-OIS")
        .with_quantity(-10.0)
        .with_spot_id("SPOT-B");
    let mut second_a = a.clone();
    second_a.id = "another-position-a".into();
    second_a.quantity = 3.0;
    let market = usd_ois_market(as_of)?
        .insert_price("SPOT-A", MarketScalar::unitless(100.0)?)
        .insert_price("SPOT-B", MarketScalar::unitless(80.0)?)
        .insert_price("UNRELATED", MarketScalar::unitless(500.0)?)
        .insert_price("DIV-A", MarketScalar::unitless(0.02)?);
    let history = MarketHistory::new(
        as_of,
        [("SPOT-A", -0.1), ("SPOT-B", 0.2), ("UNRELATED", -0.3)]
            .into_iter()
            .enumerate()
            .map(|(i, (ticker, shift))| {
                MarketScenario::new(
                    date!(2023 - 12 - 28) + time::Duration::days(i as i64),
                    vec![RiskFactorShift {
                        factor: RiskFactorType::EquitySpot {
                            ticker: ticker.to_owned(),
                        },
                        shift,
                    }],
                )
                .with_id(format!("eq-{i}"))
            })
            .collect(),
    );

    let full = VarConfig::new(0.95, VarMethod::FullRevaluation);
    let taylor = VarConfig::new(0.95, VarMethod::TaylorApproximation).with_taylor_step(0.1);
    for (positions, expected) in [
        (vec![&a as &dyn Instrument, &b], vec![-160.0, -100.0, 0.0]),
        (vec![&b as &dyn Instrument], vec![-160.0, 0.0, 0.0]),
        (
            vec![&a as &dyn Instrument, &second_a],
            vec![-130.0, 0.0, 0.0],
        ),
    ] {
        for cfg in [&full, &taylor] {
            let actual = calculate_var_with_dispatch(
                &positions,
                &market,
                &history,
                as_of,
                cfg,
                PricingDispatch::FamilyDefault,
                None,
            )?;
            for (actual, expected) in actual.pnl_distribution.iter().zip(&expected) {
                assert!(
                    (actual - expected).abs() < 1e-9,
                    "{:?}: {actual} != {expected}",
                    cfg.method
                );
            }
        }
    }
    Ok(())
}

#[test]
fn taylor_quoted_equity_has_no_market_spot_sensitivity() -> Result<()> {
    let as_of = sample_as_of();
    let equity = Equity::new("position", "DISPLAY", Currency::USD, 1.0, "USD-OIS")
        .with_quantity(10.0)
        .with_spot_id("SPOT")
        .with_quoted_spot(120.0);
    let market = usd_ois_market(as_of)?.insert_price("SPOT", MarketScalar::unitless(100.0)?);
    let history = MarketHistory::new(
        as_of,
        vec![MarketScenario::new(
            as_of,
            vec![RiskFactorShift {
                factor: RiskFactorType::EquitySpot {
                    ticker: "SPOT".to_owned(),
                },
                shift: -0.5,
            }],
        )],
    );
    let result = calculate_var_with_dispatch(
        &[&equity as &dyn Instrument],
        &market,
        &history,
        as_of,
        &VarConfig::new(0.95, VarMethod::TaylorApproximation).with_taylor_step(0.1),
        PricingDispatch::FamilyDefault,
        None,
    )?;
    assert_eq!(result.pnl_distribution, vec![0.0]);
    Ok(())
}

#[test]
fn taylor_multifactor_instrument_accepts_empty_direction() -> Result<()> {
    let as_of = sample_as_of();
    let basket = finstack_quant_valuations::instruments::exotics::basket::Basket::example()?;
    let market = usd_ois_market(as_of)?
        .insert_price(
            "AAPL-SPOT",
            MarketScalar::price(finstack_quant_core::money::Money::new(
                100.0,
                Currency::USD,
            )?),
        )
        .insert_price(
            "UST10Y-PRICE",
            MarketScalar::price(finstack_quant_core::money::Money::new(
                100.0,
                Currency::USD,
            )?),
        );
    let history = MarketHistory::new(as_of, vec![MarketScenario::new(as_of, vec![])]);
    let result = calculate_var_with_dispatch(
        &[&basket as &dyn Instrument],
        &market,
        &history,
        as_of,
        &VarConfig::new(0.95, VarMethod::TaylorApproximation).with_taylor_step(0.1),
        PricingDispatch::FamilyDefault,
        None,
    )?;
    assert_eq!(result.pnl_distribution, vec![0.0]);
    Ok(())
}

#[test]
fn historical_vol_point_revaluation_matches_manual_surface() -> Result<()> {
    let as_of = sample_as_of();
    let option = EquityOption::european(EquityOptionParams {
        id: "call".into(),
        ticker: "DISPLAY".into(),
        strike: 105.0,
        expiry: date!(2025 - 01 - 01),
        quantity: 1.0,
        currency: Currency::USD,
        option_type: finstack_quant_models::types::OptionType::Call,
        discount_curve_id: "USD-OIS".into(),
    })?;
    let base_surface = VolSurface::builder("DISPLAY-VOL")
        .expiry_clock(act365f_clock(as_of))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.5, 1.5])
        .secondary_values(&[100.0, 110.0])
        .row(&[0.20, 0.23])
        .row(&[0.24, 0.25])
        .build()?;
    let manual_surface = VolSurface::builder("DISPLAY-VOL")
        .expiry_clock(act365f_clock(as_of))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.5, 1.5])
        .secondary_values(&[100.0, 110.0])
        .row(&[0.21, 0.23])
        .row(&[0.24, 0.23])
        .build()?;
    let market = usd_ois_market(as_of)?
        .insert_price("DISPLAY-SPOT", MarketScalar::unitless(100.0)?)
        .insert_price("EQUITY-DIVYIELD", MarketScalar::unitless(0.0)?)
        .insert_surface(base_surface);
    let manual_market = market.clone().insert_surface(manual_surface);
    let expected_pnl =
        option.value(&manual_market, as_of)?.amount() - option.value(&market, as_of)?.amount();
    let history = MarketHistory::new(
        as_of,
        vec![MarketScenario::new(
            as_of,
            vec![
                RiskFactorShift {
                    factor: RiskFactorType::ImpliedVol {
                        vol_surface_id: "DISPLAY-VOL".into(),
                        expiry_years: 0.5,
                        strike: 100.0,
                    },
                    shift: 0.01,
                },
                RiskFactorShift {
                    factor: RiskFactorType::ImpliedVol {
                        vol_surface_id: "DISPLAY-VOL".into(),
                        expiry_years: 1.5,
                        strike: 110.0,
                    },
                    shift: -0.02,
                },
            ],
        )],
    );
    let actual = calculate_var_with_dispatch(
        &[&option as &dyn Instrument],
        &market,
        &history,
        as_of,
        &VarConfig::new(0.95, VarMethod::FullRevaluation),
        PricingDispatch::FamilyDefault,
        None,
    )?;
    assert!((actual.pnl_distribution[0] - expected_pnl).abs() < 1e-12);
    assert_eq!(
        market.get_surface("DISPLAY-VOL")?.vols(),
        &[0.20, 0.23, 0.24, 0.25]
    );
    Ok(())
}

#[test]
fn taylor_vol_edge_stencil_requires_explicit_opt_in() -> Result<()> {
    let as_of = sample_as_of();
    let option = EquityOption::european(EquityOptionParams {
        id: "zero-vol-call".into(),
        ticker: "DISPLAY".into(),
        strike: 100.0,
        expiry: date!(2024 - 12 - 31), // 2024 is leap year: 365 days = exact T = 1.0 under Act365F
        quantity: 1.0,
        currency: Currency::USD,
        option_type: finstack_quant_models::types::OptionType::Call,
        discount_curve_id: "USD-ZERO".into(),
    })?;
    let zero_curve = DiscountCurve::builder("USD-ZERO")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots(vec![(0.0, 1.0), (2.0, 1.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()?;
    let surface = VolSurface::builder("DISPLAY-VOL")
        .expiry_clock(act365f_clock(as_of))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.5, 1.5])
        .secondary_values(&[90.0, 110.0])
        .row(&[0.0, 0.0])
        .row(&[0.0, 0.0])
        .build()?;
    let market = MarketContext::new()
        .insert(zero_curve)?
        .insert_price("DISPLAY-SPOT", MarketScalar::unitless(100.0)?)
        .insert_price("EQUITY-DIVYIELD", MarketScalar::unitless(0.0)?)
        .insert_surface(surface);
    // Uniform +0.15 vol shock across all four grid nodes from sigma = 0.0.
    // With S = K = 100, r = q = 0, T = 1.0 (Act365F on leap year 2024):
    //   C(sigma) = 100 * (2 * Phi(sigma/2) - 1)
    //   f'(0) = 100 * 0.15 / sqrt(2 * pi) = 5.984134206021491, f''(0) = 0.
    let history = MarketHistory::new(
        as_of,
        vec![MarketScenario::new(
            as_of,
            vec![
                RiskFactorShift {
                    factor: RiskFactorType::ImpliedVol {
                        vol_surface_id: "DISPLAY-VOL".into(),
                        expiry_years: 0.5,
                        strike: 90.0,
                    },
                    shift: 0.15,
                },
                RiskFactorShift {
                    factor: RiskFactorType::ImpliedVol {
                        vol_surface_id: "DISPLAY-VOL".into(),
                        expiry_years: 0.5,
                        strike: 110.0,
                    },
                    shift: 0.15,
                },
                RiskFactorShift {
                    factor: RiskFactorType::ImpliedVol {
                        vol_surface_id: "DISPLAY-VOL".into(),
                        expiry_years: 1.5,
                        strike: 90.0,
                    },
                    shift: 0.15,
                },
                RiskFactorShift {
                    factor: RiskFactorType::ImpliedVol {
                        vol_surface_id: "DISPLAY-VOL".into(),
                        expiry_years: 1.5,
                        strike: 110.0,
                    },
                    shift: 0.15,
                },
            ],
        )],
    );

    let rejected = calculate_var(
        &[&option],
        &market,
        &history,
        as_of,
        &VarConfig::new(0.95, VarMethod::TaylorApproximation).with_taylor_step(0.6),
        None,
        None,
    )
    .expect_err("vol boundary must reject without explicit opt-in");
    assert!(rejected.to_string().contains("allow_vol_edge_stencil"));

    let opted_in = calculate_var(
        &[&option],
        &market,
        &history,
        as_of,
        &VarConfig::new(0.95, VarMethod::TaylorApproximation)
            .with_taylor_step(0.6)
            .with_vol_edge_stencil(true),
        None,
        None,
    )?;
    // Independently computed cubic Newton forward stencil value at e = [0.2, 0.4, 0.6]
    // for ATM Black-Scholes C(sigma) = 100*(2*Phi(sigma/2)-1) with 0.15*x shock
    // (within 2.0e-6 of the exact analytic derivative 100*0.15/sqrt(2*pi) = 5.984134206021491).
    assert!(
        (opted_in.pnl_distribution[0] - 5.984_132_207_315_513).abs() < 1e-9,
        "expected ATM BS cubic forward Taylor 5.984132207315513, got {}",
        opted_in.pnl_distribution[0]
    );
    Ok(())
}

#[test]
fn directional_taylor_keeps_nonstandard_tenor_and_unrelated_curves() -> Result<()> {
    let as_of = sample_as_of();
    let mut usd = standard_bond("USD", as_of, date!(2028 - 01 - 01));
    usd.discount_curve_id = "USD-OIS".into();
    let mut eur = standard_bond("EUR-CURVE", as_of, date!(2028 - 01 - 01));
    eur.discount_curve_id = "EUR-OIS".into();
    let market = usd_ois_market(as_of)?.insert(
        DiscountCurve::builder("EUR-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (10.0, 0.8)])
            .day_count(DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()?,
    )?;
    let scenario = MarketScenario::new(
        as_of,
        vec![
            RiskFactorShift {
                factor: RiskFactorType::DiscountRate {
                    curve_id: "USD-OIS".into(),
                    tenor_years: 1.4,
                    grid_years: vec![1.4],
                },
                shift: 0.0005,
            },
            RiskFactorShift {
                factor: RiskFactorType::DiscountRate {
                    curve_id: "EUR-OIS".into(),
                    tenor_years: 2.3,
                    grid_years: vec![2.3],
                },
                shift: -0.0004,
            },
        ],
    );
    let history = MarketHistory::new(as_of, vec![scenario]);
    let taylor = calculate_var_with_dispatch(
        &[&usd, &eur],
        &market,
        &history,
        as_of,
        &VarConfig::new(0.95, VarMethod::TaylorApproximation).with_taylor_step(0.25),
        PricingDispatch::FamilyDefault,
        None,
    )?;
    let full = calculate_var_with_dispatch(
        &[&usd, &eur],
        &market,
        &history,
        as_of,
        &VarConfig::new(0.95, VarMethod::FullRevaluation),
        PricingDispatch::FamilyDefault,
        None,
    )?;
    // Independent offline Hagan-West MonotoneConvex DCF P&L for the two 4Y 5%
    // semiannual 30/360 bonds (2024-01-01..2028-01-01, USNY ModFol payment dates):
    //   USD-OIS (+5 bp parallel): -196.747234 USD
    //   EUR-OIS (-4 bp parallel): +163.661488 USD
    //   Portfolio P&L:             -33.085746 USD
    let expected_pnl = -33.085_745_83_f64;
    assert!(
        full.pnl_distribution[0].abs() > 1.0,
        "nonstandard-tenor P&L must be non-zero, got {}",
        full.pnl_distribution[0]
    );
    assert!(
        (full.pnl_distribution[0] - expected_pnl).abs() < 1e-3,
        "full={} vs offline reference {expected_pnl}",
        full.pnl_distribution[0]
    );
    assert!(
        (taylor.pnl_distribution[0] - full.pnl_distribution[0]).abs() < 1e-4,
        "taylor={} full={}",
        taylor.pnl_distribution[0],
        full.pnl_distribution[0]
    );
    Ok(())
}

#[test]
fn test_portfolio_var_with_diversification() -> Result<()> {
    let as_of = sample_as_of();
    let bond1 = standard_bond("BOND-5Y", as_of, date!(2029 - 01 - 01));
    let bond2 = standard_bond("BOND-2Y", as_of, date!(2026 - 01 - 01));
    let market = usd_ois_market(as_of)?;
    let scenario = |d: Date, shift: f64| {
        MarketScenario::new(
            d,
            vec![RiskFactorShift {
                factor: RiskFactorType::DiscountRate {
                    curve_id: CurveId::from("USD-OIS"),
                    tenor_years: 5.0,
                    grid_years: vec![5.0],
                },
                shift,
            }],
        )
    };
    let history = MarketHistory::new(
        as_of,
        vec![
            scenario(date!(2023 - 12 - 31), 0.0100),
            scenario(date!(2023 - 12 - 30), -0.0075),
            scenario(date!(2023 - 12 - 29), 0.0025),
            scenario(date!(2023 - 12 - 28), -0.0050),
        ],
    );
    let config = VarConfig::new(0.95, VarMethod::FullRevaluation);
    let v1 = calculate_var_with_dispatch(
        &[&bond1 as &dyn Instrument],
        &market,
        &history,
        as_of,
        &config,
        PricingDispatch::FamilyDefault,
        None,
    )?
    .var
    .expect("var1");
    let v2 = calculate_var_with_dispatch(
        &[&bond2 as &dyn Instrument],
        &market,
        &history,
        as_of,
        &config,
        PricingDispatch::FamilyDefault,
        None,
    )?
    .var
    .expect("var2");
    let portfolio_var = calculate_var_with_dispatch(
        &[&bond1 as &dyn Instrument, &bond2 as &dyn Instrument],
        &market,
        &history,
        as_of,
        &config,
        PricingDispatch::FamilyDefault,
        None,
    )?
    .var
    .expect("portfolio_var");

    // Independent offline Hagan-West MonotoneConvex DCF 95% historical VaR
    // (linear quantile p=0.05 over 4 sorted scenarios, USNY ModFol payment dates):
    //   5Y bond:   -4,224.571588 USD
    //   2Y bond:   -1,761.153022 USD
    //   Portfolio: -5,985.724610 USD
    assert!(
        (v1.abs() - 4_224.571_587_79).abs() < 1e-4,
        "v1={v1} vs offline reference"
    );
    assert!(
        (v2.abs() - 1_761.153_021_81).abs() < 1e-4,
        "v2={v2} vs offline reference"
    );
    assert!(
        (portfolio_var.abs() - 5_985.724_609_60).abs() < 1e-4,
        "portfolio_var={portfolio_var} vs offline reference"
    );
    assert!(portfolio_var.abs() <= v1.abs() + v2.abs() + 1e-6);
    Ok(())
}

#[test]
fn var_preserves_chronological_scenario_order_and_rejects_empty_history() -> Result<()> {
    let as_of = sample_as_of();
    let equity = Equity::new("POS", "POS", Currency::USD, 1.0, "USD-OIS")
        .with_quantity(10.0)
        .with_spot_id("POS-SPOT");
    let market = usd_ois_market(as_of)?.insert_price("POS-SPOT", MarketScalar::unitless(100.0)?);
    let config = VarConfig::new(0.95, VarMethod::FullRevaluation);

    let empty = calculate_var_with_dispatch(
        &[&equity],
        &market,
        &MarketHistory::new(as_of, vec![]),
        as_of,
        &config,
        PricingDispatch::FamilyDefault,
        None,
    )
    .expect_err("empty history must not report zero risk");
    assert!(empty.to_string().contains("at least one market scenario"));

    // Power-of-two shifts for exact binary floating-point arithmetic:
    // +12.5%, -25%, +6.25% on $1000 -> exact P&Ls [+125.0, -250.0, +62.5].
    let history = MarketHistory::new(
        as_of,
        vec![
            MarketScenario::new(
                date!(2023 - 12 - 28),
                vec![RiskFactorShift {
                    factor: RiskFactorType::EquitySpot {
                        ticker: "POS-SPOT".into(),
                    },
                    shift: 0.125,
                }],
            )
            .with_id("day-1"),
            MarketScenario::new(
                date!(2023 - 12 - 29),
                vec![RiskFactorShift {
                    factor: RiskFactorType::EquitySpot {
                        ticker: "POS-SPOT".into(),
                    },
                    shift: -0.25,
                }],
            )
            .with_id("day-2"),
            MarketScenario::new(
                date!(2023 - 12 - 30),
                vec![RiskFactorShift {
                    factor: RiskFactorType::EquitySpot {
                        ticker: "POS-SPOT".into(),
                    },
                    shift: 0.0625,
                }],
            )
            .with_id("day-3"),
        ],
    );
    let result = calculate_var(&[&equity], &market, &history, as_of, &config, None, None)?;
    assert_eq!(result.pnl_distribution, vec![-250.0, 62.5, 125.0]);
    assert_eq!(result.scenario_pnls.len(), 3);
    assert_eq!(result.scenario_pnls[0].id.as_deref(), Some("day-1"));
    assert_eq!(result.scenario_pnls[0].pnl, 125.0);
    assert_eq!(result.scenario_pnls[1].id.as_deref(), Some("day-2"));
    assert_eq!(result.scenario_pnls[1].pnl, -250.0);
    assert_eq!(result.scenario_pnls[2].id.as_deref(), Some("day-3"));
    assert_eq!(result.scenario_pnls[2].pnl, 62.5);
    Ok(())
}

#[test]
fn taylor_distinguishes_rate_grids_and_clears_shifts_between_scenarios() -> Result<()> {
    let as_of = sample_as_of();
    let bond = standard_bond("GRID", as_of, date!(2034 - 01 - 01));
    let market = usd_ois_market(as_of)?;
    let cfg = VarConfig::new(0.95, VarMethod::TaylorApproximation).with_taylor_step(0.5);
    let run = |scenarios: Vec<MarketScenario>| {
        calculate_var_with_dispatch(
            &[&bond],
            &market,
            &MarketHistory::new(as_of, scenarios),
            as_of,
            &cfg,
            PricingDispatch::FamilyDefault,
            None,
        )
    };
    let narrow = usd_ois_rate_scenario(as_of, 0.0001);
    let wide = MarketScenario::new(
        as_of,
        vec![RiskFactorShift {
            factor: RiskFactorType::DiscountRate {
                curve_id: "USD-OIS".into(),
                tenor_years: 5.0,
                grid_years: vec![1.0, 5.0, 15.0],
            },
            shift: 0.0001,
        }],
    );
    let a = run(vec![narrow.clone()])?.pnl_distribution[0];
    let b = run(vec![wide.clone()])?.pnl_distribution[0];
    assert!((a - b).abs() > 1.0);
    let combined = run(vec![
        narrow.clone(),
        wide,
        MarketScenario::new(as_of, vec![]),
        narrow,
    ])?;
    let mut expected = [a, b, 0.0, a];
    expected.sort_by(f64::total_cmp);
    assert_eq!(combined.pnl_distribution, expected);
    Ok(())
}
