//! Models of the statements scale benches.

use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::types::{
    AmountOrScalar, FinancialModelSpec, ForecastMethod, ForecastSpec,
};
use indexmap::IndexMap;

/// Build a small forecast model that exercises the Monte Carlo path loop.
pub fn build_mc_model() -> FinancialModelSpec {
    let actual_q = PeriodId::quarter(2024, 4).expect("valid period fixture");
    let mut params = IndexMap::new();
    params.insert("mean".into(), serde_json::json!(0.05));
    params.insert("std_dev".into(), serde_json::json!(0.02));
    params.insert("seed".into(), serde_json::json!("42"));

    {
        let mut model_builder = ModelBuilder::new("mc-model");
        model_builder
            .periods("2024Q4..2026Q4", Some("2024Q4"))
            .unwrap();
        model_builder.value("revenue", &[(actual_q, AmountOrScalar::scalar(100.0))]);
        model_builder.forecast(
            "revenue",
            ForecastSpec::from_params(ForecastMethod::Normal, params).unwrap(),
        );
        model_builder.compute("cogs", "revenue * 0.6").unwrap();
        model_builder
            .compute("gross_profit", "revenue - cogs")
            .unwrap();
        model_builder.build().unwrap()
    }
}

/// Build a model with a single value series plus N rolling-aggregate formulas
/// that all reference it.
pub fn build_rolling_model(n_rolling: usize, n_periods: usize) -> FinancialModelSpec {
    let revenue_values: Vec<(PeriodId, AmountOrScalar)> = (0..n_periods)
        .map(|i| {
            let period = PeriodId::quarter(2020 + (i / 4) as i32, ((i % 4) + 1) as u8)
                .expect("valid period fixture");
            (period, AmountOrScalar::scalar(100.0 + i as f64))
        })
        .collect();

    let period_range = format!(
        "2020Q1..{}Q{}",
        2020 + ((n_periods - 1) / 4) as i32,
        ((n_periods - 1) % 4) + 1
    );

    let mut builder = {
        let mut model_builder = ModelBuilder::new("rolling");
        model_builder.periods(&period_range, None).unwrap();
        model_builder.value("revenue", &revenue_values);
        model_builder
    };

    for i in 0..n_rolling {
        let window = (i % 6) + 2; // mix of window sizes 2..=7
        builder
            .compute(
                format!("rolling_{}", i),
                format!("rolling_mean(revenue, {})", window),
            )
            .unwrap();
    }

    builder.build().unwrap()
}

/// Build a realistic-shaped LBO/operating model: monthly periods over five
/// years, ~100 derived nodes referencing a small shared driver set.
pub fn build_large_lbo_model(n_nodes: usize, n_months: usize) -> FinancialModelSpec {
    // Build a monthly period range like "2024M01..2028M12".
    let last_year = 2024 + ((n_months - 1) / 12) as i32;
    let last_month = ((n_months - 1) % 12) + 1;
    let period_range = format!("2024M01..{}M{:02}", last_year, last_month);

    let revenue_values: Vec<(PeriodId, AmountOrScalar)> = (0..n_months)
        .map(|i| {
            let period = PeriodId::month(2024 + (i / 12) as i32, ((i % 12) + 1) as u8)
                .expect("valid period fixture");
            (
                period,
                AmountOrScalar::scalar(1_000_000.0 + i as f64 * 1_000.0),
            )
        })
        .collect();

    let mut builder = {
        let mut model_builder = ModelBuilder::new("lbo");
        model_builder.periods(&period_range, None).unwrap();
        model_builder.value("revenue", &revenue_values);
        model_builder
    };

    // Three shared drivers + (n_nodes - 4) derived metrics that fan out from
    // the driver set. Mirrors the typical LBO shape: a handful of P&L drivers
    // feeding many ratio / margin / coverage outputs.
    builder
        .compute("cogs", "revenue * 0.55")
        .unwrap()
        .compute("opex", "revenue * 0.20")
        .unwrap()
        .compute("ebitda", "revenue - cogs - opex")
        .unwrap();

    for i in 0..n_nodes.saturating_sub(4) {
        let formula = match i % 5 {
            0 => format!("ebitda * {}", 0.01 + 0.001 * i as f64),
            1 => format!("revenue / {}", 1.0 + 0.001 * i as f64),
            2 => format!("rolling_mean(ebitda, 3) + {}", i as f64),
            3 => format!("lag(ebitda, 1) * {}", 0.5 + 0.001 * i as f64),
            _ => format!("ebitda - cogs * {}", 0.001 * i as f64),
        };
        builder.compute(format!("derived_{}", i), formula).unwrap();
    }

    builder.build().unwrap()
}
