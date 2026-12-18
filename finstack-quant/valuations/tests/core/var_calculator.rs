//! Historical VaR over built-in instruments.
//!
//! Bond references were tabulated offline in USD from semiannual 2,500
//! coupons and 100,000 redemption, rolled to USNY business days. Base
//! factors use the Hagan–West integrals of the two five-year forwards.
//! Triangular zero-rate shocks use the payment tenors. Taylor references
//! use analytical first and second derivatives, with USD 0.00002 allowed
//! for the production 1 bp stencil. VaR is the interpolated 5th percentile.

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
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::metrics::risk::var_calculator::calculate_var_with_dispatch;
use finstack_quant_valuations::metrics::risk::{
    MarketHistory, MarketScenario, RiskFactorShift, RiskFactorType, VarConfig, VarMethod,
};
use finstack_quant_valuations::pricer::PricingDispatch;
use finstack_quant_valuations::pricer::calculate_var;
use finstack_quant_valuations_test_support::volatility::act365f_clock;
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

/// Fixed-rate USD bond used by the VaR tests.
fn standard_bond(id: &str, as_of: Date, maturity: Date) -> Bond {
    Bond::fixed(
        id,
        Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
        finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
        as_of,
        maturity,
        finstack_quant_core::dates::StubKind::ShortFront,
        "USD-OIS",
    )
    .expect("standard_bond should build successfully")
}

/// Single-factor USD-OIS rate scenario.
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

/// Market history from `(date, shift)` pairs on the USD-OIS 5y node.
fn history_from_rate_shifts(as_of: Date, shifts: &[(Date, f64)]) -> MarketHistory {
    let scenarios = shifts
        .iter()
        .map(|(date, shift)| usd_ois_rate_scenario(*date, *shift))
        .collect();
    MarketHistory::new(as_of, shifts.len() as u32, scenarios)
}

fn history_from_scenarios(
    as_of: Date,
    window_days: u32,
    scenarios: Vec<MarketScenario>,
) -> MarketHistory {
    MarketHistory::new(as_of, window_days, scenarios)
}

