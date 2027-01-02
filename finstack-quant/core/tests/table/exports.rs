//! Table contracts of the core date and market-data exports.

use std::sync::Arc;

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    Date, DayCount, GridMode, Schedule, StubKind, Tenor, build_periods,
};
use finstack_quant_core::market_data::context::ConvertedMoney;
use finstack_quant_core::market_data::scalars::{
    InflationIndex, InflationObservation, ScalarTimeSeries, SeriesExtrapolation,
    SeriesInterpolation,
};
use finstack_quant_core::market_data::surfaces::{
    FxDeltaVolSurface, SabrParameterData, VolCube, VolCubeExpirySlice, VolInterpolationMode,
    VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::{
    BaseCorrelationCurve, DiscountCurve, ForwardCurve, HazardCurve, InflationCurve, PriceCurve,
    PriceCurveKind,
};
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;
use finstack_quant_core::money::fx::{
    CurrencyPair, FxConfig, FxConversionPolicy, FxMatrix, FxMatrixState, FxProvider, FxRateResult,
    SimpleFxProvider,
};
use finstack_quant_core::table::{TableColumnData, TableEnvelope};
use time::Month;

fn d(year: i32, month: Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).expect("valid date")
}

fn names(table: &TableEnvelope) -> Vec<&str> {
    table
        .get_columns()
        .iter()
        .map(|c| c.name.as_str())
        .collect()
}

fn data<'a>(table: &'a TableEnvelope, name: &str) -> &'a TableColumnData {
    &table
        .column(name)
        .unwrap_or_else(|| panic!("missing column {name}"))
        .data
}

fn f64s(values: &[f64]) -> TableColumnData {
    TableColumnData::Float64(values.to_vec())
}

fn strings(values: &[&str]) -> TableColumnData {
    TableColumnData::String(values.iter().map(|v| (*v).to_owned()).collect())
}

fn dates(values: &[Date]) -> TableColumnData {
    TableColumnData::Date(values.to_vec())
}

/// Every export is a plain, metadata-free envelope whose columns share one length.
fn assert_plain_table(table: &TableEnvelope, expected_names: &[&str], rows: usize) {
    assert_eq!(names(table), expected_names);
    assert_eq!(table.get_row_count(), rows);
    assert!(table.get_metadata().is_empty());
    for column in table.get_columns() {
        assert_eq!(column.len(), rows, "column {}", column.name);
        assert_eq!(column.role, None);
        assert!(column.metadata.is_empty());
    }
    table
        .validate()
        .expect("export satisfies the envelope contract");
}

fn quarterly_schedule(fixing_lag: Option<i32>) -> Schedule {
    let builder = Schedule::builder(d(2025, Month::January, 15), d(2025, Month::July, 15))
        .expect("schedule builder")
        .frequency(Tenor::quarterly())
        .stub_rule(StubKind::None)
        .grid(GridMode::Natural)
        .unadjusted();
    match fixing_lag {
        Some(lag) => builder.fixing_lag_business_days(lag),
        None => builder,
    }
    .build()
    .expect("quarterly schedule")
}

#[test]
fn schedule_table_lists_accrual_periods_with_optional_fixings() {
    let schedule = quarterly_schedule(None);
    let table = schedule.to_table().expect("schedule table");
    let starts = [d(2025, Month::January, 15), d(2025, Month::April, 15)];
    let ends = [d(2025, Month::April, 15), d(2025, Month::July, 15)];

    assert_plain_table(
        &table,
        &["period_start", "period_end", "payment_date", "fixing_date"],
        2,
    );
    assert_eq!(data(&table, "period_start"), &dates(&starts));
    assert_eq!(data(&table, "period_end"), &dates(&ends));
    assert_eq!(
        data(&table, "payment_date"),
        &dates(schedule.get_payment_dates())
    );
    assert_eq!(data(&table, "payment_date"), &dates(&ends));
    assert_eq!(
        data(&table, "fixing_date"),
        &TableColumnData::NullableDate(vec![None, None])
    );

    let with_fixings = quarterly_schedule(Some(0))
        .to_table()
        .expect("schedule table with fixings");
    assert_eq!(
        data(&with_fixings, "fixing_date"),
        &TableColumnData::NullableDate(starts.iter().copied().map(Some).collect())
    );
}

