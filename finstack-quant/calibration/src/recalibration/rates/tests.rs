#![allow(clippy::expect_used, clippy::panic)]

use super::discount::*;
use super::forward_ois::*;
use crate::CalibrationConfig;
use crate::api::schema::{DiscountCurveParams, ForwardCurveParams, StepParams};
use crate::config::CalibrationMethod;
use crate::config::RatesStepConventions;
use crate::quotes::MarketQuote;
use crate::quotes::Pillar;
use crate::quotes::QuoteId;
use crate::quotes::RateQuote;
use crate::step_runtime;
use crate::targets::rate_recipe::{original_execution, rate_quotes_from_recipe};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::RateCalibrationQuote;
use finstack_quant_core::market_data::term_structures::{
    DiscountCurve, ForwardCurve, OvernightProjection, RateCalibrationCurveRole,
    RateCalibrationRecipe,
};
use finstack_quant_core::math::interp::ExtrapolationPolicy;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::types::IndexId;
use finstack_quant_valuations_core::recalibration::QuoteBump;
use std::cell::Cell;
use std::sync::Arc;
use time::Duration;

use finstack_quant_core::market_data::term_structures::{
    RateCalibrationMethod, RateCalibrationPillar,
};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_valuations_core::market::conventions::ids::IrFutureContractId;

const LINKED_OIS_TENORS: [&str; 3] = ["6M", "1Y", "2Y"];
const LINKED_OIS_DEPOSIT_RATES: [f64; 3] = [0.0430, 0.0410, 0.0390];

fn linked_single_curve_ois_market() -> (MarketContext, CurveId, CurveId, Vec<f64>) {
    linked_ois_market_at_rates(LINKED_OIS_DEPOSIT_RATES)
}

fn linked_ois_market_at_rates(rates: [f64; 3]) -> (MarketContext, CurveId, CurveId, Vec<f64>) {
    let base_date = Date::from_calendar_date(2025, time::Month::January, 2).expect("valid date");
    let discount_curve_id = CurveId::new("USD-OIS");
    let forward_curve_id = CurveId::new("USD-SOFR-OIS");
    let index_id = IndexId::new("USD-SOFR-OIS");
    let quotes: Vec<_> = LINKED_OIS_TENORS
        .into_iter()
        .zip(rates)
        .map(|(tenor, rate)| RateQuote::Deposit {
            id: QuoteId::new(format!("USD-DEP-{tenor}")),
            index: index_id.clone(),
            pillar: Pillar::Tenor(tenor.parse().expect("valid tenor")),
            rate,
        })
        .collect();
    let params = DiscountCurveParams {
        curve_id: discount_curve_id.clone(),
        currency: Currency::USD,
        base_date,
        method: CalibrationMethod::Bootstrap,
        interpolation: InterpStyle::LogLinear,
        extrapolation: ExtrapolationPolicy::Extend,
        overnight_projection: Some(OvernightProjection {
            index_id,
            projection_curve_id: forward_curve_id.clone(),
        }),
        pricing_forward_id: None,
        conventions: RatesStepConventions {
            ois_compounding: Some(
                finstack_quant_cashflows::builder::FloatingLegCompounding::Simple,
            ),
            curve_day_count: Some(DayCount::Act365F),
        },
    };
    let discount = solve_discount_curve(
        &quotes,
        &params,
        &MarketContext::new(),
        &CalibrationConfig::default(),
    )
    .expect("fit source deposit quotes")
    .to_builder_with_id(discount_curve_id.clone())
    .fx_policy("single_curve_ois::USD")
    .build()
    .expect("discount representation");

    let projection_grid = vec![0.0, 0.237, 0.849, 1.347, 2.41];
    (
        MarketContext::new()
            .insert(discount)
            .expect("publish source and projection"),
        discount_curve_id,
        forward_curve_id,
        projection_grid,
    )
}

