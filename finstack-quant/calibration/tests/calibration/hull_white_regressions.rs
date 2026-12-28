use finstack_quant_calibration::api::{
    engine, market_datum::MarketDatum, prior_market::PriorMarketObject, schema::*,
};
use finstack_quant_calibration::quotes::{QuoteId, VolQuote};
use finstack_quant_core::{
    currency::Currency,
    dates::{Date, DayCount},
    market_data::{
        surfaces::VolQuoteType,
        term_structures::{DiscountCurve, ForwardCurve},
    },
    math::interp::InterpStyle,
};

fn cap_envelope(prior_market: Vec<PriorMarketObject>, dual_curve: bool) -> CalibrationEnvelope {
    let base_date = Date::from_ordinal_date(2025, 1).expect("base date");
    CalibrationEnvelope::new(
        CalibrationPlan {
            id: "cap-test".into(),
            description: None,
            settings: Default::default(),
            quote_sets: [("caps".into(), vec![QuoteId::new("cap")])]
                .into_iter()
                .collect(),
            steps: vec![CalibrationStep {
                id: "hw".into(),
                quote_set: "caps".into(),
                params: StepParams::CapFloorHullWhite(CapFloorHullWhiteStepParams {
                    fit_tolerance: 1e-6,
                    discount_curve_id: "D".into(),
                    forward_curve_id: if dual_curve { "F" } else { "D" }.into(),
                    currency: Currency::USD,
                    base_date,
                    fixed_kappa: Some(0.0342),
                    initial_kappa: None,
                    initial_sigma: None,
                    index_id: "USD-SOFR-3M".into(),
                    volatility_mode: HullWhiteVolatilityMode::Scalar,
                }),
            }],
        },
        vec![MarketDatum::VolQuote(VolQuote::CapFloorVol {
            id: QuoteId::new("cap"),
            expiry: Date::from_ordinal_date(2030, 1).expect("expiry"),
            strike: 0.0365,
            vol: 0.01,
            quote_type: VolQuoteType::Normal,
            is_cap: true,
            include_first_coupon: false,
        })],
        prior_market,
    )
}

// The same dated discount factors, represented on different curve clocks.
fn discount(dc: DayCount, shift_years: u32) -> DiscountCurve {
    // Tabulated log D(t) = -.03t-.001t² relative to the chosen origin.
    let base = match shift_years {
        0 => time::macros::date!(2025 - 01 - 01),
        1 => time::macros::date!(2024 - 01 - 02),
        _ => unreachable!("fixture origins"),
    };
    let knots = match (dc, shift_years) {
        (DayCount::Act365F, 0) => vec![
            (0.0, 1.0),
            (5.0, 0.8394570207692074),
            (10.0, 0.6703200460356393),
        ],
        (DayCount::Act365F, 1) => vec![
            (0.0, 1.0),
            (1.0, 0.9714164644666048),
            (6.0, 0.8154623711872927),
            (11.0, 0.6511599291810325),
        ],
        (DayCount::Act360, 0) => vec![
            (0.0, 1.0),
            (5.069444444444445, 0.8394570207692074),
            (10.13888888888889, 0.6703200460356393),
        ],
        (DayCount::Act360, 1) => vec![
            (0.0, 1.0),
            (1.0138888888888888, 0.9714164644666048),
            (6.083333333333333, 0.8154623711872927),
            (11.152777777777777, 0.6511599291810325),
        ],
        _ => unreachable!("fixture clocks"),
    };
    DiscountCurve::builder("D")
        .base_date(base)
        .day_count(dc)
        .knots(knots)
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount")
}

fn projection(dc: DayCount, shift_years: u32) -> ForwardCurve {
    let base = match shift_years {
        0 => time::macros::date!(2025 - 01 - 01),
        1 => time::macros::date!(2024 - 01 - 02),
        _ => unreachable!("fixture origins"),
    };
    // Equivalent 4% ACT/365F instantaneous projection.
    let rate = match dc {
        DayCount::Act365F => 0.04,
        DayCount::Act360 => 0.03945205479452055,
        _ => unreachable!("fixture clocks"),
    };
    ForwardCurve::flat("F", base, rate, dc).expect("projection")
}

fn fitted_sigma(envelope: &CalibrationEnvelope) -> f64 {
    let result = engine::calibrate(envelope).expect("calibration");
    assert!(result.result.report.success);
    let finstack_quant_core::market_data::context::CapFloorHullWhiteVolatility::Scalar(sigma) =
        result.result.final_market.cap_floor_hw1f_models[0].volatility
    else {
        unreachable!("expected scalar fit");
    };
    sigma
}

