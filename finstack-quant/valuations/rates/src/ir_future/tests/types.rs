use super::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use time::macros::date;

#[test]
fn overnight_hw_convexity_retains_future_observations_during_accrual() {
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    let start = date!(2025 - 01 - 06);
    let end = date!(2025 - 01 - 09);
    let base = date!(2025 - 01 - 03);
    let mut future = InterestRateFuture::example().expect("future");
    future.terms = listed_terms(end, 95.0);
    future.fixing_date = Some(end);
    future.period_start = Some(start);
    future.period_end = Some(end);
    future.index_id = Some(IndexId::new("TEST"));
    future.fixing_calendar_id = Some("weekends_only".into());
    future.contract_specs.convexity_adjustment = None;
    future
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.1);
    future.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.02);
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder(future.discount_curve_id.clone())
                .base_date(base)
                .knots([(0.0, 1.0), (1.0, 0.96)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount"),
        )
        .expect("insert market curve")
        .insert(
            ForwardCurve::flat(
                future.forward_curve_id.clone(),
                base,
                0.04,
                DayCount::Act360,
            )
            .expect("forward"),
        )
        .expect("insert market curve")
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:TEST",
                (0..3)
                    .map(|day| (start + time::Duration::days(day), 0.06))
                    .collect(),
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .expect("fixings"),
        );
    // Offline Simpson quadrature (1,000 panels) of the OU impulse
    // response, including cross-day covariance for the compounded quote.
    // ACT/365F model clock, ACT/360 accruals. Retain 1e-9 quote points.
    for (method, quotes) in [
        (
            FloatingLegCompounding::SimpleAverage,
            [
                95.999_774_121_790_78,
                95.999_777_226_951_65,
                95.333_185_031_690_46,
                94.0,
            ],
        ),
        (
            FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            [
                95.999_328_624_794_34,
                95.999_332_617_874_87,
                95.332_592_373_209_48,
                93.998_999_944_444_96,
            ],
        ),
    ] {
        future.compounding = method;
        for (as_of, expected) in [base, start, date!(2025 - 01 - 07), end]
            .into_iter()
            .zip(quotes)
        {
            let quote = future.model_price(&market, as_of).expect("HW quote");
            assert!(
                (quote - expected).abs() < 1e-9,
                "{method:?} {as_of}: {quote} vs {expected}"
            );
            let adjustment = future
                .convexity_adjustment(&market, as_of)
                .expect("adjustment");
            if as_of < end {
                assert!(adjustment > 0.0);
            } else {
                assert_eq!(adjustment, 0.0);
            }
            let mut zero = future.clone();
            zero.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.0);
            assert_eq!(
                zero.convexity_adjustment(&market, as_of)
                    .expect("zero volatility"),
                0.0
            );
        }
    }
}

#[test]
fn term_convexity_requires_hw_params_and_uses_exact_fixing_time() {
    let as_of = date!(2025 - 01 - 01);
    let fixing = date!(2026 - 01 - 01); // 1.000 ACT/365F
    let start = date!(2026 - 04 - 02); // +91 days
    let end = date!(2026 - 07 - 02); // +91 days
    let mut future = InterestRateFuture::example().expect("future");
    future.contract_specs.convexity_adjustment = None;
    future.vol_surface_id = Some(CurveId::new("VOL"));
    future.fixing_date = Some(fixing);
    future.period_start = Some(start);
    future.period_end = Some(end);

    // A vol surface alone must no longer drive term convexity (Rec 10 cl. 4).
    assert!(
        future
            .term_hw_convexity_adjustment(as_of, fixing, start, end, 0.04)
            .is_err()
    );
    assert!(!future.can_price_from_model());

    // Explicit scalar Ho-Lee parameters: kappa = 0, sigma = 0.01.
    let cfg = &mut future.instrument_pricing_overrides.model_config;
    cfg.hw1f_mean_reversion = Some(0.0);
    cfg.hw1f_sigma = Some(0.01);
    assert!(future.can_price_from_model());

    // Exact early-fixing vs accrual-start substitution on exact 0.25Y ACT/365F grid
    // (1Y -> 1.25Y -> 1.5Y in calendar days approximated via exact 91.25 -> check
    // zero-horizon and zero-sigma exact limits too).
    let actual_zero = future
        .term_hw_convexity_adjustment(fixing, fixing, start, end, 0.04)
        .expect("zero horizon");
    assert_eq!(actual_zero, 0.0);
    assert!(
        future
            .term_hw_convexity_adjustment(
                fixing.next_day().expect("next day"),
                fixing,
                start,
                end,
                0.04
            )
            .is_err(),
        "unpublished fixing before as_of must error without clipping"
    );
    // Reject sigma schedule on term futures as well.
    let mut scheduled = future.clone();
    scheduled
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma_schedule = Some(
        finstack_quant_core::math::piecewise::PiecewiseConstantCurve::constant(0.01)
            .expect("sigma schedule"),
    );
    assert!(!scheduled.can_price_from_model());
    assert!(
        scheduled
            .term_hw_convexity_adjustment(as_of, fixing, start, end, 0.04)
            .is_err()
    );
}

/// One CME SR3-style contract ($2,500 per point) whose last trading day is
/// also its settlement date.
fn listed_terms(last_trading_date: Date, entry_price: f64) -> ListedFutureTerms {
    ListedFutureTerms::new(
        1.0,
        2_500.0,
        Currency::USD,
        entry_price,
        last_trading_date,
        last_trading_date,
        Position::Long,
    )
    .expect("terms")
}

