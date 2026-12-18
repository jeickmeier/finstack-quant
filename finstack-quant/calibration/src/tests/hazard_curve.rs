//! Hazard curve calibration tests (canonical).

use crate::api::engine;
use crate::api::schema::{
    CalibrationEnvelope, CalibrationPlan, CalibrationStep, HazardCurveParams, StepParams,
};
use crate::build::BuildCtx;
use crate::build::cds::build_cds_instrument;
use crate::quotes::CdsQuote;
use crate::quotes::MarketQuote;
use crate::quotes::{Pillar, QuoteId};
use crate::recalibration::bump_hazard_spreads;
use crate::{CalibrationConfig, CalibrationMethod, ResidualWeightingScheme};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::term_structures::Seniority;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::market::conventions::ids::{CdsConventionKey, CdsDocClause};
use finstack_quant_valuations_core::recalibration::QuoteBump;
use time::Month;

use crate::test_support as cal_utils;

fn create_test_discount_curve(base: Date) -> DiscountCurve {
    DiscountCurve::builder("TEST-DISC")
        .base_date(base)
        .knots(vec![
            (0.0, 1.0),
            (1.0, 0.98),
            (3.0, 0.94),
            (5.0, 0.88),
            (10.0, 0.75),
        ])
        .interp(InterpStyle::Linear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap()
}

#[test]
fn hazard_recipe_act360_credit_act365f_discount_replays_and_rejects_tampering() {
    // Use ISDA-friendly dates (IMM 20th) because canonical hazard bootstrapping builds
    // canonical CDS instruments under ISDA conventions.
    let base = Date::from_calendar_date(2025, Month::March, 20).unwrap();
    let currency = Currency::JPY;

    let disc = create_test_discount_curve(base);
    let source_market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    let mut quotes = vec![
        MarketQuote::Cds(CdsQuote::CdsParSpread {
            id: QuoteId::new(format!(
                "CDS-{:?}",
                Date::from_calendar_date(2026, Month::March, 20).unwrap()
            )),
            entity: "ACME-Corp".to_string(),
            pillar: Pillar::Date(Date::from_calendar_date(2026, Month::March, 20).unwrap()),
            spread_bp: 100.0,
            recovery_rate: 0.40,
            convention: CdsConventionKey {
                currency,
                doc_clause: CdsDocClause::IsdaAs,
            },
        }),
        MarketQuote::Cds(CdsQuote::CdsParSpread {
            id: QuoteId::new(format!(
                "CDS-{:?}",
                Date::from_calendar_date(2028, Month::March, 20).unwrap()
            )),
            entity: "ACME-Corp".to_string(),
            pillar: Pillar::Date(Date::from_calendar_date(2028, Month::March, 20).unwrap()),
            spread_bp: 150.0,
            recovery_rate: 0.40,
            convention: CdsConventionKey {
                currency,
                doc_clause: CdsDocClause::IsdaAs,
            },
        }),
        MarketQuote::Cds(CdsQuote::CdsParSpread {
            id: QuoteId::new(format!(
                "CDS-{:?}",
                Date::from_calendar_date(2030, Month::March, 20).unwrap()
            )),
            entity: "ACME-Corp".to_string(),
            pillar: Pillar::Date(Date::from_calendar_date(2030, Month::March, 20).unwrap()),
            spread_bp: 200.0,
            recovery_rate: 0.40,
            convention: CdsConventionKey {
                currency,
                doc_clause: CdsDocClause::IsdaAs,
            },
        }),
    ];
    quotes.reverse();

    let (prior, mut market_data) = cal_utils::split_market_context(&source_market);
    cal_utils::extend_market_data(&mut market_data, &quotes);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert("credit".to_string(), cal_utils::quote_set_ids(&quotes));

    let hazard_id: CurveId = "ACME-Corp-SENIOR".into();

    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings: Default::default(),
        steps: vec![CalibrationStep {
            id: "haz".to_string(),
            quote_set: "credit".to_string(),
            params: StepParams::Hazard(HazardCurveParams {
                curve_id: hazard_id.clone(),
                entity: "ACME-Corp".to_string(),
                seniority: Seniority::Senior,
                currency,
                base_date: base,
                discount_curve_id: "TEST-DISC".into(),
                recovery_rate: 0.40,
                notional: 1.0,
                method: CalibrationMethod::Bootstrap,

                doc_clause: Some("isda_as".to_string()),
                cds_valuation_convention: None,
            }),
        }],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,

        schema: crate::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: prior,
    };

    let result = engine::calibrate(&envelope).expect("execute");
    assert!(result.result.report.success);

    let ctx = MarketContext::try_from(result.result.final_market).expect("restore context");
    let curve = ctx.get_hazard(hazard_id.as_str()).expect("hazard curve");

    for (_t, lambda) in curve.iter_knots() {
        assert!(lambda > 0.0, "hazard rate should be positive, got {lambda}");
    }

    let recipe = curve
        .hazard_calibration()
        .expect("calibrated hazard curve must retain replay inputs");
    assert!(
        recipe
            .calibration_inputs()
            .windows(2)
            .all(|pair| pair[0].pillar_time < pair[1].pillar_time),
        "unsorted market inputs must persist in canonical pillar order"
    );
    let serialized_recipe = serde_json::to_string(recipe).expect("serialize recipe");
    let round_trip: finstack_quant_core::market_data::term_structures::HazardCalibrationRecipe =
        serde_json::from_str(&serialized_recipe).expect("deserialize recipe");
    assert!(
        round_trip
            .calibration_inputs()
            .windows(2)
            .all(|pair| pair[0].pillar_time < pair[1].pillar_time),
        "canonical pillar ordering must survive serde"
    );
    assert_eq!(
        recipe.calibration_inputs()[0].quote["pillar"]["date"],
        serde_json::json!("2026-03-20"),
        "absolute CDS pillars must survive calibration losslessly"
    );
    assert_eq!(
        recipe.calibration_inputs()[0].pillar_date,
        Date::from_calendar_date(2026, Month::March, 20).expect("valid pillar date")
    );
    // JPY:isda_as uses ACT/360 for CDS pillars, independent of the
    // ACT/365F discount curve. March 20 2025 to March 20 2026 is 365 days.
    assert_eq!(
        recipe.calibration_inputs()[0].pillar_time,
        1.0138888888888888
    );
    assert_eq!(
        recipe.spread_risk_inputs()[0].pillar_time,
        1.0138888888888888
    );

    let mut mismatched_cal = recipe.calibration_inputs().to_vec();
    let mut mismatched_risk = recipe.spread_risk_inputs().to_vec();
    mismatched_cal[0].pillar_time = 1.25;
    mismatched_risk[0].pillar_time = 1.25;
    let mismatched_recipe =
        finstack_quant_core::market_data::term_structures::HazardCalibrationRecipe::new(
            recipe.hazard_params().clone(),
            mismatched_cal,
            mismatched_risk,
            recipe.calibration_config().clone(),
        )
        .expect("core accepts convention-dependent bindings");
    let mismatched_curve = curve
        .to_builder_with_id(curve.id().clone())
        .hazard_calibration(mismatched_recipe)
        .build()
        .expect("core accepts convention-dependent bindings");
    let mismatch_error = bump_hazard_spreads(
        &mismatched_curve,
        &ctx,
        &QuoteBump::ParallelBp(1.0),
        &CurveId::new("TEST-DISC"),
        None,
        None,
    )
    .expect_err("valuations replay must reject mismatched pillar time");
    assert!(
        mismatch_error.to_string().contains("stored pillar"),
        "{mismatch_error}"
    );

    let mut tampered_cal = recipe.calibration_inputs().to_vec();
    let mut tampered_risk = recipe.spread_risk_inputs().to_vec();
    for input in [&mut tampered_cal[0], &mut tampered_risk[0]] {
        input.quote["pillar"]["date"] = serde_json::json!("2027-03-20");
    }
    let tampered_recipe =
        finstack_quant_core::market_data::term_structures::HazardCalibrationRecipe::new(
            recipe.hazard_params().clone(),
            tampered_cal,
            tampered_risk,
            recipe.calibration_config().clone(),
        )
        .expect("core accepts structurally coherent serialized quote");
    let tampered_curve = curve
        .to_builder_with_id(curve.id().clone())
        .hazard_calibration(tampered_recipe)
        .build()
        .expect("core accepts structurally coherent serialized quote");
    let tamper_error = bump_hazard_spreads(
        &tampered_curve,
        &ctx,
        &QuoteBump::ParallelBp(1.0),
        &CurveId::new("TEST-DISC"),
        None,
        None,
    )
    .expect_err("valuations replay must reject altered quote pillar");
    assert!(
        tamper_error.to_string().contains("serialized quote")
            && tamper_error.to_string().contains("stored pillar"),
        "{tamper_error}"
    );

    let mut upfront_risk = recipe.spread_risk_inputs().to_vec();
    let par_quote: CdsQuote =
        serde_json::from_value(upfront_risk[0].quote.clone()).expect("stored par quote");
    let CdsQuote::CdsParSpread {
        id,
        entity,
        pillar,
        recovery_rate,
        convention,
        ..
    } = par_quote
    else {
        panic!("spread-risk input must start as par spread");
    };
    upfront_risk[0].quote = serde_json::to_value(CdsQuote::CdsUpfront {
        id,
        entity,
        pillar,
        coupon_bp: 100.0,
        upfront_fraction: 0.02,
        upfront_basis: crate::quotes::CdsUpfrontBasis::Clean,
        recovery_rate,
        convention,
    })
    .expect("serialize malformed upfront risk quote");
    let upfront_error =
        finstack_quant_core::market_data::term_structures::HazardCalibrationRecipe::new(
            recipe.hazard_params().clone(),
            recipe.calibration_inputs().to_vec(),
            upfront_risk,
            recipe.calibration_config().clone(),
        )
        .expect_err("recipe construction must reject upfront spread-risk input");
    assert!(
        upfront_error.to_string().contains("par-spread"),
        "{upfront_error}"
    );

    let zero = bump_hazard_spreads(
        curve.as_ref(),
        &ctx,
        &QuoteBump::ParallelBp(0.0),
        &CurveId::new("TEST-DISC"),
        None,
        None,
    )
    .expect("zero-shock replay");
    assert_eq!(
        zero.iter_knots().collect::<Vec<_>>(),
        curve.iter_knots().collect::<Vec<_>>(),
        "zero-shock replay must be identical"
    );

    // The direct boundary and independently callable provider must reject the
    // same malformed quote shocks before an unmatched tenor can become a no-op.
    use finstack_quant_valuations_core::recalibration::{
        HazardRecalibrationAction, HazardRecalibrationRequest, RecalibrationProvider,
    };
    let provider = crate::recalibration::CachedRecalibrationProvider::default();
    let market = std::sync::Arc::new(ctx.clone());
    let replay = |bump: &QuoteBump| {
        provider.rebuild_hazard_curve(&HazardRecalibrationRequest {
            hazard: std::sync::Arc::clone(&curve),
            source_market: std::sync::Arc::clone(&market),
            target_market: std::sync::Arc::clone(&market),
            discount_curve_id: CurveId::new("TEST-DISC"),
            doc_clause: None,
            cds_valuation_convention: None,
            deal_quote_override: None,
            action: HazardRecalibrationAction::SpreadBump(bump.clone()),
        })
    };
    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        for bump in [
            QuoteBump::ParallelBp(invalid),
            QuoteBump::TenorsBp(vec![(invalid, 1.0)]),
            QuoteBump::TenorsBp(vec![(invalid, 0.0)]),
            QuoteBump::TenorsBp(vec![(1.0, invalid)]),
        ] {
            let direct_error =
                bump_hazard_spreads(&curve, &ctx, &bump, &CurveId::new("TEST-DISC"), None, None)
                    .expect_err("invalid direct bump");
            let provider_error = replay(&bump).expect_err("invalid provider bump");
            assert!(
                direct_error.to_string().contains("finite"),
                "{direct_error}"
            );
            assert_eq!(direct_error.to_string(), provider_error.to_string());
        }
    }
    let first_tenor = recipe.spread_risk_inputs()[0].pillar_time;
    for bump in [
        QuoteBump::ParallelBp(0.0),
        QuoteBump::TenorsBp(vec![(first_tenor, 0.0)]),
        QuoteBump::TenorsBp(vec![(first_tenor, 1.0)]),
    ] {
        let direct =
            bump_hazard_spreads(&curve, &ctx, &bump, &CurveId::new("TEST-DISC"), None, None)
                .expect("valid direct bump");
        let provided = replay(&bump).expect("valid provider bump");
        assert_eq!(
            direct.iter_knots().collect::<Vec<_>>(),
            provided.iter_knots().collect::<Vec<_>>()
        );
        if bump.is_zero() {
            assert_eq!(
                direct.iter_knots().collect::<Vec<_>>(),
                curve.iter_knots().collect::<Vec<_>>()
            );
        } else {
            assert!(
                direct.hazard_rate(first_tenor).expect("valid")
                    > curve.hazard_rate(first_tenor).expect("valid")
            );
        }
    }

    let up = bump_hazard_spreads(
        curve.as_ref(),
        &ctx,
        &QuoteBump::ParallelBp(1.0),
        &CurveId::new("TEST-DISC"),
        None,
        None,
    )
    .expect("up replay");
    let down = bump_hazard_spreads(
        curve.as_ref(),
        &ctx,
        &QuoteBump::ParallelBp(-1.0),
        &CurveId::new("TEST-DISC"),
        None,
        None,
    )
    .expect("down replay");
    // Independent daily four-point Gauss-Legendre worksheet on Tokyo
    // IMM-20 dates (QuantLib Japan calendar), ACT/360 premium and
    // default density, 60% LGD. Allow 1e-7 for roots and quadrature.
    for (curve, expected) in [
        (&down, 0.029212841404646618),
        (&zero, 0.029380199402207603),
        (&up, 0.029547557737488073),
    ] {
        let actual = curve.hazard_rate(3.0).expect("3Y intensity");
        assert!((actual - expected).abs() < 1e-7, "{actual} vs {expected}");
    }
}