#[test]
fn period_plan_table_lists_period_ids_bounds_and_actual_flags() {
    let plan = build_periods("2025Q1..Q4", Some("2025Q2")).expect("period plan");
    let table = plan.to_table().expect("period plan table");

    assert_plain_table(&table, &["id", "start", "end", "is_actual"], 4);
    assert_eq!(
        data(&table, "id"),
        &strings(&["2025Q1", "2025Q2", "2025Q3", "2025Q4"])
    );
    assert_eq!(
        data(&table, "start"),
        &dates(&[
            d(2025, Month::January, 1),
            d(2025, Month::April, 1),
            d(2025, Month::July, 1),
            d(2025, Month::October, 1),
        ])
    );
    assert_eq!(
        data(&table, "end"),
        &dates(&[
            d(2025, Month::April, 1),
            d(2025, Month::July, 1),
            d(2025, Month::October, 1),
            d(2026, Month::January, 1),
        ])
    );
    assert_eq!(
        data(&table, "is_actual"),
        &TableColumnData::Boolean(vec![true, true, false, false])
    );
}

#[test]
fn scalar_series_and_inflation_index_tables_list_observations() {
    let series = ScalarTimeSeries::new(
        "VOL-TS",
        vec![
            (d(2024, Month::January, 31), 0.2),
            (d(2024, Month::February, 29), 0.25),
        ],
        None,
        SeriesInterpolation::Linear,
        SeriesExtrapolation::Error,
    )
    .expect("series");
    let table = series.to_table().expect("series table");
    assert_plain_table(&table, &["date", "value"], 2);
    assert_eq!(
        data(&table, "date"),
        &dates(&[d(2024, Month::January, 31), d(2024, Month::February, 29)])
    );
    assert_eq!(data(&table, "value"), &f64s(&[0.2, 0.25]));

    let index = InflationIndex::new(
        "US-CPI",
        vec![
            InflationObservation {
                reference_month: d(2024, Month::January, 1),
                value: 300.0,
                available_on: d(2024, Month::February, 13),
            },
            InflationObservation {
                reference_month: d(2024, Month::February, 1),
                value: 301.5,
                available_on: d(2024, Month::March, 12),
            },
        ],
        finstack_quant_core::market_data::scalars::InflationSeries::new(
            "US-CPI-U",
            "fixture=100",
            false,
            Currency::USD,
            "first",
        ),
        d(2024, Month::March, 15),
    )
    .expect("inflation index");
    let table = index.to_table().expect("inflation index table");
    assert_plain_table(&table, &["reference_month", "value", "available_on"], 2);
    assert_eq!(
        data(&table, "reference_month"),
        &dates(&[d(2024, Month::January, 1), d(2024, Month::February, 1)])
    );
    assert_eq!(data(&table, "value"), &f64s(&[300.0, 301.5]));
    assert_eq!(
        data(&table, "available_on"),
        &dates(&[d(2024, Month::February, 13), d(2024, Month::March, 12)])
    );
}

#[test]
fn fx_rate_result_and_converted_money_tables_are_single_rows() {
    let rate = FxRateResult {
        rate: 1.085,
        triangulated: true,
    };
    let table = rate.to_table().expect("fx rate table");
    assert_plain_table(&table, &["rate", "triangulated"], 1);
    assert_eq!(data(&table, "rate"), &f64s(&[1.085]));
    assert_eq!(
        data(&table, "triangulated"),
        &TableColumnData::Boolean(vec![true])
    );

    let converted = ConvertedMoney {
        amount: Money::new(108.5, Currency::USD).expect("money"),
        rate: Some(rate),
    };
    let table = converted.to_table().expect("converted money table");
    assert_plain_table(&table, &["amount", "currency", "rate", "triangulated"], 1);
    assert_eq!(data(&table, "amount"), &f64s(&[108.5]));
    assert_eq!(data(&table, "currency"), &strings(&["USD"]));
    assert_eq!(
        data(&table, "rate"),
        &TableColumnData::NullableFloat64(vec![Some(1.085)])
    );
    assert_eq!(
        data(&table, "triangulated"),
        &TableColumnData::NullableBoolean(vec![Some(true)])
    );

    let same_currency = ConvertedMoney {
        amount: Money::new(-25.0, Currency::EUR).expect("money"),
        rate: None,
    };
    let table = same_currency.to_table().expect("identity conversion table");
    assert_eq!(data(&table, "amount"), &f64s(&[-25.0]));
    assert_eq!(data(&table, "currency"), &strings(&["EUR"]));
    assert_eq!(
        data(&table, "rate"),
        &TableColumnData::NullableFloat64(vec![None])
    );
    assert_eq!(
        data(&table, "triangulated"),
        &TableColumnData::NullableBoolean(vec![None])
    );
}

