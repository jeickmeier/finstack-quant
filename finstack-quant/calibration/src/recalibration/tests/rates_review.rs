//! Public-provider regressions for quote replay economics and composition.

#![allow(clippy::expect_used)]

use super::discount::*;
use super::forward_ois::*;
use crate::CalibrationConfig;
use crate::api::engine;
use crate::api::schema::DiscountCurveParams;
use crate::api::validate::parse_envelope;
use crate::config::{CalibrationMethod, RatesStepConventions};
use crate::quotes::RateQuote;
use crate::quotes::{Pillar, QuoteId};
use crate::recalibration::CachedRecalibrationProvider;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, RateCalibrationRecipe};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::types::{CurveId, IndexId};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::recalibration::QuoteBump;
use finstack_quant_valuations_core::recalibration::{
    RateMarketRecalibrationRequest, RecalibrationProvider,
};
use serde_json::{Value, json};
use std::sync::Arc;

fn calibrate(input: &str) -> std::result::Result<Arc<MarketContext>, Box<dyn std::error::Error>> {
    let envelope = parse_envelope(input)?;
    let result = engine::calibrate(&envelope)?;
    for (step, report) in &result.result.step_reports {
        assert!(report.success, "fixture step {step} failed: {report:?}");
    }
    Ok(Arc::new(MarketContext::try_from(
        result.result.final_market,
    )?))
}

fn joint_swap_fixture() -> std::result::Result<Value, Box<dyn std::error::Error>> {
    let mut input: Value = serde_json::from_str(include_str!(
        "../../../examples/market_bootstrap/02_usd_3m_forward_curve.json"
    ))?;
    input["plan"]["quote_sets"]["sofr_3m_quotes"] = json!(["FWD-1Y", "FWD-2Y", "FWD-5Y"]);
    let quotes = input["market_data"]
        .as_array_mut()
        .expect("example market data is an array");
    quotes.retain(|quote| quote["type"] != "fra");
    for (years, rate) in [(1, 0.02), (2, 0.04), (5, 0.06)] {
        quotes.push(json!({
            "kind": "rate_quote",
            "type": "swap",
            "id": format!("FWD-{years}Y"),
            "index": "USD-SOFR-3M",
            "pillar": {"tenor": {"count": years, "unit": "years"}},
            "rate": rate
        }));
    }
    Ok(input)
}

#[test]
fn linked_rate_replay_reprices_bumped_swaps_with_bumped_discounting()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let mut input = joint_swap_fixture()?;
    let source = calibrate(&input.to_string())?;
    // Authored parallel +1bp quote panel in envelope order.
    let rows = input["market_data"].as_array_mut().expect("quotes");
    assert_eq!(rows.len(), 9);
    for (row, rate) in rows.iter_mut().zip([
        0.0526, 0.0521, 0.0511, 0.0491, 0.0451, 0.0411, 0.0201, 0.0401, 0.0601,
    ]) {
        row["rate"] = json!(rate);
    }
    let direct = calibrate(&input.to_string())?;
    let provider = CachedRecalibrationProvider::default();
    let replay =
        provider.rebuild_rate_market(&RateMarketRecalibrationRequest::LinkedDiscountForward {
            market: Arc::clone(&source),
            discount_curve_id: "USD-OIS".into(),
            forward_curve_id: "USD-SOFR-3M".into(),
            bump: QuoteBump::ParallelBp(1.0),
        })?;

    // Par instruments have zero PV. The USD 0.01 gate is 1e-8 of USD 1m.
    let as_of = time::macros::date!(2026 - 05 - 08);
    for (years, rate, maturity) in [
        (1, 0.0201, time::macros::date!(2027 - 05 - 12)),
        (2, 0.0401, time::macros::date!(2028 - 05 - 12)),
        (5, 0.0601, time::macros::date!(2031 - 05 - 12)),
    ] {
        let swap = projection_swap(as_of, years, rate, maturity)?;
        for market in [&direct, &replay] {
            let pv = swap.base_value_raw(market, as_of)?;
            assert!(pv.abs() <= 0.01, "{years}Y par PV USD {pv}");
        }
    }
    Ok(())
}