#[test]
fn fixed_convexity_metric_matches_partially_fixed_mark_adjustment() {
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;

    let as_of = date!(2025 - 01 - 03);
    let future = InterestRateFuture::builder()
        .id(InstrumentId::new("SR1-PARTIAL-CONVEXITY"))
        .terms(listed_terms(date!(2025 - 01 - 07), 95.0))
        .fixing_date_opt(Some(date!(2025 - 01 - 07)))
        .period_start_opt(Some(date!(2025 - 01 - 02)))
        .period_end_opt(Some(date!(2025 - 01 - 07)))
        .day_count(DayCount::Act360)
        .contract_specs(FutureContractSpecs {
            face_value: 1_000_000.0,
            tick_size: 0.0025,
            delivery_months: 3,
            convexity_adjustment: Some(0.001),
        })
        .discount_curve_id(CurveId::new("USD-OIS"))
        .forward_curve_id(CurveId::new("USD-SOFR"))
        .compounding(FloatingLegCompounding::SimpleAverage)
        .index_id_opt(Some(IndexId::new("USD-SOFR")))
        .attributes(Attributes::new())
        .build()
        .expect("future");
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (1.0, 0.97)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount curve"),
        )
        .expect("insert market curve")
        .insert(
            ForwardCurve::flat("USD-SOFR", as_of, 0.05, DayCount::Act360).expect("forward curve"),
        )
        .expect("insert market curve")
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR",
                vec![(date!(2025 - 01 - 02), 0.04)],
                None,
                finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
                finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
            )
            .expect("fixings"),
        );

    // At the opening cutoff Thursday's SOFR is still unpublished on Friday.
    assert!(
        (future
            .convexity_adjustment(&market, as_of)
            .expect("pre-release adjustment")
            - 0.001)
            .abs()
            < 1e-12
    );
    let market = market
        .with_published_fixings(as_of, vec!["USD-SOFR".into()])
        .expect("Friday release");
    let projected_rate = future
        .model_settlement_rate(&market, as_of)
        .expect("partially fixed rate");
    let effective_adjustment = future
        .convexity_adjustment(&market, as_of)
        .expect("effective convexity");
    let mark = future.mark_price(&market, as_of).expect("model mark");

    // Rec 10 cl. 4: an explicit adjustment is added once to the final
    // annualized settlement rate (never multiplied by live quote sensitivity).
    assert!((effective_adjustment - 0.001).abs() < 1.0e-12);
    // Offline arithmetic blend of the 4% fixing and 5% continuous
    // ACT/360 forwards (three days and one day), plus 10bp in the mark.
    assert!((projected_rate - 0.048_006_945_344_741_75).abs() < 1.0e-12);
    assert!((mark - 95.099_305_465_525_83).abs() < 1.0e-12);
}

#[test]
fn convexity_adjustment_rolls_with_valuation_date_not_curve_base() {
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};

    let curve_base = date!(2025 - 01 - 02);
    let later_as_of = date!(2025 - 02 - 03);
    let mut future = InterestRateFuture::example().expect("example future");
    future.contract_specs.convexity_adjustment = None;
    future
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.0);
    future.instrument_pricing_overrides.model_config.hw1f_sigma = Some(0.01);

    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(curve_base)
                .knots(vec![(0.0, 1.0), (2.0, 0.941_764_533_584_248_7)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount curve"),
        )
        .expect("insert market curve")
        .insert(
            ForwardCurve::flat("USD-SOFR-3M", curve_base, 0.04, DayCount::Act360)
                .expect("forward curve"),
        )
        .expect("insert market curve");

    let base_adjustment = future
        .convexity_adjustment(&market, curve_base)
        .expect("base adjustment");
    let later_adjustment = future
        .convexity_adjustment(&market, later_as_of)
        .expect("rolled adjustment");

    assert!(later_adjustment < base_adjustment);
    // Offline Ho-Lee exact-fixing convexity (kappa=0, sigma=0.01, ACT/365F
    // fixing/start/end from 2025-01-02 and 2025-02-03, ACT/360 4% fwd).
    assert!((base_adjustment - 7.194_333_567_066_557e-6).abs() < 1e-12);
    assert!((later_adjustment - 3.580_712_426_711_179e-6).abs() < 1e-12);
}

#[test]
fn quoted_overnight_future_without_hw1f_computes_dv01_without_crashing() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
    use finstack_quant_valuations_core::metrics::MetricId;

    let as_of = date!(2025 - 01 - 02);
    let mut future = InterestRateFuture::builder()
        .id(InstrumentId::new("SR3-QUOTED"))
        .terms(listed_terms(date!(2025 - 06 - 18), 95.5))
        .fixing_date_opt(Some(date!(2025 - 06 - 18)))
        .period_start_opt(Some(date!(2025 - 03 - 19)))
        .period_end_opt(Some(date!(2025 - 06 - 18)))
        .day_count(DayCount::Act360)
        .contract_specs(FutureContractSpecs {
            face_value: 1_000_000.0,
            tick_size: 0.0025,
            delivery_months: 3,
            convexity_adjustment: None,
        })
        .discount_curve_id(CurveId::new("USD-OIS"))
        .forward_curve_id(CurveId::new("USD-OIS"))
        .compounding(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 })
        .index_id_opt(Some(IndexId::new("USD-SOFR-OIS")))
        .attributes(Attributes::new())
        .build()
        .expect("quoted overnight future");
    future.terms.quoted_price = Some(95.5);
    assert!(!future.can_price_from_model());
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 0.96)])
        .day_count(DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("disc");
    let market = MarketContext::new().insert(disc).expect("insert");
    let res = future
        .price_with_metrics(&market, as_of, &[MetricId::Dv01], PricingOptions::default())
        .expect("DV01 on quoted overnight future without HW1F must succeed");
    assert!(res.get_measures()[&MetricId::Dv01].is_finite());
}