#[test]
fn exact_discount_rate_replay_moves_only_the_matched_quote() {
    let base = time::macros::date!(2025 - 01 - 02);
    let short = time::macros::date!(2025 - 07 - 02);
    let long = time::macros::date!(2026 - 01 - 02);
    let params = DiscountCurveParams {
        curve_id: CurveId::new("GBP-SONIA"),
        currency: Currency::GBP,
        base_date: base,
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
    let quotes: Vec<_> = [("SHORT", short, 0.041), ("LONG", long, 0.057)]
        .into_iter()
        .map(|(id, end, rate)| RateQuote::Deposit {
            id: QuoteId::new(id),
            index: IndexId::new("GBP-SONIA-OIS"),
            pillar: Pillar::Date(end),
            rate,
        })
        .collect();
    let context = MarketContext::new();
    let config = CalibrationConfig::default();
    let center = solve_discount_curve(&quotes, &params, &context, &config).unwrap();
    let target = CalibrationQuoteCoordinate {
        quote_id: "LONG".into(),
        pillar_date: long,
    };
    let raised = bump_discount_rate_quote(&center, &context, &target, 1.0).unwrap();
    let expected = [quotes[0].clone(), quotes[1].bump_rate_bp(1.0)];
    let rebuilt = solve_discount_curve(&expected, &params, &context, &config).unwrap();
    assert_eq!(raised.dfs(), rebuilt.dfs());
    assert_eq!(
        raised.df_on_date(short).unwrap(),
        center.df_on_date(short).unwrap()
    );
    let actual = raised.df_on_date(long).unwrap() - center.df_on_date(long).unwrap();
    let expected = (1.0_f64 / 1.0571) - (1.0_f64 / 1.057);
    assert!((actual - expected).abs() < 1e-10);
    let wrong_date = CalibrationQuoteCoordinate {
        pillar_date: short,
        ..target
    };
    assert!(
        bump_discount_rate_quote(&center, &context, &wrong_date, 1.0)
            .unwrap_err()
            .to_string()
            .contains("resolved pillar")
    );
}

#[test]
fn exact_shared_ois_rate_reprices_one_quote_in_both_views() {
    let (market, discount_id, forward_id, _) = linked_single_curve_ois_market();
    let discount = market
        .get_discount(discount_id.as_str())
        .expect("center discount");
    let recipe = required_discount_rate_calibration(&discount).expect("discount recipe");
    let row = original_execution(recipe)
        .expect("execution")
        .bindings
        .iter()
        .find(|binding| binding.quote_id == "USD-DEP-1Y")
        .expect("qualified 1Y binding");
    let quote = CalibrationQuoteCoordinate {
        quote_id: row.quote_id.clone(),
        pillar_date: row.pillar_date,
    };

    let shocked = bump_linked_ois_rate_quote(&market, &discount_id, &forward_id, &quote, 1.0)
        .expect("one selected OIS quote shock");
    let raised = shocked
        .get_discount(discount_id.as_str())
        .expect("shocked discount");
    let projected = shocked
        .get_forward(forward_id.as_str())
        .expect("shocked projection");
    assert!(
        raised.df_on_date(quote.pillar_date).expect("raised DF")
            < discount.df_on_date(quote.pillar_date).expect("original DF")
    );
    for t in [0.0, 0.2149, 0.8911, 1.012, 2.5] {
        assert_eq!(projected.df(t).unwrap(), raised.df(t).unwrap());
    }
    let wrong = CalibrationQuoteCoordinate {
        quote_id: "USD-DEP-2Y".into(),
        ..quote
    };
    assert!(bump_linked_ois_rate_quote(&market, &discount_id, &forward_id, &wrong, 1.0).is_err());
}

#[test]
fn registered_linked_ois_dv01_replays_each_source_quote_once() {
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::instruments::{Instrument, PayReceive};
    use finstack_quant_valuations_core::metrics::{MetricId, format_key_rate_label};
    use finstack_quant_valuations_rates::irs::{ConventionSwapParams, InterestRateSwap};

    let (market, source, alias, _) = linked_single_curve_ois_market();
    let discount = market.get_discount(&source).unwrap();
    let as_of = discount.base_date();
    let swap = InterestRateSwap::from_conventions(ConventionSwapParams {
        id: "LINKED-OIS-DV01".into(),
        notional: Money::from((1_000_000_i64, Currency::USD)),
        side: PayReceive::Pay,
        fixed_rate: 0.04,
        start_date: time::macros::date!(2025 - 01 - 13),
        maturity: time::macros::date!(2026 - 07 - 13),
        index_id: "USD-SOFR-OIS".into(),
        discount_curve_id: source.clone(),
        forward_curve_id: alias.clone(),
    })
    .unwrap();
    let result = swap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01, MetricId::BucketedDv01],
            crate::recalibration::pricing_options(),
        )
        .unwrap();

    // Rebuild from the authored deposit rates independently of the metric's replay provider.
    let reference = |bucket: Option<usize>| {
        let price = |shift: f64| {
            let mut rates = LINKED_OIS_DEPOSIT_RATES;
            for (index, rate) in rates.iter_mut().enumerate() {
                if bucket.is_none_or(|selected| selected == index) {
                    *rate += shift;
                }
            }
            let (shocked, ..) = linked_ois_market_at_rates(rates);
            swap.base_value_raw(&shocked, as_of).unwrap()
        };
        (price(1e-4) - price(-1e-4)) / 2.0
    };
    assert!((result.measures["dv01"] - reference(None)).abs() < 1e-6);

    let execution = original_execution(discount.rate_calibration().unwrap()).unwrap();
    let mut expected_total = 0.0;
    for (index, tenor) in LINKED_OIS_TENORS.into_iter().enumerate() {
        let id = format!("USD-DEP-{tenor}");
        let row = execution
            .bindings
            .iter()
            .find(|row| row.quote_id == id)
            .unwrap();
        let label = format_key_rate_label(row.pillar_time);
        let key = format!("bucketed_dv01::{source}::{label}");
        let expected = reference(Some(index));
        assert!(
            (result.measures[key.as_str()] - expected).abs() < 1e-6,
            "{id}"
        );
        expected_total += expected;
    }
    assert!((result.measures["bucketed_dv01"] - expected_total).abs() < 1e-6);
    let alias_prefix = format!("bucketed_dv01::{alias}::");
    assert!(
        !result
            .measures
            .keys()
            .any(|id| id.as_str().starts_with(&alias_prefix))
    );
}

#[test]
fn linked_single_curve_ois_quote_shock_derives_projection_from_discount() {
    let (market, discount_curve_id, forward_curve_id, projection_grid) =
        linked_single_curve_ois_market();

    let shocked = bump_market_via_rate_quote_shock(
        &market,
        &discount_curve_id,
        &forward_curve_id,
        &QuoteBump::ParallelBp(5.0),
    )
    .expect("linked OIS quote shock");
    let shocked_discount = shocked
        .get_discount(discount_curve_id.as_str())
        .expect("shocked discount representation");
    let shocked_forward = shocked
        .get_forward(forward_curve_id.as_str())
        .expect("shocked projection representation");
    let source_discount = market
        .get_discount(discount_curve_id.as_str())
        .expect("source discount representation");
    let source_forward = market
        .get_forward(forward_curve_id.as_str())
        .expect("source projection representation");

    for period in projection_grid.windows(2) {
        let (start, end) = (period[0], period[1]);
        let discount_implied =
            (shocked_discount.df(start).unwrap() / shocked_discount.df(end).unwrap() - 1.0)
                / (end - start);
        let projected = shocked_forward
            .rate_between(start, end, end - start)
            .expect("projection-grid forward");
        assert!(
            (projected - discount_implied).abs() < 1e-12,
            "linked OIS representations diverged over [{start}, {end}]: \
             projection={projected:.12}, discount-implied={discount_implied:.12}"
        );
    }
    assert!(
        (shocked_discount.df(1.0).expect("valid") - source_discount.df(1.0).expect("valid")).abs()
            > 1e-8,
        "non-zero shared quote shock must move the linked discount curve"
    );

    assert_eq!(shocked_forward.id(), source_forward.id());
    assert_eq!(shocked_forward.knots(), source_forward.knots());
    assert_eq!(shocked_forward.index_tenor(), source_forward.index_tenor());
    assert_eq!(shocked_forward.day_count(), source_forward.day_count());
    assert_eq!(
        shocked_forward.interp_style(),
        source_forward.interp_style()
    );
    assert_eq!(
        shocked_forward.extrapolation(),
        source_forward.extrapolation()
    );
    assert_eq!(shocked_forward.fx_policy(), source_forward.fx_policy());
    assert_eq!(
        shocked_forward.rate_calibration(),
        shocked_discount.rate_calibration()
    );
    assert_ne!(
        shocked_forward.rate_calibration().unwrap().quotes,
        source_forward.rate_calibration().unwrap().quotes
    );
}