#[test]
fn hazard_calibration_rejects_zero_spread() {
    let base = Date::from_calendar_date(2025, Month::March, 20).unwrap();
    let currency = Currency::USD;

    let disc = create_test_discount_curve(base);
    let source_market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    let quotes = vec![MarketQuote::Cds(CdsQuote::CdsParSpread {
        id: QuoteId::new(format!(
            "CDS-{:?}",
            Date::from_calendar_date(2026, Month::March, 20).unwrap()
        )),
        entity: "ZERO-SPREAD".to_string(),
        pillar: Pillar::Date(Date::from_calendar_date(2026, Month::March, 20).unwrap()),
        spread_bp: 0.0,
        recovery_rate: 0.40,
        convention: CdsConventionKey {
            currency,
            doc_clause: CdsDocClause::IsdaNa,
        },
    })];

    let (prior, mut market_data) = cal_utils::split_market_context(&source_market);
    cal_utils::extend_market_data(&mut market_data, &quotes);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert("credit".to_string(), cal_utils::quote_set_ids(&quotes));

    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings: Default::default(),
        steps: vec![CalibrationStep {
            id: "haz".to_string(),
            quote_set: "credit".to_string(),
            params: StepParams::Hazard(HazardCurveParams {
                curve_id: "ZERO-SPREAD-SENIOR".into(),
                entity: "ZERO-SPREAD".to_string(),
                seniority: Seniority::Senior,
                currency,
                base_date: base,
                discount_curve_id: "TEST-DISC".into(),
                recovery_rate: 0.40,
                notional: 1.0,
                method: CalibrationMethod::Bootstrap,

                doc_clause: None,
                cds_valuation_convention: None,
            }),
        }],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,

        schema: crate::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: prior,
    };

    let err: finstack_quant_core::Error = engine::calibrate(&envelope)
        .expect_err("zero spread should be invalid")
        .into();
    assert!(matches!(
        err,
        finstack_quant_core::Error::Validation(_)
            | finstack_quant_core::Error::Input(_)
            | finstack_quant_core::Error::Calibration { .. }
    ));
}

