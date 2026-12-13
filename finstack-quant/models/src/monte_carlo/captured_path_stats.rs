//! Descriptive statistics of the retained discounted path values.
//!
use crate::monte_carlo::paths::SimulatedPath;
use crate::monte_carlo::results::MoneyEstimate;
use finstack_quant_core::math::stats::quantile_sorted;

pub(crate) fn apply_captured_path_statistics_from_values(
    estimate: MoneyEstimate,
    values: &mut [f64],
) -> finstack_quant_core::Result<MoneyEstimate> {
    if values.is_empty() {
        return Ok(estimate);
    }

    if values.iter().any(|v| !v.is_finite()) {
        return Err(finstack_quant_core::Error::Validation(
            "retained path values must be finite".into(),
        ));
    }
    values.sort_unstable_by(f64::total_cmp);
    Ok(MoneyEstimate {
        median: quantile_sorted(values, 0.5)?,
        percentile_25: quantile_sorted(values, 0.25)?,
        percentile_75: quantile_sorted(values, 0.75)?,
        min: values.first().copied(),
        max: values.last().copied(),
        ..estimate
    })
}

pub(crate) fn apply_captured_path_statistics(
    estimate: MoneyEstimate,
    paths: &[SimulatedPath],
) -> finstack_quant_core::Result<MoneyEstimate> {
    if paths.is_empty() {
        return Ok(estimate);
    }

    let mut values = Vec::new();
    values.try_reserve_exact(paths.len()).map_err(|_| {
        finstack_quant_core::Error::Validation("cannot allocate retained path statistics".into())
    })?;
    values.extend(paths.iter().map(|path| path.final_value));
    apply_captured_path_statistics_from_values(estimate, &mut values)
}

#[cfg(test)]
mod tests {
    use super::{MoneyEstimate, apply_captured_path_statistics};
    use crate::monte_carlo::estimate::Estimate;
    use crate::monte_carlo::paths::SimulatedPath;
    use finstack_quant_core::currency::Currency;

    fn captured_path(path_id: usize, final_value: f64) -> SimulatedPath {
        let mut path = SimulatedPath::new(path_id);
        path.set_final_value(final_value);
        path
    }

    #[test]
    fn test_apply_captured_path_statistics_uses_expected_percentiles() {
        let estimate = Estimate::new(0.0, 0.0, (0.0, 0.0), 5);
        let paths = vec![
            captured_path(0, 0.625),
            captured_path(1, 0.125),
            captured_path(2, 0.375),
            captured_path(3, 0.5),
            captured_path(4, 0.25),
        ];

        let estimate = apply_captured_path_statistics(
            MoneyEstimate::from_estimate(estimate, Currency::USD).unwrap(),
            &paths,
        )
        .expect("finite sorted path values");

        assert_eq!(estimate.median, Some(0.375));
        assert_eq!(estimate.percentile_25, Some(0.25));
        assert_eq!(estimate.percentile_75, Some(0.5));
        assert_eq!(estimate.min, Some(0.125));
        assert_eq!(estimate.max, Some(0.625));
    }

    #[test]
    fn test_apply_captured_path_statistics_interpolates_even_sample_percentiles() {
        let estimate = Estimate::new(0.0, 0.0, (0.0, 0.0), 4);
        let paths = vec![
            captured_path(0, 4.0),
            captured_path(1, 1.0),
            captured_path(2, 3.0),
            captured_path(3, 2.0),
        ];

        let estimate = apply_captured_path_statistics(
            MoneyEstimate::from_estimate(estimate, Currency::USD).unwrap(),
            &paths,
        )
        .expect("finite sorted path values");

        assert_eq!(estimate.median, Some(2.5));
        assert_eq!(estimate.percentile_25, Some(1.75));
        assert_eq!(estimate.percentile_75, Some(3.25));
    }
}
