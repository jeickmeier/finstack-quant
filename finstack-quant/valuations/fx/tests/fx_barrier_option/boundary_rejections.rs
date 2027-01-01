//! FX barrier and touch monitoring boundaries (record CORE-CONVENTIONS-020).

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
use finstack_quant_valuations_core::instruments::{Instrument, Monitoring, Position};
use finstack_quant_valuations_core::pricer::{InstrumentType, ModelKey, PricerKey};
use finstack_quant_valuations_fx::FX;
use finstack_quant_valuations_fx::FxSpotBasis;
use finstack_quant_valuations_fx::fx_barrier_option::{FxBarrierObservation, FxBarrierOption};
use finstack_quant_valuations_fx::fx_touch_option::{FxTouchOption, TouchType};
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount;
use finstack_quant_valuations_test_support::volatility::flat_vol_surface;
use std::sync::Arc;
use time::macros::date;

const AS_OF: Date = date!(2026 - 04 - 30);
const EXPIRY: Date = date!(2027 - 04 - 30);
const SEASONED_START: Date = date!(2026 - 01 - 30);
const SPOT_ID: &str = "EURUSD-SPOT";

fn market(spot: f64) -> MarketContext {
    let provider = SimpleFxProvider::new();
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, spot)])
        .expect("valid FX quote");
    MarketContext::new()
        .insert(flat_discount("USD-OIS", AS_OF, 0.04, DayCount::Act365F))
        .expect("insert USD curve")
        .insert(flat_discount("EUR-OIS", AS_OF, 0.025, DayCount::Act365F))
        .expect("insert EUR curve")
        .insert_surface(flat_vol_surface(
            "EURUSD-VOL",
            &[0.25, 0.5, 1.0, 2.0],
            &[0.8, 0.9, 1.0, 1.1, 1.2, 1.3, 1.4],
            0.10,
            None,
        ))
        .insert_price(SPOT_ID, MarketScalar::unitless(spot).expect("valid spot"))
        .insert_fx(FxMatrix::new(Arc::new(provider), None))
}

fn usd(amount: f64) -> Money {
    Money::new(amount, Currency::USD).expect("USD amount")
}

