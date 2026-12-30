//! Price and volatility-index curve construction, interpolation, shocks and wire format.

use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::bumps::{BumpMode, BumpSpec, BumpType, BumpUnits, Bumpable};
use finstack_quant_core::market_data::term_structures::{
    PriceCurve, PriceCurveConventions, PriceCurveKind,
};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};

#[test]
fn negative_vol_index_extension_is_rejected_for_numeric_and_dated_queries() {
    let base = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();
    let expiry = Date::from_calendar_date(2026, time::Month::January, 1).unwrap();
    for policy in [ExtrapolationPolicy::Extend, ExtrapolationPolicy::Error] {
        let curve = PriceCurve::builder("VIX")
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::Linear)
            .kind(PriceCurveKind::VolIndex)
            .base_date(base)
            .knots([(0.0, 30.0), (0.25, 20.0)])
            .extrapolation(policy)
            .build()
            .unwrap();
        assert_eq!(curve.price(0.0).unwrap(), 30.0);
        assert_eq!(curve.price(0.25).unwrap(), 20.0);
        assert!(curve.price(1.0).is_err());
        assert!(curve.price_on_date(expiry).is_err());
    }
}

#[test]
fn percentage_bucket_shocks_scale_local_signed_levels() {
    for spot in [100.0, 0.0, -50.0] {
        let curve = PriceCurve::builder("LOCAL-PERCENT")
            .kind(PriceCurveKind::Price)
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::Linear)
            .extrapolation(ExtrapolationPolicy::Flat)
            .base_date(Date::from_calendar_date(2025, time::Month::January, 1).expect("date"))
            .knots([
                (0.0, spot),
                (0.5, 80.0),
                (1.0, 200.0),
                (1.5, -100.0),
                (2.0, 300.0),
            ])
            .build()
            .expect("price curve");
        let bumped = curve
            .apply_bump(BumpSpec {
                mode: BumpMode::Multiplicative,
                units: BumpUnits::Percent,
                value: 10.0,
                bump_type: BumpType::TriangularKeyRate {
                    prev_bucket: Some(0.0),
                    target_bucket: 1.0,
                    next_bucket: Some(2.0),
                },
            })
            .expect("percentage bucket shock");
        for (time, expected) in [
            (0.0, spot),
            (0.5, 84.0),
            (1.0, 220.0),
            (1.5, -105.0),
            (2.0, 300.0),
        ] {
            assert!((bumped.price(time).unwrap() - expected).abs() < 1e-12);
        }
    }
}

fn sample_wti_curve() -> PriceCurve {
    PriceCurve::builder("WTI-FORWARD")
        .kind(PriceCurveKind::Price)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .base_date(
            Date::from_calendar_date(2025, time::Month::January, 1).expect("Valid test date"),
        )
        .knots([(0.0, 75.0), (0.25, 76.5), (0.5, 77.2), (1.0, 78.0)])
        .build()
        .expect("PriceCurve builder should succeed with valid test data")
}

#[test]
fn interpolates_forward_price() {
    let curve = sample_wti_curve();
    assert!((curve.price(0.0).unwrap() - 75.0).abs() < 1e-10);
    // At 0.25Y, should be 76.5
    assert!((curve.price(0.25).unwrap() - 76.5).abs() < 1e-10);
    // At 0.125Y (midpoint of first segment), should be ~75.75
    let mid = curve.price(0.125).unwrap();
    assert!((mid - 75.75).abs() < 0.01, "Expected ~75.75, got {}", mid);
}

#[test]
fn future_only_sources_preserve_the_grid_and_apply_declared_tails() {
    for first in [1e-16, 1.0] {
        let base = time::macros::date!(2025 - 01 - 01);
        let curve = PriceCurve::builder("WTI")
            .kind(PriceCurveKind::Price)
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::Linear)
            .base_date(base)
            .knots([(first, 80.0), (2.0, 100.0)])
            .extrapolation(ExtrapolationPolicy::Error)
            .build()
            .unwrap();
        assert_eq!(curve.knots(), &[first, 2.0]);
        assert!(curve.price(0.0).is_err());
        assert!(curve.price_on_date(base).is_err());
        assert_eq!(curve.price(first).unwrap(), 80.0);
        let restored: PriceCurve =
            serde_json::from_value(serde_json::to_value(&curve).unwrap()).unwrap();
        assert_eq!(restored.knots(), curve.knots());
    }
}