#[test]
fn fx_matrix_quote_tables_export_each_quote_store() {
    let on = d(2025, Month::March, 31);
    let matrix = FxMatrix::from_state(&FxMatrixState {
        generated: Vec::new(),
        config: FxConfig::new(Some(Currency::USD)),
        quotes: vec![(Currency::EUR, Currency::USD, 1.1)],
        provider_quotes: vec![(Currency::GBP, Currency::USD, 1.27)],
        provider_pinned_quotes: vec![(
            Currency::USD,
            Currency::JPY,
            on,
            FxConversionPolicy::PeriodEnd,
            151.0,
        )],
        pinned_quotes: vec![(
            Currency::EUR,
            Currency::USD,
            on,
            FxConversionPolicy::CashflowDate,
            1.09,
        )],
    })
    .expect("fx matrix");

    let global = matrix.quotes_table().expect("quotes table");
    assert_plain_table(&global, &["base", "quote", "rate"], 1);
    assert_eq!(data(&global, "base"), &strings(&["EUR"]));
    assert_eq!(data(&global, "quote"), &strings(&["USD"]));
    assert_eq!(data(&global, "rate"), &f64s(&[1.1]));

    let provider = matrix.provider_quotes_table().expect("provider quotes");
    assert_plain_table(&provider, &["base", "quote", "rate"], 1);
    assert_eq!(data(&provider, "base"), &strings(&["GBP"]));
    assert_eq!(data(&provider, "quote"), &strings(&["USD"]));
    assert_eq!(data(&provider, "rate"), &f64s(&[1.27]));

    let pinned_names = ["base", "quote", "date", "policy", "rate"];
    let pinned = matrix.pinned_quotes_table().expect("pinned quotes");
    assert_plain_table(&pinned, &pinned_names, 1);
    assert_eq!(data(&pinned, "base"), &strings(&["EUR"]));
    assert_eq!(data(&pinned, "quote"), &strings(&["USD"]));
    assert_eq!(data(&pinned, "date"), &dates(&[on]));
    assert_eq!(data(&pinned, "policy"), &strings(&["cashflow_date"]));
    assert_eq!(data(&pinned, "rate"), &f64s(&[1.09]));

    let provider_pinned = matrix
        .provider_pinned_quotes_table()
        .expect("provider pinned quotes");
    assert_plain_table(&provider_pinned, &pinned_names, 1);
    assert_eq!(data(&provider_pinned, "base"), &strings(&["USD"]));
    assert_eq!(data(&provider_pinned, "quote"), &strings(&["JPY"]));
    assert_eq!(data(&provider_pinned, "date"), &dates(&[on]));
    assert_eq!(data(&provider_pinned, "policy"), &strings(&["period_end"]));
    assert_eq!(data(&provider_pinned, "rate"), &f64s(&[151.0]));

    let empty = FxMatrix::new(Arc::new(SimpleFxProvider::new()), None);
    for table in [
        empty.quotes_table().expect("empty quotes"),
        empty
            .provider_quotes_table()
            .expect("empty provider quotes"),
    ] {
        assert_plain_table(&table, &["base", "quote", "rate"], 0);
    }
    for table in [
        empty.pinned_quotes_table().expect("empty pinned"),
        empty
            .provider_pinned_quotes_table()
            .expect("empty provider pinned"),
    ] {
        assert_plain_table(&table, &pinned_names, 0);
    }
}

#[test]
fn fx_matrix_quote_tables_propagate_state_capture_errors() {
    struct UnrevisionedProvider;

    impl FxProvider for UnrevisionedProvider {
        fn rate(
            &self,
            _from: Currency,
            _to: Currency,
            _on: Date,
            _policy: FxConversionPolicy,
        ) -> finstack_quant_core::Result<f64> {
            Err(finstack_quant_core::Error::Internal(
                "unexpected quote lookup during state capture".into(),
            ))
        }
    }

    let matrix = FxMatrix::new(Arc::new(UnrevisionedProvider), None);
    for result in [
        matrix.quotes_table(),
        matrix.provider_quotes_table(),
        matrix.pinned_quotes_table(),
        matrix.provider_pinned_quotes_table(),
    ] {
        assert!(
            matches!(result, Err(finstack_quant_core::Error::Validation(message))
            if message.contains("provider that reports a revision"))
        );
    }
}

