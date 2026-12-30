//! Validate the complete report before exporting either long table.
//!
//! Equation and term key coefficients. One-based step and equation key
//! predictions. Repeated attributes carry coverage through host conversions
//! without parsing rendered sentences or rounding numeric measures.

use super::{estimates::invalid, types::*};
use finstack_quant_core::{
    Result,
    table::{
        TableColumn as Column, TableColumnData as Data, TableColumnRole as Role, TableEnvelope,
    },
};

impl ReportBand {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Confidence => "confidence",
            Self::Percentile => "percentile",
            Self::Credible => "credible",
            Self::Prediction => "prediction",
            Self::Unavailable => "unavailable",
        }
    }
}

impl ReportFit {
    /// Validate a stored report's numeric data and axes without refitting.
    ///
    /// The rendered strings are supplied by the original producer. Validation
    /// does not authenticate them or make untrusted markup safe to display.
    ///
    /// # Returns
    ///
    /// Unit if the stored arrays, axes, optional bounds and diagnostics
    /// pass the structural checks. The original fit and formatted output
    /// remain unchanged.
    ///
    /// # Errors
    ///
    /// Rejects malformed samples, diagnostics, coefficient or prediction rows,
    /// invalid coverage, and reports exceeding the model reporting limits.
    pub fn validate(&self) -> Result<()> {
        self.check_size(self.predictions.len())?;
        crate::check_level(self.level)?;
        self.validate_sample()?;
        self.validate_coefficients()?;
        self.validate_predictions()
    }

    fn validate_sample(&self) -> Result<()> {
        let n = self.n_obs;
        if self.model.trim().is_empty()
            || (!self.rows.is_empty() && self.rows.len() != n)
            || self.rank.is_some_and(|r| r == 0 || r > n)
            || self.residual_df.is_some_and(|df| df > n)
            || self
                .rank
                .zip(self.residual_df)
                .is_some_and(|(r, df)| r.checked_add(df) != Some(n))
            || self.reference_df == Some(0)
            || self.cutoff.is_some_and(|x| x < 0.)
            || self.spectral_radius.is_some_and(|x| x < 0.)
            || self.critical.is_some_and(|x| x < 0.)
        {
            return Err(invalid("inconsistent sample or model diagnostics"));
        }
        // Chronological ordering need not match the original input ordering.
        if !self.rows.is_sorted_by(|a, b| a < b) {
            let mut rows = self.rows.clone();
            rows.sort_unstable();
            if rows.windows(2).any(|pair| pair[0] == pair[1]) {
                return Err(invalid("duplicate retained row"));
            }
        }
        crate::check_finite(
            [
                self.cutoff,
                self.critical,
                self.spectral_radius,
                self.log_likelihood,
                self.null_log_likelihood,
                self.aic,
                self.bic,
                self.r_squared,
            ]
            .iter()
            .flatten(),
        )?;
        for (name, data, width) in [
            ("design", &self.design, self.terms.len()),
            ("response", &self.response, self.equations.len()),
            ("fitted", &self.fitted, self.equations.len()),
            ("residuals", &self.residuals, self.equations.len()),
            ("weights", &self.weights, 1),
        ] {
            if let Some(values) = data {
                if n.checked_mul(width) != Some(values.len()) {
                    return Err(invalid(&format!(
                        "{name} does not match retained sample axes"
                    )));
                }
                crate::check_finite(values)?;
            }
        }
        if self
            .weights
            .as_ref()
            .is_some_and(|w| w.iter().any(|&x| x <= 0.))
        {
            return Err(invalid("analytic weights must be positive"));
        }
        Ok(())
    }

    fn validate_coefficients(&self) -> Result<()> {
        let rows = &self.coefficients;
        if (self.coefficient_band == ReportBand::Percentile
            && (self.simultaneous || !matches!(self.model.as_str(), "quantile" | "robust")))
            || self.terms.len().checked_mul(self.equations.len()) != Some(rows.len())
        {
            return Err(invalid("one coefficient per term and equation is required"));
        }
        for (i, r) in rows.iter().enumerate() {
            crate::check_finite(
                [r.std_error, r.statistic, r.p_value, r.lower, r.upper]
                    .iter()
                    .flatten(),
            )?;
            if r.term != self.terms[i % self.terms.len()]
                || r.equation != self.equations[i / self.terms.len()]
                || !r.estimate.is_finite()
                || r.std_error.is_some_and(|se| se < 0.)
                || r.p_value.is_some_and(|p| !(0.0..=1.0).contains(&p))
                || r.statistic.is_some() != r.p_value.is_some()
                || (self.coefficient_band == ReportBand::Unavailable && r.lower.is_some())
                || r.lower.is_some() != r.upper.is_some()
                || r.lower > r.upper
                || (self.coefficient_band == ReportBand::Percentile
                    && (r.std_error.is_none() || r.lower.is_none() || r.statistic.is_some()))
                || (self.coefficient_band != ReportBand::Percentile
                    && (r.lower.is_some_and(|lo| lo > r.estimate)
                        || r.upper.is_some_and(|hi| hi < r.estimate)))
            {
                return Err(invalid("inconsistent coefficient axes or estimate"));
            }
        }
        Ok(())
    }