#[test]
fn generic_construction_requires_explicit_source_conventions() {
    let builder = || {
        PriceCurve::builder("P")
            .base_date(time::macros::date!(2025 - 01 - 01))
            .knots([(0.0, 1.0), (1.0, 2.0)])
    };
    assert!(builder().build().is_err());
    assert!(
        builder()
            .kind(PriceCurveKind::Price)
            .interp(InterpStyle::Linear)
            .extrapolation(ExtrapolationPolicy::Flat)
            .build()
            .is_err()
    );
    assert!(
        builder()
            .kind(PriceCurveKind::Price)
            .day_count(DayCount::Act365F)
            .extrapolation(ExtrapolationPolicy::Flat)
            .build()
            .is_err()
    );
    assert!(
        builder()
            .kind(PriceCurveKind::Price)
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::Linear)
            .build()
            .is_err()
    );
}

#[test]
fn complete_clock_and_native_interpolation_are_required() {
    let builder = || {
        PriceCurve::builder("WTI")
            .kind(PriceCurveKind::Price)
            .day_count(DayCount::Act365F)
            .interp(InterpStyle::Linear)
            .extrapolation(ExtrapolationPolicy::Flat)
            .base_date(time::macros::date!(2025 - 01 - 01))
            .knots([(0.5, 1.0), (1.0, 2.0)])
    };
    for day_count in [
        DayCount::Bus252,
        DayCount::ActActIsma,
        DayCount::Act365L,
        DayCount::ThirtyE360Isda,
    ] {
        assert!(builder().day_count(day_count).build().is_err());
    }
    for style in [
        InterpStyle::MonotoneConvex,
        InterpStyle::PiecewiseQuadraticForward,
    ] {
        assert!(builder().interp(style).build().is_err());
    }
    let curve = builder()
        .day_count(DayCount::Bus252)
        .calendar_id("weekends_only")
        .build()
        .unwrap();
    assert_eq!(curve.price_on_date(curve.base_date()).unwrap(), 1.0);
    assert_eq!(curve.calendar_id(), Some("weekends_only"));
}

#[test]
fn parallel_bump() {
    let curve = sample_wti_curve();
    let bumped = curve
        .apply_bump(BumpSpec {
            mode: BumpMode::Additive,
            units: BumpUnits::Fraction,
            value: 2.0,
            bump_type: BumpType::Parallel,
        })
        .expect("Bump should succeed");
    assert!((bumped.price(0.0).unwrap() - 77.0).abs() < 1e-10);
    assert!((bumped.price(0.25).unwrap() - 78.5).abs() < 1e-10);
}

#[test]
fn percentage_bump() {
    let curve = sample_wti_curve();
    let bumped = curve.bump_parallel_pct(10.0).expect("Bump should succeed");
    // 75.0 * 1.10 = 82.5
    assert!((bumped.price(0.0).unwrap() - 82.5).abs() < 1e-10);
}

#[test]
fn permits_finite_signed_futures_prices() {
    let base = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();
    let curve = PriceCurve::builder("POWER")
        .kind(PriceCurveKind::Price)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .base_date(base)
        .knots([(0.0, -10.0), (1.0, -20.0)])
        .build()
        .expect("finite signed prices are valid market data");
    assert!((curve.price(0.5).unwrap() + 15.0).abs() < 1e-12);
}

#[test]
fn triangular_bumps_preserve_signed_prices() {
    let base = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();
    let curve = PriceCurve::builder("POWER")
        .kind(PriceCurveKind::Price)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .base_date(base)
        .knots([(0.25, -5.0), (0.5, -3.0), (1.0, 5.0)])
        .build()
        .unwrap();
    for bump in [0.0, -2.0, 6.0] {
        let bumped = curve
            .apply_bump(BumpSpec {
                mode: BumpMode::Additive,
                units: BumpUnits::Fraction,
                value: bump,
                bump_type: BumpType::TriangularKeyRate {
                    prev_bucket: None,
                    target_bucket: 0.25,
                    next_bucket: Some(0.5),
                },
            })
            .unwrap();
        assert_eq!(bumped.price(0.25).unwrap(), -5.0 + bump);
        assert_eq!(bumped.price(0.5).unwrap(), -3.0);
        assert_eq!(bumped.price(1.0).unwrap(), 5.0);
        assert_eq!(bumped.kind(), PriceCurveKind::Price);
    }
}

