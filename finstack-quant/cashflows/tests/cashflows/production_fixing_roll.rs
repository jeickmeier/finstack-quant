//! Explicit selection, release timing and provenance of hypothetical fixing rows.
use finstack_quant_cashflows::fixings::{
    ProjectedFixing, materialize_fixings, roll_fixings, roll_valuation_fixings,
};
use finstack_quant_core::{
    currency::Currency,
    dates::Date,
    market_data::{
        context::MarketContext,
        scalars::{ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation},
    },
};
use time::macros::date;

const FRIDAY: Date = date!(2025 - 01 - 03);
const MONDAY: Date = date!(2025 - 01 - 06);
const TUESDAY: Date = date!(2025 - 01 - 07);

fn market(history: Vec<(Date, f64)>) -> MarketContext {
    MarketContext::new().insert_series(
        ScalarTimeSeries::new(
            "FIXING:USD-SOFR",
            history,
            Some(Currency::USD),
            SeriesInterpolation::Linear,
            SeriesExtrapolation::Error,
        )
        .unwrap(),
    )
}

fn projection(as_of: Date, rate: f64) -> ProjectedFixing {
    ProjectedFixing::new("USD-SOFR", FRIDAY, rate, as_of, "USD-OIS").unwrap()
}

#[test]
fn production_roll_keeps_existing_fixing_values_and_series_metadata() {
    let market = market(vec![(FRIDAY, 0.07)]);
    let required = [("USD-SOFR".to_owned(), FRIDAY)];
    let rolled = materialize_fixings(&market, &required, &[projection(FRIDAY, 0.03)]).unwrap();
    let series = rolled.get_series("FIXING:USD-SOFR").unwrap();
    assert_eq!(series.get_value_exact(FRIDAY).unwrap(), 0.07);
    assert_eq!(series.currency(), Some(Currency::USD));
    assert_eq!(series.interpolation(), SeriesInterpolation::Linear);
    assert_eq!(series.extrapolation(), SeriesExtrapolation::Error);
    assert!(series.model_fixings().is_empty());
    assert_eq!(market.get_series("FIXING:USD-SOFR").unwrap(), series);
    assert!(
        materialize_fixings(
            &market,
            &required,
            &[
                projection(FRIDAY, 0.03),
                projection(FRIDAY, 0.030000000000000002)
            ]
        )
        .is_err()
    );
    // In a forecast roll the preloaded Friday value is unavailable until
    // Monday. The independent source market still holds its actual release.
    assert!(roll_fixings(&market, &[projection(FRIDAY, 0.03)], FRIDAY, TUESDAY).is_err());
    let scenario =
        roll_valuation_fixings(&market, &[projection(FRIDAY, 0.03)], FRIDAY, TUESDAY).unwrap();
    let selected = scenario.get_series("FIXING:USD-SOFR").unwrap();
    assert_eq!(selected.get_value_exact(FRIDAY).unwrap(), 0.03);
    assert_eq!(selected.model_fixings(), &[projection(FRIDAY, 0.03)]);
    assert_eq!(
        market
            .get_series("FIXING:USD-SOFR")
            .unwrap()
            .get_value_exact(FRIDAY)
            .unwrap(),
        0.07
    );
}

