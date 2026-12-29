//! CORE-CONVENTIONS-020 boundary rows at the FX barrier and FX touch consumers.
//!
//! Every value comes from `data/fx_barrier_boundary_quantlib.json`, generated
//! by QuantLib (`generate_fx_barrier_boundary_quantlib.py`). Spot sits on the
//! barrier (an inclusive hit), beyond it (a legitimate hit-side observation)
//! or one binary64 step short of it (no hit, no epsilon). Seasoned rows open
//! the monitoring window before the valuation date with a recorded hit. On and
//! beyond the barrier the Monte Carlo engine simulates a knocked-in option
//! rather than returning the closed-form vanilla. The FX engine publishes its
//! standard error (not an interval), so that row must sit within
//! `MC_STANDARD_ERRORS` of the engine's own standard error from QuantLib's
//! vanilla.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{FxMatrix, SimpleFxProvider};
use finstack_quant_core::types::{
    Attributes, BarrierDirection, BarrierType, CurveId, InstrumentId, PayoutTiming,
};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::{Instrument, Monitoring};
use finstack_quant_valuations_core::pricer::{InstrumentType, ModelKey, PricerKey};
use finstack_quant_valuations_core::results::ValuationDetails;
use finstack_quant_valuations_fx::FX;
use finstack_quant_valuations_fx::fx_barrier_option::FxBarrierOption;
use finstack_quant_valuations_fx::fx_touch_option::{FxTouchOption, TouchType};
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;
use finstack_quant_valuations_test_support::volatility::flat_vol_surface;
use serde::Deserialize;
use std::sync::Arc;
use time::macros::date;

#[derive(Deserialize)]
struct Suite {
    market: SuiteMarket,
    barrier_cases: Vec<BarrierCase>,
    touch_cases: Vec<TouchCase>,
}

#[derive(Deserialize)]
struct SuiteMarket {
    domestic_rate: f64,
    foreign_rate: f64,
    volatility: f64,
    strike: f64,
    notional_eur: f64,
    rebate_usd: f64,
    payout_usd: f64,
}

#[derive(Deserialize)]
struct BarrierCase {
    id: String,
    barrier_type: BarrierType,
    option_type: OptionType,
    position: String,
    spot: f64,
    barrier: f64,
    rebate_timing: PayoutTiming,
    expected_pv: f64,
    abs_tolerance: f64,
}

#[derive(Clone, Deserialize)]
struct TouchCase {
    id: String,
    touch_type: TouchType,
    barrier_direction: BarrierDirection,
    position: String,
    spot: f64,
    barrier: f64,
    payout_timing: PayoutTiming,
    expected_pv: f64,
    abs_tolerance: f64,
}

const AS_OF: Date = date!(2026 - 04 - 30);
const EXPIRY: Date = date!(2027 - 04 - 30);
const SEASONED_START: Date = date!(2026 - 01 - 30);
const SPOT_ID: &str = "EURUSD-SPOT";
/// Acceptance band for a simulated row, in units of the engine's reported
/// standard error: a two-sided 99.99% normal band for the fixed-seed estimate.
const MC_STANDARD_ERRORS: f64 = 3.9;

fn suite() -> Suite {
    serde_json::from_str(include_str!("data/fx_barrier_boundary_quantlib.json"))
        .expect("FX barrier boundary fixture parses")
}

fn market(suite: &Suite, spot: f64) -> MarketContext {
    let provider = SimpleFxProvider::new();
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, spot)])
        .expect("valid FX quote");
    MarketContext::new()
        .insert(flat_discount(
            "USD-OIS",
            AS_OF,
            suite.market.domestic_rate,
            DayCount::Act365F,
        ))
        .expect("insert USD curve")
        .insert(flat_discount(
            "EUR-OIS",
            AS_OF,
            suite.market.foreign_rate,
            DayCount::Act365F,
        ))
        .expect("insert EUR curve")
        .insert_surface(flat_vol_surface(
            "EURUSD-VOL",
            &[0.25, 0.5, 1.0, 2.0],
            &[0.8, 0.9, 1.0, 1.1, 1.2, 1.3, 1.4],
            suite.market.volatility,
            None,
        ))
        .insert_price(SPOT_ID, MarketScalar::unitless(spot).expect("valid spot"))
        .insert_fx(FxMatrix::new(Arc::new(provider), None))
}

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("USD amount")
}

