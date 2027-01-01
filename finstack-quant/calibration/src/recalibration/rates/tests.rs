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

/// Replay the discount and projection pair with nothing cached yet.
fn bump_market_via_rate_quote_shock(
    market: &MarketContext,
    discount_curve_id: &CurveId,
    forward_curve_id: &CurveId,
    bump: &QuoteBump,
) -> finstack_quant_core::Result<Arc<MarketContext>> {
    bump_market_via_rate_quote_shock_cached(
        &RateRecalibrationCache::default(),
        market,
        discount_curve_id,
        forward_curve_id,
        bump,
    )
}

/// Replay `curve` from its own recipe with nothing cached yet.
fn bump_discount(
    curve: &DiscountCurve,
    context: &MarketContext,
    bump: &QuoteBump,
) -> finstack_quant_core::Result<Arc<DiscountCurve>> {
    bump_discount_curve(&RateRecalibrationCache::default(), curve, context, bump)
}

/// Give a curve a calibration recipe it was not fitted from.
fn with_recipe(curve: &DiscountCurve, recipe: &RateCalibrationRecipe) -> DiscountCurve {
    curve
        .to_builder_with_id(curve.id().clone())
        .rate_calibration(recipe.clone())
        .build()
        .expect("curve carrying a recipe")
}

/// Shock of one recorded quote of `curve_id` by one basis point.
fn exact_quote(curve_id: &CurveId, quote_id: &str, pillar_date: Date) -> QuoteBump {
    QuoteBump::RateQuoteBp {
        curve_id: curve_id.clone(),
        quote_id: quote_id.into(),
        pillar_date,
        bp: 1.0,
    }
}