#[test]
fn cap_floor_fit_is_invariant_to_discount_and_projection_clocks() {
    let clocks = [DayCount::Act365F, DayCount::Act360];
    let shifts = [0, 1];

    // SOFR fixings, Federal Reserve payments, ACT/360 accrual, Gaussian bond option
    // prices inverted against the quoted 1% normal strip, kappa .0342.
    for dc in clocks {
        for shift in shifts {
            let sigma = fitted_sigma(&cap_envelope(
                vec![PriorMarketObject::DiscountCurve(discount(dc, shift))],
                false,
            ));
            let expected = 0.010591875344280296;
            assert!(
                (sigma - expected).abs() < 1e-9,
                "discount={dc:?}/{shift}: {sigma} != {expected}"
            );
        }
    }

    for dc in clocks {
        for shift in shifts {
            for forward_dc in clocks {
                for forward_shift in shifts {
                    let sigma = fitted_sigma(&cap_envelope(
                        vec![
                            PriorMarketObject::DiscountCurve(discount(dc, shift)),
                            PriorMarketObject::ForwardCurve(projection(forward_dc, forward_shift)),
                        ],
                        true,
                    ));
                    let expected = 0.010588041731128855;
                    assert!(
                        (sigma - expected).abs() < 1e-9,
                        "discount={dc:?}/{shift} forward={forward_dc:?}/{forward_shift}: {sigma} != {expected}"
                    );
                }
            }
        }
    }
}

#[test]
fn cap_floor_plan_rejects_conflicting_quotes_in_any_order() {
    for vols in [[0.005, 0.015, 0.010], [0.005, 0.010, 0.015]] {
        let mut env = cap_envelope(
            vec![PriorMarketObject::DiscountCurve(
                DiscountCurve::builder("D")
                    .base_date(Date::from_ordinal_date(2025, 1).expect("base date"))
                    .knots([(0.0, 1.0), (10.0, 0.7408182206817179)])
                    .interp(InterpStyle::LogLinear)
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("flat curve"),
            )],
            false,
        );
        // Flat 3% money-market quarter over 1826 ACT/365F days.
        let strike = 0.03011284373114407;
        env.market_data = vols
            .into_iter()
            .enumerate()
            .map(|(index, vol)| {
                MarketDatum::VolQuote(VolQuote::CapFloorVol {
                    id: QuoteId::new(format!("cap-{index}")),
                    expiry: Date::from_ordinal_date(2030, 1).expect("expiry"),
                    strike,
                    vol,
                    quote_type: VolQuoteType::Normal,
                    is_cap: true,
                    include_first_coupon: false,
                })
            })
            .collect();
        env.plan.quote_sets.insert(
            "caps".into(),
            (0..3).map(|i| QuoteId::new(format!("cap-{i}"))).collect(),
        );
        assert!(
            engine::calibrate(&env).is_err(),
            "strict acceptance must reject conflicting quotes"
        );
        env.plan.settings.fail_on_bad_fit = false;
        let result = engine::calibrate(&env).expect("diagnostic result");
        assert!(!result.result.report.success);
        assert_eq!(result.result.step_reports["hw"].residuals.len(), 3);
    }
}

#[test]
fn m11_hull_white_step_requires_explicit_quote_fit_tolerance() {
    let value = serde_json::json!({
        "curve_id": "D", "currency": "USD", "base_date": "2025-01-01",
        "initial_kappa": null, "initial_sigma": null
    });
    assert!(
        serde_json::from_value::<HullWhiteStepParams>(value).is_err(),
        "missing fit tolerance accepted"
    );
}