#[test]
fn hazard_calibration_rejects_negative_spread() {
    let base = Date::from_calendar_date(2025, Month::March, 20).unwrap();
    let currency = Currency::USD;

    let disc = create_test_discount_curve(base);
    let source_market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    let quotes = vec![MarketQuote::Cds(CdsQuote::CdsParSpread {
        id: QuoteId::new(format!(
            "CDS-{:?}",
            Date::from_calendar_date(2026, Month::March, 20).unwrap()
        )),
        entity: "NEGATIVE-SPREAD".to_string(),
        pillar: Pillar::Date(Date::from_calendar_date(2026, Month::March, 20).unwrap()),
        spread_bp: -50.0, // Negative spread is invalid
        recovery_rate: 0.40,
        convention: CdsConventionKey {
            currency,
            doc_clause: CdsDocClause::IsdaNa,
        },
    })];

    let (prior, mut market_data) = cal_utils::split_market_context(&source_market);
    cal_utils::extend_market_data(&mut market_data, &quotes);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert("credit".to_string(), cal_utils::quote_set_ids(&quotes));

    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings: Default::default(),
        steps: vec![CalibrationStep {
            id: "haz".to_string(),
            quote_set: "credit".to_string(),
            params: StepParams::Hazard(HazardCurveParams {
                curve_id: "NEGATIVE-SPREAD-SENIOR".into(),
                entity: "NEGATIVE-SPREAD".to_string(),
                seniority: Seniority::Senior,
                currency,
                base_date: base,
                discount_curve_id: "TEST-DISC".into(),
                recovery_rate: 0.40,
                notional: 1.0,
                method: CalibrationMethod::Bootstrap,

                doc_clause: None,
                cds_valuation_convention: None,
            }),
        }],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,

        schema: crate::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: prior,
    };

    let err: finstack_quant_core::Error = engine::calibrate(&envelope)
        .expect_err("negative spread should be invalid")
        .into();
    assert!(matches!(
        err,
        finstack_quant_core::Error::Validation(_)
            | finstack_quant_core::Error::Input(_)
            | finstack_quant_core::Error::Calibration { .. }
    ));
}

