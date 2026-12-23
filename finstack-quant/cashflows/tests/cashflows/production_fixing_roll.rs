//! Crossed fixings preserve source observations and fail atomically.
use finstack_quant_cashflows::{
    builder::{CashFlowMeta, CashFlowSchedule, Notional},
    fixings::{ProjectedFixing, materialize_fixings},
};
use finstack_quant_core::{
    currency::Currency,
    dates::DayCount,
    market_data::{
        context::MarketContext,
        scalars::{ScalarTimeSeries, SeriesInterpolation},
    },
};
use time::macros::date;

fn schedule(values: &[Option<f64>]) -> CashFlowSchedule {
    CashFlowSchedule::from_flows(
        vec![],
        Notional::par(1.0, Currency::USD).unwrap(),
        DayCount::Act360,
        CashFlowMeta {
            projected_fixings: values
                .iter()
                .map(|value| ProjectedFixing {
                    series_id: "FIXING:USD-SOFR".into(),
                    date: date!(2025 - 01 - 03),
                    value: *value,
                })
                .collect(),
            ..Default::default()
        },
    )
    .expect("valid schedule fixture")
}

#[test]
fn production_roll_keeps_existing_fixing_values_and_series_metadata() {
    let market = MarketContext::new().insert_series(
        ScalarTimeSeries::new(
            "FIXING:USD-SOFR",
            vec![(date!(2025 - 01 - 03), 0.07)],
            Some(Currency::USD),
            SeriesInterpolation::Linear,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .unwrap(),
    );
    let projected = schedule(&[Some(0.03), None, Some(f64::NAN)]);
    let rolled = materialize_fixings(
        &market,
        &projected.get_meta().projected_fixings,
        date!(2025 - 01 - 02),
        date!(2025 - 01 - 07),
    )
    .unwrap();
    let series = rolled.get_series("FIXING:USD-SOFR").unwrap();
    assert_eq!(series.get_value_exact(date!(2025 - 01 - 03)).unwrap(), 0.07);
    assert_eq!(series.currency(), Some(Currency::USD));
    assert_eq!(series.interpolation(), SeriesInterpolation::Linear);
    assert_eq!(
        market.get_series("FIXING:USD-SOFR").unwrap().observations(),
        series.observations()
    );
}

#[test]
fn production_roll_materializes_once_and_reports_conflicting_or_missing_projections() {
    let market = MarketContext::new();
    let projected = schedule(&[None, Some(0.03), Some(0.03)]);
    let rolled = materialize_fixings(
        &market,
        &projected.get_meta().projected_fixings,
        date!(2025 - 01 - 02),
        date!(2025 - 01 - 07),
    )
    .unwrap();
    let repeated = materialize_fixings(
        &rolled,
        &projected.get_meta().projected_fixings,
        date!(2025 - 01 - 02),
        date!(2025 - 01 - 07),
    )
    .unwrap();
    assert_eq!(
        repeated
            .get_series("FIXING:USD-SOFR")
            .unwrap()
            .observations(),
        vec![(date!(2025 - 01 - 03), 0.03)]
    );
    assert!(market.get_series("FIXING:USD-SOFR").is_err());
    for (values, message) in [
        (vec![None], "missing pre-roll projection"),
        (
            vec![Some(0.03), Some(0.04)],
            "conflicting pre-roll projections",
        ),
        (vec![Some(f64::INFINITY)], "non-finite pre-roll projection"),
    ] {
        let invalid = schedule(&values);
        let error = materialize_fixings(
            &market,
            &invalid.get_meta().projected_fixings,
            date!(2025 - 01 - 02),
            date!(2025 - 01 - 07),
        )
        .unwrap_err();
        assert!(error.to_string().contains(message), "{error}");
        assert!(error.to_string().contains("FIXING:USD-SOFR"), "{error}");
        assert!(market.get_series("FIXING:USD-SOFR").is_err());
    }
}

#[test]
fn production_roll_crosses_the_friday_sofr_publication_on_monday() {
    let friday = date!(2025 - 01 - 03);
    let monday = date!(2025 - 01 - 06);
    let tuesday = date!(2025 - 01 - 07);
    let market = MarketContext::new();
    let unavailable = schedule(&[None]);
    let before_release = materialize_fixings(
        &market,
        &unavailable.get_meta().projected_fixings,
        friday,
        monday,
    )
    .unwrap();
    assert!(before_release.get_series("FIXING:USD-SOFR").is_err());
    assert!(
        materialize_fixings(
            &market,
            &unavailable.get_meta().projected_fixings,
            monday,
            tuesday
        )
        .is_err()
    );
    assert!(
        materialize_fixings(
            &market,
            &unavailable.get_meta().projected_fixings,
            monday,
            friday
        )
        .is_err()
    );

    let projected = schedule(&[Some(0.03)]);
    let advancing = materialize_fixings(
        &market,
        &projected.get_meta().projected_fixings,
        monday,
        tuesday,
    )
    .unwrap();
    assert_eq!(
        advancing
            .get_series("FIXING:USD-SOFR")
            .unwrap()
            .get_value_exact(friday)
            .unwrap(),
        0.03
    );
    let same_day = materialize_fixings(
        &market,
        &unavailable.get_meta().projected_fixings,
        monday,
        monday,
    )
    .unwrap();
    assert!(same_day.get_series("FIXING:USD-SOFR").is_err());
}

#[test]
fn a_scenario_cannot_publish_a_term_sofr_fixing_for_good_friday() {
    let bad = CashFlowSchedule::from_flows(
        vec![],
        Notional::par(1.0, Currency::USD).unwrap(),
        DayCount::Act360,
        CashFlowMeta {
            projected_fixings: vec![ProjectedFixing {
                series_id: "FIXING:USD-SOFR-3M".into(),
                date: date!(2025 - 04 - 18),
                value: Some(0.05),
            }],
            ..Default::default()
        },
    )
    .unwrap();
    let market = MarketContext::new();
    let err = materialize_fixings(
        &market,
        &bad.get_meta().projected_fixings,
        date!(2025 - 04 - 17),
        date!(2025 - 04 - 21),
    )
    .unwrap_err();
    assert!(
        err.to_string().contains("no publication on 2025-04-18"),
        "{err}"
    );
    assert!(market.get_series("FIXING:USD-SOFR-3M").is_err());
}
