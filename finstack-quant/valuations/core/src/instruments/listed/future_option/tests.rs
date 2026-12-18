use super::*;
use crate::instruments::pricing_overrides::ModelConfig;
use crate::instruments::{GreekBumps, OptionGreekKind, OptionGreeksRequest, Position};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use time::macros::date;

fn market(rate: f64) -> MarketContext {
    MarketContext::new()
        .insert(
            DiscountCurve::flat("USD-OIS", date!(2026 - 01 - 01), rate, DayCount::Act365F)
                .expect("discount curve"),
        )
        .expect("insert market curve")
}

fn option(model: FutureOptionModel, option_type: OptionType) -> FutureOptionTerms {
    FutureOptionTerms::builder()
        .underlying("TEST-Z6".to_string())
        .futures_price(100.0)
        .strike(100.0)
        .contracts(1.0)
        .multiplier(10.0)
        .currency(Currency::USD)
        .option_type(option_type)
        .position(Position::Long)
        .exercise_style(ExerciseStyle::European)
        .expiry(date!(2027 - 01 - 01))
        .settlement(FutureOptionSettlement::Cash {
            payment_date: date!(2027 - 01 - 01),
        })
        .model(model)
        .premium_style(FutureOptionPremiumStyle::PremiumPaid)
        .day_count(DayCount::Act365F)
        .discount_curve_id(CurveId::new("USD-OIS"))
        .build()
        .expect("option")
}

/// Test volatility in the model's units: 20% lognormal or 5 price points normal.
fn vol(model: FutureOptionModel) -> Option<f64> {
    Some(match model {
        FutureOptionModel::Black76 => 0.20,
        FutureOptionModel::Normal => 5.0,
    })
}

#[test]
fn put_call_parity_holds_for_black_and_normal() {
    let config = ModelConfig::default();
    let market = market(0.05);
    let as_of = date!(2026 - 01 - 01);
    for model in [FutureOptionModel::Black76, FutureOptionModel::Normal] {
        let call = option(model, OptionType::Call)
            .npv_raw(
                &InstrumentId::new("TEST-FOP"),
                &config,
                vol(model),
                &market,
                as_of,
            )
            .expect("call");
        let put = option(model, OptionType::Put)
            .npv_raw(
                &InstrumentId::new("TEST-FOP"),
                &config,
                vol(model),
                &market,
                as_of,
            )
            .expect("put");
        assert!((call - put).abs() < 1e-10);
    }
}

#[test]
fn normal_atm_matches_closed_form() {
    let market = market(0.0);
    let as_of = date!(2026 - 01 - 01);
    let option = option(FutureOptionModel::Normal, OptionType::Call);
    // One-year Bachelier ATM premium in USD for a ten-unit position.
    let expected = 19.947_114_020_071_638;
    let actual = option
        .npv_raw(
            &InstrumentId::new("TEST-FOP"),
            &ModelConfig::default(),
            vol(FutureOptionModel::Normal),
            &market,
            as_of,
        )
        .expect("normal pv");
    assert!((actual - expected).abs() < 1e-10 * expected);
}

#[test]
fn futures_style_value_is_pnl_against_reference_quote() {
    let config = ModelConfig::default();
    let market = market(0.05);
    let as_of = date!(2026 - 01 - 01);
    let premium_paid = option(FutureOptionModel::Black76, OptionType::Call);
    let mut futures_style = premium_paid.clone();
    futures_style.premium_style = FutureOptionPremiumStyle::FuturesStyle;
    let paid = premium_paid
        .npv_raw(
            &InstrumentId::new("TEST-FOP"),
            &config,
            vol(FutureOptionModel::Black76),
            &market,
            as_of,
        )
        .expect("paid");
    let undiscounted_quote = futures_style
        .live_unit_price(
            &market,
            as_of,
            futures_style.futures_price,
            0.20,
            &config,
            401,
        )
        .expect("undiscounted quote");
    // Offline Black-76 ATM call, 20% over a year and 5% continuous
    // discounting. The paid premium covers ten units, the quote one.
    assert!((paid - 75.770_821_464_272_8).abs() < 1e-10);
    assert!((undiscounted_quote - 7.965_567_455_405_804).abs() < 1e-10);

    futures_style.option_reference_price = Some(7.965_567_455_405_804);
    let pnl = futures_style
        .npv_raw(
            &InstrumentId::new("TEST-FOP"),
            &config,
            vol(FutureOptionModel::Black76),
            &market,
            as_of,
        )
        .expect("margined pnl");
    assert!(pnl.abs() < 1e-10);
}