#[test]
fn restored_cap_model_reprices_after_both_volatility_mode_replacements() {
    use finstack_quant_core::market_data::context::{
        CapFloorHullWhiteKey, CapFloorHullWhiteModel, CapFloorHullWhiteVolatility,
    };
    use finstack_quant_core::market_data::term_structures::{NelsonSiegelModel, ParametricCurve};
    use finstack_quant_valuations::pricer::{ModelKey, STANDARD};
    use finstack_quant_valuations_rates::cap_floor::{CapFloor, CapFloorParams, RateOptionType};

    let day = time::macros::date!(2025 - 01 - 01);
    let native = ParametricCurve::builder("D")
        .base_date(day)
        .day_count(DayCount::Act365F)
        .model(NelsonSiegelModel::ns(0.03, -0.012, 0.005, 2.0).expect("NS"))
        .build()
        .expect("analytic discount curve");
    for dual in [false, true] {
        let mut prior = vec![PriorMarketObject::ParametricCurve(native.clone())];
        if dual {
            prior.push(PriorMarketObject::ForwardCurve(projection(
                DayCount::Act365F,
                0,
            )));
        }
        let untouched = CapFloorHullWhiteModel {
            key: CapFloorHullWhiteKey {
                discount_curve_id: "D".into(),
                forward_curve_id: if dual { "F" } else { "D" }.into(),
                index_id: "USD-SOFR-6M".into(),
            },
            base_date: day,
            kappa: 0.12,
            volatility: CapFloorHullWhiteVolatility::Scalar(0.025),
        };
        prior.push(PriorMarketObject::CapFloorHullWhiteModel(untouched.clone()));
        let mut envelope = cap_envelope(prior, dual);
        let cap = CapFloor::new(CapFloorParams {
            id: "holdout".into(),
            rate_option_type: RateOptionType::Caplet,
            notional: finstack_quant_core::money::Money::from((1_000_000_i64, Currency::USD)),
            strike: 0.0365,
            start_date: time::macros::date!(2027 - 01 - 05),
            maturity: time::macros::date!(2027 - 04 - 05),
            frequency: None,
            day_count: DayCount::Act360,
            discount_curve_id: "D".into(),
            forward_curve_id: if dual { "F" } else { "D" }.into(),
            index_id: Some("USD-SOFR-3M".into()),
            vol_surface_id: "UNUSED".into(),
        })
        .expect("term caplet");
        // Independent strip and holdout (USD) from a Gaussian bond-option
        // worksheet. Nelson-Siegel discounting, same curve or 4% projection,
        // ACT/360 quarterly SOFR, Federal Reserve payments, Jan 5 2027 holdout fixes Dec 31 2026.
        let panel = if dual {
            [
                (
                    0.008,
                    0.008473800017108468,
                    29241.215760286017,
                    1496.5825267731398,
                ),
                (
                    0.012,
                    0.012706209644706853,
                    39605.39126244389,
                    2024.3950247914233,
                ),
                (
                    0.009,
                    0.009531787018568206,
                    31809.41758420868,
                    1627.4216324577449,
                ),
            ]
        } else {
            [
                (
                    0.008,
                    0.008531594872005891,
                    8382.82694936075,
                    335.60309390445605,
                ),
                (
                    0.012,
                    0.012768477504961195,
                    16984.51101308909,
                    775.8825746465344,
                ),
                (
                    0.009,
                    0.009591030173522374,
                    10421.85253604975,
                    438.29236619433937,
                ),
            ]
        };
        for (mode, (quote_vol, expected_sigma, expected_strip, expected_caplet)) in [
            HullWhiteVolatilityMode::Scalar,
            HullWhiteVolatilityMode::Piecewise,
            HullWhiteVolatilityMode::Scalar,
        ]
        .into_iter()
        .zip(panel)
        {
            let StepParams::CapFloorHullWhite(params) = &mut envelope.plan.steps[0].params else {
                unreachable!("cap/floor step");
            };
            params.volatility_mode = mode;
            let MarketDatum::VolQuote(VolQuote::CapFloorVol { vol, .. }) =
                &mut envelope.market_data[0]
            else {
                unreachable!("cap quote");
            };
            *vol = quote_vol;
            let result = engine::calibrate(&envelope).expect("calibrate").result;
            assert!(result.report.success);
            assert_eq!(result.final_market.cap_floor_hw1f_models.len(), 2);
            let restored = result.market().expect("restore calibrated snapshot");
            assert_eq!(
                restored
                    .get_cap_floor_hw1f(&untouched.key)
                    .expect("distinct model"),
                &untouched
            );
            let fitted = restored
                .get_cap_floor_hw1f(&CapFloorHullWhiteKey {
                    index_id: "USD-SOFR-3M".into(),
                    ..untouched.key.clone()
                })
                .expect("calibrated strip");
            let sigma = match (mode, &fitted.volatility) {
                (HullWhiteVolatilityMode::Scalar, CapFloorHullWhiteVolatility::Scalar(sigma)) => {
                    *sigma
                }
                (
                    HullWhiteVolatilityMode::Piecewise,
                    CapFloorHullWhiteVolatility::Piecewise(schedule),
                ) => {
                    assert_eq!(schedule.get_times(), &[0.]);
                    schedule.get_values()[0]
                }
                _ => unreachable!("published volatility mode differs from the latest fit"),
            };
            assert!(
                (sigma - expected_sigma).abs() < 1e-9,
                "{sigma} vs {expected_sigma}"
            );
            let price = |deal: &CapFloor| {
                STANDARD
                    .pricers()
                    .price_raw(deal, ModelKey::HullWhite1F, &restored, day)
            };
            // The 5Y market cap starts one quarterly reset after T+2 spot.
            // Reconstruct that quoted strip and value its flat normal premium independently.
            let mut strip = cap.clone();
            strip.rate_option_type = RateOptionType::Cap;
            strip.start_date = time::macros::date!(2025 - 04 - 03);
            strip.maturity = time::macros::date!(2030 - 01 - 01);
            strip.frequency = finstack_quant_core::dates::Tenor::quarterly();
            strip.stub = finstack_quant_core::dates::StubKind::ShortBack;
            strip.vol_type = finstack_quant_valuations_rates::cap_floor::CapFloorVolType::Normal;
            let fitted_strip = price(&strip).expect("calibrated strip");
            // $1m times the 1e-6 vol fit gate allows less than $5 on a 5Y cap.
            assert!(
                (fitted_strip - expected_strip).abs() < 5.0,
                "{fitted_strip} vs {expected_strip}"
            );
            let pv = price(&cap).expect("stored fitted model");
            assert!(
                (pv - expected_caplet).abs() < 0.01,
                "{pv} vs {expected_caplet}"
            );
            let mut other = cap.clone();
            other.index_id = Some("OTHER-INDEX".into());
            assert!(price(&other).is_err());
            envelope
                .prior_market
                .retain(|prior| !matches!(prior, PriorMarketObject::CapFloorHullWhiteModel(model) if model.key == fitted.key));
            envelope
                .prior_market
                .push(PriorMarketObject::CapFloorHullWhiteModel(fitted.clone()));
        }
    }
}

