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
        })],
        prior_market,
    )
}

// The same dated discount factors, represented on different curve clocks.
fn discount(dc: DayCount, shift_years: u32) -> DiscountCurve {
    let base = Date::from_ordinal_date(2025, 1).expect("base date")
        - time::Duration::days(i64::from(shift_years) * 365);
    let scale = if dc == DayCount::Act360 {
        365.0 / 360.0
    } else {
        1.0
    };
    let shift = f64::from(shift_years);
    let log_df = |t: f64| -0.03 * t - 0.001 * t * t;
    let mut knots = vec![(0.0, 1.0)];
    for t in [0.0, 5.0, 10.0] {
        if t + shift > 0.0 {
            knots.push(((t + shift) * scale, (log_df(t) - log_df(-shift)).exp()));
        }
    }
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
    let base = Date::from_ordinal_date(2025, 1).expect("base date")
        - time::Duration::days(i64::from(shift_years) * 365);
    let scale = if dc == DayCount::Act360 {
        365.0 / 360.0
    } else {
        1.0
    };
    ForwardCurve::flat("F", base, 0.04 / scale, dc).expect("projection")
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

    let mut single_curve = None;
    for dc in clocks {
        for shift in shifts {
            let sigma = fitted_sigma(&cap_envelope(
                vec![PriorMarketObject::DiscountCurve(discount(dc, shift))],
                false,
            ));
            let expected = *single_curve.get_or_insert(sigma);
            assert!(
                (sigma - expected).abs() < 1e-9,
                "discount={dc:?}/{shift}: {sigma} != {expected}"
            );
        }
    }

    let mut dual_curve = None;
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
                    let expected = *dual_curve.get_or_insert(sigma);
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
                    .knots([(0.0, 1.0), (10.0, (-0.3_f64).exp())])
                    .interp(InterpStyle::LogLinear)
                    .day_count(finstack_quant_core::dates::DayCount::Act365F)
                    .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                    .build()
                    .expect("flat curve"),
            )],
            false,
        );
        let maturity = 1826.0 / 365.0;
        let accrual = maturity / 20.0;
        let strike = ((0.03_f64 * accrual).exp() - 1.0) / accrual;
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
        let mut previous_pv = None;
        for (mode, quote_vol) in [
            (HullWhiteVolatilityMode::Scalar, 0.008),
            (HullWhiteVolatilityMode::Piecewise, 0.012),
            (HullWhiteVolatilityMode::Scalar, 0.009),
        ] {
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
            let mut explicit = cap.clone();
            let config = &mut explicit.instrument_pricing_overrides.model_config;
            config.hw1f_mean_reversion = Some(fitted.kappa);
            match (mode, &fitted.volatility) {
                (HullWhiteVolatilityMode::Scalar, CapFloorHullWhiteVolatility::Scalar(sigma)) => {
                    config.hw1f_sigma = Some(*sigma);
                }
                (
                    HullWhiteVolatilityMode::Piecewise,
                    CapFloorHullWhiteVolatility::Piecewise(schedule),
                ) => {
                    config.hw1f_sigma_schedule = Some(schedule.clone());
                }
                _ => unreachable!("published volatility mode differs from the latest fit"),
            }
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
            strip
                .instrument_pricing_overrides
                .market_quotes
                .implied_volatility = Some(quote_vol);
            let fitted_strip = price(&strip).expect("price calibrated strip");
            let quoted_strip = STANDARD
                .pricers()
                .price_raw(&strip, ModelKey::Black76, &restored, day)
                .expect("quoted Bachelier premium");
            // $1m notional × 5Y × sqrt(5Y)/sqrt(2π) × 1e-6 vol < $5.
            assert!(
                (fitted_strip - quoted_strip).abs() < 5.0,
                "strip PV {fitted_strip} vs quoted premium {quoted_strip} in mode {mode:?} (dual={dual})"
            );
            let pv = price(&cap).expect("stored fitted model");
            assert!((pv - price(&explicit).expect("explicit model")).abs() < 1e-8);
            assert!(previous_pv.is_none_or(|previous: f64| (pv - previous).abs() > 1.0));
            previous_pv = Some(pv);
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
    use finstack_quant_models::rates::clock::model_time;
    use finstack_quant_valuations::pricer::{ModelKey, STANDARD};
    use finstack_quant_valuations_rates::cap_floor::{
        CapFloor, CapFloorParams, CapFloorVolType, RateOptionType,
    };
    use time::macros::date;

    let base = date!(2025 - 01 - 01);
    let start = date!(2025 - 04 - 03);
    let payment = date!(2025 - 04 - 25);
    let index_end = date!(2025 - 07 - 03);
    let discount = DiscountCurve::flat("D", base, 0.03, DayCount::Act365F).expect("discount");
    let projection = ForwardCurve::builder("F")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .index_tenor(Tenor::quarterly())
        .knots([base, start, payment, index_end].map(|date| {
            let t = model_time(base, date);
            (t, (-0.015 * t - 0.055 * t * t).exp())
        }))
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
    optionlet
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.01);
    let price = |model| {
        STANDARD
            .pricers()
            .price_raw(&optionlet, model, &market, base)
            .expect("price stub optionlet")
    };
    let quoted = price(ModelKey::Black76);
    let fitted = price(ModelKey::HullWhite1F);
    // Direct Bachelier PV with the April–July forward, the April 1 fixing time and April 25 settlement.
    assert!(
        (quoted - 234.5804863755).abs() < 1e-5,
        "quoted stub premium {quoted}"
    );
    assert!(
        (fitted - quoted).abs() < 0.01,
        "fitted stub premium {fitted} vs quoted {quoted}"
    );
    let StepParams::CapFloorHullWhite(params) = &mut envelope.plan.steps[0].params else {
        unreachable!("term cap step")
    };
    params.index_id = "USD-SOFR-6M".into();
    let error =
        engine::calibrate(&envelope).expect_err("three-month projection on a six-month index");
    assert!(error.to_string().contains("tenor"), "{error}");
}