#[test]
fn futures_style_requires_reference_quote() {
    let mut terms = option(FutureOptionModel::Black76, OptionType::Call);
    terms.premium_style = FutureOptionPremiumStyle::FuturesStyle;
    assert!(terms.validate().is_err());
}

#[test]
fn black_greeks_keep_bumped_futures_prices_positive() {
    let config = ModelConfig::default();
    let market = market(0.0);
    let as_of = date!(2026 - 01 - 01);
    let mut terms = option(FutureOptionModel::Black76, OptionType::Call);
    terms.futures_price = 1.0e-8;
    terms.strike = 1.0e-8;
    assert!(
        terms
            .cash_delta(&config, vol(FutureOptionModel::Black76), &market, as_of)
            .expect("delta")
            .is_finite()
    );
    assert!(
        terms
            .cash_gamma(&config, vol(FutureOptionModel::Black76), &market, as_of)
            .expect("gamma")
            .is_finite()
    );
}

#[test]
fn american_normal_lattice_does_not_undervalue_european() {
    let config = ModelConfig {
        tree_steps: Some(400),
        ..ModelConfig::default()
    };
    let market = market(0.08);
    let as_of = date!(2026 - 01 - 01);
    let mut european = option(FutureOptionModel::Normal, OptionType::Put);
    european.settlement = FutureOptionSettlement::Future {
        underlying_last_trading_date: european.expiry,
        underlying_settlement_date: european.expiry,
        underlying_settlement_price: None,
    };
    let mut american = european.clone();
    american.exercise_style = ExerciseStyle::American;
    let european_pv = european
        .npv_raw(
            &InstrumentId::new("TEST-FOP"),
            &config,
            vol(FutureOptionModel::Normal),
            &market,
            as_of,
        )
        .expect("european");
    let american_pv = american
        .npv_raw(
            &InstrumentId::new("TEST-FOP"),
            &config,
            vol(FutureOptionModel::Normal),
            &market,
            as_of,
        )
        .expect("american");
    // The even-step additive tree can exercise early at positive rates.
    assert!(american_pv > european_pv);
}

#[test]
fn delivered_future_keeps_directional_delta_after_exercise() {
    let config = ModelConfig::default();
    let market = market(0.0);
    let mut option = option(FutureOptionModel::Black76, OptionType::Call);
    option.expiry = date!(2026 - 06 - 01);
    option.futures_price = 104.0;
    option.strike = 100.0;
    option.settlement = FutureOptionSettlement::Future {
        underlying_last_trading_date: date!(2026 - 12 - 30),
        underlying_settlement_date: date!(2026 - 12 - 31),
        underlying_settlement_price: None,
    };
    option.exercise =
        Some(FutureOptionExercise::new(date!(2026 - 06 - 01), 102.0).expect("exercise"));
    let as_of = date!(2026 - 06 - 02);
    assert_eq!(
        option
            .npv_raw(
                &InstrumentId::new("TEST-FOP"),
                &config,
                None,
                &market,
                as_of
            )
            .expect("pnl"),
        40.0
    );
    assert_eq!(
        option
            .cash_delta(&config, None, &market, as_of)
            .expect("delta"),
        10.0
    );
}

#[test]
fn live_option_requires_market_quote_implied_volatility() {
    let market = market(0.0);
    let option = option(FutureOptionModel::Black76, OptionType::Call);
    let error = option
        .npv_raw(
            &InstrumentId::new("TEST-FOP"),
            &ModelConfig::default(),
            None,
            &market,
            date!(2026 - 01 - 01),
        )
        .expect_err("live option without a volatility quote");
    assert!(
        error
            .to_string()
            .contains("instrument_pricing_overrides.market_quotes.implied_volatility")
    );
}

#[test]
fn terms_reject_retired_volatility_key() {
    let mut value = serde_json::to_value(FutureOptionTerms::example().expect("example"))
        .expect("serialize terms");
    // schema-rejection-test
    value["volatility"] = serde_json::json!(0.2);
    let error = serde_json::from_value::<FutureOptionTerms>(value)
        .expect_err("retired terms.volatility must be rejected");
    assert!(error.to_string().contains("unknown field"), "{error}");
}