#[test]
fn linked_ois_projection_preserves_curve_clock_and_contractual_accrual() {
    let (market, discount_curve_id, forward_curve_id, projection_grid) =
        linked_single_curve_ois_market();

    let shocked = bump_market_via_rate_quote_shock(
        &market,
        &discount_curve_id,
        &forward_curve_id,
        &QuoteBump::ParallelBp(5.0),
    )
    .expect("linked OIS quote shock");
    let shocked_discount = shocked
        .get_discount(discount_curve_id.as_str())
        .expect("shocked discount representation");
    let shocked_forward = shocked
        .get_forward(forward_curve_id.as_str())
        .expect("shocked projection representation");

    assert_eq!(shocked_forward.day_count(), DayCount::Act365F);
    assert_eq!(shocked_discount.day_count(), DayCount::Act365F);
    for period in projection_grid.windows(2) {
        let (start, end) = (period[0], period[1]);
        let start_date =
            shocked_forward.base_date() + Duration::days((start * 360.0).round() as i64);
        let end_date = shocked_forward.base_date() + Duration::days((end * 360.0).round() as i64);
        let tau = (end_date - start_date).whole_days() as f64 / 360.0;
        let date_implied = (shocked_discount.df_on_date(start_date).unwrap()
            / shocked_discount.df_on_date(end_date).unwrap()
            - 1.0)
            / tau;
        let projected = shocked_forward
            .rate_between_dates(start_date, end_date, tau)
            .unwrap();
        assert!(
            (projected - date_implied).abs() < 1e-12,
            "mixed-day-count linked projection diverged over {start_date}..{end_date}: \
             projection={projected:.12}, date-implied={date_implied:.12}"
        );
    }
}

#[test]
fn linked_replay_rejects_a_projection_inconsistent_with_its_source_discount() {
    let (market, discount_id, forward_id, _) = linked_single_curve_ois_market();
    let source = market.get_forward(forward_id.as_str()).unwrap();
    let altered = source
        .rebuild_with_knots(
            source
                .knots()
                .iter()
                .zip(source.factors())
                .map(|(&time, &df)| (time, if time > 0.0 { df * 0.95 } else { df })),
        )
        .unwrap()
        .to_builder_with_id(source.id().clone())
        .rate_calibration(source.rate_calibration().unwrap().clone())
        .build()
        .unwrap();
    let error = market.insert(altered).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("only be published by its source")
    );
    assert_ne!(discount_id, forward_id);
}

#[test]
fn linked_ois_quote_shock_verifies_source_before_calibrating_target() {
    let (market, discount_curve_id, forward_curve_id, _) = linked_single_curve_ois_market();
    DISCOUNT_CALIBRATION_RUNS.with(|runs| runs.set(0));

    let shocked = bump_market_via_rate_quote_shock(
        &market,
        &discount_curve_id,
        &forward_curve_id,
        &QuoteBump::ParallelBp(5.0),
    )
    .expect("linked OIS quote shock");

    assert_eq!(
        DISCOUNT_CALIBRATION_RUNS.with(Cell::get),
        2,
        "one solve verifies the source, one fits the shocked quotes"
    );
    assert_eq!(
        shocked
            .get_discount(discount_curve_id.as_str())
            .expect("shocked discount curve")
            .knots(),
        market
            .get_discount(discount_curve_id.as_str())
            .expect("source discount curve")
            .knots(),
        "single calibration must still be sampled on the source discount grid"
    );
}

#[test]
fn rate_recalibration_cache_reuses_identical_market_shock() {
    let (market, discount_curve_id, forward_curve_id, _) = linked_single_curve_ois_market();
    let cache = RateRecalibrationCache::default();
    DISCOUNT_CALIBRATION_RUNS.with(|runs| runs.set(0));

    let first = bump_market_via_rate_quote_shock_cached(
        &cache,
        &market,
        &discount_curve_id,
        &forward_curve_id,
        &QuoteBump::ParallelBp(5.0),
    )
    .expect("first cached quote shock");
    let second = bump_market_via_rate_quote_shock_cached(
        &cache,
        &market,
        &discount_curve_id,
        &forward_curve_id,
        &QuoteBump::ParallelBp(5.0),
    )
    .expect("reused cached quote shock");

    assert!(Arc::ptr_eq(&first, &second));
    assert_eq!(
        DISCOUNT_CALIBRATION_RUNS.with(Cell::get),
        2,
        "identical requests share both verification and shocked calibration"
    );
}

#[test]
fn linked_rate_cache_preserves_each_source_market() {
    use finstack_quant_core::market_data::scalars::MarketScalar;

    let (market, discount_id, forward_id, _) = linked_single_curve_ois_market();
    let first_market = market.clone().insert_price(
        "EQUITY",
        MarketScalar::unitless(100.0).expect("valid scalar"),
    );
    let second_market = market.insert_price(
        "EQUITY",
        MarketScalar::unitless(200.0).expect("valid scalar"),
    );
    let cache = RateRecalibrationCache::default();
    let bump = QuoteBump::ParallelBp(1.0);
    let first = bump_market_via_rate_quote_shock_cached(
        &cache,
        &first_market,
        &discount_id,
        &forward_id,
        &bump,
    )
    .expect("first market replay");
    let second = bump_market_via_rate_quote_shock_cached(
        &cache,
        &second_market,
        &discount_id,
        &forward_id,
        &bump,
    )
    .expect("second market replay");
    assert!(
        first
            .get_price("EQUITY")
            .is_ok_and(|s| s.get_unitless() == Some(100.0))
    );
    assert!(
        second
            .get_price("EQUITY")
            .is_ok_and(|s| s.get_unitless() == Some(200.0))
    );
    assert!(!Arc::ptr_eq(&first, &second));
}