#[test]
fn short_stub_cap_strip_reprices_the_quoted_three_month_fixing() {
    use finstack_quant_core::dates::Tenor;
    use finstack_quant_valuations::pricer::{ModelKey, STANDARD};
    use finstack_quant_valuations_rates::cap_floor::{
        CapFloor, CapFloorParams, CapFloorVolType, RateOptionType,
    };
    use time::macros::date;

    let base = date!(2025 - 01 - 01);
    let start = date!(2025 - 04 - 03);
    let payment = date!(2025 - 04 - 25);
    let discount = DiscountCurve::flat("D", base, 0.03, DayCount::Act365F).expect("discount");
    let projection = ForwardCurve::builder("F")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .index_tenor(Tenor::quarterly())
        // Jan 1, Apr 3, Apr 25, Jul 3 on log D=-.015t-.055t².
        .knots([
            (0.0, 1.0),
            (0.25205479452054796, 0.9927513382117442),
            (0.31232876712328766, 0.990000193163028),
            (0.5013698630136987, 0.9788802196604836),
        ])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("sloping term projection");
    let mut envelope = cap_envelope(
        vec![
            PriorMarketObject::DiscountCurve(discount),
            PriorMarketObject::ForwardCurve(projection),
        ],
        true,
    );
    let MarketDatum::VolQuote(VolQuote::CapFloorVol { expiry, strike, .. }) =
        &mut envelope.market_data[0]
    else {
        unreachable!("cap quote")
    };
    *expiry = payment;
    *strike = 0.053;
    let market = engine::calibrate(&envelope)
        .expect("fit stub cap")
        .result
        .market()
        .expect("calibrated market");
    // The first spot-start coupon is excluded. This single live coupon pays 22 days
    // of the three-month SOFR fixing observed April 1 and maturing July 3.
    let mut optionlet = CapFloor::new(CapFloorParams {
        id: "stub".into(),
        rate_option_type: RateOptionType::Caplet,
        notional: finstack_quant_core::money::Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.053,
        start_date: start,
        maturity: payment,
        frequency: None,
        day_count: DayCount::Act360,
        discount_curve_id: "D".into(),
        forward_curve_id: "F".into(),
        index_id: Some("USD-SOFR-3M".into()),
        vol_surface_id: "UNUSED".into(),
    })
    .expect("stub optionlet");
    optionlet.vol_type = CapFloorVolType::Normal;
    let price = |model| {
        STANDARD
            .pricers()
            .price_raw(&optionlet, model, &market, base)
            .expect("price stub optionlet")
    };
    // Independent Bachelier premium at 1% normal, Apr 1 fixing,
    // Apr 3-Jul 3 forward and Apr 25 settlement.
    let fitted = price(ModelKey::HullWhite1F);
    assert!((fitted - 234.5804863755).abs() < 0.01, "{fitted}");
    let StepParams::CapFloorHullWhite(params) = &mut envelope.plan.steps[0].params else {
        unreachable!("term cap step")
    };
    params.index_id = "USD-SOFR-6M".into();
    let error =
        engine::calibrate(&envelope).expect_err("three-month projection on a six-month index");
    assert!(error.to_string().contains("tenor"), "{error}");
}
