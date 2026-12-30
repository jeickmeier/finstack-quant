use super::*;
use crate::dates::calendar_by_id_strict;
use crate::dates::{Date, DayCount};
use crate::math::Compounding;
use crate::math::interp::{ExtrapolationPolicy, InterpStyle};
use crate::table::TableColumnData;

// Independently rounded continuous discount factors at 0, 3m, 1y, 5y and 30y.
// The 1e-12 allowance includes extrapolation from the one-year pillar.
const POSITIVE: [(f64, f64); 5] = [
    (0., 1.0),
    (0.25, 0.9900498337491681),
    (1., 0.9607894391523232),
    (5., 0.8187307530779818),
    (30., 0.3011942119122021),
];

#[test]
fn flat_curve_uses_continuous_rate_at_all_maturities() {
    let base = Date::from_calendar_date(2025, time::Month::January, 2).expect("valid base date");
    for (rate, expected) in [
        (0.04, POSITIVE),
        (
            0.,
            [(0., 1.0), (0.25, 1.0), (1., 1.0), (5., 1.0), (30., 1.0)],
        ),
        (
            -0.01,
            [
                (0., 1.0),
                (0.25, 1.0025031276057952),
                (1., 1.010050167084168),
                (5., 1.0512710963760241),
                (30., 1.3498588075760032),
            ],
        ),
    ] {
        let curve = DiscountCurve::flat("USD-OIS", base, rate, DayCount::Act365F).expect("flat");
        for (t, df) in expected {
            assert!((curve.df(t).expect("df") - df).abs() < 1e-12);
        }
        assert!((curve.forward(2., 9.).expect("flat forward") - rate).abs() < 1e-12);
    }
}

#[test]
fn rate_table_reports_factors_zeros_and_forwards() {
    let base = Date::from_calendar_date(2025, time::Month::January, 2).expect("valid base date");
    // Continuous zeros of 4% at 1y and 5% at 5y imply a 5.25% forward between them.
    let curve = DiscountCurve::from_zero_rates(
        "USD-OIS",
        base,
        &[(1.0, 0.04), (5.0, 0.05)],
        Compounding::Continuous,
        DayCount::Act365F,
        InterpStyle::LogLinear,
        ExtrapolationPolicy::Extend,
    )
    .expect("curve");
    let table = curve
        .rate_table(&[1.0, 5.0], Compounding::Continuous)
        .expect("rate table");
    for (name, expected) in [
        ("t", [1.0, 5.0]),
        ("df", [0.9607894391523232, 0.7788007830714049]),
        ("zero_rate", [0.04, 0.05]),
        ("forward_rate", [0.04, 0.0525]),
    ] {
        let Some(TableColumnData::Float64(values)) = table
            .get_columns()
            .iter()
            .find(|c| c.name == name)
            .map(|c| &c.data)
        else {
            panic!("missing column {name}");
        };
        assert_eq!(values.len(), 2);
        for (value, reference) in values.iter().zip(expected) {
            assert!((value - reference).abs() < 1e-12, "{name}");
        }
    }
    for invalid in [&[0.0, 1.0][..], &[2.0, 1.0], &[1.0, 1.0], &[f64::NAN]] {
        curve
            .rate_table(invalid, Compounding::Continuous)
            .expect_err("maturities must be positive and increasing");
    }
}

#[test]
fn flat_curve_matches_manually_built_continuous_curve() {
    let base = Date::from_calendar_date(2025, time::Month::January, 2).expect("valid base date");
    let flat = DiscountCurve::flat("USD-OIS", base, 0.04, DayCount::Act365F).expect("flat");
    let manual = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.9607894391523232)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("explicit pillar");
    for (t, df) in POSITIVE {
        assert!((flat.df(t).expect("df") - df).abs() < 1e-12);
        assert!((manual.df(t).expect("df") - df).abs() < 1e-12);
    }
}

#[test]
fn optional_rate_calibration_round_trips_as_none() {
    let canonical = serde_json::json!({
        "id": "USD-OIS",
        "base": "2025-01-02",
        "day_count": "act_365f",
        "knot_points": [[0.0, 1.0], [5.0, 0.8]],
        "interp_style": "linear",
        "extrapolation": "extend",
        "rate_calibration": null,
        "fx_policy": null
    });

    let curve: DiscountCurve =
        serde_json::from_value(canonical).expect("canonical serialized curve");
    let serialized = serde_json::to_value(curve).expect("serialize curve");
    let restored: DiscountCurve =
        serde_json::from_value(serialized.clone()).expect("round-trip curve");

    assert!(serialized["rate_calibration"].is_null());
    assert!(restored.rate_calibration().is_none());
    assert!(serialized.get("calendar_id").is_none());
}