fn barrier_option(barrier_type: BarrierType, monitoring_start: Date) -> FxBarrierOption {
    FxBarrierOption::builder()
        .id(InstrumentId::new("FX-BARRIER-CALL"))
        .position(Position::Long)
        .spot_basis(FxSpotBasis::Cash)
        .strike(1.1)
        .barrier(1.25)
        .rebate_opt(Some(usd(10_000.0)))
        .rebate_timing_opt(Some(PayoutTiming::AtExpiry))
        .option_type(OptionType::Call)
        .barrier_type(barrier_type)
        .expiry(EXPIRY)
        .payment_date(EXPIRY)
        .monitoring_start_date_opt(Some(monitoring_start))
        .notional(Money::new(1_000_000.0, Currency::EUR).expect("notional"))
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

fn touch_option(
    touch_type: TouchType,
    barrier: f64,
    payout_timing: PayoutTiming,
    monitoring_start: Date,
) -> finstack_quant_core::Result<FxTouchOption> {
    FxTouchOption::builder()
        .id(InstrumentId::new("FX-TOUCH-UP"))
        .position(Position::Long)
        .spot_basis(FxSpotBasis::Cash)
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .barrier(barrier)
        .touch_type(touch_type)
        .barrier_direction(BarrierDirection::Up)
        .payout_amount(usd(100_000.0))
        .payout_timing(payout_timing)
        .expiry(EXPIRY)
        .payment_date(EXPIRY)
        .monitoring_start_date_opt(Some(monitoring_start))
        .day_count(DayCount::Act365F)
        .domestic_discount_curve_id(CurveId::new("USD-OIS"))
        .foreign_discount_curve_id(CurveId::new("EUR-OIS"))
        .vol_surface_id(CurveId::new("EURUSD-VOL"))
        .attributes(Attributes::new())
        .build()
}

fn price(model: ModelKey, option: &FxBarrierOption, market: &MarketContext) -> Result<f64, String> {
    let registry = FX.pricers();
    let pricer = registry
        .get_pricer(PricerKey::new(InstrumentType::FxBarrierOption, model))
        .expect("FX barrier pricer is registered");
    pricer
        .price_dyn(option, market, AS_OF)
        .map(|result| result.value.amount())
        .map_err(|error| error.to_string())
}

#[test]
fn a_processed_hit_has_no_remaining_immediate_cash() {
    let market = market(1.1);
    let mut knock_out = barrier_option(BarrierType::UpAndOut, SEASONED_START);
    knock_out.barrier_observation = Some(FxBarrierObservation::breached(
        SEASONED_START,
        1.26,
        "WMR-4PM",
        "london",
    ));
    for engine in [ModelKey::FxBarrierBSContinuous, ModelKey::MonteCarloGBM] {
        knock_out.rebate_timing = Some(PayoutTiming::AtHit);
        assert!(price(engine, &knock_out, &market).is_err());
        knock_out.at_hit_payment = Some(
            finstack_quant_valuations_core::instruments::AtHitPayment::Unpaid {
                hit_date: SEASONED_START,
                due_date: AS_OF,
            },
        );
        assert_eq!(
            price(engine, &knock_out, &MarketContext::new()).unwrap(),
            10_000.
        );
        knock_out.at_hit_payment = Some(
            finstack_quant_valuations_core::instruments::AtHitPayment::Discharged {
                hit_date: SEASONED_START,
                discharge_date: AS_OF,
            },
        );
        assert_eq!(price(engine, &knock_out, &market).unwrap(), 0.0);
        knock_out.at_hit_payment = None;
        knock_out.rebate_timing = Some(PayoutTiming::AtExpiry);
        // One year at 4% continuously compounded on USD 10,000.
        let deferred = price(engine, &knock_out, &market).unwrap();
        assert!((deferred - 9_607.894_391_523_232).abs() < 1e-8);
    }
    let mut touch = touch_option(
        TouchType::OneTouch,
        1.25,
        PayoutTiming::AtHit,
        SEASONED_START,
    )
    .unwrap();
    touch.barrier_observation = Some(FxBarrierObservation::breached(
        SEASONED_START,
        1.26,
        "WMR-4PM",
        "london",
    ));
    assert!(touch.value(&market, AS_OF).is_err());
    touch.at_hit_payment = Some(
        finstack_quant_valuations_core::instruments::AtHitPayment::Unpaid {
            hit_date: SEASONED_START,
            due_date: AS_OF,
        },
    );
    assert_eq!(
        touch.value(&MarketContext::new(), AS_OF).unwrap().amount(),
        100_000.
    );
    touch.at_hit_payment = Some(
        finstack_quant_valuations_core::instruments::AtHitPayment::Discharged {
            hit_date: SEASONED_START,
            discharge_date: AS_OF,
        },
    );
    assert_eq!(touch.value(&market, AS_OF).unwrap().amount(), 0.0);
    touch.at_hit_payment = None;
    touch.payout_timing = PayoutTiming::AtExpiry;
    let deferred = touch.value(&market, AS_OF).unwrap().amount();
    assert!((deferred - 96_078.943_915_232_32).abs() < 1e-8);
}

#[test]
fn future_continuous_window_ignores_a_hit_before_opening() {
    // Strike equals the upper barrier, so only the deferred rebate can pay.
    // Offline Gauss-Legendre integration of the reflection-principle hit
    // probability over the normal log spot at day 183 (32 and 64 nodes)
    // gives 0.916090463379645. The discounted USD 10,000 Bernoulli payoff
    // has SE 8.42 for 100k paths. Allow five SE, rounded up to whole USD.
    let mut contract = barrier_option(BarrierType::UpAndOut, date!(2026 - 10 - 30));
    contract.strike = 1.25;
    let value = price(ModelKey::MonteCarloGBM, &contract, &market(1.3125)).unwrap();
    assert!((value - 8_801.700_425_233_21).abs() < 43.0, "{value}");
}

#[test]
fn seasoned_window_without_recorded_history_is_rejected() {
    let barrier = barrier_option(BarrierType::UpAndIn, SEASONED_START);
    let market = market(1.1);
    for model in [ModelKey::FxBarrierBSContinuous, ModelKey::MonteCarloGBM] {
        let error = price(model, &barrier, &market).expect_err("history is required");
        assert!(error.contains("barrier_observation"), "{model:?}: {error}");
    }

    let touch = touch_option(
        TouchType::OneTouch,
        1.25,
        PayoutTiming::AtExpiry,
        SEASONED_START,
    )
    .expect("FX touch option");
    let error = touch
        .value(&market, AS_OF)
        .expect_err("history is required");
    assert!(error.to_string().contains("barrier_observation"), "{error}");
}

#[test]
fn analytic_fx_barrier_rejects_a_window_that_opens_after_the_valuation_date() {
    let option = barrier_option(BarrierType::UpAndOut, date!(2026 - 06 - 30));
    let error = price(ModelKey::FxBarrierBSContinuous, &option, &market(1.3125))
        .expect_err("a spot beyond the barrier before the window opens is not a hit");
    assert!(error.contains("monitoring_start_date"), "{error}");
}

#[test]
fn no_touch_paid_at_hit_and_nonfinite_barriers_are_owner_validation_errors() {
    let error = touch_option(TouchType::NoTouch, 1.25, PayoutTiming::AtHit, AS_OF)
        .expect_err("no-touch cannot pay at the hit");
    assert!(error.to_string().contains("at_expiry"), "{error}");

    for barrier in [f64::NAN, f64::INFINITY] {
        assert!(
            touch_option(TouchType::NoTouch, barrier, PayoutTiming::AtExpiry, AS_OF).is_err(),
            "touch barrier {barrier}"
        );
        let mut option = barrier_option(BarrierType::UpAndOut, AS_OF);
        option.barrier = barrier;
        assert!(option.validate_invariants().is_err(), "barrier {barrier}");
    }
}
