//! Explainability tests for calibration canonical.
//!
//! canonical captures explainability traces at the per-step report level.

use crate::cal_utils;
use finstack_quant_calibration::CalibrationConfig;
use finstack_quant_calibration::api::engine;
use finstack_quant_calibration::api::schema::{
    CalibrationEnvelope, CalibrationPlan, CalibrationStep, ForwardCurveParams, StepParams,
};
use finstack_quant_calibration::quotes::MarketQuote;
use finstack_quant_calibration::quotes::RateQuote;
use finstack_quant_calibration::quotes::{Pillar, QuoteId};
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::create_date;
use finstack_quant_core::explain::TraceEntry;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::types::IndexId;
use time::Month;

fn base_discount_curve(base_date: finstack_quant_core::dates::Date) -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots(vec![
            (0.0, 1.0),
            (0.2465753424657534, 0.9888),
            (0.4958904109589041, 0.9775),
            (1.0, 0.9550),
            (2.0, 0.9100),
        ])
        .interp(InterpStyle::MonotoneConvex)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap()
}

fn forward_quotes() -> Vec<MarketQuote> {
    vec![
        MarketQuote::Rates(RateQuote::Fra {
            id: "FRA-1".into(),
            index: IndexId::new("USD-LIBOR-3M"),
            start: Pillar::Date(create_date(2025, Month::April, 15).unwrap()),
            end: Pillar::Date(create_date(2025, Month::July, 15).unwrap()),
            rate: 0.045,
        }),
        MarketQuote::Rates(RateQuote::Fra {
            id: "FRA-2".into(),
            index: IndexId::new("USD-LIBOR-3M"),
            start: Pillar::Date(create_date(2025, Month::July, 15).unwrap()),
            end: Pillar::Date(create_date(2025, Month::October, 15).unwrap()),
            rate: 0.046,
        }),
    ]
}

#[test]
fn explanation_not_computed_by_default() {
    let base_date = create_date(2025, Month::January, 15).unwrap();

    let ctx = MarketContext::new()
        .insert(base_discount_curve(base_date))
        .expect("insert market curve");
    let fwd_quotes = forward_quotes();
    let (prior, mut market_data) = cal_utils::split_market_context(&ctx);
    cal_utils::extend_market_data(&mut market_data, &fwd_quotes);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert("fwd".to_string(), cal_utils::quote_set_ids(&fwd_quotes));

    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings: CalibrationConfig::default(),
        steps: vec![CalibrationStep {
            id: "fwd".to_string(),
            quote_set: "fwd".to_string(),
            params: StepParams::Forward(ForwardCurveParams {
                curve_id: CurveId::from("USD-SOFR-3M"),
                currency: Currency::USD,
                base_date,
                index_tenor: Some(finstack_quant_core::dates::Tenor::quarterly()),
                discount_curve_id: CurveId::from("USD-OIS"),
                interpolation: Default::default(),
                extrapolation: finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
                conventions: Default::default(),
            }),
        }],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,

        schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: prior,
    };

    let result = engine::calibrate(&envelope).expect("execute");
    let step = result.result.step_reports.get("fwd").expect("step report");

    assert!(step.explanation.is_none());
}

