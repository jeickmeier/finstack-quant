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
fn convexity_requires_normal_quote_metadata_even_below_sanity_bound() {
    use finstack_quant_core::market_data::surfaces::{
        VolGridOpts, VolInterpolationMode, VolSurface,
    };
    let mut future = InterestRateFuture::example().expect("future");
    future.vol_surface_id = Some(CurveId::new("VOL"));
    let base = VolSurface::builder("VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[1.0])
        .secondary_values(&[0.04])
        .row(&[0.01])
        .build()
        .unwrap();
    for surface in [
        base.clone(),
        VolSurface::from_grid(
            base.id(),
            base.expiries(),
            base.secondary_values(),
            base.vols(),
            VolGridOpts {
                secondary_axis: base.secondary_axis(),
                quote_type: VolQuoteType::ShiftedBlackLognormal,
                interpolation_mode: base.interpolation_mode(),
            },
            Some(&[0.02]),
        )
        .unwrap(),
        VolSurface::from_grid(
            base.id(),
            base.expiries(),
            base.secondary_values(),
            base.vols(),
            VolGridOpts {
                secondary_axis: VolSurfaceAxis::Tenor,
                quote_type: VolQuoteType::Normal,
                interpolation_mode: VolInterpolationMode::Vol,
            },
            None,
        )
        .expect("tenor surface"),
    ] {
        assert!(
            future
                .calculate_convexity_adjusted_rate(
                    &MarketContext::new().insert_surface(surface),
                    0.04,
                    1.0,
                    1.25
                )
                .is_err()
        );
    }
    let normal = VolSurface::builder("VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::Normal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[1.0])
        .secondary_values(&[0.04])
        .row(&[0.01])
        .build()
        .unwrap();
    let adjusted = future
        .calculate_convexity_adjusted_rate(
            &MarketContext::new().insert_surface(normal),
            0.04,
            1.0,
            1.25,
        )
        .unwrap();
    assert!((adjusted - 0.040_062_5).abs() < 1e-14);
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
            convexity_adjustment: Some(0.001),
            ..FutureContractSpecs::default()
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

    assert!((effective_adjustment - 0.0008).abs() < 1.0e-12);
    // Offline arithmetic blend of the 4% fixing and 5% continuous
    // ACT/360 forwards (three days and one day), plus 8bp in the mark.
    assert!((projected_rate - 0.048_006_945_344_741_75).abs() < 1.0e-12);
    assert!((mark - 95.119_305_465_525_83).abs() < 1.0e-12);
}

#[test]
fn convexity_adjustment_rolls_with_valuation_date_not_curve_base() {
    use finstack_quant_core::market_data::surfaces::{VolInterpolationMode, VolSurface};
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};

    let curve_base = date!(2025 - 01 - 02);
    let later_as_of = date!(2025 - 02 - 03);
    let mut future = InterestRateFuture::example().expect("example future");
    future.contract_specs.convexity_adjustment = None;
    future.vol_surface_id = Some(CurveId::new("USD-SR3-NORMAL-VOL"));

    let normal_vol = 0.01;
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
        .expect("insert market curve")
        .insert_surface(
            VolSurface::builder("USD-SR3-NORMAL-VOL")
                .secondary_axis(VolSurfaceAxis::Strike)
                .quote_type(VolQuoteType::Normal)
                .interpolation_mode(VolInterpolationMode::Vol)
                .expiries(&[0.1, 0.25, 0.5, 1.0])
                .secondary_values(&[0.0, 0.04, 0.10])
                .row(&[normal_vol; 3])
                .row(&[normal_vol; 3])
                .row(&[normal_vol; 3])
                .row(&[normal_vol; 3])
                .build()
                .expect("vol surface"),
        );

    let base_adjustment = future
        .convexity_adjustment(&market, curve_base)
        .expect("base adjustment");
    let later_adjustment = future
        .convexity_adjustment(&market, later_as_of)
        .expect("rolled adjustment");

    assert!(later_adjustment < base_adjustment);
    // Offline normal-volatility convexity with ACT/360 horizons to
    // 19 March and 18 June. The adjustment is in decimal rate units.
    assert!((base_adjustment - 4.896_604_938_271_605e-6).abs() < 1e-12);
    assert!((later_adjustment - 2.291_666_666_666_667e-6).abs() < 1e-12);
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
        .contract_specs(FutureContractSpecs::CME_SR3)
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
