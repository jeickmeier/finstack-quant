//! Economic identities across market-data transformations.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::bumps::{BumpMode, BumpSpec, BumpType, BumpUnits, Bumpable};
use finstack_quant_core::market_data::surfaces::VolSurface;
use finstack_quant_core::market_data::term_structures::{
    InflationCurve, PriceCurve, PriceCurveKind,
};
use finstack_quant_core::money::fx::{FxConversionPolicy, FxMatrix, FxQuery};
use std::sync::Arc;

/// Parallel price shock in native price units.
fn par(value: f64) -> BumpSpec {
    BumpSpec {
        mode: BumpMode::Additive,
        units: BumpUnits::Fraction,
        value,
        bump_type: BumpType::Parallel,
    }
}

/// Parallel relative shock in percentage points.
fn pct(percent: f64) -> BumpSpec {
    BumpSpec {
        mode: BumpMode::Multiplicative,
        units: BumpUnits::Percent,
        value: percent,
        bump_type: BumpType::Parallel,
    }
}

fn base() -> Date {
    Date::from_ordinal_date(2025, 1).unwrap()
}

#[test]
fn signed_price_shocks_preserve_zero_identity_and_native_units() {
    let curve = PriceCurve::builder("POWER")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(base())
        .knots([(0.0, -10.0), (1.0, -5.0), (2.0, 5.0)])
        .build()
        .unwrap();
    // Linear POWER knots, USD per unit. Columns are base, minus USD 2 and plus 10%.
    for (t, base, lower, higher) in [
        (0., -10., -12., -11.),
        (0.25, -8.75, -10.75, -9.625),
        (1., -5., -7., -5.5),
        (1.5, 0., -2., 0.),
        (2., 5., 3., 5.5),
    ] {
        assert_eq!(curve.price(t).unwrap(), base);
        for bumped in [curve.apply_bump(par(0.0)), curve.apply_bump(pct(0.0))] {
            assert_eq!(bumped.unwrap().price(t).unwrap(), base);
        }
        assert!((curve.apply_bump(par(-2.0)).unwrap().price(t).unwrap() - lower).abs() < 1e-12);
        assert!((curve.apply_bump(pct(10.0)).unwrap().price(t).unwrap() - higher).abs() < 1e-12);
    }
    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(curve.apply_bump(par(invalid)).is_err());
        assert!(curve.apply_bump(pct(invalid)).is_err());
    }
    let vol_index = PriceCurve::builder("VIX")
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .kind(PriceCurveKind::VolIndex)
        .base_date(base())
        .knots([(0.0, 10.0), (1.0, 15.0)])
        .build()
        .unwrap();
    assert!(vol_index.apply_bump(par(-11.0)).is_err());
    assert!(vol_index.apply_bump(pct(-200.0)).is_err());
}