#[test]
fn bus252_curve_calendar_round_trips_and_survives_roll_and_bump() {
    use crate::dates::DayCountContext;
    use crate::market_data::bumps::{BumpSpec, Bumpable};
    use crate::market_data::traits::Discounting;

    let base = Date::from_calendar_date(2025, time::Month::January, 6).expect("base");
    let pay = Date::from_calendar_date(2025, time::Month::February, 3).expect("pay");
    let curve = DiscountCurve::builder("BRL-CDI")
        .base_date(base)
        .day_count(DayCount::Bus252)
        .calendar_id("brbd")
        .knots([(0.0, 1.0), (1.0, 0.9)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("Bus/252 curve with calendar");

    let brbd = calendar_by_id_strict("brbd").expect("brbd");
    let business_days = brbd
        .count_business_days(base, pay)
        .expect("calendar lookup");
    let t = DayCount::Bus252
        .year_fraction(
            base,
            pay,
            DayCountContext {
                calendar: Some(brbd),
                ..DayCountContext::default()
            },
        )
        .expect("bus/252 time");
    // Four complete business weeks from January 6 to February 3, 2025.
    assert_eq!(business_days, 20);
    assert_eq!(t, 0.07936507936507936);
    let df = curve
        .df_between_dates(base, pay)
        .expect("curve-owned calendar");
    // Log-linear interpolation at 20 Brazilian business days.
    assert!((df - 0.9916729181365639).abs() < 1e-15);
    assert!((curve.df(t).expect("df") - 0.9916729181365639).abs() < 1e-15);

    let json = serde_json::to_value(&curve).expect("serialize");
    assert_eq!(json["calendar_id"], "brbd");
    let restored: DiscountCurve = serde_json::from_value(json).expect("deserialize");
    assert_eq!(restored.calendar_id(), Some("brbd"));
    assert_eq!(restored.df_between_dates(base, pay).expect("restored"), df);

    let rolled = curve
        .condition(
            Date::from_calendar_date(2025, time::Month::January, 13).expect("reference date"),
        )
        .expect("condition");
    assert_eq!(rolled.calendar_id(), Some("brbd"));
    let bumped = curve
        .apply_bump(BumpSpec::parallel_bp(1.0))
        .expect("bump keeps calendar");
    assert_eq!(bumped.calendar_id(), Some("brbd"));
    assert!(Discounting::day_count_context(&bumped).calendar.is_some());
}

#[test]
fn rate_change_table_reports_moved_less_base_in_bp() {
    let base = Date::from_calendar_date(2025, time::Month::January, 2).expect("valid base date");
    let curve = |zeros: &[(f64, f64)]| {
        DiscountCurve::from_zero_rates(
            "USD-OIS",
            base,
            zeros,
            Compounding::Continuous,
            DayCount::Act365F,
            InterpStyle::LogLinear,
            ExtrapolationPolicy::Extend,
        )
        .expect("curve")
    };
    // Base: 4% at 1y, 5% at 5y (5.25% forward). Moved: 4% at 1y, 5.2% at 5y,
    // so the 1y-5y forward is (5 * 0.052 - 0.04) / 4 = 5.5%: +20 bp zero and
    // +25 bp forward at 5y, nothing at 1y.
    let table = curve(&[(1.0, 0.04), (5.0, 0.05)])
        .rate_change_table(
            &curve(&[(1.0, 0.04), (5.0, 0.052)]),
            &[1.0, 5.0],
            Compounding::Continuous,
        )
        .expect("change table");
    for (name, expected) in [
        ("t", [1.0, 5.0]),
        ("zero_rate_change_bp", [0.0, 20.0]),
        ("forward_rate_change_bp", [0.0, 25.0]),
    ] {
        let Some(TableColumnData::Float64(values)) = table
            .get_columns()
            .iter()
            .find(|c| c.name == name)
            .map(|c| &c.data)
        else {
            panic!("missing column {name}");
        };
        for (value, reference) in values.iter().zip(expected) {
            assert!((value - reference).abs() < 1e-9, "{name}: {value}");
        }
    }
}