    fn finish(
        &self,
        mut columns: Vec<Column>,
        source: &str,
        band: ReportBand,
        n: usize,
    ) -> Result<TableEnvelope> {
        columns.extend([
            Column::float64("level", std::iter::repeat_n(self.level, n)).with_role(Role::Attribute),
            Column::new("band", Data::String(vec![band.label().into(); n]))
                .with_role(Role::Attribute),
            Column::new("simultaneous", Data::Boolean(vec![self.simultaneous; n]))
                .with_role(Role::Attribute),
        ]);
        TableEnvelope::new(columns, TableEnvelope::metadata_with_layout("long", source))
    }

    pub(super) fn tables(&self) -> Result<(TableEnvelope, TableEnvelope)> {
        self.validate()?;
        Ok((self.coefficient_table()?, self.prediction_table()?))
    }

    /// Export coefficient estimates, tests and intervals in equation and term order.
    ///
    /// # Returns
    ///
    /// A long `TableEnvelope` with source `econ.report.coefficients`.
    /// Each `equation` and `term` pair identifies one row in equation-major
    /// order. `estimate` is in coefficient units. Nullable measures are
    /// `std_error`, `statistic`, `p_value`, `lower` and `upper`. A null means
    /// the corresponding inference is unavailable. The attributes `level`,
    /// `band` and `simultaneous` repeat the table's coverage probability,
    /// interval interpretation and within-table adjustment on each row.
    /// See [`crate::report()`] for an example.
    ///
    /// # Errors
    ///
    /// Rejects any inconsistency in the stored report detected by [Self::validate].
    pub fn to_table(&self) -> Result<TableEnvelope> {
        self.validate()?;
        self.coefficient_table()
    }

    fn coefficient_table(&self) -> Result<TableEnvelope> {
        let rows = &self.coefficients;
        let value = |name: &str, f: fn(&ReportedCoefficient) -> Option<f64>| {
            Column::nullable_finite_f64(name, rows.iter().map(f)).with_role(Role::Measure)
        };
        self.finish(
            vec![
                Column::new(
                    "equation",
                    Data::String(rows.iter().map(|r| r.equation.clone()).collect()),
                )
                .with_role(Role::Dimension),
                Column::new(
                    "term",
                    Data::String(rows.iter().map(|r| r.term.clone()).collect()),
                )
                .with_role(Role::Dimension),
                Column::float64("estimate", rows.iter().map(|r| r.estimate))
                    .with_role(Role::Measure),
                value("std_error", |r| r.std_error),
                value("statistic", |r| r.statistic),
                value("p_value", |r| r.p_value),
                value("lower", |r| r.lower),
                value("upper", |r| r.upper),
            ],
            "econ.report.coefficients",
            self.coefficient_band,
            rows.len(),
        )
    }

    fn validate_predictions(&self) -> Result<()> {
        let rows = &self.predictions;
        let k = self.equations.len();
        if !rows.len().is_multiple_of(k)
            || (self.horizon != 0 && self.horizon.checked_mul(k) != Some(rows.len()))
            || rows.iter().enumerate().any(|(i, r)| {
                r.step != i / k + 1
                    || r.equation != self.equations[i % k]
                    || (self.prediction_band == ReportBand::Unavailable && r.lower.is_some())
                    || r.std_error.is_some_and(|se| se < 0.)
                    || r.lower.is_some() != r.upper.is_some()
                    || r.lower > r.upper
            })
        {
            return Err(invalid("inconsistent forecast step or equation order"));
        }
        for r in rows {
            crate::check_finite([r.estimate, r.std_error, r.lower, r.upper].iter().flatten())?;
        }
        Ok(())
    }

    /// Export forecast or new-row predictions in step and equation order.
    ///
    /// # Returns
    ///
    /// A long `TableEnvelope` with source `econ.report.predictions`.
    /// Rows are keyed by one-based `step` (forecast lead or new predictor
    /// row), then `equation`. Measures `estimate`, `std_error`, `lower` and
    /// `upper` are nullable in response units. Missing quantities stay null.
    /// The attributes `level`, `band` and `simultaneous` distinguish mean
    /// confidence bounds from predictive intervals and record coverage.
    /// Without predictions the table keeps its schema and has zero rows.
    ///
    /// # Errors
    ///
    /// Rejects any inconsistency in the stored report detected by [Self::validate].
    pub fn to_prediction_table(&self) -> Result<TableEnvelope> {
        self.validate()?;
        self.prediction_table()
    }

    fn prediction_table(&self) -> Result<TableEnvelope> {
        let rows = &self.predictions;
        let value = |name: &str, f: fn(&ReportedPrediction) -> Option<f64>| {
            Column::nullable_finite_f64(name, rows.iter().map(f)).with_role(Role::Measure)
        };
        self.finish(
            vec![
                Column::try_int64("step", rows.iter().map(|r| r.step))?.with_role(Role::Index),
                Column::new(
                    "equation",
                    Data::String(rows.iter().map(|r| r.equation.clone()).collect()),
                )
                .with_role(Role::Dimension),
                value("estimate", |r| r.estimate),
                value("std_error", |r| r.std_error),
                value("lower", |r| r.lower),
                value("upper", |r| r.upper),
            ],
            "econ.report.predictions",
            self.prediction_band,
            rows.len(),
        )
    }
}