fn fixing_seed(
    id: &str,
    base_date: Date,
    rate: f64,
) -> finstack_quant_core::Result<ScalarTimeSeries> {
    ScalarTimeSeries::new(
        format!("FIXING:{id}"),
        vec![
            (base_date - Duration::days(3), rate),
            (base_date - Duration::days(2), rate),
            (base_date - Duration::days(1), rate),
            (base_date, rate),
        ],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
}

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
    let raised = bump_discount(
        &center,
        &context,
        &exact_quote(&params.curve_id, "LONG", long),
    )
    .unwrap();
    let expected = [quotes[0].clone(), quotes[1].bump_rate_bp(1.0)];
    let rebuilt = solve_discount_curve(&expected, &params, &context, &config).unwrap();
    assert_eq!(raised.dfs(), rebuilt.dfs());
    assert_eq!(
        raised.df_on_date(short).unwrap(),
        center.df_on_date(short).unwrap()
    );
    // GBP same-day ACT/365F par deposits, D=1/(1+r*t).
    assert!((center.df_on_date(long).unwrap() - 0.946073793755913).abs() < 1e-10);
    assert!((raised.df_on_date(long).unwrap() - 0.9459842966606755).abs() < 1e-10);
    assert!((raised.df_on_date(short).unwrap() - 0.9800736263529715).abs() < 1e-10);
    let wrong_date = exact_quote(&params.curve_id, "LONG", short);
    assert!(
        bump_discount(&center, &context, &wrong_date)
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
    let pillar_date = row.pillar_date;
    let replay = |quote_id| {
        bump_single_ois_market_via_rate_quote_shock_cached(
            &RateRecalibrationCache::default(),
            &market,
            &discount_id,
            &exact_quote(&discount_id, quote_id, pillar_date),
        )
    };

    let shocked = replay("USD-DEP-1Y").expect("one selected OIS quote shock");
    let raised = shocked
        .get_discount(discount_id.as_str())
        .expect("shocked discount");
    let projected = shocked
        .get_forward(forward_id.as_str())
        .expect("shocked projection");
    assert!(
        raised.df_on_date(pillar_date).expect("raised DF")
            < discount.df_on_date(pillar_date).expect("original DF")
    );
    for t in [0.0, 0.2149, 0.8911, 1.012, 2.5] {
        assert_eq!(projected.df(t).unwrap(), raised.df(t).unwrap());
    }
    assert!(replay("USD-DEP-2Y").is_err());
}

#[test]
fn registered_linked_ois_dv01_replays_each_source_quote_once() {
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::instruments::{Instrument, PayReceive};
    use finstack_quant_valuations_core::metrics::MetricId;
    use finstack_quant_valuations_core::metrics::sensitivities::dv01::rate_quote_bucket_labels;
    use finstack_quant_valuations_rates::irs::{ConventionSwapParams, InterestRateSwap};

    let (market, source, alias, _) = linked_single_curve_ois_market();
    let discount = market.get_discount(&source).unwrap();
    let as_of = discount.base_date();
    let mut swap = InterestRateSwap::from_conventions(ConventionSwapParams {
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
    swap.metric_pricing_overrides
        .bump_config
        .use_rate_quote_replay = Some(true);
    let result = swap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::Dv01, MetricId::BucketedDv01],
            crate::recalibration::pricing_options(),
        )
        .unwrap();

    // USD per bp from a separate ACT/360 cashflow worksheet on log-linear
    // deposit DFs (spot Jan 6). Short front stub to Jul 14 2025 then Jul 13
    // 2026, payments two business days later. Each bucket moves one deposit.
    assert!(
        (result.get_measures()["dv01"] - 140.26244623458763).abs() < 1e-6,
        "{:?}",
        result.get_measures()
    );
    for (tenor, expected) in [
        ("6M", -0.9580809335883487),
        ("1Y", 46.34151010386097),
        ("2Y", 94.87901607541505),
    ] {
        let id = format!("USD-DEP-{tenor}");
        let bindings = &original_execution(discount.rate_calibration().unwrap())
            .unwrap()
            .bindings;
        let index = bindings.iter().position(|row| row.quote_id == id).unwrap();
        let label = &rate_quote_bucket_labels(&source, bindings).unwrap()[index];
        let key = format!("bucketed_dv01::{source}::{label}");
        assert!(
            (result.get_measures()[key.as_str()] - expected).abs() < 1e-6,
            "{id}"
        );
    }
    assert!((result.get_measures()["bucketed_dv01"] - 140.26244524568767).abs() < 1e-6);
    let alias_prefix = format!("bucketed_dv01::{alias}::");
    assert!(
        !result
            .get_measures()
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

    // Independent log-linear table. T+2 spot, ACT/360 deposits at
    // 4.35%, 4.15%, 3.95%, ACT/365F curve and last segment extension.
    assert_eq!(projection_grid, [0., 0.237, 0.849, 1.347, 2.41]);
    for (start, end, tau, expected_df, expected_rate) in [
        (0.0, 0.237, 0.237, 0.9897138586808404, 0.043852513314382204),
        (0.237, 0.849, 0.612, 0.965212967818975, 0.04147699702550318),
        (0.849, 1.347, 0.498, 0.9476825935143244, 0.03714487853794665),
        (1.347, 2.41, 1.063, 0.9122610300033699, 0.0365271122715875),
    ] {
        let projected = shocked_forward.rate_between(start, end, tau).unwrap();
        let factor = shocked_discount.df(end).unwrap();
        assert!(
            (factor - expected_df).abs() < 1e-12,
            "{end}: {factor} vs {expected_df}"
        );
        assert!(
            (projected - expected_rate).abs() < 1e-12,
            "{end}: {projected} vs {expected_rate}"
        );
    }
    assert!((source_discount.df(1.0).unwrap() - 0.9600392139957465).abs() < 1e-12);
    assert!((shocked_discount.df(1.0).unwrap() - 0.9595719792842542).abs() < 1e-12);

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
    let (market, discount_curve_id, forward_curve_id, _) = linked_single_curve_ois_market();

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
    // Same table sampled at the adjusted deposit dates. ACT/360 contractual accruals.
    let spot = time::macros::date!(2025 - 01 - 06);
    assert!((shocked_discount.df_on_date(spot).unwrap() - 0.9995220189330616).abs() < 1e-12);
    for (end, tau, factor, rate) in [
        (
            time::macros::date!(2025 - 07 - 07),
            0.5055555555555555,
            0.9780138640397215,
            0.0435,
        ),
        (
            time::macros::date!(2026 - 01 - 06),
            1.0138888888888888,
            0.9591638670546976,
            0.0415,
        ),
        (
            time::macros::date!(2027 - 01 - 06),
            2.0277777777777777,
            0.925400045818669,
            0.0395,
        ),
    ] {
        let projected = shocked_forward.rate_between_dates(spot, end, tau).unwrap();
        assert!((shocked_discount.df_on_date(end).unwrap() - factor).abs() < 1e-12);
        assert!((projected - rate).abs() < 1e-12, "{end}: {projected}");
    }
}

#[test]
fn linked_replay_rejects_a_projection_inconsistent_with_its_source_discount() {
    let (market, discount_id, forward_id, _) = linked_single_curve_ois_market();
    let source = market.get_forward(forward_id.as_str()).unwrap();
    let altered = source
        .rebuild_with_knots(source.knots().iter().copied().zip([1.0, 0.97, 0.94, 0.89]))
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

const OIS_QUOTES: [f64; 6] = [0.0525, 0.052, 0.051, 0.049, 0.045, 0.041];
const SECOND_OIS_QUOTES: [f64; 6] = [0.0625, 0.062, 0.061, 0.059, 0.055, 0.051];

fn single_ois_example_market(rates: [f64; 6]) -> MarketContext {
    let mut envelope: serde_json::Value = serde_json::from_str(include_str!(
        "../../../examples/market_bootstrap/01_usd_discount.json"
    ))
    .expect("example envelope");
    let quotes = envelope["market_data"].as_array_mut().expect("quotes");
    assert_eq!(quotes.len(), rates.len());
    for (quote, rate) in quotes.iter_mut().zip(rates) {
        quote["rate"] = serde_json::json!(rate);
    }
    let parsed = crate::api::validate::parse_envelope(&envelope.to_string())
        .expect("parsed single-OIS envelope");
    let result = crate::api::engine::calibrate(&parsed).expect("calibrated single-OIS market");
    MarketContext::try_from(result.result.final_market).expect("materialized market")
}

#[test]
fn single_ois_cache_uses_current_source_quotes() {
    let first_market = single_ois_example_market(OIS_QUOTES);
    let second_market = single_ois_example_market(SECOND_OIS_QUOTES);
    let cache = RateRecalibrationCache::default();
    let id = CurveId::new("USD-OIS");
    let bump = QuoteBump::ParallelBp(1.0);
    let first =
        bump_single_ois_market_via_rate_quote_shock_cached(&cache, &first_market, &id, &bump)
            .expect("first market replay");
    let second =
        bump_single_ois_market_via_rate_quote_shock_cached(&cache, &second_market, &id, &bump)
            .expect("second market replay");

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
    // Log-linear DF table between the 3M deposit and annual OIS
    // coupon, ACT/365F May 8 2027 on each parallel +1bp input panel.
    assert!((first_df - 0.95070730424054).abs() < 1e-12, "{first_df}");
    assert!(
        (second_df - 0.9416239810782969).abs() < 1e-12,
        "{second_df}"
    );
}

#[test]
fn rate_replay_requires_the_original_execution_and_complete_fit_evidence() {
    let market = single_ois_example_market(OIS_QUOTES);
    let source = market.get_discount("USD-OIS").unwrap();
    let state = serde_json::to_value(source.as_ref()).unwrap();
    let mut incomplete = state.clone();
    incomplete["rate_calibration"]
        .as_object_mut()
        .unwrap()
        .remove("execution");
    assert!(serde_json::from_value::<DiscountCurve>(incomplete).is_err());
    let mut incomplete = state.clone();
    incomplete["rate_calibration"]["execution"]["fit"]["outcome"]["residuals_per_unit"] =
        serde_json::json!({});
    assert!(serde_json::from_value::<DiscountCurve>(incomplete).is_err());

    let mut stale = state.clone();
    stale["rate_calibration"]["execution"]["fit"]["outcome"]["producer"] =
        serde_json::json!("unrecognized");
    let stale: DiscountCurve = serde_json::from_value(stale).unwrap();
    assert!(bump_discount(&stale, &market, &QuoteBump::ParallelBp(0.0)).is_err());
    let mut incomplete = state.clone();
    incomplete["rate_calibration"]["execution"]["fit"]["calibration_config"]
        .as_object_mut()
        .unwrap()
        .remove("solver");
    let incomplete: DiscountCurve = serde_json::from_value(incomplete).unwrap();
    assert!(bump_discount(&incomplete, &market, &QuoteBump::ParallelBp(0.0)).is_err());

    let restored: DiscountCurve = serde_json::from_value(state).unwrap();
    assert!(restored.matches_recorded_output().unwrap());
    let moved = restored
        .condition(restored.base_date() + Duration::days(1))
        .unwrap();
    assert_eq!(moved.rate_calibration(), restored.rate_calibration());
    assert!(!moved.matches_recorded_output().unwrap());
    assert!(bump_discount(&moved, &market, &QuoteBump::ParallelBp(0.0)).is_err());
    assert!(bump_discount(&restored, &market, &QuoteBump::ParallelBp(0.0)).is_ok());
}

#[test]
fn discount_cache_separates_source_curves_and_their_recipes() {
    let market = single_ois_example_market(OIS_QUOTES);
    let source = market.get_discount("USD-OIS").expect("source curve");
    let recipe = source.rate_calibration().expect("recipe");
    let shifted = source
        .rebuild_with_knots(
            source
                .knots()
                .iter()
                .copied()
                .zip([1.0, 0.993, 0.98, 0.93, 0.87, 0.77, 0.6]),
        )
        .expect("different stored source curve");
    let different_curve = with_recipe(&shifted, recipe);
    let cache = RateRecalibrationCache::default();
    let bump = QuoteBump::ParallelBp(1.0);
    let first =
        bump_discount_curve(&cache, &source, &market, &bump).expect("first source curve replay");
    let different = bump_discount_curve(&cache, &different_curve, &market, &bump)
        .expect_err("stored curve differs from quote fit");
    assert!(different.to_string().contains("source factor"));
    assert!((first.df(1.0).expect("valid") - 0.95070730424054).abs() < 1e-12);

    let mut different_recipe = recipe.clone();
    for (quote, other_rate) in different_recipe.quotes.iter_mut().zip(SECOND_OIS_QUOTES) {
        if let RateCalibrationQuote::Deposit { rate, .. }
        | RateCalibrationQuote::Swap { rate, .. } = quote
        {
            *rate = other_rate;
        }
    }
    let mismatch = bump_discount_curve(
        &cache,
        &with_recipe(&source, &different_recipe),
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

    let single_market = single_ois_example_market(OIS_QUOTES);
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
    let replayed = bump_single_ois_market_via_rate_quote_shock_cached(
        &RateRecalibrationCache::default(),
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

    let bumped = shock_rate_quotes(
        &CurveId::new("USD-OIS"),
        quotes,
        &[],
        &QuoteBump::ParallelBp(1.0),
    )
    .expect("parallel bump");

    assert_eq!(bumped.len(), 3);
    assert!(matches!(&bumped[0], RateQuote::Deposit{rate,..} if (*rate-0.0501).abs()<1e-12));
    assert!(matches!(&bumped[1], RateQuote::Futures{price,..} if (*price-95.99).abs()<1e-12));
    assert!(matches!(&bumped[2], RateQuote::Swap{rate,..} if (*rate-0.0451).abs()<1e-12));
    for (q, expected) in bumped.iter().zip([0.0501, 0.0401, 0.0451]) {
        assert!((q.implied_rate() - expected).abs() < 1e-12);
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
        .rebuild_with_knots(source.knots().iter().copied().zip([1.0, 0.98, 0.955]))
        .unwrap()
        .to_builder_with_id(source.id().clone())
        .rate_calibration(record.clone())
        .build()
        .unwrap();
    assert!(bump_forward_curve(&shifted, &context, &context, &bump).is_err());
    let actual = bump_forward_curve(&source, &context, &context, &bump).unwrap();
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
    // Only the projection moves, so its discount curve needs no recipe of its own.
    assert!(
        context
            .get_discount(&params.discount_curve_id)
            .unwrap()
            .rate_calibration()
            .is_none()
    );
    let target = exact_quote(&params.curve_id, &row.quote_id, row.pillar_date);
    let single = |curve: ForwardCurve| {
        bump_market_via_rate_quote_shock(
            &context.clone().insert(curve).unwrap(),
            &params.discount_curve_id,
            &params.curve_id,
            &target,
        )?
        .get_forward(&params.curve_id)
    };
    let shifted = single(shifted);
    let single = single(source).expect("admitted 6M quote");
    let expected = rebootstrap_forward_curve(
        vec![quotes[0].clone(), quotes[1].bump_rate_bp(1.0)],
        &params,
        &context,
        &config,
    )
    .expect("independent 6M shock");
    assert_eq!(single.factors(), expected.factors());
    assert!(shifted.is_err());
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
    let rate = 0.05263157894736836;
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
    let bump = QuoteBump::ParallelBp(1.108149888355836);
    let shifted = source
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
    let altered = with_recipe(&shifted, recipe);
    let err = bump_discount(&altered, &context, &bump).unwrap_err();
    assert!(err.to_string().contains("source factor"));
    let replayed = bump_discount(&source, &context, &bump).unwrap();
    let target = replayed.df_on_date(maturity).unwrap();
    assert!((target - 0.9499).abs() < 1e-10);
    // Reprice the one-pound par deposit on its shocked curve.
    let quote = RateQuote::Deposit {
        id: QuoteId::new("SONIA-SHOCK"),
        index: IndexId::new("GBP-SONIA-OIS"),
        pillar: Pillar::Date(maturity),
        rate: 0.052742393936203946,
    };
    let ctx = crate::build::RatesBuildCtx::new(base, 1.0, "GBP-SONIA", "GBP-SONIA");
    let deposit = crate::build::prepared::build_rate_instrument(&quote, &ctx).unwrap();
    let replay = MarketContext::new().insert(replayed).unwrap();
    // After the inception cash transfer the holder owns a unit claim.
    // Trade NPV must include the T+0 transfer for the par check.
    assert!((deposit.base_value_raw(&replay, base).unwrap() - 1.).abs() < 1e-10);
    let traded = deposit
        .as_any()
        .downcast_ref::<finstack_quant_valuations_rates::deposit::Deposit>()
        .expect("deposit");
    assert!(traded.npv_raw(&replay, base).unwrap().abs() < 1e-10);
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
    let shifted = source
        .rebuild_with_knots(source.knots().iter().copied().zip([1.0, 0.987, 0.94, 0.9]))
        .expect("valid curve with mismatched prices");
    let altered = with_recipe(&shifted, &calibration);
    let error = bump_discount(&altered, &context, &QuoteBump::ParallelBp(1.0))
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

    let zero =
        bump_discount(&source, &context, &QuoteBump::ParallelBp(0.0)).expect("zero quote shock");
    for (&time, &source_df) in source.knots().iter().zip(source.dfs()) {
        assert!(
            (zero.df(time).expect("valid") - source_df).abs() < 1e-12,
            "zero shock changed DF at {time}"
        );
    }

    for bump_bp in [-1.0, 1.0] {
        let replayed = bump_discount(&source, &context, &QuoteBump::ParallelBp(bump_bp))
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
        execution: finstack_quant_core::market_data::term_structures::RateCalibrationOrigin::Fit(Box::new(finstack_quant_core::market_data::term_structures::RateCalibrationExecution {
            bindings: ["deposit", "fra", "futures", "swap"].map(|id| finstack_quant_core::market_data::term_structures::RateQuoteBinding {
                quote_id: id.to_owned(), pillar_date: date, pillar_time: 1.0,
            }).to_vec(), outcome: finstack_quant_core::market_data::term_structures::CalibrationOutcome {
            producer: "quote transport".into(),
            output: serde_json::json!({"id": "USD-OIS"}),
            dependencies: Default::default(),
            residuals_per_unit: Default::default(),
            accepted: true,
        }, step_params: serde_json::json!({}), calibration_config: serde_json::json!({}),
        })),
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