fn single_ois_example_market(quote_shift: f64) -> MarketContext {
    let mut envelope: serde_json::Value = serde_json::from_str(include_str!(
        "../../../examples/market_bootstrap/01_usd_discount.json"
    ))
    .expect("example envelope");
    for quote in envelope["market_data"].as_array_mut().expect("quotes") {
        quote["rate"] = serde_json::json!(quote["rate"].as_f64().expect("rate") + quote_shift);
    }
    let parsed = crate::api::validate::parse_envelope(&envelope.to_string())
        .expect("parsed single-OIS envelope");
    let result = crate::api::engine::calibrate(&parsed).expect("calibrated single-OIS market");
    MarketContext::try_from(result.result.final_market).expect("materialized market")
}

#[test]
fn single_ois_cache_uses_current_source_quotes() {
    let first_market = single_ois_example_market(0.0);
    let second_market = single_ois_example_market(0.01);
    let cache = RateRecalibrationCache::default();
    let id = CurveId::new("USD-OIS");
    let bump = QuoteBump::ParallelBp(1.0);
    let first =
        bump_single_ois_market_via_rate_quote_shock_cached(&cache, &first_market, &id, &bump)
            .expect("first market replay");
    let second =
        bump_single_ois_market_via_rate_quote_shock_cached(&cache, &second_market, &id, &bump)
            .expect("second market replay");
    let expected = bump_single_ois_market_via_rate_quote_shock(&second_market, &id, &bump)
        .expect("independent second market replay");
    let first_df = first
        .get_discount(&id)
        .expect("first curve")
        .df(1.0)
        .expect("df");
    let second_df = second
        .get_discount(&id)
        .expect("second curve")
        .df(1.0)
        .expect("df");
    let expected_df = expected
        .get_discount(&id)
        .expect("expected curve")
        .df(1.0)
        .expect("df");
    assert!((second_df - expected_df).abs() < 1e-12);
    assert!((second_df - first_df).abs() > 1e-3);
}

#[test]
fn discount_cache_uses_source_curve_and_explicit_recipe() {
    let market = single_ois_example_market(0.0);
    let source = market.get_discount("USD-OIS").expect("source curve");
    let recipe = source.rate_calibration().expect("recipe");
    let different_curve = source
        .rebuild_with_knots(
            source
                .knots()
                .iter()
                .zip(source.dfs())
                .map(|(&t, &df)| (t, df * (-0.01 * t).exp())),
        )
        .expect("different stored source curve");
    let cache = RateRecalibrationCache::default();
    let bump = QuoteBump::ParallelBp(1.0);
    let first = bump_discount_curve_from_rate_calibration_cached(
        &cache,
        source.as_ref(),
        recipe,
        &market,
        &bump,
    )
    .expect("first source curve replay");
    let different = bump_discount_curve_from_rate_calibration_cached(
        &cache,
        &different_curve,
        recipe,
        &market,
        &bump,
    )
    .expect_err("stored curve differs from quote fit");
    assert!(different.to_string().contains("source factor"));
    assert!(first.df(1.0).expect("valid").is_finite());

    let mut different_recipe = recipe.clone();
    for quote in &mut different_recipe.quotes {
        if let RateCalibrationQuote::Deposit { rate, .. }
        | RateCalibrationQuote::Swap { rate, .. } = quote
        {
            *rate += 0.01;
        }
    }
    let mismatch = bump_discount_curve_from_rate_calibration_cached(
        &cache,
        source.as_ref(),
        &different_recipe,
        &market,
        &bump,
    )
    .expect_err("a different quote record cannot describe this source");
    assert!(mismatch.to_string().contains("source factor"));
}

#[test]
fn rate_replay_preserves_observed_fixings_and_does_not_publish_seeds() {
    let (market, discount_id, forward_id, _) = linked_single_curve_ois_market();
    let base_date = market
        .get_discount(&discount_id)
        .expect("curve")
        .base_date();
    let observed = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-OIS",
        vec![
            (base_date - Duration::days(30), 0.066),
            (base_date - Duration::days(1), 0.067),
        ],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("observed fixing history");
    let with_history = market.clone().insert_series(observed.clone());
    for bump in [QuoteBump::ParallelBp(0.0), QuoteBump::ParallelBp(1.0)] {
        let replayed =
            bump_market_via_rate_quote_shock(&with_history, &discount_id, &forward_id, &bump)
                .expect("linked market replay");
        assert_eq!(
            replayed
                .get_series(observed.id())
                .expect("preserved history")
                .observations(),
            observed.observations()
        );
        assert!(replayed.get_series("FIXING:USD-OIS").is_err());
    }
    let no_history = bump_market_via_rate_quote_shock(
        &market,
        &discount_id,
        &forward_id,
        &QuoteBump::ParallelBp(0.0),
    )
    .expect("replay with private calibration seeds");
    assert!(no_history.get_series(observed.id()).is_err());

    let single_market = single_ois_example_market(0.0);
    let single_base = single_market
        .get_discount("USD-OIS")
        .expect("curve")
        .base_date();
    let single_history = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-OIS",
        vec![
            (single_base - Duration::days(30), 0.066),
            (single_base - Duration::days(1), 0.067),
        ],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("single-OIS history");
    let single_market = single_market.insert_series(single_history.clone());
    let replayed = bump_single_ois_market_via_rate_quote_shock(
        &single_market,
        &CurveId::new("USD-OIS"),
        &QuoteBump::ParallelBp(0.0),
    )
    .expect("single-OIS replay");
    assert_eq!(
        replayed
            .get_series(single_history.id())
            .expect("preserved single-OIS history")
            .observations(),
        single_history.observations()
    );
    assert!(replayed.get_series("FIXING:USD-OIS").is_err());
}

