//! Results of the large export cases.

use finstack_quant_core::dates::PeriodId;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::evaluator::{Evaluator, StatementResult};
use finstack_quant_statements::types::AmountOrScalar;

/// One input and 20 formulas over 24 months.
pub fn export_results() -> StatementResult {
    let mut large_builder = {
        let mut model_builder = ModelBuilder::new("large");
        model_builder.periods("2025M01..2026M12", None).unwrap();
        model_builder
    };

    let mut monthly_values = Vec::new();
    for m in 1..=24 {
        monthly_values.push((
            PeriodId::month(2025 + (m - 1) / 12, (((m - 1) % 12) + 1) as u8)
                .expect("valid period fixture"),
            AmountOrScalar::scalar(100_000.0 + m as f64 * 1000.0),
        ));
    }

    large_builder.value("revenue", &monthly_values);

    for i in 1..=20 {
        large_builder
            .compute(
                format!("metric_{}", i),
                format!("revenue * {}", 0.05 * i as f64),
            )
            .unwrap();
    }

    let large_model = large_builder.build().unwrap();
    let mut evaluator = Evaluator::new();
    evaluator.evaluate(&large_model).unwrap()
}