#[test]
fn expiry_requires_official_observation_across_pv_and_greeks() {
    let config = ModelConfig::default();
    let market = market(0.0);
    let option = option(FutureOptionModel::Normal, OptionType::Call);
    let error = option
        .npv_raw(
            &InstrumentId::new("TEST-FOP"),
            &config,
            vol(FutureOptionModel::Normal),
            &market,
            option.expiry,
        )
        .expect_err("missing expiry observation on PV");
    assert!(
        error
            .to_string()
            .contains("requires an exercise/expiry observation")
    );
    for res in [
        option.cash_delta(
            &config,
            vol(FutureOptionModel::Normal),
            &market,
            option.expiry,
        ),
        option.cash_gamma(
            &config,
            vol(FutureOptionModel::Normal),
            &market,
            option.expiry,
        ),
        option.cash_vega(
            &config,
            vol(FutureOptionModel::Normal),
            &market,
            option.expiry,
        ),
        option.cash_theta(
            &config,
            vol(FutureOptionModel::Normal),
            &market,
            option.expiry,
        ),
    ] {
        let err = res.expect_err("missing expiry observation on Greek");
        assert!(
            err.to_string()
                .contains("requires an exercise/expiry observation"),
            "{err}"
        );
    }

    // Past terminal settlement date returns 0 across PV and Greeks.
    let past = date!(2027 - 01 - 02);
    assert_eq!(
        option
            .npv_raw(&InstrumentId::new("TEST-FOP"), &config, None, &market, past)
            .expect("past terminal PV"),
        0.0
    );
    assert_eq!(
        option
            .cash_delta(&config, None, &market, past)
            .expect("past terminal delta"),
        0.0
    );
    assert_eq!(
        option
            .cash_gamma(&config, None, &market, past)
            .expect("past terminal gamma"),
        0.0
    );
    assert_eq!(
        option
            .cash_vega(&config, None, &market, past)
            .expect("past terminal vega"),
        0.0
    );
    assert_eq!(
        option
            .cash_theta(&config, None, &market, past)
            .expect("past terminal theta"),
        0.0
    );
}