#[test]
fn triangular_bumps_include_the_origin_when_the_wing_has_support() {
    for (curve, origin, peak, boundary) in [
        (sample_wti_curve(), 77., 78.5, 77.2),
        (sample_vix_curve(), 20.5, 22., 21.5),
    ] {
        let bumped = curve
            .apply_bump(BumpSpec {
                mode: BumpMode::Additive,
                units: BumpUnits::Fraction,
                value: 2.0,
                bump_type: BumpType::TriangularKeyRate {
                    prev_bucket: None,
                    target_bucket: 0.25,
                    next_bucket: Some(0.5),
                },
            })
            .unwrap();
        assert_eq!(bumped.price(0.0).unwrap(), origin);
        assert_eq!(bumped.price(0.25).unwrap(), peak);
        assert_eq!(bumped.price(0.5).unwrap(), boundary);
    }
}

#[test]
fn triangular_bumps_reject_negative_vol_index_levels() {
    let curve = sample_vix_curve();
    let error = curve
        .apply_bump(BumpSpec {
            mode: BumpMode::Additive,
            units: BumpUnits::Fraction,
            value: -21.0,
            bump_type: BumpType::TriangularKeyRate {
                prev_bucket: None,
                target_bucket: 0.25,
                next_bucket: Some(0.5),
            },
        })
        .expect_err("negative volatility index level must fail");
    assert!(error.to_string().contains("non-negative"), "{error}");
}

#[test]
fn triangular_bumps_reject_malformed_bucket_grids() {
    let curve = sample_wti_curve();
    for (previous, target, next) in [
        (None, f64::NAN, None),
        (Some(f64::NEG_INFINITY), 1.0, None),
        (None, 1.0, Some(f64::INFINITY)),
        (Some(2.0), 1.0, Some(3.0)),
        (Some(0.0), 1.0, Some(1.0)),
    ] {
        assert!(
            curve
                .apply_bump(BumpSpec {
                    mode: BumpMode::Additive,
                    units: BumpUnits::Fraction,
                    value: 10.0,
                    bump_type: BumpType::TriangularKeyRate {
                        prev_bucket: previous,
                        target_bucket: target,
                        next_bucket: next
                    }
                })
                .is_err()
        );
    }
    assert!(
        curve
            .apply_bump(BumpSpec {
                mode: BumpMode::Additive,
                units: BumpUnits::Fraction,
                value: f64::NAN,
                bump_type: BumpType::TriangularKeyRate {
                    prev_bucket: None,
                    target_bucket: 1.0,
                    next_bucket: None
                }
            })
            .is_err()
    );
}

#[test]
fn requires_at_least_two_points() {
    let result = PriceCurve::builder("WTI")
        .base_date(sample_wti_curve().base_date())
        .kind(PriceCurveKind::Price)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .knots([(0.0, 75.0)])
        .build();
    assert!(result.is_err());
}

#[test]
fn serde_round_trip() {
    let curve = sample_wti_curve();
    let json = serde_json::to_string(&curve).expect("Serialize should succeed");
    let recovered: PriceCurve = serde_json::from_str(&json).expect("Deserialize should succeed");
    assert_eq!(curve.id(), recovered.id());
    assert!((curve.price(0.0).unwrap() - recovered.price(0.0).unwrap()).abs() < 1e-10);
    assert!((curve.price(0.5).unwrap() - recovered.price(0.5).unwrap()).abs() < 1e-10);
}

fn sample_vix_curve() -> PriceCurve {
    PriceCurve::builder("VIX")
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .kind(PriceCurveKind::VolIndex)
        .base_date(
            Date::from_calendar_date(2025, time::Month::January, 1).expect("Valid test date"),
        )
        .knots([(0.0, 18.5), (0.25, 20.0), (0.5, 21.5), (1.0, 22.0)])
        .build()
        .expect("vol-index PriceCurve builder should succeed with valid test data")
}

#[test]
fn vol_index_rejects_negative_levels() {
    let base = Date::from_calendar_date(2025, time::Month::January, 1).unwrap();
    let result = PriceCurve::builder("VIX")
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .kind(PriceCurveKind::VolIndex)
        .base_date(base)
        .knots([(0.0, 18.5), (0.5, -5.0)])
        .build();
    assert!(result.is_err());
}