#[test]
fn production_roll_materializes_once_and_reports_conflicting_or_missing_projections() {
    let market = market(vec![]);
    let required = [("USD-SOFR".to_owned(), FRIDAY)];
    let rows = [projection(FRIDAY, 0.03), projection(FRIDAY, 0.03)];
    let rolled = materialize_fixings(&market, &required, &rows).unwrap();
    let wire = serde_json::to_value(&rolled).unwrap();
    assert_eq!(wire["series"][0]["observations"], serde_json::json!([]));
    let restored: MarketContext = serde_json::from_value(wire.clone()).unwrap();
    let repeated = materialize_fixings(&restored, &required, &rows).unwrap();
    let series = repeated.get_series("FIXING:USD-SOFR").unwrap();
    assert_eq!(series.observations(), vec![(FRIDAY, 0.03)]);
    assert_eq!(series.model_fixings(), &[projection(FRIDAY, 0.03)]);
    let mut renamed = MarketContext::new();
    assert!(renamed.insert_fixing("OTHER", series.clone()).is_err());
    assert!(renamed.get_series("FIXING:OTHER").is_err());
    let second = ProjectedFixing::new("USD-SOFR", MONDAY, 0.031, TUESDAY, "USD-OIS").unwrap();
    let later = materialize_fixings(
        &restored,
        &[("USD-SOFR".into(), MONDAY)],
        std::slice::from_ref(&second),
    )
    .unwrap();
    assert_eq!(
        later.get_series("FIXING:USD-SOFR").unwrap().model_fixings(),
        &[projection(FRIDAY, 0.03), second]
    );
    assert!(materialize_fixings(&market, &required, &[]).is_err());
    assert!(materialize_fixings(&market, &[], &rows).is_err());
    assert!(materialize_fixings(&MarketContext::new(), &required, &rows).is_err());
    assert!(materialize_fixings(&rolled, &required, &[projection(MONDAY, 0.03)]).is_err());
    assert!(market.get_series("FIXING:USD-SOFR").unwrap().is_empty());
    for bad in [
        serde_json::json!({"index_id":"OTHER"}),
        serde_json::json!({"source":""}),
        serde_json::json!({"value":null}),
        serde_json::json!({"unknown":false}),
    ] {
        let mut changed = wire.clone();
        changed["series"][0]["model_fixings"][0]
            .as_object_mut()
            .unwrap()
            .extend(bad.as_object().unwrap().clone());
        assert!(serde_json::from_value::<MarketContext>(changed).is_err());
    }
    let mut overlap = wire;
    overlap["series"][0]["observations"] = serde_json::json!([["2025-01-03", 0.03]]);
    assert!(serde_json::from_value::<MarketContext>(overlap).is_err());
}

#[test]
fn production_roll_crosses_the_friday_sofr_publication_on_monday() {
    let market = market(vec![]);
    let before_release =
        roll_fixings(&market, &[projection(FRIDAY, 0.03)], FRIDAY, MONDAY).unwrap();
    assert!(
        before_release
            .get_series("FIXING:USD-SOFR")
            .unwrap()
            .is_empty()
    );
    assert!(roll_fixings(&market, &[projection(FRIDAY, 0.03)], MONDAY, TUESDAY).is_err());
    assert!(roll_fixings(&market, &[], MONDAY, FRIDAY).is_err());
    let advancing = roll_fixings(&market, &[projection(MONDAY, 0.03)], MONDAY, TUESDAY).unwrap();
    assert_eq!(
        advancing
            .get_series("FIXING:USD-SOFR")
            .unwrap()
            .get_value_exact(FRIDAY)
            .unwrap(),
        0.03
    );
    let same_day = materialize_fixings(
        &before_release,
        &[("USD-SOFR".into(), FRIDAY)],
        &[projection(MONDAY, 0.03)],
    )
    .unwrap();
    assert_eq!(
        same_day
            .get_series("FIXING:USD-SOFR")
            .unwrap()
            .get_value_exact(FRIDAY)
            .unwrap(),
        0.03
    );
}

#[test]
fn a_scenario_cannot_publish_a_term_sofr_fixing_for_good_friday() {
    let market = MarketContext::new();
    let err = materialize_fixings(
        &market,
        &[("USD-SOFR-3M".into(), date!(2025 - 04 - 18))],
        &[],
    )
    .unwrap_err();
    assert!(
        err.to_string().contains("no publication on 2025-04-18"),
        "{err}"
    );
    assert!(market.get_series("FIXING:USD-SOFR-3M").is_err());
}

#[test]
fn retained_history_must_be_eligible_for_its_index() {
    let market = MarketContext::new()
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:USD-SOFR",
                vec![(FRIDAY, 0.03)],
                Some(Currency::EUR),
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .unwrap(),
        )
        .insert_series(
            ScalarTimeSeries::new(
                "FIXING:FX-EUR-USD",
                vec![(FRIDAY, 0.0)],
                None,
                SeriesInterpolation::Step,
                SeriesExtrapolation::Error,
            )
            .unwrap(),
        );
    for id in ["USD-SOFR", "FX-EUR-USD"] {
        assert!(materialize_fixings(&market, &[(id.to_owned(), FRIDAY)], &[]).is_err());
    }
}