#[test]
fn linked_overnight_market_roundtrip_owns_one_evaluator() {
    use finstack_quant_core::market_data::context::MarketContextState;
    let (market, discount_id, forward_id, _) = linked_single_curve_ois_market();
    let state = MarketContextState::try_from(&market).unwrap();
    assert_eq!(state.curves.len(), 1);
    let json = serde_json::to_string(&state).unwrap();
    let restored =
        MarketContext::try_from(serde_json::from_str::<MarketContextState>(&json).unwrap())
            .unwrap();
    let discount = restored.get_discount(&discount_id).unwrap();
    let forward = restored.get_forward(&forward_id).unwrap();
    for t in [0.12345, 0.52617, 1.58801, 2.3154] {
        assert_eq!(discount.df(t).unwrap(), forward.df(t).unwrap());
    }
    let independent = ForwardCurve::flat(
        forward_id.clone(),
        discount.base_date(),
        0.03,
        DayCount::Act365F,
    )
    .unwrap();
    assert!(restored.clone().insert(independent.clone()).is_err());
    assert!(
        MarketContext::new()
            .insert(independent)
            .unwrap()
            .insert(Arc::clone(&discount))
            .is_err()
    );
    let mut invalid = discount.rate_calibration().unwrap().clone();
    if let RateCalibrationCurveRole::LinkedOvernight {
        discount_curve_id: source,
        ..
    } = &mut invalid.role
    {
        *source = "wrong-source".into();
    }
    let invalid_source = discount
        .to_builder_with_id(discount_id.clone())
        .rate_calibration(invalid)
        .build()
        .unwrap();
    assert!(restored.clone().insert(invalid_source).is_err());
    let recipe_free = Arc::new(
        discount
            .to_builder_with_id(discount_id.clone())
            .rate_calibration_opt(None)
            .build()
            .unwrap(),
    );
    let mut restored = restored.insert(Arc::clone(&recipe_free)).unwrap();
    assert_eq!(
        restored.get_overnight_projection_source(&forward_id),
        Some(&discount_id)
    );
    assert_eq!(
        restored.get_forward(&forward_id).unwrap().df(1.0).unwrap(),
        recipe_free.df(1.0).unwrap()
    );
    restored
        .insert_discount_with_projection(recipe_free, None)
        .unwrap();
    assert!(restored.get_forward(&forward_id).is_err());
    assert!(
        restored
            .get_overnight_projection_source(&forward_id)
            .is_none()
    );
}

#[test]
fn parallel_bump_shifts_futures_implied_rate_up() {
    let quotes = vec![
        RateQuote::Deposit {
            id: QuoteId::new("USD-DEP-3M"),
            index: IndexId::new("USD-SOFR-3M"),
            pillar: Pillar::Tenor("3M".parse().expect("valid tenor")),
            rate: 0.05,
        },
        RateQuote::Futures {
            id: QuoteId::new("USD-FUT-SEP26"),
            contract: IrFutureContractId::new("CME:SR3"),
            expiry: Date::from_calendar_date(2026, time::Month::September, 16).expect("valid date"),
            price: 96.00, // implied rate 4%
            convexity_adjustment: 0.0,
        },
        RateQuote::Swap {
            id: QuoteId::new("USD-SWAP-2Y"),
            index: IndexId::new("USD-SOFR-OIS"),
            pillar: Pillar::Tenor("2Y".parse().expect("valid tenor")),
            rate: 0.045,
            spread_decimal: None,
        },
    ];

    let implied_rate = |q: &RateQuote| -> f64 {
        match q {
            RateQuote::Deposit { rate, .. }
            | RateQuote::Fra { rate, .. }
            | RateQuote::Swap { rate, .. } => *rate,
            RateQuote::Futures { price, .. } => (100.0 - price) / 100.0,
        }
    };
    let base_rates: Vec<f64> = quotes.iter().map(implied_rate).collect();

    let bumped =
        apply_bump_to_rate_quotes(quotes, &QuoteBump::ParallelBp(1.0), &[]).expect("parallel bump");

    for (q, base) in bumped.iter().zip(base_rates.iter()) {
        let moved = implied_rate(q) - base;
        assert!(
            (moved - 1e-4).abs() < 1e-12,
            "{}: implied rate must move +1bp, moved {moved:.8}",
            q.id().as_str()
        );
    }
}