#[test]
fn hazard_calibration_rejects_non_standard_upfront_running_coupon() {
    let base = Date::from_calendar_date(2025, Month::March, 20).unwrap();
    let currency = Currency::USD;

    let disc = create_test_discount_curve(base);
    let source_market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    let quotes = vec![MarketQuote::Cds(CdsQuote::CdsUpfront {
        id: QuoteId::new("CDS-UPFRONT-250BP"),
        entity: "NONSTANDARD-UPFRONT".to_string(),
        pillar: Pillar::Date(Date::from_calendar_date(2028, Month::March, 20).unwrap()),
        coupon_bp: 250.0,
        upfront_fraction: 0.02,
        upfront_basis: crate::quotes::CdsUpfrontBasis::Clean,
        recovery_rate: 0.40,
        convention: CdsConventionKey {
            currency,
            doc_clause: CdsDocClause::IsdaNa,
        },
    })];

    let (prior, mut market_data) = cal_utils::split_market_context(&source_market);
    cal_utils::extend_market_data(&mut market_data, &quotes);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert("credit".to_string(), cal_utils::quote_set_ids(&quotes));

    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings: Default::default(),
        steps: vec![CalibrationStep {
            id: "haz".to_string(),
            quote_set: "credit".to_string(),
            params: StepParams::Hazard(HazardCurveParams {
                curve_id: "NONSTANDARD-UPFRONT-SENIOR".into(),
                entity: "NONSTANDARD-UPFRONT".to_string(),
                seniority: Seniority::Senior,
                currency,
                base_date: base,
                discount_curve_id: "TEST-DISC".into(),
                recovery_rate: 0.40,
                notional: 1.0,
                method: CalibrationMethod::Bootstrap,

                doc_clause: None,
                cds_valuation_convention: None,
            }),
        }],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,

        schema: crate::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: prior,
    };

    let err: finstack_quant_core::Error = engine::calibrate(&envelope)
        .expect_err("non-standard upfront running coupon should be invalid")
        .into();
    assert!(matches!(
        err,
        finstack_quant_core::Error::Validation(_)
            | finstack_quant_core::Error::Input(_)
            | finstack_quant_core::Error::Calibration { .. }
    ));
}