#[test]
fn explanation_is_present_when_enabled() {
    let base_date = create_date(2025, Month::January, 15).unwrap();

    let ctx = MarketContext::new()
        .insert(base_discount_curve(base_date))
        .expect("insert market curve");
    let fwd_quotes = forward_quotes();
    let (prior, mut market_data) = cal_utils::split_market_context(&ctx);
    cal_utils::extend_market_data(&mut market_data, &fwd_quotes);
    let mut quote_sets: FxHashMap<String, Vec<QuoteId>> = FxHashMap::default();
    quote_sets.insert("fwd".to_string(), cal_utils::quote_set_ids(&fwd_quotes));

    // The wire form is how hosts enable tracing: a JSON plan setting.
    let settings: CalibrationConfig = serde_json::from_value(serde_json::json!({
        "explain": {"enabled": true},
        "compute_diagnostics": true,
    }))
    .expect("explain is a wire setting");
    assert!(settings.explain.enabled && settings.explain.max_entries.is_none());

    let plan = CalibrationPlan {
        id: "plan".to_string(),
        description: None,
        quote_sets: quote_sets.into_iter().collect(),
        settings,
        steps: vec![CalibrationStep {
            id: "fwd".to_string(),
            quote_set: "fwd".to_string(),
            params: StepParams::Forward(ForwardCurveParams {
                curve_id: CurveId::from("USD-SOFR-3M"),
                currency: Currency::USD,
                base_date,
                index_tenor: Some(finstack_quant_core::dates::Tenor::quarterly()),
                discount_curve_id: CurveId::from("USD-OIS"),
                interpolation: Default::default(),
                extrapolation: finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
                conventions: Default::default(),
            }),
        }],
    };

    let envelope = CalibrationEnvelope {
        schema_url: None,

        schema: finstack_quant_calibration::api::schema::CalibrationSchema::CURRENT,
        plan,
        market_data,
        prior_market: prior,
    };

    let result = engine::calibrate(&envelope).expect("execute");
    let step = result.result.step_reports.get("fwd").expect("step report");

    assert!(step.success);
    let trace = step.explanation.as_ref().expect("step trace");
    let TraceEntry::ComputationStep { name, metadata, .. } = &trace.entries[0] else {
        panic!("unexpected entry {:?}", trace.entries[0]);
    };
    assert_eq!(name, "global_solve");
    let metadata = metadata.as_ref().expect("solve metadata");
    assert_eq!(
        metadata["solved_params"].as_array().map(Vec::len),
        metadata["times"].as_array().map(Vec::len)
    );

    // The plan-level trace nests every step trace under its step marker.
    let plan_trace = result
        .result
        .report
        .explanation
        .as_ref()
        .expect("plan trace");
    assert!(plan_trace.entries.iter().any(
        |entry| matches!(entry, TraceEntry::ComputationStep { name, .. } if name == "global_solve")
    ));

    // Per-quote rows carry the market quote next to the residual.
    let rows = step.quote_rows();
    let quoted: Vec<_> = rows.iter().map(|row| row.quote_value).collect();
    assert_eq!(quoted, [Some(0.045), Some(0.046)]);

    // The exported Jacobian has one row per quote and one column per solved
    // parameter, and reproduces each quote's reported sensitivity.
    let diagnostics = step.diagnostics.as_ref().expect("diagnostics");
    let jacobian = diagnostics
        .jacobian
        .as_ref()
        .expect("a global solve exports its Jacobian");
    let n_params = metadata["solved_params"]
        .as_array()
        .expect("solved parameters")
        .len();
    assert_eq!(jacobian.len(), diagnostics.per_quote.len());
    // Receive-fixed cash settlement, ACT/360. Differentiate the two
    // dated growth factors at par, with linear projection to Apr 15.
    // The July reset is a pillar so its first derivative cancels.
    assert_eq!(n_params, 2);
    assert_eq!(jacobian.len(), 2);
    for ((row, quote), (expected, sensitivity)) in
        jacobian.iter().zip(&diagnostics.per_quote).zip([
            ([-0.2527269410456062, 0.], 0.2527269410456062),
            ([0., -0.2498055555555556], 0.2498055555555556),
        ])
    {
        assert_eq!(row.len(), 2);
        // Central finite-difference roundoff on the normalized residual.
        for (actual, want) in row.iter().zip(expected) {
            assert!((*actual - want).abs() < 1e-7, "{row:?}");
        }
        assert!((quote.sensitivity - sensitivity).abs() < 1e-7);
    }
}

#[test]
fn disabled_explain_is_omitted_from_the_wire_form() {
    let json = serde_json::to_value(CalibrationConfig::default()).expect("serialize");
    assert!(json.get("explain").is_none());
}
