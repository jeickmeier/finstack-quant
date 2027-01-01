//! Independent numerical qualification tests for rate futures and futures
//! options (Record 10 / Evidence #25).

use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::types::{CurveId, IndexId, InstrumentId};
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_core::instruments::{
    FutureOptionModel, FutureOptionPremiumStyle, FutureOptionSettlement, FutureOptionTerms,
    Instrument, ListedFutureTerms, Position, PricingOptions,
};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_rates::ir_future::{FutureContractSpecs, InterestRateFuture};
use finstack_quant_valuations_rates::ir_future_option::InterestRateFutureOption;
use time::macros::date;

#[test]
fn early_term_fixing_hw_convexity_matches_offline_reference_not_accrual_start() {
    // Rec 10 cl. 5: Ho-Lee kappa=0, sigma=0.01, fixing 2026-01-01 (1.0Y ACT/365F),
    // start 2026-04-02 (456/365), end 2026-07-02 (547/365), ACT/360 4% continuous fwd.
    let as_of = date!(2025 - 01 - 01);
    let fixing = date!(2026 - 01 - 01);
    let start = date!(2026 - 04 - 02);
    let end = date!(2026 - 07 - 02);

    let mut future = InterestRateFuture::builder()
        .id(InstrumentId::new("TERM-EARLY-FIX"))
        .terms(
            ListedFutureTerms::new(
                1.0,
                2_500.0,
                Currency::USD,
                95.5,
                fixing,
                fixing,
                Position::Long,
            )
            .expect("terms"),
        )
        .fixing_date(fixing)
        .period_start(start)
        .period_end(end)
        .day_count(DayCount::Act360)
        .contract_specs(FutureContractSpecs {
            face_value: 1_000_000.0,
            tick_size: 0.0025,
            delivery_months: 3,
            convexity_adjustment: None,
        })
        .discount_curve_id(CurveId::new("USD-OIS"))
        .forward_curve_id(CurveId::new("USD-SOFR-3M"))
        .index_id(IndexId::new("USD-SOFR-3M"))
        .compounding(FloatingLegCompounding::Simple)
        .attributes(Default::default())
        .build()
        .expect("future");
    future
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.0);
    future.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);

    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc"))
        .expect("insert disc")
        .insert(ForwardCurve::flat("USD-SOFR-3M", as_of, 0.04, DayCount::Act360).expect("fwd"))
        .expect("insert fwd");

    let res = future
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ConvexityAdjustment],
            PricingOptions::default(),
        )
        .expect("price with convexity");
    let ca = res.metric(MetricId::ConvexityAdjustment).expect("ca");
    // Offline exact-fixing reference: 9.9497211787522903e-5 (vs wrong accrual-start 1.0878688567468862e-4).
    assert!(
        (ca - 9.949_721_178_752_29e-5).abs() < 1e-12,
        "exact fixing CA={ca}"
    );
    assert!(
        (ca - 1.087_868_856_746_886_2e-4).abs() > 5e-6,
        "must not substitute accrual start for fixing"
    );
}

#[test]
fn compounded_overnight_hw_convexity_rejects_clipped_partial_stochastic_block() {
    // Rec 10 cl. 6: Saturday 2025-02-01 start carries Friday 2025-01-31's
    // 3-day block with partial contract weight 2/360 != 3/360.
    // Compounded automatic Gaussian product formula must reject it;
    // SimpleAverage accepts partial blocks linearly.
    let as_of = date!(2025 - 01 - 29);
    let start = date!(2025 - 02 - 01); // Saturday
    let end = date!(2025 - 02 - 04); // Tuesday

    let build = |compounding| {
        let mut fut = InterestRateFuture::builder()
            .id(InstrumentId::new("OVN-PARTIAL"))
            .terms(
                ListedFutureTerms::new(1.0, 2_500.0, Currency::USD, 95.0, end, end, Position::Long)
                    .expect("terms"),
            )
            .fixing_date(end)
            .period_start(start)
            .period_end(end)
            .day_count(DayCount::Act360)
            .contract_specs(FutureContractSpecs {
                face_value: 1_000_000.0,
                tick_size: 0.0025,
                delivery_months: 3,
                convexity_adjustment: None,
            })
            .discount_curve_id(CurveId::new("USD-OIS"))
            .forward_curve_id(CurveId::new("USD-OIS"))
            .compounding(compounding)
            .index_id(IndexId::new("USD-SOFR"))
            .fixing_calendar_id("weekends_only".into())
            .attributes(Default::default())
            .build()
            .expect("overnight future");
        fut.instrument_pricing_overrides
            .model_config
            .hw1f_mean_reversion = Some(0.0);
        fut.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.02);
        fut
    };

    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc"))
        .expect("insert disc");

    let compounded = build(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 });
    let err = compounded
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ConvexityAdjustment],
            PricingOptions::default(),
        )
        .expect_err("clipped stochastic compound block must error");
    assert!(
        err.to_string().contains("w_i == alpha_i"),
        "unexpected error: {err}"
    );

    let arithmetic = build(FloatingLegCompounding::SimpleAverage);
    let ok = arithmetic
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::ConvexityAdjustment],
            PricingOptions::default(),
        )
        .expect("arithmetic linear expectation accepts partial block");
    assert!(ok.metric(MetricId::ConvexityAdjustment).expect("ca") > 0.0);
}