#[test]
fn hazard_calibration_upfront_reprices_to_zero_clean_pv() {
    let base = Date::from_calendar_date(2025, Month::April, 21).unwrap();
    let currency = Currency::USD;

    let disc = create_test_discount_curve(base);
    let source_market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    let quotes = vec![MarketQuote::Cds(CdsQuote::CdsUpfront {
        id: QuoteId::new("CDS-UPFRONT-100BP"),
        entity: "UPFRONT".to_string(),
        pillar: Pillar::Date(Date::from_calendar_date(2028, Month::March, 20).unwrap()),
        coupon_bp: 100.0,
        upfront_fraction: 0.02,
        upfront_basis: crate::quotes::CdsUpfrontBasis::Clean,
        recovery_rate: 0.40,
        convention: CdsConventionKey {
            currency,
            doc_clause: CdsDocClause::IsdaNa,
        },
    })];

    let (prior, mut market_data) = cal_utils::split_market_context(&source_market);
    cal_utils::extend_market_data(&mut market_data, &quotes);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert("credit".to_string(), cal_utils::quote_set_ids(&quotes));

    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings: Default::default(),
        steps: vec![CalibrationStep {
            id: "haz".to_string(),
            quote_set: "credit".to_string(),
            params: StepParams::Hazard(HazardCurveParams {
                curve_id: "UPFRONT-SENIOR".into(),
                entity: "UPFRONT".to_string(),
                seniority: Seniority::Senior,
                currency,
                base_date: base,
                discount_curve_id: "TEST-DISC".into(),
                recovery_rate: 0.40,
                notional: cal_utils::STANDARD_NOTIONAL,
                method: CalibrationMethod::Bootstrap,

                doc_clause: None,
                cds_valuation_convention: None,
            }),
        }],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,

        schema: crate::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: prior,
    };

    let calibrated = engine::calibrate(&envelope).expect("upfront hazard calibration");
    let market =
        MarketContext::try_from(calibrated.result.final_market).expect("calibrated market");
    let build = BuildCtx::new(
        base,
        cal_utils::STANDARD_NOTIONAL,
        [
            ("discount".to_string(), "TEST-DISC".to_string()),
            ("credit".to_string(), "UPFRONT-SENIOR".to_string()),
        ]
        .into_iter()
        .collect(),
    );
    let MarketQuote::Cds(quote) = &quotes[0] else {
        panic!("expected CDS quote");
    };
    let cds = build_cds_instrument(quote, &build).expect("book the upfront cash");
    let npv = cds.value_raw(&market, base).expect("clean calibrated NPV");
    assert!(npv.abs() < 1.0e-4, "calibrated clean NPV = {npv:.8}");
}

#[test]
fn conventional_spreads_fit_flat_model_upfronts_and_replay_as_term_par() {
    use crate::quotes::CdsUpfrontBasis;
    use crate::targets::hazard::HazardCurveTarget;
    use time::macros::date;

    let base = date!(2025 - 01 - 13);
    let source = MarketContext::new()
        .insert(create_test_discount_curve(base))
        .unwrap();
    let params = HazardCurveParams {
        curve_id: "CREDIT".into(),
        entity: "INDEX".into(),
        seniority: Seniority::Senior,
        currency: Currency::USD,
        base_date: base,
        discount_curve_id: "TEST-DISC".into(),
        recovery_rate: 0.4,
        notional: cal_utils::STANDARD_NOTIONAL,
        method: CalibrationMethod::Bootstrap,
        doc_clause: None,
        cds_valuation_convention: None,
    };
    let fit = |quotes: &[MarketQuote], index_settlement: bool| {
        let mut config = CalibrationConfig::default();
        config.hazard_curve.index_settlement = index_settlement;
        let (curve, report) = HazardCurveTarget::solve(&params, quotes, &source, &config).unwrap();
        assert!(report.success);
        curve
    };
    let mut quoted = vec![];
    let mut upfront = vec![];
    // Paired 100 bp coupon quotes captured from separate one-pillar CDS valuations
    // on TEST-DISC for January 16 settlement. The short quote includes accrued cash.
    for (maturity, spread_bp, upfront_fraction, upfront_basis) in [
        (
            date!(2026 - 03 - 20),
            40.0,
            -0.007_747_213_932_707_529,
            CdsUpfrontBasis::ActualCash,
        ),
        (
            date!(2030 - 03 - 20),
            175.0,
            0.034_442_472_317_093_714,
            CdsUpfrontBasis::Clean,
        ),
    ] {
        let quote = CdsQuote::CdsQuotedSpread {
            id: QuoteId::new(maturity.to_string()),
            entity: params.entity.clone(),
            convention: CdsConventionKey {
                currency: params.currency,
                doc_clause: CdsDocClause::IsdaNa,
            },
            pillar: Pillar::Date(maturity),
            spread_bp,
            coupon_bp: 100.0,
            recovery_rate: params.recovery_rate,
        };
        upfront.push(MarketQuote::Cds(CdsQuote::CdsUpfront {
            id: quote.id().clone(),
            entity: params.entity.clone(),
            convention: quote.convention().clone(),
            pillar: Pillar::Date(maturity),
            coupon_bp: 100.0,
            upfront_fraction,
            upfront_basis,
            recovery_rate: params.recovery_rate,
        }));
        // Serialized observations can differ from the configured recovery
        // inside the validation tolerance. Use the curve recovery on both legs.
        quoted.push(MarketQuote::Cds(
            quote.with_recovery_rate(params.recovery_rate + 1e-14),
        ));
    }
    let base_curve = fit(&quoted, false);
    let expected = fit(&upfront, true);
    let direct = fit(&upfront, false);
    let mixed = fit(&[upfront[0].clone(), quoted[1].clone()], false);
    for t in [0.5, 2.0, 5.0] {
        assert!((base_curve.sp(t).unwrap() - expected.sp(t).unwrap()).abs() < 1e-10);
        assert!((base_curve.sp(t).unwrap() - direct.sp(t).unwrap()).abs() < 1e-10);
        assert!((base_curve.sp(t).unwrap() - mixed.sp(t).unwrap()).abs() < 1e-10);
    }
    let recipe = base_curve.hazard_calibration().unwrap();
    assert_eq!(
        recipe.calibration_config()["hazard_curve"]["index_settlement"],
        true
    );
    let original = &recipe.calibration_inputs()[1].quote;
    let risk = &recipe.spread_risk_inputs()[1].quote;
    assert_eq!(original["type"], "cds_quoted_spread");
    assert_eq!(original["spread_bp"], 175.0);
    assert_eq!(original["coupon_bp"], 100.0);
    assert_eq!(risk["type"], "cds_par_spread");
    assert!((risk["spread_bp"].as_f64().unwrap() - 175.0).abs() > 0.01);
    let market = source.clone().insert(base_curve.clone()).unwrap();
    let par = crate::recalibration::hazard_pillar_par_spreads(&base_curve, &market, base).unwrap();
    assert!((par[1].unwrap() - risk["spread_bp"].as_f64().unwrap()).abs() < 1e-10);
    // Step-in on 20 March ends the first pillar's inclusive final coupon
    // and starts a new coupon on the longer pillar.
    let rolled = date!(2026 - 03 - 19);
    let requote =
        |curve| crate::recalibration::hazard_pillar_par_spreads(curve, &market, rolled).unwrap();
    for (a, b) in requote(&direct).iter().zip(requote(&base_curve)) {
        assert!((a.unwrap() - b.unwrap()).abs() < 1e-10);
    }
    let bump = |curve| {
        bump_hazard_spreads(
            curve,
            &source,
            &QuoteBump::ParallelBp(1.0),
            &params.discount_curve_id,
            None,
            None,
        )
        .unwrap()
    };
    let shocked = bump(&base_curve);
    assert!(shocked.sp(5.0).unwrap() < base_curve.sp(5.0).unwrap());
    assert!((shocked.sp(5.0).unwrap() - bump(&expected).sp(5.0).unwrap()).abs() < 1e-10);
    assert!((shocked.sp(5.0).unwrap() - bump(&direct).sp(5.0).unwrap()).abs() < 1e-10);
}