fn barrier_option(suite: &Suite, case: &BarrierCase) -> FxBarrierOption {
    let seasoned = case.position == "seasoned_hit";
    FxBarrierOption::builder()
        .id(InstrumentId::new(case.id.as_str()))
        .strike(suite.market.strike)
        .barrier(case.barrier)
        .rebate_opt(Some(usd(suite.market.rebate_usd)))
        .rebate_timing_opt(Some(case.rebate_timing))
        .option_type(case.option_type)
        .barrier_type(case.barrier_type)
        .expiry(EXPIRY)
        .monitoring_start_date_opt(Some(if seasoned { SEASONED_START } else { AS_OF }))
        .observed_barrier_breached_opt(seasoned.then_some(true))
        .notional(Money::new(suite.market.notional_eur, Currency::EUR).expect("notional"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .day_count(DayCount::Act365F)
        .monitoring(Monitoring::Continuous)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .fx_spot_id_opt(Some(SPOT_ID.into()))
        .vol_surface_id(CurveId::new("EURUSD-VOL"))
        .attributes(Attributes::new())
        .build()
        .expect("FX barrier option")
}

fn touch_option(suite: &Suite, case: &TouchCase) -> finstack_quant_core::Result<FxTouchOption> {
    let seasoned = case.position == "seasoned_hit";
    FxTouchOption::builder()
        .id(InstrumentId::new(case.id.as_str()))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .barrier(case.barrier)
        .touch_type(case.touch_type)
        .barrier_direction(case.barrier_direction)
        .payout_amount(usd(suite.market.payout_usd))
        .payout_timing(case.payout_timing)
        .expiry(EXPIRY)
        .monitoring_start_date_opt(Some(if seasoned { SEASONED_START } else { AS_OF }))
        .observed_barrier_breached_opt(seasoned.then_some(true))
        .day_count(DayCount::Act365F)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .vol_surface_id(CurveId::new("EURUSD-VOL"))
        .attributes(Attributes::new())
        .build()
}

/// Engine value and, for a simulated estimate, the engine's standard error.
fn price(
    model: ModelKey,
    option: &FxBarrierOption,
    market: &MarketContext,
) -> Result<(f64, Option<f64>), String> {
    let registry = FX.pricers();
    let pricer = registry
        .get_pricer(PricerKey::new(InstrumentType::FxBarrierOption, model))
        .expect("FX barrier pricer is registered");
    let result = pricer
        .price_dyn(option, market, AS_OF)
        .map_err(|error| error.to_string())?;
    let standard_error = match &result.details {
        Some(ValuationDetails::MonteCarlo(details)) => details.standard_error,
        _ => None,
    };
    Ok((result.value.amount(), standard_error))
}

/// Engines that must honour a row. Only the analytic engine has a closed-form
/// value one step short of the barrier; on and beyond the barrier and after a
/// recorded hit, the contract state fixes the value.
fn engines(case: &BarrierCase) -> &'static [ModelKey] {
    if case.position == "adjacent" {
        &[ModelKey::FxBarrierBSContinuous]
    } else {
        &[ModelKey::FxBarrierBSContinuous, ModelKey::MonteCarloGBM]
    }
}

fn simulated_reference(case: &BarrierCase, model: ModelKey) -> bool {
    model == ModelKey::MonteCarloGBM
        && case.barrier_type.is_knock_in()
        && matches!(case.position.as_str(), "equal" | "beyond")
}

/// Check every row of one barrier type against QuantLib. Each type has its own
/// test: the simulated rows together are too slow for one coverage-build test.
fn assert_engines_match_quantlib(barrier_type: BarrierType, expected_rows: usize) {
    let suite = suite();
    let mut checked = 0;
    let mut failures = Vec::new();
    for case in suite
        .barrier_cases
        .iter()
        .filter(|case| case.barrier_type == barrier_type)
    {
        let market = market(&suite, case.spot);
        let option = barrier_option(&suite, case);
        for &model in engines(case) {
            checked += 1;
            match price(model, &option, &market) {
                Ok((actual, Some(standard_error)))
                    if simulated_reference(case, model)
                        && (actual - case.expected_pv).abs()
                            <= MC_STANDARD_ERRORS * standard_error => {}
                Ok((actual, _))
                    if !simulated_reference(case, model)
                        && (actual - case.expected_pv).abs() <= case.abs_tolerance => {}
                Ok((actual, standard_error)) => failures.push(format!(
                    "{} {model:?}: {actual} (standard error {standard_error:?}) vs QuantLib {} (tolerance {})",
                    case.id, case.expected_pv, case.abs_tolerance
                )),
                Err(error) => failures.push(format!("{} {model:?}: {error}", case.id)),
            }
        }
    }
    assert_eq!(checked, expected_rows);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn fx_up_and_out_engines_match_quantlib_around_the_barrier() {
    assert_engines_match_quantlib(BarrierType::UpAndOut, 22);
}

#[test]
fn fx_up_and_in_engines_match_quantlib_around_the_barrier() {
    assert_engines_match_quantlib(BarrierType::UpAndIn, 14);
}

#[test]
fn fx_down_and_out_engines_match_quantlib_around_the_barrier() {
    assert_engines_match_quantlib(BarrierType::DownAndOut, 22);
}

#[test]
fn fx_down_and_in_engines_match_quantlib_around_the_barrier() {
    assert_engines_match_quantlib(BarrierType::DownAndIn, 14);
}

#[test]
fn fx_touch_matches_quantlib_on_beyond_and_adjacent_to_the_barrier() {
    let suite = suite();
    assert_eq!(suite.touch_cases.len(), 22);
    let mut failures = Vec::new();
    for case in &suite.touch_cases {
        let market = market(&suite, case.spot);
        let option = touch_option(&suite, case).expect("FX touch option");
        match option.value(&market, AS_OF) {
            Ok(pv) if (pv.amount() - case.expected_pv).abs() <= case.abs_tolerance => {}
            Ok(pv) => failures.push(format!(
                "{}: {} vs QuantLib {} (tolerance {})",
                case.id,
                pv.amount(),
                case.expected_pv,
                case.abs_tolerance
            )),
            Err(error) => failures.push(format!("{}: {error}", case.id)),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn seasoned_window_without_recorded_history_is_rejected() {
    let suite = suite();
    let barrier_case = suite
        .barrier_cases
        .iter()
        .find(|case| case.id == "up_and_in_call_seasoned_hit_at_expiry")
        .expect("seasoned barrier row");
    let mut barrier = barrier_option(&suite, barrier_case);
    barrier.observed_barrier_breached = None;
    let market = market(&suite, barrier_case.spot);
    for model in [ModelKey::FxBarrierBSContinuous, ModelKey::MonteCarloGBM] {
        let error = price(model, &barrier, &market).expect_err("history is required");
        assert!(
            error.contains("observed_barrier_breached"),
            "{model:?}: {error}"
        );
    }

    let touch_case = suite
        .touch_cases
        .iter()
        .find(|case| case.id == "one_touch_up_seasoned_hit_at_expiry")
        .expect("seasoned touch row");
    let mut touch = touch_option(&suite, touch_case).expect("FX touch option");
    touch.observed_barrier_breached = None;
    let error = touch
        .value(&market, AS_OF)
        .expect_err("history is required");
    assert!(
        error.to_string().contains("observed_barrier_breached"),
        "{error}"
    );
}

#[test]
fn analytic_fx_barrier_rejects_a_window_that_opens_after_the_valuation_date() {
    let suite = suite();
    let case = suite
        .barrier_cases
        .iter()
        .find(|case| case.id == "up_and_out_call_beyond_at_hit")
        .expect("beyond row");
    let mut option = barrier_option(&suite, case);
    option.monitoring_start_date = Some(date!(2026 - 06 - 30));
    let error = price(
        ModelKey::FxBarrierBSContinuous,
        &option,
        &market(&suite, case.spot),
    )
    .expect_err("a spot beyond the barrier before the window opens is not a hit");
    assert!(error.contains("monitoring_start_date"), "{error}");
}

#[test]
fn no_touch_paid_at_hit_and_nonfinite_barriers_are_owner_validation_errors() {
    let suite = suite();
    let no_touch = suite
        .touch_cases
        .iter()
        .find(|case| case.id == "no_touch_up_equal_at_expiry")
        .expect("no-touch row");
    let rejected = TouchCase {
        id: "no_touch_at_hit".to_string(),
        payout_timing: PayoutTiming::AtHit,
        ..no_touch.clone()
    };
    let error = touch_option(&suite, &rejected).expect_err("no-touch cannot pay at the hit");
    assert!(error.to_string().contains("at_expiry"), "{error}");

    for barrier in [f64::NAN, f64::INFINITY] {
        let touch = TouchCase {
            id: "nonfinite_touch".to_string(),
            barrier,
            ..no_touch.clone()
        };
        assert!(
            touch_option(&suite, &touch).is_err(),
            "touch barrier {barrier}"
        );
        let mut option = barrier_option(&suite, &suite.barrier_cases[0]);
        option.barrier = barrier;
        assert!(option.validate_invariants().is_err(), "barrier {barrier}");
    }
}