#[test]
fn kind_is_explicit_in_wire_state() {
    for curve in [sample_wti_curve(), sample_vix_curve()] {
        let mut wire = serde_json::to_value(&curve).unwrap();
        assert_eq!(wire["level_kind"], curve.kind().as_str());
        assert_eq!(
            serde_json::from_value::<PriceCurve>(wire.clone())
                .unwrap()
                .kind(),
            curve.kind()
        );
        wire.as_object_mut().unwrap().remove("level_kind");
        assert!(serde_json::from_value::<PriceCurve>(wire).is_err());
    }
}

#[test]
fn kind_labels_round_trip_and_reject_unknown_names() {
    for kind in [PriceCurveKind::Price, PriceCurveKind::VolIndex] {
        assert_eq!(kind.to_string().parse::<PriceCurveKind>().ok(), Some(kind));
    }
    assert_eq!(PriceCurveKind::VolIndex.as_str(), "vol_index");
    assert!("Price".parse::<PriceCurveKind>().is_err());
}

#[test]
fn vol_index_bumps_preserve_kind() {
    let curve = sample_vix_curve();
    let bumped = curve
        .apply_bump(BumpSpec {
            mode: BumpMode::Additive,
            units: BumpUnits::Fraction,
            value: 2.0,
            bump_type: BumpType::Parallel,
        })
        .expect("Bump should succeed");
    assert_eq!(bumped.kind(), PriceCurveKind::VolIndex);
    assert!((bumped.price(0.0).unwrap() - 20.5).abs() < 1e-10);
    assert!((bumped.price(0.25).unwrap() - 22.0).abs() < 1e-10);
    let scaled = curve
        .apply_bump(BumpSpec {
            mode: BumpMode::Multiplicative,
            units: BumpUnits::Percent,
            value: 10.0,
            bump_type: BumpType::Parallel,
        })
        .expect("Bump should succeed");
    assert_eq!(scaled.kind(), PriceCurveKind::VolIndex);
    assert!((scaled.price(0.0).unwrap() - 20.35).abs() < 1e-10);
}

#[test]
fn price_on_date() {
    let base = Date::from_calendar_date(2025, time::Month::January, 1).expect("Valid date");
    let curve = PriceCurve::builder("WTI")
        .kind(PriceCurveKind::Price)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .base_date(base)
        .knots([(0.0, 75.0), (1.0, 78.0)])
        .build()
        .expect("Should build");

    assert_eq!(curve.price_on_date(base).unwrap(), 75.0);

    // 6 months forward
    let six_months = Date::from_calendar_date(2025, time::Month::July, 1).expect("Valid date");
    let fwd_price = curve.price_on_date(six_months).expect("Should succeed");
    assert!(fwd_price > 75.0 && fwd_price < 78.0);
}

#[test]
fn pre_base_pillars_and_queries_are_rejected() {
    let curve = sample_wti_curve();
    assert!(curve.price(-0.25).is_err());
    assert!(
        curve
            .price_on_date(curve.base_date().previous_day().unwrap())
            .is_err()
    );
    assert!(
        curve
            .rebuild_with_knots([(-0.25, 1.0), (0.0, 2.0)])
            .is_err()
    );
}

#[test]
fn identity_bumps_preserve_source_levels_bit_for_bit() {
    let curve = sample_wti_curve()
        .rebuild_with_knots([(0.0, -0.0), (1.0, 1.0)])
        .unwrap();
    for (mode, units, value) in [
        (BumpMode::Additive, BumpUnits::Fraction, 0.0),
        (BumpMode::Multiplicative, BumpUnits::Percent, 0.0),
        (BumpMode::Multiplicative, BumpUnits::Factor, 1.0),
    ] {
        let bumped = curve
            .apply_bump(BumpSpec {
                mode,
                units,
                value,
                bump_type: BumpType::Parallel,
            })
            .unwrap();
        assert_eq!(bumped.prices()[0].to_bits(), (-0.0_f64).to_bits());
        assert_eq!(bumped.prices()[1], 1.0);
    }
}