#[test]
fn single_ois_quote_replay_composes_and_preserves_zero_shock_identity()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let source = calibrate(include_str!(
        "../../../examples/market_bootstrap/01_usd_discount.json"
    ))?;
    let provider = CachedRecalibrationProvider::default();
    let bump = |market: Arc<MarketContext>, bp: f64| {
        provider.rebuild_rate_market(&RateMarketRecalibrationRequest::SingleOis {
            market,
            curve_id: "USD-OIS".into(),
            bump: QuoteBump::ParallelBp(bp),
        })
    };
    let plus_one = bump(Arc::clone(&source), 1.0)?;
    let twice = bump(Arc::clone(&plus_one), 1.0)?;
    let direct_two = bump(Arc::clone(&source), 2.0)?;
    let zero_after = bump(Arc::clone(&plus_one), 0.0)?;
    let restored = bump(Arc::clone(&plus_one), -1.0)?;

    assert!(
        (source.get_discount("USD-OIS")?.df(5.0)? - plus_one.get_discount("USD-OIS")?.df(5.0)?)
            .abs()
            > 1e-6,
        "fixture must have a material response to the first quote shock"
    );
    for time in [0.25, 1.0, 2.0, 5.0, 10.0] {
        for (label, actual, expected) in [
            ("+1bp then +1bp equals +2bp", &twice, &direct_two),
            (
                "zero shock preserves the bumped market",
                &zero_after,
                &plus_one,
            ),
            (
                "inverse quote shock restores the source",
                &restored,
                &source,
            ),
        ] {
            let actual_df = actual.get_discount("USD-OIS")?.df(time)?;
            let expected_df = expected.get_discount("USD-OIS")?.df(time)?;
            assert!(
                (actual_df - expected_df).abs() <= 1e-10,
                "{label} at t={time}: actual={actual_df:.15}, expected={expected_df:.15}"
            );
        }
    }
    Ok(())
}

#[test]
fn linked_rate_quote_replay_composes_both_curve_recipes()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let source = calibrate(&joint_swap_fixture()?.to_string())?;
    let provider = CachedRecalibrationProvider::default();
    let bump = |market: Arc<MarketContext>, bp: f64| {
        provider.rebuild_rate_market(&RateMarketRecalibrationRequest::LinkedDiscountForward {
            market,
            discount_curve_id: "USD-OIS".into(),
            forward_curve_id: "USD-SOFR-3M".into(),
            bump: QuoteBump::ParallelBp(bp),
        })
    };
    let plus_one = bump(Arc::clone(&source), 1.0)?;
    let twice = bump(Arc::clone(&plus_one), 1.0)?;
    let direct_two = bump(Arc::clone(&source), 2.0)?;
    let zero_after = bump(Arc::clone(&plus_one), 0.0)?;
    let restored = bump(Arc::clone(&plus_one), -1.0)?;

    for time in [0.25, 1.0, 2.0, 3.0, 5.0] {
        for (label, actual, expected) in [
            ("+1bp then +1bp equals +2bp", &twice, &direct_two),
            (
                "zero shock preserves the bumped market",
                &zero_after,
                &plus_one,
            ),
            (
                "inverse quote shock restores the source",
                &restored,
                &source,
            ),
        ] {
            let actual_df = actual.get_discount("USD-OIS")?.df(time)?;
            let expected_df = expected.get_discount("USD-OIS")?.df(time)?;
            assert!(
                (actual_df - expected_df).abs() <= 1e-10,
                "{label}, discount at t={time}: actual={actual_df:.15}, expected={expected_df:.15}"
            );
            let actual_forward = actual.get_forward("USD-SOFR-3M")?.df(time)?;
            let expected_forward = expected.get_forward("USD-SOFR-3M")?.df(time)?;
            assert!(
                (actual_forward - expected_forward).abs() <= 1e-9,
                "{label}, forward at t={time}: actual={actual_forward:.15}, \
                 expected={expected_forward:.15}"
            );
        }
    }
    Ok(())
}

fn discount_floor_fixture(
    rate: f64,
) -> std::result::Result<(DiscountCurve, RateCalibrationRecipe), Box<dyn std::error::Error>> {
    let base_date = Date::from_calendar_date(2025, time::Month::January, 2)?;
    let mut quotes = Vec::new();
    for tenor in ["1Y", "2Y"] {
        quotes.push(RateQuote::Deposit {
            id: QuoteId::new(format!("USD-{tenor}")),
            index: IndexId::new("USD-SOFR-OIS"),
            pillar: Pillar::Tenor(tenor.parse()?),
            rate,
        });
    }
    let params = DiscountCurveParams {
        curve_id: CurveId::new("USD-OIS"),
        base_date,
        currency: Currency::USD,
        method: CalibrationMethod::Bootstrap,
        interpolation: InterpStyle::LogLinear,
        extrapolation: ExtrapolationPolicy::Extend,
        overnight_projection: None,
        pricing_forward_id: None,
        conventions: RatesStepConventions {
            curve_day_count: Some(DayCount::Act365F),
            ois_compounding: None,
        },
    };
    let curve = solve_discount_curve(
        &quotes,
        &params,
        &MarketContext::new(),
        &CalibrationConfig::default(),
    )?;
    let recipe = required_discount_rate_calibration(&curve)?.clone();
    Ok((curve, recipe))
}