#[test]
fn projection_replay_returns_the_accepted_solve_and_rejects_a_shifted_source() {
    let base_date = time::macros::date!(2025 - 01 - 02);
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .knots([(0.0, 1.0), (5.0, 0.80)])
        .build()
        .expect("discount curve");
    let context = MarketContext::new()
        .insert(discount)
        .expect("insert market curve");
    let params = ForwardCurveParams {
        curve_id: CurveId::new("USD-TERM"),
        base_date,
        currency: Currency::USD,
        index_tenor: Some(finstack_quant_core::dates::Tenor::quarterly()),
        discount_curve_id: CurveId::new("USD-OIS"),
        method: CalibrationMethod::GlobalSolve {
            use_analytical_jacobian: false,
        },
        interpolation: InterpStyle::LogLinear,
        extrapolation: ExtrapolationPolicy::Extend,
        conventions: RatesStepConventions {
            curve_day_count: Some(DayCount::Act360),
            ois_compounding: None,
        },
    };
    let quotes: Vec<_> = [("3M", 0.04), ("6M", 0.042)]
        .into_iter()
        .map(|(tenor, rate)| RateQuote::Deposit {
            id: QuoteId::new(format!("SOFR-{tenor}")),
            index: IndexId::new("USD-SOFR-3M"),
            pillar: Pillar::Tenor(tenor.parse().unwrap()),
            rate,
        })
        .collect();
    let config = CalibrationConfig::default();
    let source = rebootstrap_forward_curve(quotes.clone(), &params, &context, &config).unwrap();
    let source = source
        .to_builder_with_id(source.id().clone())
        .fx_policy("projection-policy")
        .build()
        .unwrap();
    let record = required_forward_rate_calibration(&source).unwrap();
    let bump = QuoteBump::ParallelBp(1.0);
    let shifted = source
        .rebuild_with_knots(
            source
                .knots()
                .iter()
                .zip(source.factors())
                .map(|(&time, &factor)| (time, if time == 0.0 { factor } else { 0.95 * factor })),
        )
        .unwrap();
    assert!(
        bump_forward_curve_from_rate_calibration(&shifted, record, &context, &context, &bump)
            .is_err()
    );
    let actual =
        bump_forward_curve_from_rate_calibration(&source, record, &context, &context, &bump)
            .unwrap();
    let fitted = rebootstrap_forward_curve(
        quotes.iter().map(|quote| quote.bump_rate_bp(1.0)).collect(),
        &params,
        &context,
        &config,
    )
    .unwrap();
    assert_eq!(actual.knots(), fitted.knots());
    assert_eq!(actual.factors(), fitted.factors());
    assert_eq!(actual.rate_calibration(), fitted.rate_calibration());
    assert_eq!(actual.fx_policy(), source.fx_policy());
    let row = original_execution(record)
        .expect("executed quote")
        .bindings
        .iter()
        .find(|binding| binding.quote_id == "SOFR-6M")
        .expect("quoted 6M");
    let target = CalibrationQuoteCoordinate {
        quote_id: row.quote_id.clone(),
        pillar_date: row.pillar_date,
    };
    let single =
        bump_forward_rate_quote(&source, &context, &target, 1.0).expect("admitted 6M quote");
    let expected = rebootstrap_forward_curve(
        vec![quotes[0].clone(), quotes[1].bump_rate_bp(1.0)],
        &params,
        &context,
        &config,
    )
    .expect("independent 6M shock");
    assert_eq!(single.factors(), expected.factors());
    assert!(bump_forward_rate_quote(&shifted, &context, &target, 1.0).is_err());
}