#[test]
fn hazard_calibration_handles_extreme_high_spread() {
    // Test that very high spreads (>1000bp) are handled correctly.
    // High spreads are valid for distressed credits (e.g., CCC-rated).
    let base = Date::from_calendar_date(2025, Month::March, 20).unwrap();
    let currency = Currency::USD;

    let disc = create_test_discount_curve(base);
    let source_market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    let quotes = vec![
        MarketQuote::Cds(CdsQuote::CdsParSpread {
            id: QuoteId::new(format!(
                "CDS-{:?}",
                Date::from_calendar_date(2026, Month::March, 20).unwrap()
            )),
            entity: "DISTRESSED-CORP".to_string(),
            pillar: Pillar::Date(Date::from_calendar_date(2026, Month::March, 20).unwrap()),
            spread_bp: 1500.0, // 15% spread - distressed
            recovery_rate: 0.40,
            convention: CdsConventionKey {
                currency,
                doc_clause: CdsDocClause::IsdaNa,
            },
        }),
        MarketQuote::Cds(CdsQuote::CdsParSpread {
            id: QuoteId::new(format!(
                "CDS-{:?}",
                Date::from_calendar_date(2028, Month::March, 20).unwrap()
            )),
            entity: "DISTRESSED-CORP".to_string(),
            pillar: Pillar::Date(Date::from_calendar_date(2028, Month::March, 20).unwrap()),
            spread_bp: 2000.0, // 20% spread - very distressed
            recovery_rate: 0.40,
            convention: CdsConventionKey {
                currency,
                doc_clause: CdsDocClause::IsdaNa,
            },
        }),
        MarketQuote::Cds(CdsQuote::CdsParSpread {
            id: QuoteId::new(format!(
                "CDS-{:?}",
                Date::from_calendar_date(2030, Month::March, 20).unwrap()
            )),
            entity: "DISTRESSED-CORP".to_string(),
            pillar: Pillar::Date(Date::from_calendar_date(2030, Month::March, 20).unwrap()),
            spread_bp: 2500.0, // 25% spread - near-default
            recovery_rate: 0.40,
            convention: CdsConventionKey {
                currency,
                doc_clause: CdsDocClause::IsdaNa,
            },
        }),
    ];

    let (prior, mut market_data) = cal_utils::split_market_context(&source_market);
    cal_utils::extend_market_data(&mut market_data, &quotes);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert("credit".to_string(), cal_utils::quote_set_ids(&quotes));

    let hazard_id: CurveId = "DISTRESSED-CORP-SENIOR".into();

    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings: Default::default(),
        steps: vec![CalibrationStep {
            id: "haz".to_string(),
            quote_set: "credit".to_string(),
            params: StepParams::Hazard(HazardCurveParams {
                curve_id: hazard_id.clone(),
                entity: "DISTRESSED-CORP".to_string(),
                seniority: Seniority::Senior,
                currency,
                base_date: base,
                discount_curve_id: "TEST-DISC".into(),
                recovery_rate: 0.40,
                notional: 1.0,
                method: CalibrationMethod::Bootstrap,

                doc_clause: None,
                cds_valuation_convention: None,
            }),
        }],
    };

    let mut envelope = CalibrationEnvelope {
        schema_url: None,

        schema: crate::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: prior,
    };

    envelope.plan.settings.validation.max_hazard_rate = Some(0.5);
    assert!(
        engine::calibrate(&envelope).is_err(),
        "elected hazard cap must be respected"
    );
    envelope.plan.settings.validation.max_hazard_rate = Some(2.0);
    let result =
        engine::calibrate(&envelope).expect("explicit distressed-credit cap permits calibration");
    assert!(result.result.report.success);

    let ctx = MarketContext::try_from(result.result.final_market).expect("restore context");
    let curve = ctx.get_hazard(hazard_id.as_str()).expect("hazard curve");

    // Independent daily four-node Gauss-Legendre integration of
    // discounted default density and accrued coupon, NYSE IMM dates,
    // ACT/360 premium and survival, 60% LGD and linear discount factors.
    // Allow 1e-7 of intensity for root and quadrature errors.
    let knots: Vec<_> = curve.iter_knots().collect();
    assert_eq!(knots.len(), 3);
    for ((t, actual), expected) in
        knots
            .into_iter()
            .zip([0.2494474835742913, 0.40387058896846517, 1.0021021490119941])
    {
        assert!(
            (actual - expected).abs() < 1e-7,
            "{t}: {actual} vs {expected}"
        );
    }
}