#[test]
fn factor_shocks_preserve_tiny_factors_and_signed_price_stresses() {
    let curve = sample_wti_curve()
        .rebuild_with_knots([(0.0, 1e300), (1.0, -1e300)])
        .unwrap();
    let mut spec = BumpSpec {
        mode: BumpMode::Multiplicative,
        units: BumpUnits::Factor,
        value: 1e-300,
        bump_type: BumpType::Parallel,
    };
    let tiny = curve.apply_bump(spec).unwrap();
    assert_eq!(tiny.prices(), &[1.0, -1.0]);
    assert_eq!(tiny.id(), curve.id());
    spec.value = -1.0;
    assert_eq!(curve.apply_bump(spec).unwrap().prices(), &[-1e300, 1e300]);
    spec.bump_type = BumpType::TriangularKeyRate {
        prev_bucket: Some(2.0),
        target_bucket: 3.0,
        next_bucket: Some(4.0),
    };
    assert!(curve.apply_bump(spec).is_err());
    spec.bump_type = BumpType::TriangularKeyRate {
        prev_bucket: Some(0.0),
        target_bucket: 0.5,
        next_bucket: Some(1.5),
    };
    assert_eq!(curve.apply_bump(spec).unwrap().price(1.0).unwrap(), 0.0);
    spec.mode = BumpMode::Additive;
    spec.units = BumpUnits::Percent;
    assert!(curve.apply_bump(spec).is_err());
}

#[test]
fn dated_price_curve_uses_calendar_clock() {
    use time::macros::date;
    let mut conventions = PriceCurveConventions {
        kind: PriceCurveKind::Price,
        day_count: DayCount::Bus252,
        interp: InterpStyle::Linear,
        extrapolation: ExtrapolationPolicy::Flat,
        calendar_id: None,
    };
    let base = date!(2025 - 01 - 02);
    let points = [(base, -1.), (date!(2025 - 02 - 03), 2.)];
    assert!(PriceCurve::from_dates("WTI", base, &points, conventions.clone()).is_err());
    conventions.calendar_id = Some("nyse".into());
    let curve = PriceCurve::from_dates("WTI", base, &points, conventions.clone()).unwrap();
    // Twenty NYSE days. January 9 and January 20 were exchange holidays.
    assert_eq!(
        finstack_quant_core::dates::calendar_by_id_strict("nyse")
            .unwrap()
            .count_business_days(base, date!(2025 - 02 - 03))
            .unwrap(),
        20
    );
    assert_eq!(curve.knots(), &[0., 0.07936507936507936]);
    assert!(
        PriceCurve::from_dates(
            "WTI",
            base,
            &[(date!(2025 - 01 - 04), 1.), (date!(2025 - 01 - 05), 2.)],
            conventions
        )
        .is_err()
    );
}

/// A flat curve returns its one level at every time and date, before, between and
/// after its two knots, and a volatility-index curve refuses a negative level.
#[test]
fn flat_curve_holds_one_level_everywhere() {
    let base = Date::from_calendar_date(2025, time::Month::January, 15).unwrap();
    let curve = PriceCurve::flat(
        "WTI-FORWARD",
        base,
        75.0,
        PriceCurveKind::Price,
        DayCount::Act365F,
    )
    .unwrap();
    assert_eq!(curve.kind(), PriceCurveKind::Price);
    assert_eq!(curve.base_date(), base);
    for t in [0.0, 0.5, 1.0, 30.0] {
        assert_eq!(curve.price(t).unwrap(), 75.0);
    }
    let later = Date::from_calendar_date(2030, time::Month::June, 30).unwrap();
    assert_eq!(curve.price_on_date(later).unwrap(), 75.0);
    assert!(
        PriceCurve::flat(
            "VIX",
            base,
            -1.0,
            PriceCurveKind::VolIndex,
            DayCount::Act365F
        )
        .is_err()
    );
    assert!(
        PriceCurve::flat(
            "WTI",
            base,
            f64::NAN,
            PriceCurveKind::Price,
            DayCount::Act365F
        )
        .is_err()
    );
}