#[test]
fn replay_checks_source_unit_cashflow_before_publishing_target() {
    let base = time::macros::date!(2025 - 01 - 02);
    let maturity = time::macros::date!(2026 - 01 - 02);
    let params = DiscountCurveParams {
        curve_id: CurveId::new("GBP-SONIA"),
        currency: Currency::GBP,
        base_date: base,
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
    // SONIA deposits start on trade date. The one-year unit payment has
    // discount factor 1/(1+r) since its ACT/365F accrual is exactly one.
    let rate = 1.0 / 0.95 - 1.0;
    let quotes = [time::macros::date!(2025 - 07 - 02), maturity].map(|end| RateQuote::Deposit {
        id: QuoteId::new(format!("SONIA-{end}")),
        index: IndexId::new("GBP-SONIA-OIS"),
        pillar: Pillar::Date(end),
        rate,
    });
    let context = MarketContext::new();
    let source =
        solve_discount_curve(&quotes, &params, &context, &CalibrationConfig::default()).unwrap();
    let recipe = required_discount_rate_calibration(&source).unwrap();
    let source_factor = source.df_on_date(maturity).unwrap();
    assert!((source_factor - 0.95).abs() < 1e-10);
    let bump = QuoteBump::ParallelBp((1.0 / 0.9499 - 1.0 / 0.95) * 10_000.0);
    let altered = source
        .rebuild_with_knots(
            source
                .knots()
                .iter()
                .zip(source.dfs())
                .map(|(&time, &factor)| {
                    (
                        time,
                        if (time - 1.0).abs() < 1e-12 {
                            0.90
                        } else {
                            factor
                        },
                    )
                }),
        )
        .unwrap();
    let err =
        bump_discount_curve_from_rate_calibration(&altered, recipe, &context, &bump).unwrap_err();
    assert!(err.to_string().contains("source factor"));
    let replayed =
        bump_discount_curve_from_rate_calibration(&source, recipe, &context, &bump).unwrap();
    let target = replayed.df_on_date(maturity).unwrap();
    assert!((target - 0.9499).abs() < 1e-10);
    assert!((target - source_factor + 0.0001).abs() < 1e-10);
    assert!((target * (1.0 + rate + (1.0 / 0.9499 - 1.0 / 0.95)) - 1.0).abs() < 1e-10);
}

#[test]
fn sofr_cutoff_recipe_replays_zero_and_symmetric_quote_shocks() {
    let base_date = Date::from_calendar_date(2025, time::Month::January, 2).expect("valid date");
    let index = IndexId::new("USD-SOFR-OIS");
    let quotes = vec![
        RateQuote::Deposit {
            id: QuoteId::new("SOFR-DEP-1M"),
            index: index.clone(),
            pillar: Pillar::Tenor("1M".parse().expect("valid tenor")),
            rate: 0.0430,
        },
        RateQuote::Swap {
            id: QuoteId::new("SOFR-OIS-1Y"),
            index: index.clone(),
            pillar: Pillar::Tenor("1Y".parse().expect("valid tenor")),
            rate: 0.0410,
            spread_decimal: None,
        },
        RateQuote::Swap {
            id: QuoteId::new("SOFR-OIS-2Y"),
            index: index.clone(),
            pillar: Pillar::Tenor("2Y".parse().expect("valid tenor")),
            rate: 0.0390,
            spread_decimal: None,
        },
    ];
    let params = DiscountCurveParams {
        curve_id: CurveId::new("USD-OIS"),
        currency: Currency::USD,
        base_date,
        method: CalibrationMethod::Bootstrap,
        interpolation: InterpStyle::Linear,
        extrapolation: ExtrapolationPolicy::Extend,
        overnight_projection: Some(OvernightProjection {
            index_id: index.clone(),
            projection_curve_id: CurveId::new("USD-OIS"),
        }),
        pricing_forward_id: None,
        conventions: RatesStepConventions {
            curve_day_count: Some(DayCount::Act365F),
            ois_compounding: Some(
                finstack_quant_cashflows::builder::FloatingLegCompounding::CompoundedWithRateCutoff {
                    cutoff_days: 1,
                },
            ),
        },
    };
    let context = MarketContext::new()
        .insert_series(fixing_seed(index.as_str(), base_date, 0.0430).expect("SOFR fixing seed"));
    let cfg = CalibrationConfig {
        ..CalibrationConfig::default()
    };
    let source =
        solve_discount_curve(&quotes, &params, &context, &cfg).expect("source SOFR calibration");
    let calibration = source
        .rate_calibration()
        .cloned()
        .expect("calibrated curve recipe metadata");
    let altered = source
        .rebuild_with_knots(
            source
                .knots()
                .iter()
                .zip(source.dfs())
                .map(|(&time, &factor)| {
                    (
                        time,
                        if time > 0.0 {
                            factor * 0.90 / 0.95
                        } else {
                            factor
                        },
                    )
                }),
        )
        .expect("valid curve with mismatched prices");
    let error = bump_discount_curve_from_rate_calibration(
        &altered,
        &calibration,
        &context,
        &QuoteBump::ParallelBp(1.0),
    )
    .expect_err("reject source level before publishing bumped quotes");
    assert!(error.to_string().contains("source factor"));
    let recipe = source
        .rate_calibration()
        .expect("calibration target must stamp replay recipe");
    assert!(matches!(
        recipe.ois_compounding,
        Some(
            finstack_quant_core::market_data::term_structures::RateCalibrationOisCompounding::CompoundedWithRateCutoff {
                cutoff_days: 1
            }
        )
    ));

    let zero = bump_discount_curve_from_rate_calibration(
        &source,
        &calibration,
        &context,
        &QuoteBump::ParallelBp(0.0),
    )
    .expect("zero quote shock");
    for (&time, &source_df) in source.knots().iter().zip(source.dfs()) {
        assert!(
            (zero.df(time).expect("valid") - source_df).abs() < 1e-12,
            "zero shock changed DF at {time}"
        );
    }

    for bump_bp in [-1.0, 1.0] {
        let replayed = bump_discount_curve_from_rate_calibration(
            &source,
            &calibration,
            &context,
            &QuoteBump::ParallelBp(bump_bp),
        )
        .expect("stored-recipe quote shock");
        let direct = solve_discount_curve(
            &quotes
                .iter()
                .map(|quote| quote.bump_rate_bp(bump_bp))
                .collect::<Vec<_>>(),
            &params,
            &context,
            &cfg,
        )
        .expect("explicit-recipe quote shock");
        for &time in source.knots() {
            assert!(
                (replayed.df(time).expect("valid") - direct.df(time).expect("valid")).abs() < 1e-12,
                "{bump_bp:+}bp replay mismatch at {time}: replayed={}, direct={}",
                replayed.df(time).expect("valid"),
                direct.df(time).expect("valid")
            );
        }
    }
}

#[test]
fn discount_replay_rejects_a_failed_fit_before_returning_curve() {
    let params: DiscountCurveParams = serde_json::from_value(serde_json::json!({
        "curve_id": "USD-DISC", "currency": "USD", "base_date": "2025-01-02",
        "method": {"global_solve": {"use_analytical_jacobian": false}},
        "interpolation": "log_linear"
    }))
    .expect("params");
    let quotes = vec![RateQuote::Deposit {
        id: QuoteId::new("DEP"),
        index: IndexId::new("USD-Deposit"),
        pillar: Pillar::Tenor("5Y".parse().expect("tenor")),
        rate: 0.20,
    }];
    let mut config = CalibrationConfig::default();
    config.solver = config.solver.with_max_iterations(1);
    config.discount_curve.bootstrap_seed_global_solve = false;
    let market_quotes = quotes
        .iter()
        .cloned()
        .map(MarketQuote::Rates)
        .collect::<Vec<_>>();
    let (_, report) = step_runtime::execute_params_and_apply(
        &StepParams::Discount(params.clone()),
        &market_quotes,
        &MarketContext::new(),
        &config,
    )
    .expect("optimizer returns diagnostics");
    assert!(
        !report.success,
        "fixture must fail the fit gate: {report:?}"
    );
    let error = solve_discount_curve(&quotes, &params, &MarketContext::new(), &config)
        .expect_err("strict replay");
    assert!(error.to_string().contains("failed fit acceptance"));
    config.fail_on_bad_fit = false;
    let exploratory = solve_discount_curve(&quotes, &params, &MarketContext::new(), &config)
        .expect_err("a diagnostic solve cannot deliver a failed risk curve");
    assert_eq!(exploratory.to_string(), error.to_string());
}

#[test]
fn typed_recipe_replay_restores_mixed_quote_fields() {
    let date = Date::from_calendar_date(2025, time::Month::September, 17).expect("valid date");
    let recipe = RateCalibrationRecipe {
        execution: Some(finstack_quant_core::market_data::term_structures::RateCalibrationExecution {
            bindings: ["deposit", "fra", "futures", "swap"].map(|id| finstack_quant_core::market_data::term_structures::RateQuoteBinding {
                quote_id: id.to_owned(), pillar_date: date, pillar_time: 1.0,
            }).to_vec(), accepted: true, step_params: serde_json::json!({}), calibration_config: serde_json::json!({}),
        }),
        currency: Currency::USD,
        method: RateCalibrationMethod::Bootstrap,
        curve_day_count: DayCount::Act365F,
        ois_compounding: None,
        role: RateCalibrationCurveRole::Discount {
            projection_curve_id: CurveId::new("USD-OIS"),
        },
        quotes: vec![
            RateCalibrationQuote::Deposit {
                index_id: IndexId::new("USD-SOFR-OIS"),
                pillar: RateCalibrationPillar::Date(date),
                rate: 0.043,
            },
            RateCalibrationQuote::Fra {
                index_id: IndexId::new("USD-SOFR-3M"),
                start: RateCalibrationPillar::Tenor(
                    "3M".parse().expect("valid start tenor"),
                ),
                end: RateCalibrationPillar::Date(date),
                rate: 0.041,
            },
            RateCalibrationQuote::Futures {
                contract: finstack_quant_core::market_data::term_structures::RateCalibrationFutureContractId::new("CME:SR3"),
                expiry: date,
                price: 95.75,
                convexity_adjustment: Some(0.0001),
            },
            RateCalibrationQuote::Swap {
                index_id: IndexId::new("USD-SOFR-OIS"),
                pillar: RateCalibrationPillar::Tenor(
                    "5Y".parse().expect("valid swap tenor"),
                ),
                rate: 0.039,
                spread_decimal: Some(0.00025),
            },
        ],
    };

    let restored =
        rate_quotes_from_recipe(&recipe, &CurveId::new("USD-OIS")).expect("typed replay");

    assert!(matches!(
        &restored[0],
        RateQuote::Deposit {
            pillar: Pillar::Date(value),
            ..
        } if *value == date
    ));
    assert!(matches!(
        &restored[1],
        RateQuote::Fra {
            start: Pillar::Tenor(_),
            end: Pillar::Date(value),
            ..
        } if *value == date
    ));
    assert!(matches!(
        &restored[2],
        RateQuote::Futures {
            contract,
            convexity_adjustment: value,
            ..
        } if contract.as_str() == "CME:SR3" && (*value - 0.0001).abs() < f64::EPSILON
    ));
    assert!(matches!(
        &restored[3],
        RateQuote::Swap {
            spread_decimal: Some(value),
            ..
        } if (*value - 0.00025).abs() < f64::EPSILON
    ));
}

#[test]
fn linked_overnight_alias_survives_curve_shock_condition_and_restore() {
    use finstack_quant_core::market_data::bumps::BumpSpec;
    use finstack_quant_core::market_data::context::MarketContextState;
    let (mut market, source, alias, _) = linked_single_curve_ois_market();
    let as_of = market.get_discount(&source).unwrap().base_date();
    let before = market.get_forward(&alias).unwrap().df(0.863).unwrap();
    let token = market
        .apply_curve_bump_in_place(&source, BumpSpec::parallel_bp(10.0))
        .unwrap();
    let check = |m: &MarketContext| {
        assert_eq!(
            m.get_discount(&source).unwrap().df(0.863).unwrap(),
            m.get_forward(&alias).unwrap().df(0.863).unwrap()
        );
        assert!(
            m.validate_projection_index(&alias, &"USD-SOFR-3M".into())
                .is_err()
        );
        assert!(m.validate_term_projection(&source).is_err());
    };
    check(&market);
    assert_ne!(
        market.get_forward(&alias).unwrap().df(0.863).unwrap(),
        before
    );
    let restored = MarketContext::try_from(
        MarketContextState::try_from(&market.condition(as_of + Duration::days(37)).unwrap())
            .unwrap(),
    )
    .unwrap();
    check(&restored);
    market.revert_scratch_bump(token).unwrap();
    check(&market);
    assert_eq!(
        market.get_forward(&alias).unwrap().df(0.863).unwrap(),
        before
    );
}

#[test]
fn discount_fit_requires_a_live_benchmark_in_its_currency() {
    let base = time::macros::date!(2025 - 01 - 02);
    let mut params = DiscountCurveParams {
        curve_id: "USD-OIS".into(),
        currency: Currency::USD,
        base_date: base,
        method: CalibrationMethod::GlobalSolve {
            use_analytical_jacobian: false,
        },
        interpolation: InterpStyle::LogLinear,
        extrapolation: ExtrapolationPolicy::Extend,
        overnight_projection: None,
        pricing_forward_id: Some("USD-EXTERNAL".into()),
        conventions: Default::default(),
    };
    let quoted = RateQuote::Futures {
        id: "SR3-U25".into(),
        contract: "CME:SR3".into(),
        expiry: time::macros::date!(2025 - 09 - 16),
        price: 96.50,
        convexity_adjustment: 0.0,
    };
    let market = MarketContext::new()
        .insert(ForwardCurve::flat("USD-EXTERNAL", base, 0.035, DayCount::Act365F).unwrap())
        .unwrap()
        .insert(ForwardCurve::flat("USD-ZERO", base, 0.0, DayCount::Act365F).unwrap())
        .unwrap();
    let fit = |p: &DiscountCurveParams, q: &RateQuote| {
        solve_discount_curve(
            std::slice::from_ref(q),
            p,
            &market,
            &CalibrationConfig::default(),
        )
    };
    assert!(
        fit(&params, &quoted)
            .unwrap_err()
            .to_string()
            .contains("cannot identify a discount knot")
    );
    let one_payment = RateQuote::Swap {
        id: "USD-1W".into(),
        index: "USD-SOFR-3M".into(),
        pillar: Pillar::Tenor("1W".parse().unwrap()),
        rate: 0.035,
        spread_decimal: None,
    };
    assert!(
        fit(&params, &one_payment)
            .unwrap_err()
            .to_string()
            .contains("one payment date")
    );
    params.pricing_forward_id = Some("USD-ZERO".into());
    let no_cash = RateQuote::Swap {
        id: "USD-5Y".into(),
        index: "USD-SOFR-3M".into(),
        pillar: Pillar::Tenor("5Y".parse().unwrap()),
        rate: 0.0,
        spread_decimal: None,
    };
    assert!(
        fit(&params, &no_cash)
            .unwrap_err()
            .to_string()
            .contains("zero sensitivity to the fitted discount curve")
    );
    params.pricing_forward_id = None;
    params.overnight_projection = Some(OvernightProjection {
        index_id: "USD-SOFR".into(),
        projection_curve_id: "USD-OIS".into(),
    });
    assert!(fit(&params, &quoted).unwrap().df(1.0).unwrap() < 1.0);
    params.overnight_projection.as_mut().unwrap().index_id = "USD-FEDFUNDS".into();
    assert!(
        fit(&params, &quoted)
            .unwrap_err()
            .to_string()
            .contains("does not use linked overnight benchmark")
    );
    params.overnight_projection = None;
    let wrong = RateQuote::Deposit {
        id: "EUR-DEP".into(),
        index: "EUR-ESTR-OIS".into(),
        pillar: Pillar::Tenor("1Y".parse().unwrap()),
        rate: 0.02,
    };
    assert!(
        fit(&params, &wrong)
            .unwrap_err()
            .to_string()
            .contains("requires USD")
    );
}
