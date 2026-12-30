use super::{estimates::invalid, types::*};
use finstack_quant_core::{
    Result,
    table::{TableColumn as Column, TableColumnData as Data, TableEnvelope},
};

fn finish(
    mut columns: Vec<Column>,
    level: f64,
    simultaneous: bool,
    band: ReportBand,
    n: usize,
) -> Result<TableEnvelope> {
    crate::check_level(level)?;
    for column in &columns {
        if let Data::NullableFloat64(values) = &column.data {
            crate::check_finite(values.iter().flatten())?;
        }
    }
    let kind = match band {
        ReportBand::Confidence => "confidence",
        ReportBand::Percentile => "percentile",
        ReportBand::Credible => "credible",
        ReportBand::Prediction => "prediction",
        ReportBand::Unavailable => "unavailable",
    };
    columns.extend([
        Column::new("level", Data::Float64(vec![level; n])),
        Column::new("band", Data::String(vec![kind.into(); n])),
        Column::new("simultaneous", Data::Boolean(vec![simultaneous; n])),
    ]);
    TableEnvelope::new(columns, Default::default())
}

impl ReportFit {
    /// Export coefficient estimates, tests and intervals in equation and term order.
    ///
    /// # Errors
    ///
    /// Rejects invalid coverage, nonfinite statistics and inconsistent row counts.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let rows = &self.coefficients;
        crate::check_names(&self.terms, false)?;
        crate::check_names(&self.equations, false)?;
        if self.terms.is_empty()
            || self.equations.is_empty()
            || (self.coefficient_band == ReportBand::Percentile
                && (self.simultaneous || !matches!(self.model.as_str(), "quantile" | "robust")))
            || self.terms.len().checked_mul(self.equations.len()) != Some(rows.len())
        {
            return Err(invalid("one coefficient per term and equation is required"));
        }
        for (i, r) in rows.iter().enumerate() {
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
        let value = |name: &str, f: fn(&ReportedCoefficient) -> Option<f64>| {
            Column::new(name, Data::NullableFloat64(rows.iter().map(f).collect()))
        };
        finish(
            vec![
                Column::new(
                    "equation",
                    Data::String(rows.iter().map(|r| r.equation.clone()).collect()),
                ),
                Column::new(
                    "term",
                    Data::String(rows.iter().map(|r| r.term.clone()).collect()),
                ),
                Column::new(
                    "estimate",
                    Data::Float64(rows.iter().map(|r| r.estimate).collect()),
                ),
                value("std_error", |r| r.std_error),
                value("statistic", |r| r.statistic),
                value("p_value", |r| r.p_value),
                value("lower", |r| r.lower),
                value("upper", |r| r.upper),
            ],
            self.level,
            self.simultaneous,
            self.coefficient_band,
            rows.len(),
        )
    }
    /// Export forecast or new-row predictions in step and equation order.
    ///
    /// # Errors
    ///
    /// Rejects malformed step and equation axes or invalid coverage.
    pub fn to_prediction_table(&self) -> Result<TableEnvelope> {
        let rows = &self.predictions;
        let k = self.equations.len();
        crate::check_names(&self.equations, false)?;
        if k == 0
            || !rows.len().is_multiple_of(k)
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
        let value = |name: &str, f: fn(&ReportedPrediction) -> Option<f64>| {
            Column::new(name, Data::NullableFloat64(rows.iter().map(f).collect()))
        };
        finish(
            vec![
                Column::new(
                    "step",
                    Data::Int64(rows.iter().map(|r| r.step as i64).collect()),
                ),
                Column::new(
                    "equation",
                    Data::String(rows.iter().map(|r| r.equation.clone()).collect()),
                ),
                value("estimate", |r| r.estimate),
                value("std_error", |r| r.std_error),
                value("lower", |r| r.lower),
                value("upper", |r| r.upper),
            ],
            self.level,
            self.simultaneous,
            self.prediction_band,
            rows.len(),
        )
    }
}
