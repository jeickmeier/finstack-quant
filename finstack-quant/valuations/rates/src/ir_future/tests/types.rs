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
    // Independent numerical integration of OU impulse responses. These
    // variances use neither HW model primitives nor the pricing projector.
    let variance_integral = |horizon: f64| {
        let n = 1000;
        let h = horizon / n as f64;
        let mut sum = 0.0;
        for i in 0..=n {
            let u = i as f64 * h;
            let response = (1.0 - (-0.1 * (horizon - u)).exp()) / 0.1;
            let w = if i == 0 || i == n {
                1.0
            } else if i % 2 == 0 {
                2.0
            } else {
                4.0
            };
            sum += w * 0.02_f64.powi(2) * response * response;
        }
        sum * h / 3.0
    };
    let tau = 3.0 / 360.0;
    for method in [
        FloatingLegCompounding::SimpleAverage,
        FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
    ] {
        future.compounding = method;
        for as_of in [base, start, start + time::Duration::days(1), end] {
            let mut means = Vec::new();
            let mut expected_product = 1.0;
            let mut expected_sum = 0.0;
            let mut total_shift = 0.0;
            for day in 0..3 {
                let observation = start + time::Duration::days(day);
                if observation < as_of {
                    expected_product *= 1.0 + 0.06 / 360.0;
                    expected_sum += 0.06 / 360.0;
                    continue;
                }
                let t = (observation - as_of).whole_days() as f64 / 365.0;
                let u = t + 1.0 / 365.0;
                let b = (1.0 - (-0.1_f64 / 365.0).exp()) / 0.1;
                let variance = 0.02_f64.powi(2) * (1.0 - (-0.2 * t).exp()) / 0.2;
                let shift =
                    0.5 * (variance_integral(u) - variance_integral(t) - variance_integral(u - t));
                let factor = (0.04_f64 / 360.0).exp();
                expected_sum += factor * (shift + 0.5 * b * b * variance).exp() - 1.0;
                expected_product *= factor;
                total_shift += shift;
                means.push((t, b));
            }
            let mut covariance_sum = 0.0;
            for &(t, b) in &means {
                for &(u, c) in &means {
                    let variance = 0.02_f64.powi(2) * (1.0 - (-0.2 * t.min(u)).exp()) / 0.2;
                    covariance_sum += b * c * variance * (-0.1 * (t - u).abs()).exp();
                }
            }
            let expected_rate = if matches!(method, FloatingLegCompounding::SimpleAverage) {
                expected_sum / tau
            } else {
                (expected_product * (total_shift + 0.5 * covariance_sum).exp() - 1.0) / tau
            };
            let quote = future.model_price(&market, as_of).expect("HW quote");
            assert!(
                (quote - 100.0 * (1.0 - expected_rate)).abs() < 1e-9,
                "{method:?} {as_of}: {quote} vs {}",
                100.0 * (1.0 - expected_rate)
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
    let normal = finstack_quant_valuations_test_support::volatility::relabel_quote_type(
        &base,
        VolQuoteType::Normal,
    )
    .unwrap();
    let adjusted = future
        .calculate_convexity_adjusted_rate(
            &MarketContext::new().insert_surface(normal),
            0.04,
            1.0,
            1.25,
        )
        .unwrap();
    assert!((adjusted - (0.04 + 0.5 * 0.01 * 0.01 * 1.25)).abs() < 1e-14);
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
    assert!((mark - 100.0 * (1.0 - projected_rate - effective_adjustment)).abs() < 1.0e-12);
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
                .knots(vec![(0.0, 1.0), (2.0, (-0.03_f64 * 2.0).exp())])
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
    let (_, period_start, period_end) = future.resolve_dates().expect("dates");
    let t1 = future
        .day_count
        .year_fraction(
            later_as_of,
            period_start,
            finstack_quant_core::dates::DayCountContext::default(),
        )
        .expect("t1")
        .max(0.0);
    let t2 = future
        .day_count
        .year_fraction(
            later_as_of,
            period_end,
            finstack_quant_core::dates::DayCountContext::default(),
        )
        .expect("t2")
        .max(t1);
    assert!((later_adjustment - 0.5 * normal_vol * normal_vol * t1 * t2).abs() < 1e-12);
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
    assert!(res.measures[&MetricId::Dv01].is_finite());
}
