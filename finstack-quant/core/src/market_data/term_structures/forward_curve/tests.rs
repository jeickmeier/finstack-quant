//! Unit tests for factor-native [`ForwardCurve`] construction, evaluation, bumps, and conditioning.

use super::ForwardCurve;
use crate::dates::{Date, DayCount, Tenor};
use crate::market_data::bumps::{BumpMode, BumpSpec, BumpType, BumpUnits, Bumpable};
use crate::market_data::term_structures::{DiscountCurve, ShortRateQuotes};
use crate::math::Compounding;
use crate::math::interp::{ExtrapolationPolicy, InterpStyle};
use time::Month;

fn d(year: i32, month: Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).expect("valid date")
}

#[test]
fn overlapping_short_rate_quotes_round_trip_and_clear_on_curve_changes() -> crate::Result<()> {
    let base = d(2026, Month::January, 5);
    let plain = ForwardCurve::flat("TERM", base, 0.03, DayCount::Act365F)?;
    let mut state = serde_json::to_value(&plain).expect("serialize curve");
    assert!(state.get("short_rate_quotes").is_none());
    let input = serde_json::json!({
        "currency": "EUR",
        "discount_curve_id": "DISCOUNT",
        "periods": [
            {"start": "2026-01-07", "end": "2026-04-07", "rate": 0.03},
            {"start": "2026-02-09", "end": "2026-05-11", "rate": 0.031}
        ]
    });
    let quotes: ShortRateQuotes = serde_json::from_value(input.clone()).expect("dated quotes");
    let curve = plain
        .to_builder_with_id("TERM")
        .short_rate_quotes(quotes)
        .build()?;
    state["short_rate_quotes"] = input;
    assert_eq!(
        serde_json::to_value(&curve).expect("serialize curve"),
        state
    );
    let restored: ForwardCurve = serde_json::from_value(state.clone()).expect("restore curve");
    assert_eq!(restored.short_rate_quotes(), curve.short_rate_quotes());
    assert!(
        restored
            .apply_bump(BumpSpec::parallel_bp(1.0))?
            .short_rate_quotes()
            .is_none()
    );
    assert!(
        restored
            .condition(d(2026, Month::April, 7))?
            .short_rate_quotes()
            .is_none()
    );
    assert!(
        restored
            .rebuild_with_knots([(1.0, 0.96)])?
            .short_rate_quotes()
            .is_none()
    );

    state["short_rate_quotes"]["periods"][1]["end"] = "2026-04-07".into();
    assert!(serde_json::from_value::<ForwardCurve>(state).is_err());
    Ok(())
}

#[test]
fn flat_and_zero_rate_and_dated_builders_construct_positive_factors() {
    let base = d(2025, Month::January, 2);
    let flat = ForwardCurve::flat("USD-SOFR-3M", base, 0.04, DayCount::Act360).expect("flat");
    assert_eq!(flat.index_tenor(), None);
    let f1 = flat.df(1.0).expect("df(1)");
    assert!((f1 - 0.9607894391523232).abs() < 1e-12);
    let r = flat.rate_between(0.0, 0.25, 0.25).expect("3m rate");
    // Three-month simple quote equivalent to 4% continuous.
    let expected = 0.04020066833667223;
    assert!((r - expected).abs() < 1e-12);

    let zr = ForwardCurve::from_zero_rates(
        "EUR-EURIBOR-3M",
        base,
        &[(0.5, -0.005), (2.0, 0.01)],
        Compounding::Continuous,
        DayCount::Act360,
        InterpStyle::LogLinear,
        ExtrapolationPolicy::Extend,
    )
    .expect("negative zero rate allowed");
    assert!(zr.df(0.5).expect("neg rate factor > 1") > 1.0);
    assert!(zr.rate_between(0.0, 0.5, 0.5).expect("neg simple rate") < 0.0);

    let dated = ForwardCurve::from_dates(
        "DATED-FWD",
        base,
        &[
            (d(2025, Month::July, 2), 0.98),
            (d(2026, Month::January, 2), 0.96),
        ],
        DayCount::Act365F,
        InterpStyle::Linear,
        ExtrapolationPolicy::Flat,
        None,
    )
    .expect("from_dates");
    assert!((dated.df_on_date(d(2025, Month::July, 2)).expect("df") - 0.98).abs() < 1e-12);
}