#[test]
fn saturday_to_tuesday_overnight_fixing_preserves_full_weekend_block() {
    // Rec 10 independent evidence:
    // Friday rate 0.036 with contract weight 2/360, Monday 0.072 with weight 1/360.
    // Arithmetic = 0.048, Compound = 0.0480048 (splitting weekend gives 0.04800600024).
    let start = date!(2025 - 02 - 01); // Saturday
    let end = date!(2025 - 02 - 04); // Tuesday
    let fixings = ScalarTimeSeries::new(
        "FIXING:USD-SOFR",
        vec![
            (date!(2025 - 01 - 31), 0.036),
            (date!(2025 - 02 - 03), 0.072),
        ],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixings");
    let market = MarketContext::new()
        .insert(ForwardCurve::flat("USD-SOFR", end, 0.10, DayCount::Act360).expect("fwd"))
        .expect("insert fwd")
        .insert_series(fixings)
        .with_published_fixings(end, vec!["USD-SOFR".into()])
        .expect("published");

    for (compounding, expected) in [
        (FloatingLegCompounding::SimpleAverage, 0.048),
        (
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            0.048_004_8,
        ),
    ] {
        let fut = InterestRateFuture::builder()
            .id(InstrumentId::new("OVN-SAT-TUE"))
            .terms(
                ListedFutureTerms::new(1.0, 2_500.0, Currency::USD, 95.0, end, end, Position::Long)
                    .expect("terms"),
            )
            .fixing_date(end)
            .period_start(start)
            .period_end(end)
            .day_count(DayCount::Act360)
            .contract_specs(FutureContractSpecs {
                face_value: 1_000_000.0,
                tick_size: 0.0025,
                delivery_months: 3,
                convexity_adjustment: Some(0.0),
            })
            .discount_curve_id(CurveId::new("USD-OIS"))
            .forward_curve_id(CurveId::new("USD-SOFR"))
            .compounding(compounding)
            .index_id(IndexId::new("USD-SOFR"))
            .fixing_calendar_id("weekends_only".into())
            .attributes(Default::default())
            .build()
            .expect("future");
        let rate = fut.model_settlement_rate(&market, end).expect("rate");
        assert!(
            (rate - expected).abs() < 1e-12,
            "{compounding:?}: rate={rate} vs expected={expected}"
        );
    }
}

#[test]
fn live_quoted_future_dv01_never_clears_quote_or_fails_on_missing_model_data() {
    // Audit #7 / Rec 10 cl. 8: even with explicit convexity_adjustment or HW
    // params set, a live quoted_price must NOT be cleared during DV01.
    let as_of = date!(2025 - 01 - 02);
    let end = date!(2025 - 06 - 18);
    let mut future = InterestRateFuture::builder()
        .id(InstrumentId::new("LIVE-QUOTE-AUDIT7"))
        .terms(
            ListedFutureTerms::new(1.0, 2_500.0, Currency::USD, 95.5, end, end, Position::Long)
                .expect("terms"),
        )
        .fixing_date(date!(2025 - 03 - 19))
        .period_start(date!(2025 - 03 - 19))
        .period_end(end)
        .day_count(DayCount::Act360)
        .contract_specs(FutureContractSpecs {
            face_value: 1_000_000.0,
            tick_size: 0.0025,
            delivery_months: 3,
            convexity_adjustment: Some(0.0002),
        })
        .discount_curve_id(CurveId::new("USD-OIS"))
        .forward_curve_id(CurveId::new("MISSING-FWD"))
        .index_id(IndexId::new("MISSING-FWD"))
        .compounding(FloatingLegCompounding::Simple)
        .attributes(Default::default())
        .build()
        .expect("future");
    future.terms.quoted_price = Some(95.60);

    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("disc"))
        .expect("insert disc");
    let res = future
        .price_with_metrics(&market, as_of, &[MetricId::Dv01], PricingOptions::default())
        .expect("live quote DV01 must not clear quote and touch missing forward curve");
    assert!((res.value.amount() - 250.0).abs() < 1e-10);
    assert_eq!(res.get_measures()[&MetricId::Dv01], 0.0);
}