#[test]
fn vol_cube_table_lists_sabr_nodes_row_major() {
    let shifted = SabrParameterData::new(0.035, 0.5, 0.4, -0.2, Some(0.01)).expect("sabr");
    let plain = SabrParameterData::new(0.04, 0.6, 0.3, 0.1, None).expect("sabr");
    let cube = VolCube::from_grid(
        "USD-SWAPTION",
        &[1.0, 2.0],
        &[5.0, 10.0],
        &[shifted, plain, plain, shifted],
        &[0.030, 0.032, 0.034, 0.036],
    )
    .expect("vol cube");
    let table = cube.to_table().expect("vol cube table");

    assert_plain_table(
        &table,
        &[
            "expiry", "tenor", "alpha", "beta", "rho", "nu", "shift", "forward",
        ],
        4,
    );
    assert_eq!(data(&table, "expiry"), &f64s(&[1.0, 1.0, 2.0, 2.0]));
    assert_eq!(data(&table, "tenor"), &f64s(&[5.0, 10.0, 5.0, 10.0]));
    assert_eq!(data(&table, "alpha"), &f64s(&[0.035, 0.04, 0.04, 0.035]));
    assert_eq!(data(&table, "beta"), &f64s(&[0.5, 0.6, 0.6, 0.5]));
    assert_eq!(data(&table, "nu"), &f64s(&[0.4, 0.3, 0.3, 0.4]));
    assert_eq!(data(&table, "rho"), &f64s(&[-0.2, 0.1, 0.1, -0.2]));
    assert_eq!(
        data(&table, "shift"),
        &TableColumnData::NullableFloat64(vec![Some(0.01), None, None, Some(0.01)])
    );
    assert_eq!(
        data(&table, "forward"),
        &f64s(&[0.030, 0.032, 0.034, 0.036])
    );
}