#[test]
fn fixed_date_cash_american_matches_european_and_recorded_exercise() {
    let config = ModelConfig::default();
    let as_of = date!(2026 - 01 - 01);
    let id = InstrumentId::new("CASH-SETTLEMENT");
    for model in [FutureOptionModel::Black76, FutureOptionModel::Normal] {
        for kind in [OptionType::Call, OptionType::Put] {
            // Offline zero-volatility cash settlements. USD 100 paid at
            // 365 or 396 ACT/365F days vs a futures quote of 1.25.
            for (rate, payment_date, long, short) in [
                (
                    -0.05,
                    date!(2027 - 01 - 01),
                    105.127_109_637_602_42,
                    -105.127_109_637_602_42,
                ),
                (
                    -0.05,
                    date!(2027 - 02 - 01),
                    105.574_489_072_137_62,
                    -105.574_489_072_137_62,
                ),
                (0.0, date!(2027 - 01 - 01), 100.0, -100.0),
                (0.0, date!(2027 - 02 - 01), 100.0, -100.0),
                (
                    0.05,
                    date!(2027 - 01 - 01),
                    95.122_942_450_071_4,
                    -95.122_942_450_071_4,
                ),
                (
                    0.05,
                    date!(2027 - 02 - 01),
                    94.719_852_190_495_9,
                    -94.719_852_190_495_9,
                ),
            ] {
                let market = market(rate);
                for (premium_style, position, expected) in [
                    (FutureOptionPremiumStyle::PremiumPaid, Position::Long, long),
                    (
                        FutureOptionPremiumStyle::PremiumPaid,
                        Position::Short,
                        short,
                    ),
                    (FutureOptionPremiumStyle::FuturesStyle, Position::Long, 87.5),
                    (
                        FutureOptionPremiumStyle::FuturesStyle,
                        Position::Short,
                        -87.5,
                    ),
                ] {
                    let mut terms = option(model, kind);
                    terms.futures_price = if kind == OptionType::Call {
                        110.0
                    } else {
                        90.0
                    };
                    terms.position = position;
                    terms.premium_style = premium_style;
                    terms.option_reference_price = Some(1.25);
                    terms.settlement = FutureOptionSettlement::Cash { payment_date };
                    for sigma in [0.0, 1e-10, vol(model).expect("vol")] {
                        terms.exercise_style = ExerciseStyle::European;
                        let european = terms
                            .npv_raw(&id, &config, Some(sigma), &market, as_of)
                            .expect("European");
                        terms.exercise_style = ExerciseStyle::American;
                        let american = terms
                            .npv_raw(&id, &config, Some(sigma), &market, as_of)
                            .expect("American");
                        assert!((american - european).abs() < 1e-12);
                        if sigma == 0.0 {
                            assert!((american - expected).abs() < 1e-10);
                            let mut exercised = terms.clone();
                            exercised.exercise = Some(
                                FutureOptionExercise::new(as_of, terms.futures_price)
                                    .expect("exercise"),
                            );
                            let settled = exercised
                                .npv_raw(&id, &config, None, &market, as_of)
                                .expect("recorded");
                            assert!((settled - american).abs() < 1e-12);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn future_delivery_american_zero_vol_retains_exercise_economics() {
    let config = ModelConfig::default();
    let as_of = date!(2026 - 01 - 01);
    let id = InstrumentId::new("FUTURE-DELIVERY");
    for model in [FutureOptionModel::Black76, FutureOptionModel::Normal] {
        for kind in [OptionType::Call, OptionType::Put] {
            // One-year zero-volatility delivery at a ten point intrinsic.
            // Negative rates favor deferral, positive rates immediate exercise.
            for (rate, premium_style, expected, expected_european) in [
                (
                    -0.05,
                    FutureOptionPremiumStyle::PremiumPaid,
                    105.127_109_637_602_42,
                    105.127_109_637_602_42,
                ),
                (0.0, FutureOptionPremiumStyle::PremiumPaid, 100.0, 100.0),
                (
                    0.05,
                    FutureOptionPremiumStyle::PremiumPaid,
                    100.0,
                    95.122_942_450_071_4,
                ),
                (-0.05, FutureOptionPremiumStyle::FuturesStyle, 87.5, 87.5),
                (0.0, FutureOptionPremiumStyle::FuturesStyle, 87.5, 87.5),
                (0.05, FutureOptionPremiumStyle::FuturesStyle, 87.5, 87.5),
            ] {
                let market = market(rate);
                let mut terms = option(model, kind);
                terms.futures_price = if kind == OptionType::Call {
                    110.0
                } else {
                    90.0
                };
                terms.premium_style = premium_style;
                terms.option_reference_price = Some(1.25);
                terms.settlement = FutureOptionSettlement::Future {
                    underlying_last_trading_date: date!(2027 - 02 - 01),
                    underlying_settlement_date: date!(2027 - 02 - 02),
                    underlying_settlement_price: None,
                };
                let european = terms
                    .npv_raw(&id, &config, Some(0.0), &market, as_of)
                    .expect("European");
                terms.exercise_style = ExerciseStyle::American;
                let american = terms
                    .npv_raw(&id, &config, Some(0.0), &market, as_of)
                    .expect("American");
                let tiny = terms
                    .npv_raw(&id, &config, Some(1e-6), &market, as_of)
                    .expect("tiny sigma");
                assert!((european - expected_european).abs() < 1e-10);
                assert!((american - expected).abs() < 1e-10);
                assert!(
                    (american - tiny).abs() < 1e-5,
                    "{model:?}: zero={american}, tiny={tiny}"
                );
                assert!(american >= european - 1e-10);
            }
        }
    }
}

#[test]
fn delivered_future_delta_stops_when_official_settlement_fixes_the_mark() {
    let config = ModelConfig::default();
    let market = market(0.0);
    let id = InstrumentId::new("DELIVERED");
    // Ten USD per price point on a strike of 100. The delivered future
    // trades at 105 and settles at 108 irrespective of the exercise mark.
    for (kind, position, official_exercise, live_delta, live_usd, fixed_usd) in [
        (OptionType::Call, Position::Long, 110.0, 10.0, 50.0, 80.0),
        (
            OptionType::Call,
            Position::Short,
            110.0,
            -10.0,
            -50.0,
            -80.0,
        ),
        (OptionType::Put, Position::Long, 90.0, -10.0, -50.0, -80.0),
        (OptionType::Put, Position::Short, 90.0, 10.0, 50.0, 80.0),
    ] {
        let mut terms = option(FutureOptionModel::Black76, kind);
        terms.position = position;
        terms.expiry = date!(2026 - 06 - 01);
        terms.futures_price = 105.0;
        terms.exercise =
            Some(FutureOptionExercise::new(terms.expiry, official_exercise).expect("exercise"));
        terms.settlement = FutureOptionSettlement::Future {
            underlying_last_trading_date: date!(2026 - 06 - 05),
            underlying_settlement_date: date!(2026 - 06 - 10),
            underlying_settlement_price: Some(108.0),
        };
        for (as_of, expected_delta, expected_usd) in [
            (date!(2026 - 06 - 04), live_delta, live_usd),
            (date!(2026 - 06 - 05), live_delta, live_usd),
            (date!(2026 - 06 - 06), 0.0, fixed_usd),
            (date!(2026 - 06 - 10), 0.0, fixed_usd),
            (date!(2026 - 06 - 11), 0.0, 0.0),
        ] {
            let pv = terms
                .npv_raw(&id, &config, None, &market, as_of)
                .expect("delivered future");
            let delta = terms
                .cash_delta(&config, None, &market, as_of)
                .expect("delta");
            assert_eq!(pv, expected_usd);
            assert_eq!(delta, expected_delta);
        }
        if let FutureOptionSettlement::Future {
            underlying_settlement_price,
            ..
        } = &mut terms.settlement
        {
            *underlying_settlement_price = None;
        }
        assert!(
            terms
                .cash_delta(&config, None, &market, date!(2026 - 06 - 06))
                .is_err()
        );
        assert!(
            terms
                .npv_raw(&id, &config, None, &market, date!(2026 - 06 - 06))
                .is_err()
        );
    }
}

#[test]
fn non_positive_discount_factor_is_rejected() {
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};

    let base_date = date!(2026 - 01 - 01);
    let as_of = date!(2026 - 07 - 02);
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots([(0.0, 1.0), (0.5, 1.0e-200), (1.0, 1.0e200)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .day_count(DayCount::Act365F)
        .build()
        .expect("curve");
    let bad_market = MarketContext::new().insert(curve).expect("insert");
    let terms = option(FutureOptionModel::Black76, OptionType::Call);
    let err = terms
        .npv_raw(
            &InstrumentId::new("BAD-DF"),
            &ModelConfig::default(),
            Some(0.20),
            &bad_market,
            as_of,
        )
        .expect_err("overflowing between-date discount factor must fail");
    assert!(
        err.to_string().contains("Invalid relative discount factor")
            || err.to_string().contains("finite and positive"),
        "{err}"
    );
}

#[test]
fn non_finite_greek_triggers_validation_error() {
    let market = market(0.0);
    let as_of = date!(2026 - 01 - 01);
    let mut terms = option(FutureOptionModel::Normal, OptionType::Call);
    terms.contracts = f64::MAX / 2.0;
    terms.multiplier = 1.0e10;
    let err = terms
        .cash_delta(
            &ModelConfig::default(),
            vol(FutureOptionModel::Normal),
            &market,
            as_of,
        )
        .expect_err("overflowing greek must fail");
    assert!(err.to_string().contains("must be finite"), "{err}");
}

#[test]
fn option_greeks_honors_custom_spot_and_vol_bumps() {
    let config = ModelConfig::default();
    let market = market(0.03);
    let as_of = date!(2026 - 01 - 01);
    let mut terms = option(FutureOptionModel::Black76, OptionType::Call);
    terms.strike = 100.0;
    let vol = Some(0.10);

    let small_delta = terms
        .option_greeks(
            &config,
            vol,
            &market,
            as_of,
            &OptionGreeksRequest {
                greek: OptionGreekKind::Delta,
                base_pv: None,
                bumps: GreekBumps {
                    spot_bump_decimal: 1e-4,
                    ..GreekBumps::default()
                },
            },
        )
        .expect("small delta")
        .delta
        .expect("delta");
    let wide_delta = terms
        .option_greeks(
            &config,
            vol,
            &market,
            as_of,
            &OptionGreeksRequest {
                greek: OptionGreekKind::Delta,
                base_pv: None,
                bumps: GreekBumps {
                    spot_bump_decimal: 0.25,
                    ..GreekBumps::default()
                },
            },
        )
        .expect("wide delta")
        .delta
        .expect("delta");
    // Offline QuantLib 1.43 Black-76 calls at 10% vol, 3% continuous
    // discounting. USD per futures point for ±0.01 and ±25 price moves.
    assert!((small_delta - 5.045_722_821_778_753).abs() < 1e-8);
    assert!((wide_delta - 4.860_926_477_382_78).abs() < 1e-8);
    assert!((small_delta - wide_delta).abs() > 1e-3);

    let small_vega = terms
        .option_greeks(
            &config,
            vol,
            &market,
            as_of,
            &OptionGreeksRequest {
                greek: OptionGreekKind::Vega,
                base_pv: None,
                bumps: GreekBumps {
                    vol_bump_decimal: 1e-4,
                    ..GreekBumps::default()
                },
            },
        )
        .expect("small vega")
        .vega
        .expect("vega");
    let wide_vega = terms
        .option_greeks(
            &config,
            vol,
            &market,
            as_of,
            &OptionGreeksRequest {
                greek: OptionGreekKind::Vega,
                base_pv: None,
                bumps: GreekBumps {
                    vol_bump_decimal: 0.15,
                    ..GreekBumps::default()
                },
            },
        )
        .expect("wide vega")
        .vega
        .expect("vega");
    // Same call in USD per vol point, evaluated at vol 10.01% and 25%.
    assert!((small_vega - 3.866_676_333_075_247_4).abs() < 1e-8);
    assert!((wide_vega - 3.855_828_408_383_346).abs() < 1e-8);
    assert!((small_vega - wide_vega).abs() < 20.0);
    assert!((small_vega - wide_vega).abs() > 1e-3);

    assert!(
        terms
            .option_greeks(
                &config,
                vol,
                &market,
                as_of,
                &OptionGreeksRequest {
                    greek: OptionGreekKind::Delta,
                    base_pv: None,
                    bumps: GreekBumps {
                        spot_bump_decimal: 0.0,
                        ..GreekBumps::default()
                    },
                },
            )
            .is_err()
    );
    assert!(
        terms
            .option_greeks(
                &config,
                vol,
                &market,
                as_of,
                &OptionGreeksRequest {
                    greek: OptionGreekKind::Vega,
                    base_pv: None,
                    bumps: GreekBumps {
                        vol_bump_decimal: -0.01,
                        ..GreekBumps::default()
                    },
                },
            )
            .is_err()
    );
}

#[test]
fn capture_listed_futures_reconciles_both_margin_quotes() -> finstack_quant_core::Result<()> {
    use finstack_quant_models::capture::{CaptureRequest, TreeWindow, with_capture};
    let mut terms = FutureOptionTerms::example()?;
    terms.contracts = 3.0;
    terms.multiplier = 100.0;
    terms.exercise_style = ExerciseStyle::American;
    terms.premium_style = FutureOptionPremiumStyle::FuturesStyle;
    terms.option_reference_price = Some(3.25);
    terms.settlement = FutureOptionSettlement::Future {
        underlying_last_trading_date: terms.expiry,
        underlying_settlement_date: terms.expiry,
        underlying_settlement_price: None,
    };
    let market = MarketContext::new();
    let config = ModelConfig {
        tree_steps: Some(3),
        ..ModelConfig::default()
    };
    let request = CaptureRequest {
        paths: None,
        tree: Some(TreeWindow::default()),
    };
    // Three-step terminal binomial sums computed offline at zero carry
    // (symmetric additive and Leisen-Reimer with Peizer-Pratt II). Root
    // quotes are per unit and P&L is USD for three 100-unit contracts.
    for (model, vol, name, quote, expected_usd) in [
        (
            FutureOptionModel::Normal,
            20.0,
            "normal_futures",
            8.660_254_037_844_387,
            1_623.076_211_353_316_2,
        ),
        (
            FutureOptionModel::Black76,
            0.20,
            "leisen_reimer",
            7.935_198_238_999_072,
            1_405.559_471_699_721_6,
        ),
    ] {
        terms.model = model;
        let price = || {
            terms.npv_raw(
                &InstrumentId::new("listed"),
                &config,
                Some(vol),
                &market,
                terms.expiry - time::Duration::days(365),
            )
        };
        let (pv, capture) = with_capture(Some(&request), || {
            let value = price()?;
            let delta = terms.cash_delta(
                &config,
                Some(vol),
                &market,
                terms.expiry - time::Duration::days(365),
            )?;
            assert!(delta.is_finite());
            Ok::<_, finstack_quant_core::Error>(value)
        })?;
        assert_eq!(pv.to_bits(), price()?.to_bits());
        let tree = capture.expect("capture").tree.expect("futures option tree");
        assert_eq!(tree.model, name);
        assert_eq!(tree.currency.as_deref(), Some("USD"));
        assert_eq!(tree.quantity, Some(300.0));
        assert_eq!(tree.reference_price, Some(3.25));
        assert_eq!(tree.nodes.len(), 10);
        assert_eq!(tree.edges.len(), 12);
        assert_eq!(tree.nodes[0].value, tree.root_value);
        assert!((tree.root_value.expect("root") - quote).abs() < 1e-12);
        assert!((pv - expected_usd).abs() < 1e-9);
        if model == FutureOptionModel::Normal {
            assert!(tree.edges.iter().all(|e| e.probability == 0.5));
        }
    }
    Ok(())
}