#[test]
fn hazard_calibration_global_solve_sqrt_time_recovers_segment_intensities() {
    let base = Date::from_calendar_date(2025, Month::March, 20).unwrap();
    let currency = Currency::USD;

    let disc = create_test_discount_curve(base);
    let source_market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    let quotes = vec![
        MarketQuote::Cds(CdsQuote::CdsParSpread {
            id: QuoteId::new(format!(
                "CDS-{:?}",
                Date::from_calendar_date(2026, Month::March, 20).unwrap()
            )),
            entity: "ACME-Corp".to_string(),
            pillar: Pillar::Date(Date::from_calendar_date(2026, Month::March, 20).unwrap()),
            spread_bp: 110.0,
            recovery_rate: 0.40,
            convention: CdsConventionKey {
                currency,
                doc_clause: CdsDocClause::IsdaNa,
            },
        }),
        MarketQuote::Cds(CdsQuote::CdsParSpread {
            id: QuoteId::new(format!(
                "CDS-{:?}",
                Date::from_calendar_date(2028, Month::March, 20).unwrap()
            )),
            entity: "ACME-Corp".to_string(),
            pillar: Pillar::Date(Date::from_calendar_date(2028, Month::March, 20).unwrap()),
            spread_bp: 170.0,
            recovery_rate: 0.40,
            convention: CdsConventionKey {
                currency,
                doc_clause: CdsDocClause::IsdaNa,
            },
        }),
        MarketQuote::Cds(CdsQuote::CdsParSpread {
            id: QuoteId::new(format!(
                "CDS-{:?}",
                Date::from_calendar_date(2030, Month::March, 20).unwrap()
            )),
            entity: "ACME-Corp".to_string(),
            pillar: Pillar::Date(Date::from_calendar_date(2030, Month::March, 20).unwrap()),
            spread_bp: 210.0,
            recovery_rate: 0.40,
            convention: CdsConventionKey {
                currency,
                doc_clause: CdsDocClause::IsdaNa,
            },
        }),
        MarketQuote::Cds(CdsQuote::CdsParSpread {
            id: QuoteId::new(format!(
                "CDS-{:?}",
                Date::from_calendar_date(2032, Month::March, 20).unwrap()
            )),
            entity: "ACME-Corp".to_string(),
            pillar: Pillar::Date(Date::from_calendar_date(2032, Month::March, 20).unwrap()),
            spread_bp: 190.0,
            recovery_rate: 0.40,
            convention: CdsConventionKey {
                currency,
                doc_clause: CdsDocClause::IsdaNa,
            },
        }),
    ];

    let (prior, mut market_data) = cal_utils::split_market_context(&source_market);
    cal_utils::extend_market_data(&mut market_data, &quotes);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert("credit".to_string(), cal_utils::quote_set_ids(&quotes));

    let hazard_id_boot: CurveId = "ACME-Corp-BOOT".into();
    let hazard_id_global: CurveId = "ACME-Corp-GLOBAL".into();

    let bootstrap_plan = CalibrationPlan {
        id: "plan-bootstrap".to_string(),
        description: None,
        quote_sets: quote_sets.clone().into_iter().collect(),
        settings: CalibrationConfig::default(),
        steps: vec![CalibrationStep {
            id: "haz".to_string(),
            quote_set: "credit".to_string(),
            params: StepParams::Hazard(HazardCurveParams {
                curve_id: hazard_id_boot.clone(),
                entity: "ACME-Corp".to_string(),
                seniority: Seniority::Senior,
                currency,
                base_date: base,
                discount_curve_id: "TEST-DISC".into(),
                recovery_rate: 0.40,
                notional: 1.0,
                method: CalibrationMethod::Bootstrap,

                doc_clause: None,
                cds_valuation_convention: None,
            }),
        }],
    };

    let bootstrap_env = CalibrationEnvelope {
        schema_url: None,

        schema: crate::api::schema::CalibrationSchema::CURRENT,
        plan: bootstrap_plan,
        market_data: market_data.clone(),
        prior_market: prior.clone(),
    };

    let bootstrap_result = engine::calibrate(&bootstrap_env).expect("bootstrap execute");
    let bootstrap_report = bootstrap_result
        .result
        .step_reports
        .get("haz")
        .expect("bootstrap report");
    assert!(bootstrap_report.success);

    let bootstrap_ctx =
        MarketContext::try_from(bootstrap_result.result.final_market).expect("restore context");
    let bootstrap_curve = bootstrap_ctx
        .get_hazard(hazard_id_boot.as_str())
        .expect("bootstrap curve");

    let mut global_settings = CalibrationConfig::default();
    global_settings.hazard_curve.weighting_scheme = ResidualWeightingScheme::SqrtTime;

    let global_plan = CalibrationPlan {
        id: "plan-global".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings: global_settings.clone(),
        steps: vec![CalibrationStep {
            id: "haz".to_string(),
            quote_set: "credit".to_string(),
            params: StepParams::Hazard(HazardCurveParams {
                curve_id: hazard_id_global.clone(),
                entity: "ACME-Corp".to_string(),
                seniority: Seniority::Senior,
                currency,
                base_date: base,
                discount_curve_id: "TEST-DISC".into(),
                recovery_rate: 0.40,
                notional: 1.0,
                method: CalibrationMethod::GlobalSolve {
                    use_analytical_jacobian: false,
                },

                doc_clause: None,
                cds_valuation_convention: None,
            }),
        }],
    };

    let global_env = CalibrationEnvelope {
        schema_url: None,

        schema: crate::api::schema::CalibrationSchema::CURRENT,
        plan: global_plan,
        market_data,
        prior_market: prior,
    };

    let global_result = engine::calibrate(&global_env).expect("global execute");
    let global_report = global_result
        .result
        .step_reports
        .get("haz")
        .expect("global report");
    assert!(global_report.success);
    assert!(
        global_report.max_residual <= global_settings.hazard_curve.validation_tolerance,
        "max_residual {} exceeds tolerance {}",
        global_report.max_residual,
        global_settings.hazard_curve.validation_tolerance
    );

    let global_ctx =
        MarketContext::try_from(global_result.result.final_market).expect("restore context");
    let global_curve = global_ctx
        .get_hazard(hazard_id_global.as_str())
        .expect("global curve");

    // Same daily ACT/360 default-density worksheet as the distressed
    // case. Both solvers should agree with each independent segment.
    let a: Vec<_> = bootstrap_curve.iter_knots().collect();
    let b: Vec<_> = global_curve.iter_knots().collect();
    assert_eq!(a.len(), 4);
    assert_eq!(b.len(), 4);
    for (((ta, x), (tb, y)), expected) in a.into_iter().zip(b).zip([
        0.018286508884422938,
        0.03362112552876038,
        0.04656628753495153,
        0.021080348012701436,
    ]) {
        assert_eq!(ta, tb);
        assert!((x - expected).abs() < 1e-7, "{ta}: {x} vs {expected}");
        assert!((y - expected).abs() < 1e-7, "{tb}: {y} vs {expected}");
        assert!((x - y).abs() < 1e-7);
    }
}

