//! Forecast-path completeness: linear trend continuation and seasonal shape.

use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::evaluator::Evaluator;
use finstack_quant_statements::types::{AmountOrScalar, ForecastMethod, ForecastSpec};
use indexmap::indexmap;

#[test]
fn test_timeseries_forecast_with_trend_detection() {
    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder
            .periods("2025Q1..2025Q4", Some("2025Q1"))
            .unwrap();
        model_builder.value(
            "sales",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(100_000.0),
            )],
        );
        model_builder.forecast("sales", ForecastSpec::from_params(ForecastMethod::TimeSeries, indexmap! {
                "historical".into() => serde_json::json!([80_000, 85_000, 90_000, 95_000, 100_000]),
                "method".into() => serde_json::json!("linear"),
            }).unwrap());
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    // The supplied equally spaced observations lie exactly on a 5000/quarter line.
    for (q, expected) in [(2, 105_000.), (3, 110_000.), (4, 115_000.)] {
        let actual = results
            .get("sales", &PeriodId::quarter(2025, q).unwrap())
            .unwrap();
        assert!((actual - expected).abs() < 1e-9, "Q{q}: {actual}");
    }
}

#[test]
fn test_seasonal_forecast_with_decomposition() {
    // Create historical data with clear seasonal pattern
    let historical = vec![
        100.0, 90.0, 110.0, 85.0, // Year 1: Q1=100, Q2=90, Q3=110, Q4=85
        105.0, 95.0, 115.0, 90.0, // Year 2: slight growth
        110.0, 100.0, 120.0, 95.0, // Year 3: continued growth
    ];

    let model = {
        let mut model_builder = ModelBuilder::new("test");
        model_builder
            .periods("2025Q1..2025Q4", Some("2025Q1"))
            .unwrap();
        model_builder.value(
            "seasonal_sales",
            &[(
                PeriodId::quarter(2025, 1).expect("valid period fixture"),
                AmountOrScalar::scalar(115.0),
            )],
        );
        model_builder.forecast(
            "seasonal_sales",
            ForecastSpec::from_params(
                ForecastMethod::Seasonal,
                indexmap! {
                    "historical".into() => serde_json::json!(historical),
                    "season_length".into() => serde_json::json!(4),
                    "growth".into() => serde_json::json!(0.02),  // 2% growth
                    "mode".into() => serde_json::json!("additive"),
                },
            )
            .unwrap(),
        );
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    // Rational 2x4 moving average worksheet, terminal trend 108.125
    // at 2% per slot with additive effects 5.625, -5.625, 13.125.
    for (q, expected) in [(1, 115.0), (2, 115.9125), (3, 106.86825), (4, 127.868115)] {
        let actual = results
            .get("seasonal_sales", &PeriodId::quarter(2025, q).unwrap())
            .unwrap();
        assert!((actual - expected).abs() < 1e-12, "Q{q}: {actual}");
    }
}

#[test]
fn test_all_features_integrated() {
    // Build a comprehensive model using all new features
    let model = {
        let mut model_builder = ModelBuilder::new("comprehensive");
        model_builder
            .periods("2025Q1..2025Q4", Some("2025Q2"))
            .unwrap();
        model_builder
            // Historical revenue with seasonality
            .value(
                "revenue",
                &[
                    (
                        PeriodId::quarter(2025, 1).expect("valid period fixture"),
                        AmountOrScalar::scalar(100_000.0),
                    ),
                    (
                        PeriodId::quarter(2025, 2).expect("valid period fixture"),
                        AmountOrScalar::scalar(90_000.0),
                    ),
                ],
            );
        model_builder
        // Seasonal forecast with decomposition
        .forecast("revenue", ForecastSpec::from_params(ForecastMethod::Seasonal, indexmap! {
                "historical".into() => serde_json::json!([100_000, 90_000, 110_000, 85_000, 105_000, 95_000, 115_000, 90_000]),
                "season_length".into() => serde_json::json!(4),
                "mode".into() => serde_json::json!("multiplicative"),
                "growth".into() => serde_json::json!(0.02),
            }).unwrap());
        model_builder
            // Cost with time-series forecast
            .value(
                "costs",
                &[
                    (
                        PeriodId::quarter(2025, 1).expect("valid period fixture"),
                        AmountOrScalar::scalar(60_000.0),
                    ),
                    (
                        PeriodId::quarter(2025, 2).expect("valid period fixture"),
                        AmountOrScalar::scalar(55_000.0),
                    ),
                ],
            );
        model_builder.forecast("costs", ForecastSpec::from_params(ForecastMethod::TimeSeries, indexmap! {
                "historical".into() => serde_json::json!([50_000, 52_000, 55_000, 58_000, 60_000]),
                "method".into() => serde_json::json!("exponential"),
                "alpha".into() => serde_json::json!(0.3),
                "beta".into() => serde_json::json!(0.1),
            }).unwrap());
        model_builder
            // Statistical calculations
            .compute("profit", "revenue - costs")
            .unwrap();
        model_builder
            .compute("profit_rank", "rank(profit)")
            .unwrap();
        model_builder
            .compute("profit_75th", "quantile(profit, 0.75)")
            .unwrap();
        model_builder
            .compute("profit_ewm", "ewm_mean(profit, 0.2)")
            .unwrap();
        model_builder
            // Margins
            .compute("margin", "profit / revenue")
            .unwrap();
        model_builder.build().unwrap()
    };

    let mut evaluator = Evaluator::new();
    let results = evaluator.evaluate(&model).unwrap();

    // Independent rational worksheet. Seasonal terminal trend 103125 with
    // normalized ratio-to-moving-average factors. Holt ends at 60049.58205
    // with trend 2506.591555. Profits start at 40000, 35000, sorted ascending
    // for ranks and linear quartiles, first profit seeds the 20% EWM.
    // Absolute tolerances cover conversion of the rational controls to f64.
    for (q, revenue, costs, profit, rank, quartile, ewm, margin) in [
        (
            3,
            111232.91155919697,
            62556.173605,
            48676.73795419698,
            3.,
            44338.368977098486,
            40935.347590839396,
            0.43761093072073126,
        ),
        (
            4,
            101076.53676026783,
            65062.76516,
            36013.77160026783,
            2.,
            42169.18448854925,
            39951.03239272508,
            0.35630199405906515,
        ),
    ] {
        let period = PeriodId::quarter(2025, q).unwrap();
        for (node, expected) in [
            ("revenue", revenue),
            ("costs", costs),
            ("profit", profit),
            ("profit_75th", quartile),
            ("profit_ewm", ewm),
        ] {
            let value = results.get(node, &period).unwrap();
            assert!((value - expected).abs() < 1e-8, "{node} Q{q}: {value}");
        }
        assert_eq!(results.get("profit_rank", &period), Some(rank));
        assert!((results.get("margin", &period).unwrap() - margin).abs() < 1e-12);
    }
}