#[test]
fn taylor_equity_pnl_uses_market_spot_ids_and_aggregates_shared_spots() -> Result<()> {
    use finstack_quant_valuations::instruments::equity::spot::Equity;

    let as_of = sample_as_of();
    let mut a = Equity::new("position-a", "DISPLAY-A", Currency::USD)
        .with_quantity(10.0)
        .with_spot_id("SPOT-A")
        .with_div_yield_id("DIV-A");
    a.discount_curve_id = "USD-OIS".into();
    let mut b = Equity::new("position-b", "DISPLAY-B", Currency::USD)
        .with_quantity(-10.0)
        .with_spot_id("SPOT-B");
    b.discount_curve_id = "USD-OIS".into();
    let mut second_a = a.clone();
    second_a.id = "another-position-a".into();
    second_a.quantity = Some(3.0);
    let market = usd_ois_market(as_of)?
        .insert_price(
            "SPOT-A",
            MarketScalar::unitless(100.0).expect("valid scalar"),
        )
        .insert_price(
            "SPOT-B",
            MarketScalar::unitless(80.0).expect("valid scalar"),
        )
        .insert_price(
            "UNRELATED",
            MarketScalar::unitless(500.0).expect("valid scalar"),
        )
        .insert_price("DIV-A", MarketScalar::unitless(0.02).expect("valid scalar"));
    let history = MarketHistory::new(
        as_of,
        1,
        [("SPOT-A", -0.1), ("SPOT-B", 0.2), ("UNRELATED", -0.3)]
            .into_iter()
            .map(|(ticker, shift)| {
                MarketScenario::new(
                    as_of,
                    vec![RiskFactorShift {
                        factor: RiskFactorType::EquitySpot {
                            ticker: ticker.to_owned(),
                        },
                        shift,
                    }],
                )
            })
            .collect(),
    );

    for (positions, expected) in [
        (vec![&a as &dyn Instrument, &b], vec![-160.0, -100.0, 0.0]),
        (vec![&b as &dyn Instrument], vec![-160.0, 0.0, 0.0]),
        (
            vec![&a as &dyn Instrument, &second_a],
            vec![-130.0, 0.0, 0.0],
        ),
    ] {
        for method in [VarMethod::FullRevaluation, VarMethod::TaylorApproximation] {
            let actual = calculate_var_with_dispatch(
                &positions,
                &market,
                &history,
                as_of,
                &VarConfig::var_95().with_method(method),
                PricingDispatch::InstrumentDefault,
                None,
            )?;
            assert_eq!(actual.pnl_distribution.len(), expected.len());
            for (actual, expected) in actual.pnl_distribution.iter().zip(&expected) {
                assert!(
                    (actual - expected).abs() < 1e-9,
                    "{method:?}: {actual} != {expected}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn taylor_quoted_equity_has_no_market_spot_sensitivity() -> Result<()> {
    let as_of = sample_as_of();
    let mut equity = finstack_quant_valuations::instruments::equity::spot::Equity::new(
        "position",
        "DISPLAY",
        Currency::USD,
    )
    .with_quantity(10.0)
    .with_spot_id("SPOT")
    .with_quoted_spot(120.0);
    equity.discount_curve_id = "USD-OIS".into();
    let market = usd_ois_market(as_of)?
        .insert_price("SPOT", MarketScalar::unitless(100.0).expect("valid scalar"));
    let history = MarketHistory::new(
        as_of,
        1,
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
        &VarConfig::var_95().with_method(VarMethod::TaylorApproximation),
        PricingDispatch::InstrumentDefault,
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
            MarketScalar::unitless(100.0).expect("valid scalar"),
        )
        .insert_price(
            "UST10Y-PRICE",
            MarketScalar::unitless(100.0).expect("valid scalar"),
        );
    let history = MarketHistory::new(as_of, 1, vec![MarketScenario::new(as_of, vec![])]);
    let result = calculate_var_with_dispatch(
        &[&basket as &dyn Instrument],
        &market,
        &history,
        as_of,
        &VarConfig::var_95().with_method(VarMethod::TaylorApproximation),
        PricingDispatch::InstrumentDefault,
        None,
    )
    .expect("empty direction has zero risk for a multi-asset basket");
    assert_eq!(result.pnl_distribution, vec![0.0]);
    Ok(())
}

#[test]
fn taylor_var_precomputes_sensitivities_in_constant_pricings_across_scenarios() -> Result<()> {
    use finstack_quant_valuations::instruments::equity::spot::Equity;
    use std::sync::atomic::Ordering;

    let as_of = sample_as_of();
    let equity = Equity::new("COUNTING-EQ", "EQ", Currency::USD).with_spot_id("SPOT-COUNT");
    let market = MarketContext::new().insert_price("SPOT-COUNT", MarketScalar::unitless(100.0)?);
    // One USD 100 share. Each observation pairs a relative spot move
    // with its independently known dollar gain or loss.
    let observations = [
        (-0.25, -25.0),
        (-0.24, -24.0),
        (-0.23, -23.0),
        (-0.22, -22.0),
        (-0.21, -21.0),
        (-0.2, -20.0),
        (-0.19, -19.0),
        (-0.18, -18.0),
        (-0.17, -17.0),
        (-0.16, -16.0),
        (-0.15, -15.0),
        (-0.14, -14.0),
        (-0.13, -13.0),
        (-0.12, -12.0),
        (-0.11, -11.0),
        (-0.1, -10.0),
        (-0.09, -9.0),
        (-0.08, -8.0),
        (-0.07, -7.0),
        (-0.06, -6.0),
        (-0.05, -5.0),
        (-0.04, -4.0),
        (-0.03, -3.0),
        (-0.02, -2.0),
        (-0.01, -1.0),
        (0.0, 0.0),
        (0.01, 1.0),
        (0.02, 2.0),
        (0.03, 3.0),
        (0.04, 4.0),
        (0.05, 5.0),
        (0.06, 6.0),
        (0.07, 7.0),
        (0.08, 8.0),
        (0.09, 9.0),
        (0.1, 10.0),
        (0.11, 11.0),
        (0.12, 12.0),
        (0.13, 13.0),
        (0.14, 14.0),
        (0.15, 15.0),
        (0.16, 16.0),
        (0.17, 17.0),
        (0.18, 18.0),
        (0.19, 19.0),
        (0.2, 20.0),
        (0.21, 21.0),
        (0.22, 22.0),
        (0.23, 23.0),
        (0.24, 24.0),
    ];
    let history = MarketHistory::new(
        as_of,
        50,
        observations
            .iter()
            .map(|&(shift, _)| {
                MarketScenario::new(
                    as_of,
                    vec![RiskFactorShift {
                        factor: RiskFactorType::EquitySpot {
                            ticker: "SPOT-COUNT".into(),
                        },
                        shift,
                    }],
                )
            })
            .collect(),
    );
    let (dispatch, calls) = super::counted_dispatch(&equity);
    for (method, dispatch) in [
        (VarMethod::TaylorApproximation, dispatch),
        (
            VarMethod::FullRevaluation,
            PricingDispatch::InstrumentDefault,
        ),
    ] {
        let result = calculate_var_with_dispatch(
            &[&equity],
            &market,
            &history,
            as_of,
            &VarConfig::var_95().with_method(method),
            dispatch,
            None,
        )?;
        assert_eq!(result.pnl_distribution.len(), observations.len());
        for (actual, (_, expected)) in result.pnl_distribution.iter().zip(observations) {
            assert!(
                (actual - expected).abs() < 1e-9,
                "{method:?}: {actual} vs {expected}"
            );
        }
    }
    assert!((1..=5).contains(&calls.load(Ordering::Relaxed)));
    Ok(())
}

/// Taylor VaR carries the second-order spot term for a convex instrument.
///
/// The one-year at-the-money call and market are the fixture of
/// `fd_greeks::combined_greeks_reuse_only_identical_seeded_prices`, whose
/// independently tabulated (Python `math.erfc`) Greeks under the same 1% spot
/// stencil are delta 0.5496986551607002 per USD of spot and gamma
/// 0.01583189114197836 per USD squared. A 2% relative spot move is USD 2, so
/// by hand:
///
/// ```text
/// +2%:  0.5496986551607002 x 2 + 0.5 x 0.01583189114197836 x 4 =  1.131061092605357
/// -2%: -0.5496986551607002 x 2 + 0.5 x 0.01583189114197836 x 4 = -1.0677335280374436
/// ```
///
/// A delta-only expansion would give +/-1.0993973103214004, USD 0.0317 away.
/// The two Greek references carry 1e-9 each, which scales to under USD 1e-8.
#[test]
fn taylor_var_includes_spot_gamma_for_a_convex_instrument() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let option = super::fd_greeks::call();
    let market = super::fd_greeks::market(0.25);
    let history = MarketHistory::new(
        as_of,
        2,
        [-0.02, 0.02]
            .into_iter()
            .map(|shift| {
                MarketScenario::new(
                    as_of,
                    vec![RiskFactorShift {
                        factor: RiskFactorType::EquitySpot {
                            ticker: "EQ-SPOT".into(),
                        },
                        shift,
                    }],
                )
            })
            .collect(),
    );
    let taylor = calculate_var_with_dispatch(
        &[&option as &dyn Instrument],
        &market,
        &history,
        as_of,
        &VarConfig::var_95().with_method(VarMethod::TaylorApproximation),
        PricingDispatch::InstrumentDefault,
        None,
    )?;

    // The distribution is reported in ascending order: the down move first.
    assert_eq!(taylor.pnl_distribution.len(), 2);
    let (down, up) = (taylor.pnl_distribution[0], taylor.pnl_distribution[1]);
    assert!((down - (-1.067_733_528_037_443_6)).abs() < 1e-8, "{down}");
    assert!((up - 1.131_061_092_605_357).abs() < 1e-8, "{up}");
    Ok(())
}

#[test]
fn historical_vol_point_revaluation_matches_european_call_reference() -> Result<()> {
    let as_of = sample_as_of();
    let option =
        finstack_quant_valuations::instruments::equity::equity_option::EquityOption::european(
            "call",
            "DISPLAY",
            105.0,
            date!(2025 - 01 - 01),
            1.0,
            Currency::USD,
            finstack_quant_models::types::OptionType::Call,
        )?;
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
    let market = usd_ois_market(as_of)?
        .insert_price(
            "DISPLAY-SPOT",
            MarketScalar::unitless(100.0).expect("valid scalar"),
        )
        .insert_price(
            "EQUITY-DIVYIELD",
            MarketScalar::unitless(0.0).expect("valid scalar"),
        )
        .insert_surface(base_surface);
    let history = MarketHistory::new(
        as_of,
        1,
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
        &VarConfig::var_95(),
        PricingDispatch::InstrumentDefault,
        None,
    )?;
    // Offline Black–Scholes reference (erfc), spot 100, K 105, expiry
    // 366/365, discount 0.9694072808415792. Vols at K are interpolated
    // between 21.5% and 24.5% before, 22% and 23.5% after the shocks.
    assert_eq!(actual.pnl_distribution.len(), 1);
    assert!((actual.pnl_distribution[0] - (-0.1014435047105593)).abs() < 1e-12);
    assert_eq!(
        market.get_surface("DISPLAY-VOL")?.vols(),
        &[0.20, 0.23, 0.24, 0.25]
    );
    Ok(())
}

#[test]
fn test_taylor_method_matches_full_revaluation_small_shifts() -> Result<()> {
    let as_of = sample_as_of();
    let bond = standard_bond("TEST-BOND", as_of, date!(2029 - 01 - 01));
    let base_market = usd_ois_market(as_of)?;
    let history = history_from_rate_shifts(
        as_of,
        &[
            (date!(2023 - 12 - 31), 0.0005),
            (date!(2023 - 12 - 30), -0.0003),
            (date!(2023 - 12 - 29), 0.0002),
        ],
    );
    let full_config = VarConfig::var_95();
    let taylor_config = VarConfig::var_95().with_method(VarMethod::TaylorApproximation);

    let full = calculate_var_with_dispatch(
        &[&bond as &dyn Instrument],
        &base_market,
        &history,
        as_of,
        &full_config,
        PricingDispatch::InstrumentDefault,
        None,
    )?;
    let taylor = calculate_var_with_dispatch(
        &[&bond as &dyn Instrument],
        &base_market,
        &history,
        as_of,
        &taylor_config,
        PricingDispatch::InstrumentDefault,
        None,
    )?;

    assert!((full.var - (-210.4002711678)).abs() < 1e-7);
    assert!((taylor.var - (-210.4000652562)).abs() < 0.00002);
    Ok(())
}

/// The USD-OIS five-year node rises by five basis points.
#[test]
fn taylor_shift_convention_uses_decimal_rates() -> Result<()> {
    let as_of = sample_as_of();
    let bond = standard_bond("LINEAR-BOND", as_of, date!(2029 - 01 - 01));
    let base_market = usd_ois_market(as_of)?;
    let shift_decimal = 0.0005;
    let history = history_from_rate_shifts(as_of, &[(date!(2023 - 12 - 31), shift_decimal)]);

    // Full revaluation: direct repricing under shifted curve
    let full_config = VarConfig::var_95();
    let full_result = calculate_var_with_dispatch(
        &[&bond as &dyn Instrument],
        &base_market,
        &history,
        as_of,
        &full_config,
        PricingDispatch::InstrumentDefault,
        None,
    )?;

    let taylor_config = VarConfig::var_95().with_method(VarMethod::TaylorApproximation);
    let taylor_result = calculate_var_with_dispatch(
        &[&bond as &dyn Instrument],
        &base_market,
        &history,
        as_of,
        &taylor_config,
        PricingDispatch::InstrumentDefault,
        None,
    )?;

    assert_eq!(full_result.pnl_distribution.len(), 1);
    assert_eq!(taylor_result.pnl_distribution.len(), 1);
    assert!((full_result.pnl_distribution[0] - (-223.8230550671)).abs() < 1e-7);
    assert!((taylor_result.pnl_distribution[0] - (-223.8228278925)).abs() < 0.00002);
    Ok(())
}

#[test]
fn test_var_calculation_simple_bond() -> Result<()> {
    let as_of = sample_as_of();

    let bond = standard_bond("TEST-BOND", as_of, date!(2029 - 01 - 01));
    let base_market = usd_ois_market(as_of)?;

    let history = history_from_rate_shifts(
        as_of,
        &[
            (date!(2023 - 12 - 31), 0.0050),
            (date!(2023 - 12 - 30), -0.0030),
            (date!(2023 - 12 - 29), 0.0010),
        ],
    );
    let result = calculate_var(
        &[&bond as &dyn Instrument],
        &base_market,
        &history,
        as_of,
        None,
        None,
        None,
    )?;
    let explicit_defaults = calculate_var(
        &[&bond],
        &base_market,
        &history,
        as_of,
        Some(VarConfig::var_95()),
        Some("default"),
        None,
    )?;
    assert_eq!(result, explicit_defaults);

    assert_eq!(result.num_scenarios, 3);
    assert_eq!(result.pnl_distribution.len(), 3);
    assert!((result.var - (-2037.0197084800)).abs() < 1e-7);
    assert!(result.expected_shortfall <= result.var);
    for (actual, expected) in
        result
            .pnl_distribution
            .iter()
            .zip([-2213.6777999092, -447.0968856175, 1354.5485662894])
    {
        assert!((actual - expected).abs() < 1e-7);
    }
    Ok(())
}

#[test]
fn test_var_empty_history_is_rejected_for_non_empty_portfolio() -> Result<()> {
    let as_of = sample_as_of();
    let bond = standard_bond("TEST-BOND", as_of, date!(2029 - 01 - 01));
    let base_market = usd_ois_market(as_of)?;
    let history = history_from_scenarios(as_of, 0, vec![]);
    let config = VarConfig::var_95();

    let error = calculate_var_with_dispatch(
        &[&bond as &dyn Instrument],
        &base_market,
        &history,
        as_of,
        &config,
        PricingDispatch::InstrumentDefault,
        None,
    )
    .expect_err("empty history must not report zero risk");
    assert!(error.to_string().contains("at least one market scenario"));
    Ok(())
}

#[test]
fn test_portfolio_var_with_diversification() -> Result<()> {
    let as_of = sample_as_of();

    let bond1 = standard_bond("BOND-5Y", as_of, date!(2029 - 01 - 01));
    let bond2 = standard_bond("BOND-2Y", as_of, date!(2026 - 01 - 01));

    let market = usd_ois_market(as_of)?;
    // Opposite moves of the 2y and 5y nodes make the portfolio less
    // exposed than the long bond alone. Both positions carry risk.
    let history = MarketHistory::new(
        as_of,
        4,
        [
            (date!(2023 - 12 - 31), 0.0100, -0.0075),
            (date!(2023 - 12 - 30), -0.0075, 0.0100),
            (date!(2023 - 12 - 29), 0.0025, -0.0050),
            (date!(2023 - 12 - 28), -0.0050, 0.0025),
        ]
        .into_iter()
        .map(|(date, five_year, two_year)| {
            let mut scenario = usd_ois_rate_scenario(date, five_year);
            scenario.shifts.push(RiskFactorShift {
                factor: RiskFactorType::DiscountRate {
                    curve_id: "USD-OIS".into(),
                    tenor_years: 2.0,
                    grid_years: finstack_quant_valuations::metrics::STANDARD_BUCKETS_YEARS.to_vec(),
                },
                shift: two_year,
            });
            scenario
        })
        .collect(),
    );
    for (positions, expected) in [
        (vec![&bond1 as &dyn Instrument], -3817.4615545097),
        (vec![&bond2 as &dyn Instrument], -1703.9327697083),
        (vec![&bond1 as &dyn Instrument, &bond2], -2426.3856443899),
    ] {
        let result = calculate_var_with_dispatch(
            &positions,
            &market,
            &history,
            as_of,
            &VarConfig::var_95(),
            PricingDispatch::InstrumentDefault,
            None,
        )?;
        assert!(
            (result.var - expected).abs() < 1e-7,
            "{} vs {expected}",
            result.var
        );
    }
    Ok(())
}

#[test]
fn taylor_distinguishes_rate_grids_and_clears_shifts_between_scenarios() -> Result<()> {
    let as_of = sample_as_of();
    let bond = standard_bond("GRID", as_of, date!(2034 - 01 - 01));
    let market = usd_ois_market(as_of)?;
    let run = |scenarios: Vec<MarketScenario>| {
        calculate_var_with_dispatch(
            &[&bond],
            &market,
            &MarketHistory::new(as_of, scenarios.len() as u32, scenarios),
            as_of,
            &VarConfig::var_95().with_method(VarMethod::TaylorApproximation),
            PricingDispatch::InstrumentDefault,
            None,
        )
    };
    let narrow = usd_ois_rate_scenario(as_of, 0.0001);
    // Same 5Y centre, but now the 10Y discount knot is inside the right wing.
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
    assert!((a - (-4.2314890251)).abs() < 0.00002);
    assert!((b - (-49.0905038722)).abs() < 0.00002);
    let combined = run(vec![
        narrow.clone(),
        wide,
        MarketScenario::new(as_of, vec![]),
        narrow,
    ])?;
    assert_eq!(combined.pnl_distribution.len(), 4);
    for (actual, expected) in
        combined
            .pnl_distribution
            .iter()
            .zip([-49.0905038722, -4.2314890251, -4.2314890251, 0.0])
    {
        assert!((actual - expected).abs() < 0.00002);
    }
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
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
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
    let history = MarketHistory::new(as_of, 1, vec![scenario]);
    let taylor = calculate_var_with_dispatch(
        &[&usd, &eur],
        &market,
        &history,
        as_of,
        &VarConfig::var_95().with_method(VarMethod::TaylorApproximation),
        PricingDispatch::InstrumentDefault,
        None,
    )?;
    let full = calculate_var_with_dispatch(
        &[&usd, &eur],
        &market,
        &history,
        as_of,
        &VarConfig::var_95(),
        PricingDispatch::InstrumentDefault,
        None,
    )?;
    assert_eq!(taylor.pnl_distribution.len(), 1);
    assert_eq!(full.pnl_distribution.len(), 1);
    assert!((full.pnl_distribution[0] - (-33.0857458347)).abs() < 1e-7);
    assert!((taylor.pnl_distribution[0] - (-33.0856871101)).abs() < 0.00002);
    Ok(())
}