/// Cost of carry on a flat 4% continuous discount curve: a flat forward curve
/// earns no carry, so its net convenience yield is the rate, 0.04; a forward
/// falling from 75 to 72 over one year adds ln(75/72) = 0.0408219945, for
/// 0.0808219945. Curves on different clocks or a non-positive time are refused.
#[test]
fn net_convenience_yield_is_the_rate_less_the_forward_drift() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    let base = Date::from_calendar_date(2025, time::Month::January, 15).unwrap();
    let ois = DiscountCurve::flat("USD-OIS", base, 0.04, DayCount::Act365F).unwrap();
    let flat = PriceCurve::flat("F", base, 75.0, PriceCurveKind::Price, DayCount::Act365F).unwrap();
    assert!((flat.net_convenience_yield(&ois, 2.0).unwrap() - 0.04).abs() < 1e-15);
    let backwardated = PriceCurve::builder("WTI")
        .kind(PriceCurveKind::Price)
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 75.0), (1.0, 72.0)])
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .build()
        .unwrap();
    let y = backwardated.net_convenience_yield(&ois, 1.0).unwrap();
    assert!((y - 0.080_821_994_520_255_1).abs() < 1e-12, "{y}");
    assert!(backwardated.net_convenience_yield(&ois, 0.0).is_err());
    let act360 = DiscountCurve::flat("USD-OIS", base, 0.04, DayCount::Act360).unwrap();
    assert!(backwardated.net_convenience_yield(&act360, 1.0).is_err());
}

#[test]
fn log_linear_shocks_rebuild_parameter_levels_before_interpolation() {
    // CORE-MARKET-08. The independent geometric means of the new level
    // pairs (2,5) and (1,8) are sqrt(10) and sqrt(8), respectively.
    let curve = PriceCurve::builder("QUOTED")
        .kind(PriceCurveKind::Price)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .base_date(Date::from_calendar_date(2025, time::Month::January, 1).unwrap())
        .knots([(0.0, 1.0), (1.0, 4.0)])
        .build()
        .unwrap();
    let shifted = curve
        .apply_bump(BumpSpec {
            mode: BumpMode::Additive,
            units: BumpUnits::Fraction,
            value: 1.0,
            bump_type: BumpType::Parallel,
        })
        .unwrap();
    let scaled = curve
        .apply_bump(BumpSpec {
            mode: BumpMode::Multiplicative,
            units: BumpUnits::Percent,
            value: 100.0,
            bump_type: BumpType::TriangularKeyRate {
                prev_bucket: Some(0.0),
                target_bucket: 1.0,
                next_bucket: Some(2.0),
            },
        })
        .unwrap();
    assert!((curve.price(0.5).unwrap() - 2.0).abs() < 1e-15);
    assert!((shifted.price(0.5).unwrap() - 3.1622776601683795).abs() < 2e-15);
    assert!((scaled.price(0.5).unwrap() - 2.8284271247461903).abs() < 2e-15);
    assert!(curve.bump_parallel_pct(-100.0).is_err());
    assert_eq!(curve.prices(), &[1.0, 4.0]);
}

#[test]
fn sequential_relative_wings_compound_in_native_points() {
    // A 20-point vol index receives two half-weight 10% relative shocks.
    // Sequential application gives 22.05, compared with 22 in parallel.
    let curve = PriceCurve::builder("VOL-POINTS")
        .kind(PriceCurveKind::VolIndex)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .base_date(Date::from_calendar_date(2025, time::Month::January, 1).unwrap())
        .knots([(0.0, 20.0), (0.5, 20.0), (1.0, 20.0)])
        .build()
        .unwrap();
    let first = curve
        .apply_bump(BumpSpec {
            mode: BumpMode::Multiplicative,
            units: BumpUnits::Percent,
            value: 10.0,
            bump_type: BumpType::TriangularKeyRate {
                prev_bucket: None,
                target_bucket: 0.0,
                next_bucket: Some(1.0),
            },
        })
        .unwrap();
    let second = first
        .apply_bump(BumpSpec {
            mode: BumpMode::Multiplicative,
            units: BumpUnits::Percent,
            value: 10.0,
            bump_type: BumpType::TriangularKeyRate {
                prev_bucket: Some(0.0),
                target_bucket: 1.0,
                next_bucket: None,
            },
        })
        .unwrap();
    assert!((second.price(0.5).unwrap() - 22.05).abs() < 1e-14);
    assert_eq!(
        curve.bump_parallel_pct(10.0).unwrap().price(0.5).unwrap(),
        22.0
    );
    assert_eq!(second.kind(), PriceCurveKind::VolIndex);
}