#[test]
fn term_structure_tables_export_knots_and_values() {
    let base = d(2025, Month::January, 2);
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(base)
        .knots([(0.0, 1.0), (1.0, 0.97), (5.0, 0.85)])
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let table = discount.to_table().expect("discount table");
    assert_plain_table(&table, &["t", "df"], 3);
    assert_eq!(data(&table, "t"), &f64s(&[0.0, 1.0, 5.0]));
    assert_eq!(data(&table, "df"), &f64s(&[1.0, 0.97, 0.85]));

    let forward = ForwardCurve::builder("USD-SOFR")
        .base_date(base)
        .day_count(DayCount::Act360)
        .knots([(0.0, 1.0), (1.0, 0.97)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("forward curve");
    let table = forward.to_table().expect("forward table");
    assert_plain_table(&table, &["t", "factor"], forward.knots().len());
    assert_eq!(data(&table, "t"), &f64s(forward.knots()));
    assert_eq!(data(&table, "factor"), &f64s(forward.factors()));

    let hazard = HazardCurve::builder("CDX-HAZ")
        .base_date(base)
        .knots([(1.0, 0.01), (5.0, 0.02)])
        .recovery_rate(0.40)
        .day_count(DayCount::Act365F)
        .build()
        .expect("hazard curve");
    let table = hazard.to_table().expect("hazard table");
    assert_plain_table(&table, &["t", "hazard_rate"], 2);
    assert_eq!(data(&table, "t"), &f64s(&[1.0, 5.0]));
    assert_eq!(data(&table, "hazard_rate"), &f64s(&[0.01, 0.02]));

    let inflation = InflationCurve::builder("US-CPI-CURVE")
        .series(
            finstack_quant_core::market_data::scalars::InflationSeries::new(
                "US-CPI-U",
                "fixture=100",
                false,
                finstack_quant_core::currency::Currency::USD,
                "first",
            ),
        )
        .base_date(base)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 100.0), (1.0, 101.0)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .build()
        .expect("inflation curve");
    let table = inflation.to_table().expect("inflation table");
    assert_plain_table(&table, &["t", "cpi"], 2);
    assert_eq!(data(&table, "t"), &f64s(&[0.0, 1.0]));
    assert_eq!(data(&table, "cpi"), &f64s(&[100.0, 101.0]));

    let correlation = BaseCorrelationCurve::builder("CDX-BC")
        .knots([(3.0, 0.25), (7.0, 0.4)])
        .build()
        .expect("base correlation curve");
    let table = correlation.to_table().expect("base correlation table");
    assert_plain_table(&table, &["detachment_pct", "correlation"], 2);
    assert_eq!(data(&table, "detachment_pct"), &f64s(&[3.0, 7.0]));
    assert_eq!(data(&table, "correlation"), &f64s(&[0.25, 0.4]));

    let price = PriceCurve::builder("WTI")
        .kind(PriceCurveKind::Price)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::Linear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .base_date(base)
        .knots([(0.0, 70.0), (1.0, 72.0)])
        .build()
        .expect("price curve");
    let table = price.to_table().expect("price table");
    assert_plain_table(&table, &["t", "price"], 2);
    assert_eq!(data(&table, "t"), &f64s(&[0.0, 1.0]));
    assert_eq!(data(&table, "price"), &f64s(&[70.0, 72.0]));
}

#[test]
fn vol_surface_table_flattens_grid_row_major() {
    let surface = VolSurface::builder("EQ-VOL")
        .expiries(&[1.0, 2.0])
        .secondary_values(&[90.0, 100.0, 110.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.2, 0.21, 0.22])
        .row(&[0.19, 0.2, 0.21])
        .build()
        .expect("vol surface");
    let table = surface.to_table().expect("vol surface table");

    assert_plain_table(&table, &["expiry", "secondary_value", "vol"], 6);
    assert_eq!(
        data(&table, "expiry"),
        &f64s(&[1.0, 1.0, 1.0, 2.0, 2.0, 2.0])
    );
    assert_eq!(
        data(&table, "secondary_value"),
        &f64s(&[90.0, 100.0, 110.0, 90.0, 100.0, 110.0])
    );
    assert_eq!(
        data(&table, "vol"),
        &f64s(&[0.2, 0.21, 0.22, 0.19, 0.2, 0.21])
    );
}

#[test]
fn fx_delta_vol_surface_table_adds_ten_delta_columns_only_when_quoted() {
    let mut params = finstack_quant_core::market_data::surfaces::FxDeltaVolSurfaceParams {
        id: "EURUSD-DELTA-VOL".into(),
        pair: CurrencyPair::new(Currency::EUR, Currency::USD).expect("pair"),
        expiries: vec![0.25, 1.0],
        atm_vols: vec![0.08, 0.09],
        rr_25d: vec![0.01, 0.015],
        bf_25d: vec![0.005, 0.007],
        rr_10d: None,
        bf_10d: None,
        expiry_clock: None,
    };
    let table = FxDeltaVolSurface::from_params(params.clone())
        .expect("25d surface")
        .to_table()
        .expect("25d table");
    assert_plain_table(&table, &["expiry", "atm_vol", "rr_25d", "bf_25d"], 2);
    assert_eq!(data(&table, "expiry"), &f64s(&[0.25, 1.0]));
    assert_eq!(data(&table, "atm_vol"), &f64s(&[0.08, 0.09]));
    assert_eq!(data(&table, "rr_25d"), &f64s(&[0.01, 0.015]));
    assert_eq!(data(&table, "bf_25d"), &f64s(&[0.005, 0.007]));

    params.rr_10d = Some(vec![0.02, 0.03]);
    params.bf_10d = Some(vec![0.012, 0.016]);
    let table = FxDeltaVolSurface::from_params(params)
        .expect("10d surface")
        .to_table()
        .expect("10d table");
    assert_plain_table(
        &table,
        &["expiry", "atm_vol", "rr_25d", "bf_25d", "rr_10d", "bf_10d"],
        2,
    );
    assert_eq!(data(&table, "rr_10d"), &f64s(&[0.02, 0.03]));
    assert_eq!(data(&table, "bf_10d"), &f64s(&[0.012, 0.016]));
}

#[test]
fn vol_cube_expiry_slice_table_repeats_expiry_for_each_grid_point() {
    let slice = VolCubeExpirySlice::from_grid(
        "USD-SWAPTION-1Y",
        1.0,
        &[5.0, 10.0],
        &[0.02, 0.03],
        &[0.25, 0.22, 0.24, 0.21],
        VolQuoteType::BlackLognormal,
        None,
    )
    .expect("expiry slice");
    let table = slice.to_table().expect("expiry slice table");

    assert_plain_table(&table, &["expiry", "tenor", "strike", "vol"], 4);
    assert_eq!(data(&table, "expiry"), &f64s(&[1.0; 4]));
    assert_eq!(data(&table, "tenor"), &f64s(&[5.0, 5.0, 10.0, 10.0]));
    assert_eq!(data(&table, "strike"), &f64s(&[0.02, 0.03, 0.02, 0.03]));
    assert_eq!(data(&table, "vol"), &f64s(&[0.25, 0.22, 0.24, 0.21]));
}