#[test]
fn supports_all_five_interp_styles_including_monotone_convex_and_bus252() {
    let base = d(2025, Month::January, 2);
    for style in [
        InterpStyle::Linear,
        InterpStyle::LogLinear,
        InterpStyle::CubicHermite,
        InterpStyle::PiecewiseQuadraticForward,
        InterpStyle::MonotoneConvex,
    ] {
        let curve = ForwardCurve::builder("USD-SOFR-3M")
            .base_date(base)
            .day_count(DayCount::Bus252)
            .calendar_id("usny")
            .index_tenor(Tenor::quarterly())
            .knots([(1.0, 0.96), (2.0, 0.92), (5.0, 0.82)])
            .interp(style)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("all styles including MonotoneConvex supported");
        assert_eq!(curve.calendar_id(), Some("usny"));
        assert_eq!(curve.index_tenor(), Some(Tenor::quarterly()));
        let inst = curve.instantaneous_forward(1.5).expect("inst fwd");
        assert!(inst.is_finite());
    }

    assert!(
        ForwardCurve::builder("NO-CAL")
            .base_date(base)
            .day_count(DayCount::Bus252)
            .knots([(1.0, 0.96), (2.0, 0.92)])
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .is_err()
    );
}

#[test]
fn rate_between_dates_handles_pre_spot_and_thirty360_mar30_to_mar31() {
    let base = d(2025, Month::April, 1);
    let pre_spot = d(2025, Month::March, 28);
    let end = d(2025, Month::June, 28);

    let extend = ForwardCurve::flat("EXT", base, 0.04, DayCount::Act360).expect("flat");
    let pre_factor = extend
        .df_on_date(pre_spot)
        .expect("pre-origin factor admitted");
    // Decimal 4% continuous factor four days before spot, ACT/360.
    assert!((pre_factor - 1.0004445432245102).abs() < 1e-14);
    let pre_rate = extend
        .rate_between_dates(pre_spot, end, 0.25555555555555554)
        .expect("pre-spot reset admitted under Extend tail");
    // Independently converted 92-day simple quote.
    assert!((pre_rate - 0.04020514285386991).abs() < 1e-14);

    let err_tail = ForwardCurve::builder("ERR")
        .base_date(base)
        .day_count(DayCount::Act360)
        .knots([(0.0, 1.0), (1.0, 0.96)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Error)
        .build()
        .expect("err tail");
    assert!(err_tail.df_on_date(pre_spot).is_err());
    assert!(err_tail.rate_between_dates(pre_spot, end, 0.25).is_err());

    // ThirtyE360 clamps day 31 -> 30 unconditionally, so 2025-03-30 and 2025-03-31 map to
    // equal source coordinates and return 0.0 once both endpoint factors admit.
    let c30 = ForwardCurve::builder("C30")
        .base_date(d(2025, Month::January, 1))
        .day_count(DayCount::ThirtyE360)
        .knots([(0.0, 1.0), (1.0, 0.96)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("thirty360 curve");
    let mar30 = d(2025, Month::March, 30);
    let mar31 = d(2025, Month::March, 31);
    assert_eq!(
        c30.rate_between_dates(mar30, mar31, 0.002777777777777778)
            .expect("equal coordinate admits 0.0"),
        0.0
    );
}

#[test]
fn from_discount_curve_bumps_and_conditions_match_discount_curve() {
    let base = d(2025, Month::January, 2);
    let roll = d(2025, Month::July, 2);
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([(0.5, 0.985), (1.0, 0.968), (2.0, 0.935), (5.0, 0.84)])
        .interp(InterpStyle::MonotoneConvex)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("disc")
        .apply_bump(BumpSpec::parallel_bp(15.0))
        .expect("bumped disc")
        .condition(roll)
        .expect("conditioned disc");

    let fwd = ForwardCurve::from_discount_curve("USD-SOFR-3M", &disc, Some(Tenor::quarterly()));
    assert_eq!(fwd.base_date(), disc.base_date());
    assert_eq!(fwd.source_base_date(), disc.source_base_date());
    assert_eq!(fwd.index_tenor(), Some(Tenor::quarterly()));
    assert!(fwd.rate_calibration().is_none());

    // Hagan–West integral and complex-step derivative, prepared offline at
    // 181 ACT/365F days with a 15 bp parallel shift. Allow binary interpolation error.
    for (t, factor, forward) in [
        (-0.25, 1.0081696958323905, 0.03141221294519333),
        (0.0, 1.0, 0.03396681272658769),
        (0.5, 0.9820135400010277, 0.03627606274759919),
        (1.25, 0.9557309755796237, 0.03611945325629038),
        (4.0, 0.8631386092257922, 0.03756817736620903),
    ] {
        assert!((fwd.df(t).unwrap() - factor).abs() < 1e-13);
        assert!((fwd.instantaneous_forward(t).unwrap() - forward).abs() < 1e-13);
        assert!((fwd.df(t).expect("fwd df") - disc.df(t).expect("disc df")).abs() < 1e-13);
        assert!(
            (fwd.instantaneous_forward(t).expect("fwd inst")
                - disc.instantaneous_forward(t).expect("disc inst"))
            .abs()
                < 1e-13
        );
    }

    // Rejects multiplicative shocks.
    assert!(fwd.apply_bump(BumpSpec::multiplier(1.1)).is_err());
    assert!(
        fwd.apply_bump(BumpSpec {
            mode: BumpMode::Multiplicative,
            units: BumpUnits::Factor,
            value: 1.05,
            bump_type: BumpType::Parallel,
        })
        .is_err()
    );

    // JSON round-trip preserves conditioned transform state.
    let json = serde_json::to_string(&fwd).expect("serialize");
    let roundtrip: ForwardCurve = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(roundtrip.source_base_date(), fwd.source_base_date());
    assert!((roundtrip.df(1.25).expect("rt df") - fwd.df(1.25).expect("df")).abs() < 1e-13);
}

#[test]
fn rate_change_table_reports_both_rates_and_the_basis_in_bp() {
    use crate::table::TableColumnData;
    let base = d(2025, Month::January, 2);
    let ois = ForwardCurve::flat("OIS", base, 0.04, DayCount::Act365F).expect("curve");
    let index = ForwardCurve::flat("SOFR", base, 0.05, DayCount::Act365F).expect("curve");
    // Flat continuous curves: the simple rate over a period of t years is
    // expm1(r * t) / t. One year: expm1(0.04) and expm1(0.05); 182 days:
    // t = 182/365 = 0.4986301369863014.
    let periods = [
        (base, d(2026, Month::January, 2)),
        (d(2026, Month::January, 2), d(2026, Month::July, 3)),
    ];
    let table = ois
        .rate_change_table(&index, &periods, DayCount::Act365F)
        .expect("table");
    let column = |name: &str| {
        table
            .get_columns()
            .iter()
            .find(|c| c.name == name)
            .map(|c| c.data.clone())
            .unwrap_or_else(|| panic!("missing column {name}"))
    };
    assert_eq!(
        column("start"),
        TableColumnData::Date(periods.iter().map(|p| p.0).collect())
    );
    assert_eq!(
        column("end"),
        TableColumnData::Date(periods.iter().map(|p| p.1).collect())
    );
    for (name, expected) in [
        ("rate", [0.040810774192388224, 0.040401569461371196]),
        ("moved_rate", [0.05127109637602404, 0.050628499951767374]),
        ("rate_change_bp", [104.60322183635816, 102.26930490396177]),
    ] {
        let TableColumnData::Float64(values) = column(name) else {
            panic!("{name} is not a float column");
        };
        for (value, reference) in values.iter().zip(expected) {
            assert!((value - reference).abs() < 1e-9, "{name}: {value}");
        }
    }
    let reversed = [(d(2026, Month::January, 2), base)];
    assert!(
        ois.rate_change_table(&index, &reversed, DayCount::Act365F)
            .is_err()
    );
}