#[test]
fn variation_cash_and_option_mapped_vs_discount_dv01_match_rec10_evidence() {
    // Rec 10 cl. 7: long 2 contracts @ 2,500/pt, mark 96.00, fill 95.90 => cum 500.0.
    let as_of = date!(2026 - 01 - 01);
    let end = date!(2026 - 07 - 02);
    let mut fut = InterestRateFuture::builder()
        .id(InstrumentId::new("VAR-CASH"))
        .terms(
            ListedFutureTerms::new(2.0, 2_500.0, Currency::USD, 95.90, end, end, Position::Long)
                .expect("terms"),
        )
        .fixing_date(date!(2026 - 04 - 02))
        .period_start(date!(2026 - 04 - 02))
        .period_end(end)
        .day_count(DayCount::Act360)
        .contract_specs(FutureContractSpecs {
            face_value: 1_000_000.0,
            tick_size: 0.0025,
            delivery_months: 3,
            convexity_adjustment: Some(0.0),
        })
        .discount_curve_id(CurveId::new("USD-OIS"))
        .forward_curve_id(CurveId::new("USD-OIS"))
        .index_id(IndexId::new("USD-OIS"))
        .compounding(FloatingLegCompounding::Simple)
        .attributes(Default::default())
        .build()
        .expect("fut");
    fut.terms.quoted_price = Some(96.00);
    let empty_market = MarketContext::new();
    let var_cash = fut.value(&empty_market, as_of).expect("variation").amount();
    assert!((var_cash - 500.0).abs() < 1e-10, "var_cash={var_cash}");

    // Rec 10 cl. 9: separate mapped_rate_dv01 and discount_dv01 on Bachelier call.
    let expiry = date!(2026 - 07 - 02);
    let payment_date = date!(2026 - 10 - 02);
    let flat_rate = 0.026_912_365_587_207_295; // exp(-r * 274/365) = 0.98
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, flat_rate, DayCount::Act365F).expect("disc"))
        .expect("insert");
    let option = InterestRateFutureOption::builder()
        .id(InstrumentId::new("OPT-REC10"))
        .terms(
            FutureOptionTerms::builder()
                .underlying("SOFR-FUT".to_string())
                .futures_price(98.5)
                .strike(98.5)
                .contracts(2.0)
                .multiplier(2_500.0)
                .currency(Currency::USD)
                .option_type(OptionType::Call)
                .position(Position::Long)
                .exercise_style(ExerciseStyle::European)
                .expiry(expiry)
                .settlement(FutureOptionSettlement::Cash { payment_date })
                .model(FutureOptionModel::Normal)
                .premium_style(FutureOptionPremiumStyle::PremiumPaid)
                .day_count(DayCount::Act365F)
                .discount_curve_id(CurveId::new("USD-OIS"))
                .underlying_price_change_per_bp(-0.01)
                .build()
                .expect("terms"),
        )
        .instrument_pricing_overrides(
            InstrumentPricingOverrides::default().with_implied_volatility(1.2),
        )
        .build()
        .expect("option");

    let mapped = option.mapped_rate_dv01(&market, as_of).expect("mapped");
    let discount = option.discount_dv01(&market, as_of).expect("discount");
    assert!((mapped - (-24.50)).abs() < 1e-10, "mapped={mapped}");
    assert!(
        (discount - (-0.124_346_725_277_974)).abs() < 1e-10,
        "discount={discount}"
    );
}