#[test]
fn price_and_cpi_condition_keeps_original_clocks_and_levels() {
    use finstack_quant_core::market_data::context::MarketContext;

    let price = PriceCurve::builder("PRICE")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(base())
        .day_count(DayCount::Act365F)
        .knots([(0.0, 100.0), (1.0, 110.0), (2.0, 120.0)])
        .build()
        .unwrap();
    let cpi = InflationCurve::builder("CPI")
        .series(super::test_helpers::sample_cpi_series())
        .base_date(base())
        .day_count(DayCount::Act365F)
        .knots([(0.0, 300.0), (1.0, 306.0), (2.0, 312.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()
        .unwrap();
    let context = MarketContext::new()
        .insert(price.clone())
        .expect("insert market curve")
        .insert(cpi.clone())
        .expect("insert market curve");
    for days in [0, 183, 365, 548] {
        let horizon = base() + time::Duration::days(i64::from(days));
        let conditioned = context.condition(horizon).unwrap();
        let kept_price = conditioned.get_price_curve("PRICE").unwrap();
        let kept_cpi = conditioned.get_inflation_curve("CPI").unwrap();
        assert_eq!(kept_price.base_date(), price.base_date());
        assert_eq!(kept_cpi.base_date(), cpi.base_date());
        assert_eq!(kept_cpi.get_series(), cpi.get_series());
        // On the original Act/365F clock 2026-01-01 is the one-year pillar,
        // even when the conditioned date lies beyond it.
        let pillar = time::macros::date!(2026 - 01 - 01);
        assert_eq!(kept_cpi.cpi_on_date(pillar).unwrap(), 306.0);
        let shocked = kept_cpi.apply_bump(BumpSpec::parallel_bp(100.0)).unwrap();
        assert!((shocked.cpi_on_date(pillar).unwrap() - 309.0).abs() < 1e-12);
        for t in [0.0, 1e-8, 0.1, 0.25, 1.5] {
            assert!((kept_price.price(t).unwrap() - price.price(t).unwrap()).abs() < 1e-12);
            assert!((kept_cpi.cpi(t).unwrap() - cpi.cpi(t).unwrap()).abs() < 1e-12);
        }
    }
}

#[test]
fn inflation_freeze_retains_nonadditive_source_clock() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use time::macros::date;

    let cpi = InflationCurve::builder("CPI")
        .series(super::test_helpers::sample_cpi_series())
        .base_date(date!(2025 - 01 - 29))
        .day_count(DayCount::Thirty360)
        .knots([(0.0, 300.0), (1.0, 660.0)])
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Error)
        .build()
        .unwrap();
    let market = MarketContext::new().insert(cpi).unwrap();
    let rolled = market.condition(date!(2025 - 01 - 30)).unwrap();
    let frozen = rolled.get_inflation_curve("CPI").unwrap();
    // CORE-MARKET-10, original US 30/360 clock. Resetting on January 30
    // would collapse both dates to the same coordinate.
    assert_eq!(frozen.cpi_on_date(date!(2025 - 01 - 30)).unwrap(), 301.0);
    assert_eq!(frozen.cpi_on_date(date!(2025 - 01 - 31)).unwrap(), 302.0);
}

#[test]
fn derived_fx_shocks_preserve_dates_policies_and_reciprocals() {
    // Date- and policy-dependent pivot legs, held as scoped quotes so the
    // state can be frozen (record CORE-CONVENTIONS-013 #11).
    // EUR/USD and GBP/USD scoped quotes and independently evaluated
    // triangular crosses after a 10% EUR/GBP shock, in both directions.
    let quotes = [
        (
            base(),
            FxConversionPolicy::CashflowDate,
            1.101,
            1.25,
            0.9688800000000001,
            1.0321195607299147,
        ),
        (
            base(),
            FxConversionPolicy::PeriodEnd,
            1.101,
            1.3,
            0.9316153846153845,
            1.0734043431591116,
        ),
        (
            Date::from_ordinal_date(2025, 182).unwrap(),
            FxConversionPolicy::CashflowDate,
            1.282,
            1.25,
            1.1281600000000003,
            0.8863990923273294,
        ),
        (
            Date::from_ordinal_date(2025, 182).unwrap(),
            FxConversionPolicy::PeriodEnd,
            1.282,
            1.3,
            1.0847692307692307,
            0.9218550560204227,
        ),
    ];
    let matrix = FxMatrix::new(
        Arc::new(finstack_quant_core::money::fx::SimpleFxProvider::new()),
        Some(Currency::USD),
    );
    for (on, policy, eur, gbp, _, _) in quotes {
        matrix
            .set_quote_on(Currency::EUR, Currency::USD, on, policy, eur)
            .unwrap();
        matrix
            .set_quote_on(Currency::GBP, Currency::USD, on, policy, gbp)
            .unwrap();
    }
    let bumped = matrix
        .with_bumped_rate(
            FxQuery::new(
                Currency::EUR,
                Currency::GBP,
                base(),
                FxConversionPolicy::CashflowDate,
            ),
            0.1,
        )
        .unwrap();
    // The frozen scenario holds only quotes, so it captures and restores.
    let restored = FxMatrix::from_state(&bumped.get_serializable_state().unwrap()).unwrap();
    for fx in [&bumped, &restored] {
        for (on, policy, _, _, forward, inverse) in quotes {
            let query = FxQuery::new(Currency::EUR, Currency::GBP, on, policy);
            let reverse = FxQuery::new(Currency::GBP, Currency::EUR, on, policy);
            assert_eq!(fx.rate(query).unwrap().rate, forward);
            assert_eq!(fx.rate(reverse).unwrap().rate, inverse);
        }
        // No leg is quoted outside those scopes, so the pair stays unpriced.
        let other = Date::from_ordinal_date(2025, 300).unwrap();
        assert!(
            fx.rate(FxQuery::new(
                Currency::EUR,
                Currency::GBP,
                other,
                FxConversionPolicy::CashflowDate
            ))
            .is_err()
        );
    }
}

#[test]
fn backward_roll_is_rejected_across_context_and_curves() {
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::{
        DiscountCurve, ForwardCurve, HazardCurve,
    };

    let discount = DiscountCurve::builder("DISCOUNT")
        .base_date(base())
        .day_count(DayCount::Act360)
        .knots([(0.0, 1.0), (1.0, 0.95), (2.0, 0.9)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let forward = ForwardCurve::builder("FORWARD")
        .base_date(base())
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.96), (2.0, 0.91)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("forward curve");
    let hazard = HazardCurve::builder("HAZARD")
        .base_date(base())
        .day_count(DayCount::Act360)
        .recovery_rate(0.4)
        .knots([(1.0, 0.01), (2.0, 0.02)])
        .build()
        .expect("hazard curve");
    let inflation = InflationCurve::builder("INFLATION")
        .series(super::test_helpers::sample_cpi_series())
        .base_date(base())
        .day_count(DayCount::Act365F)
        .knots([(0.0, 300.0), (1.0, 306.0), (2.0, 312.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()
        .expect("inflation curve");
    let price = PriceCurve::builder("PRICE")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(base())
        .knots([(0.0, 100.0), (1.0, 110.0), (2.0, 120.0)])
        .build()
        .expect("price curve");

    let back_date = base() - time::Duration::days(30);
    assert!(discount.condition(back_date).is_err());
    assert!(forward.condition(back_date).is_err());
    assert!(hazard.condition(back_date).is_err());

    let context = MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(forward)
        .expect("insert market curve")
        .insert(hazard)
        .expect("insert market curve")
        .insert(inflation)
        .expect("insert market curve")
        .insert(price)
        .expect("insert market curve");
    assert!(context.condition(back_date).is_err());
}

#[test]
fn cpi_validation_survives_serialization() {
    let builder = |origin_cpi| {
        InflationCurve::builder("CPI")
            .series(super::test_helpers::sample_cpi_series())
            .base_date(base())
            .day_count(DayCount::Act365F)
            .knots([(0.0, origin_cpi), (1.0, 306.0)])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
    };
    for invalid in [f64::NAN, f64::INFINITY, 0.0, -300.0] {
        assert!(builder(invalid).build().is_err());
    }
    let curve = builder(300.0).build().unwrap();
    for invalid in [0.0, -300.0] {
        let mut state = serde_json::to_value(&curve).unwrap();
        state["knot_points"][0][1] = serde_json::json!(invalid);
        assert!(serde_json::from_value::<InflationCurve>(state).is_err());
    }
    let mut missing_series = serde_json::to_value(&curve).unwrap();
    missing_series.as_object_mut().unwrap().remove("series");
    assert!(serde_json::from_value::<InflationCurve>(missing_series).is_err());
    let mut nonzero_origin = serde_json::to_value(&curve).unwrap();
    nonzero_origin["knot_points"][0][0] = serde_json::json!(0.1);
    assert!(serde_json::from_value::<InflationCurve>(nonzero_origin).is_err());
    assert!((curve.inflation_rate(0.0, 1.0).unwrap() - 0.02).abs() < 1e-12);
}

#[test]
fn volatility_mutations_reject_invalid_values_without_changing_the_source() {
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
    };
    let mut surface = VolSurface::builder("VOL")
        .expiries(&[1.0, 2.0])
        .secondary_values(&[90.0, 100.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.2, 0.3])
        .row(&[0.25, 0.35])
        .build()
        .unwrap();
    let original = surface.vols().to_vec();
    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(
            surface
                .apply_bucket_bump(None, None, BumpSpec::multiplier(invalid))
                .is_err()
        );
        assert!(
            surface
                .bump_point_absolute_in_place(1.0, 90.0, invalid)
                .is_err()
        );
        assert!(
            surface
                .bump_point_absolute_in_place(invalid, 90.0, 0.01)
                .is_err()
        );
        assert!(
            surface
                .bump_point_absolute_in_place(1.0, invalid, 0.01)
                .is_err()
        );
    }
    assert!(
        surface
            .apply_bucket_bump(None, None, BumpSpec::multiplier(-1.0))
            .is_err()
    );
    assert_eq!(
        surface
            .apply_bucket_bump(None, None, BumpSpec::multiplier(1.0))
            .unwrap()
            .vols(),
        original
    );
    assert!(
        surface
            .apply_bucket_bump(None, None, BumpSpec::multiplier(0.0))
            .unwrap()
            .vols()
            .iter()
            .all(|v| *v == 0.0)
    );
    assert_eq!(surface.vols(), original);
    let enormous = surface
        .apply_bucket_bump(None, None, BumpSpec::multiplier(f64::MAX))
        .unwrap();
    assert!(
        enormous
            .apply_bucket_bump(None, None, BumpSpec::multiplier(10.0))
            .is_err()
    );
}