#[test]
fn discount_replay_preserves_absent_forward_floor_in_negative_rate_market()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let (source, recipe) = discount_floor_fixture(-0.015)?;
    let replay = bump_discount_curve_from_rate_calibration_cached(
        &RateRecalibrationCache::default(),
        &source,
        &recipe,
        &MarketContext::new(),
        &QuoteBump::ParallelBp(0.0),
    )?;

    assert!(replay.df(2.0)? > 1.0);
    for time in [0.0, 0.25, 0.5, 1.0, 1.5, 2.0] {
        assert!(
            (replay.df(time)? - source.df(time)?).abs() < 1e-14,
            "zero replay changed the negative-rate curve at t={time}"
        );
    }
    Ok(())
}

#[test]
fn discount_replay_supports_negative_shifted_positive_curve()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    let (source, recipe) = discount_floor_fixture(0.03)?;
    let replay = bump_discount_curve_from_rate_calibration_cached(
        &RateRecalibrationCache::default(),
        &source,
        &recipe,
        &MarketContext::new(),
        &QuoteBump::ParallelBp(0.0),
    )?;

    for time in [0.0, 0.25, 0.5, 1.0, 1.5, 2.0] {
        assert!(
            (replay.df(time)? - source.df(time)?).abs() < 1e-14,
            "zero replay changed the positive-rate curve at t={time}"
        );
    }

    let down = bump_discount_curve_from_rate_calibration_cached(
        &RateRecalibrationCache::default(),
        &source,
        &recipe,
        &MarketContext::new(),
        &QuoteBump::ParallelBp(-400.0),
    )?;
    assert!(down.df(2.0)? > 1.0);
    Ok(())
}

#[test]
fn bucketed_swap_dv01_replays_one_exact_projection_quote()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    use finstack_quant_valuations_core::metrics::MetricId;
    use finstack_quant_valuations_core::metrics::sensitivities::dv01::rate_quote_bucket_labels;

    let input = joint_swap_fixture()?;
    let center = calibrate(&input.to_string())?;
    let curve = center.get_forward("USD-SOFR-3M")?;
    let binding = curve
        .rate_calibration()
        .unwrap()
        .execution
        .as_ref()
        .unwrap()
        .bindings
        .iter()
        .find(|binding| binding.quote_id == "FWD-2Y")
        .expect("executed quote");
    let as_of = center.get_discount("USD-OIS")?.base_date();
    let swap = projection_swap(as_of, 2, 0.043, time::macros::date!(2028 - 05 - 12))?;
    let result = swap.price_with_metrics(
        &center,
        as_of,
        &[MetricId::BucketedDv01, MetricId::Dv01],
        crate::recalibration::pricing_options(),
    )?;
    let bindings = &curve
        .rate_calibration()
        .unwrap()
        .execution
        .as_ref()
        .unwrap()
        .bindings;
    let index = bindings
        .iter()
        .position(|candidate| candidate == binding)
        .expect("executed quote index");
    let labels = rate_quote_bucket_labels(&"USD-SOFR-3M".into(), bindings)?;
    let key = format!("bucketed_dv01::USD-SOFR-3M::{}", labels[index]);
    // USD 1m, 30/360 semiannual. Discounted half-year coupons at
    // Nov/May 12, 2026-28 on the ACT/360 deposit + annual OIS worksheet.
    // Projection-only PV01 = USD 100 per annuity year. Parallel includes
    // the annuity change on the -30bp fixed spread.
    assert!(
        (result.measures[key.as_str()] - 187.97982287910705).abs() < 1e-6,
        "{:?}",
        result.measures
    );
    assert!((result.measures["dv01"] - 188.66031064225444).abs() <= 0.02);
    assert!((result.measures["bucketed_dv01"] - 188.66030794092012).abs() <= 0.02);
    Ok(())
}

fn projection_swap(
    as_of: Date,
    years: u32,
    rate: f64,
    maturity: Date,
) -> std::result::Result<Box<dyn Instrument>, Box<dyn std::error::Error>> {
    let ctx = crate::build::BuildCtx::new(
        as_of,
        1_000_000.,
        [
            ("discount".into(), "USD-OIS".into()),
            ("forward".into(), "USD-SOFR-3M".into()),
        ]
        .into_iter()
        .collect(),
    );
    let quote = RateQuote::Swap {
        id: QuoteId::new(format!("FWD-{years}Y")),
        index: IndexId::new("USD-SOFR-3M"),
        pillar: Pillar::Tenor(format!("{years}Y").parse()?),
        rate,
        spread_decimal: None,
    };
    let (swap, pillar) = crate::build::rates::build_rate_instrument_with_dates(&quote, &ctx)?;
    assert_eq!(pillar, maturity);
    Ok(swap)
}