#[test]
fn hazard_calibration_reprices_par_spread() {
    let base = Date::from_calendar_date(2025, Month::March, 20).unwrap();
    let currency = Currency::USD;
    let recovery_rate = 0.40;
    let spread_bp = 120.0;
    let maturity = Date::from_calendar_date(2026, Month::March, 20).unwrap();

    let disc = create_test_discount_curve(base);
    let source_market = MarketContext::new()
        .insert(disc)
        .expect("insert market curve");

    let cds_quote = CdsQuote::CdsParSpread {
        id: QuoteId::new("CDS-1Y"),
        entity: "APPROX-REF".to_string(),
        pillar: Pillar::Date(maturity),
        spread_bp,
        recovery_rate,
        convention: CdsConventionKey {
            currency,
            doc_clause: CdsDocClause::IsdaNa,
        },
    };

    let credit_quotes = vec![MarketQuote::Cds(cds_quote.clone())];
    let (prior, mut market_data) = cal_utils::split_market_context(&source_market);
    cal_utils::extend_market_data(&mut market_data, &credit_quotes);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert(
        "credit".to_string(),
        cal_utils::quote_set_ids(&credit_quotes),
    );

    let hazard_id: CurveId = "APPROX-REF-SENIOR".into();

    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings: Default::default(),
        steps: vec![CalibrationStep {
            id: "haz".to_string(),
            quote_set: "credit".to_string(),
            params: StepParams::Hazard(HazardCurveParams {
                curve_id: hazard_id.clone(),
                entity: "APPROX-REF".to_string(),
                seniority: Seniority::Senior,
                currency,
                base_date: base,
                discount_curve_id: "TEST-DISC".into(),
                recovery_rate,
                notional: 1.0,
                method: CalibrationMethod::Bootstrap,

                doc_clause: None,
                cds_valuation_convention: None,
            }),
        }],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,

        schema: crate::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: prior,
    };

    let result = engine::calibrate(&envelope).expect("execute");
    let ctx = MarketContext::try_from(result.result.final_market).expect("restore context");

    let mut curve_ids = FxHashMap::default();
    curve_ids.insert("discount".to_string(), "TEST-DISC".to_string());
    curve_ids.insert("credit".to_string(), hazard_id.as_str().to_string());
    let build_ctx = BuildCtx::new(base, cal_utils::STANDARD_NOTIONAL, curve_ids);

    let instrument = build_cds_instrument(&cds_quote, &build_ctx).expect("cds instrument build");

    let pv = instrument.value(&ctx, base).expect("cds valuation");
    let tolerance = 5.0;
    assert!(
        pv.amount().abs() <= tolerance,
        "CDS par spread repricing should be within ${}. PV=${:.6}",
        tolerance,
        pv.amount(),
    );
}
