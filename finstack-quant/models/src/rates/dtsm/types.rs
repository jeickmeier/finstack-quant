//! Shared types for dynamic term structure models.
//!
//! Yield panel data, factor time series, and forecast results used by DTSM
//! estimators.

use finstack_quant_core::validation::validate_sorted_strict;
use nalgebra::DMatrix;
use serde::{Deserialize, Serialize};

/// Check the shared positive, finite, strictly ascending tenor-grid invariant.
///
/// # Arguments
///
/// * `tenors` - Nonempty maturity coordinates in years, in their serialized or input order.
pub(super) fn validate_tenors(tenors: &[f64]) -> finstack_quant_core::Result<()> {
    if tenors.is_empty() {
        return Err(finstack_quant_core::Error::Validation(
            "Tenor grid must not be empty".into(),
        ));
    }
    for (i, &tenor) in tenors.iter().enumerate() {
        if !tenor.is_finite() || tenor <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Tenor at index {i} must be positive and finite, got {tenor}"
            )));
        }
        if i > 0 && tenor <= tenors[i - 1] {
            return Err(finstack_quant_core::Error::Validation(
                "Tenor grid must be strictly ascending".into(),
            ));
        }
    }
    Ok(())
}

pub(super) fn rows_to_dmatrix(
    rows: &[Vec<f64>],
    label: &str,
) -> finstack_quant_core::Result<DMatrix<f64>> {
    if rows.is_empty() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{label} must not be empty"
        )));
    }

    let nrows = rows.len();
    let ncols = rows[0].len();
    for (i, row) in rows.iter().enumerate() {
        if row.len() != ncols {
            return Err(finstack_quant_core::Error::Validation(format!(
                "{label}: row {i} has length {} but expected {ncols} (first row)",
                row.len()
            )));
        }
    }

    if nrows as u128 * ncols as u128 * size_of::<f64>() as u128
        > finstack_quant_core::math::MAX_WORKSPACE_BYTES as u128
    {
        return Err(finstack_quant_core::Error::Validation(format!(
            "{label} matrix exceeds the workspace limit"
        )));
    }
    let mut matrix = DMatrix::zeros(nrows, ncols);
    for (i, row) in rows.iter().enumerate() {
        for (j, &value) in row.iter().enumerate() {
            matrix[(i, j)] = value;
        }
    }
    Ok(matrix)
}

/// Require one observation per declared slot. No dates are synthesized.
pub(super) fn check_cadence(
    cadence: &str,
    dates: Option<&[finstack_quant_core::dates::Date]>,
    rows: usize,
) -> finstack_quant_core::Result<()> {
    use finstack_quant_core::{
        Error,
        dates::{PeriodCalendar, PeriodId, PeriodKind, calendar_by_id_strict},
    };
    let invalid = || {
        Error::Validation(format!(
            "observation cadence {cadence:?} requires consecutive aligned observations, with indexed reserved for undated rows"
        ))
    };
    let Some(dates) = dates else {
        return if cadence == "indexed" {
            Ok(())
        } else {
            Err(invalid())
        };
    };
    if dates.len() != rows || dates.is_empty() || dates.windows(2).any(|p| p[0] >= p[1]) {
        return Err(invalid());
    }
    if let Some(id) = cadence.strip_prefix("business:") {
        let calendar = calendar_by_id_strict(id)?;
        for (i, &date) in dates.iter().enumerate() {
            if !calendar.is_business_day(date)?
                || (i > 0 && calendar.count_business_days(dates[i - 1], date)? != 1)
            {
                return Err(invalid());
            }
        }
    } else {
        if cadence == "indexed" {
            return Err(invalid());
        }
        let kind = cadence.parse::<PeriodKind>()?;
        let mut prior = PeriodId::from_date(dates[0], kind, None)?;
        for &date in &dates[1..] {
            let current = PeriodId::from_date(date, kind, None)?;
            if prior.shift(1, PeriodCalendar::Gregorian)? != current {
                return Err(invalid());
            }
            prior = current;
        }
    }
    Ok(())
}

/// A panel of yield observations: rows = dates, columns = tenors.
///
/// Yields are continuously compounded zero rates.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RawYieldPanel")]
#[schemars(!try_from)]
pub struct YieldPanel {
    /// Yield matrix: T rows (dates) x N columns (tenors).
    /// Entry (t, i) is the zero rate at observation t for tenor i.
    #[schemars(with = "(Vec<f64>, usize, usize)")]
    pub(super) yields: DMatrix<f64>,
    /// Tenor grid in years, length N. Must be sorted ascending, all > 0.
    pub(super) tenors: Vec<f64>,
    /// Observation dates (optional, for labeling). Length T if provided.
    #[schemars(with = "Option<Vec<finstack_quant_core::wire::DateWire>>")]
    pub(super) dates: Option<Vec<finstack_quant_core::dates::Date>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawYieldPanel {
    yields: DMatrix<f64>,
    tenors: Vec<f64>,
    dates: Option<Vec<finstack_quant_core::dates::Date>>,
}

impl TryFrom<RawYieldPanel> for YieldPanel {
    type Error = finstack_quant_core::Error;

    fn try_from(raw: RawYieldPanel) -> finstack_quant_core::Result<Self> {
        Self::new(raw.yields, raw.tenors, raw.dates)
    }
}

impl YieldPanel {
    /// Parse a numeric or tenor column label (such as `"2.0"` or `"5Y"`) into years.
    ///
    /// Accepts decimal year strings directly, falling back to
    /// [`finstack_quant_core::dates::Tenor::parse`] converted via
    /// [`finstack_quant_core::dates::Tenor::to_years_approx`].
    ///
    /// # Arguments
    ///
    /// * `label` - Column header representing a tenor in years or standard tenor notation.
    ///
    /// # Errors
    ///
    /// Returns a validation error if `label` is neither a finite number nor a valid tenor.
    pub fn parse_tenor_label(label: &str) -> finstack_quant_core::Result<f64> {
        if let Ok(value) = label.parse::<f64>()
            && value.is_finite()
        {
            return Ok(value);
        }
        finstack_quant_core::dates::Tenor::parse(label).map(|tenor| tenor.to_years_approx())
    }

    /// Construct a yield panel from row-major yield observations.
    ///
    /// `yield_rows[date_idx][tenor_idx]` is converted into a matrix
    /// and validated through [`Self::new`].
    ///
    /// # Arguments
    ///
    /// * `tenors` - Positive, strictly ascending maturity coordinates in years; each value
    ///   corresponds to one column in `yield_rows`.
    /// * `yield_rows` - Row-major, continuously compounded zero rates as decimals, with one
    ///   row per observation and one column per tenor.
    /// * `dates` - Optional observation dates, with one date per yield row when provided.
    ///
    /// # Returns
    ///
    /// A validated yield panel containing the rates, tenor grid, and optional date labels.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the rows are empty or ragged, there are fewer than two
    /// observations, a row width does not match the tenor count, a tenor is non-finite,
    /// non-positive, or not strictly ascending, a yield is non-finite, or the supplied date
    /// count does not match the number of rows or the dates fail to increase strictly.
    pub fn from_rows(
        tenors: Vec<f64>,
        yield_rows: Vec<Vec<f64>>,
        dates: Option<Vec<finstack_quant_core::dates::Date>>,
    ) -> finstack_quant_core::Result<Self> {
        let yields = rows_to_dmatrix(&yield_rows, "yield_rows")?;
        Self::new(yields, tenors, dates)
    }

    /// Construct and validate a yield panel.
    ///
    /// # Errors
    /// - Tenor grid not sorted ascending or contains non-positive values
    /// - Yield matrix column count does not match tenor grid length
    /// - Fewer than 2 observations (rows)
    /// - Any yield value is non-finite
    ///
    /// # Arguments
    ///
    /// * `yields` - Finite continuously compounded zero rates as annual decimals.
    ///   Rows follow observation order and each column corresponds to one tenor.
    /// * `tenors` - Strictly ordered tenor coordinates in year-fraction units.
    /// * `dates` - Ascending observation dates aligned with the series or panel rows
    pub fn new(
        yields: DMatrix<f64>,
        tenors: Vec<f64>,
        dates: Option<Vec<finstack_quant_core::dates::Date>>,
    ) -> finstack_quant_core::Result<Self> {
        validate_tenors(&tenors)?;

        if yields.ncols() != tenors.len() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Yield matrix has {} columns but tenor grid has {} entries",
                yields.ncols(),
                tenors.len()
            )));
        }
        if yields.nrows() < 2 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Need at least 2 observations, got {}",
                yields.nrows()
            )));
        }

        if let Some(d) = dates.as_ref().filter(|d| d.len() != yields.nrows()) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Dates vector has length {} but yield matrix has {} rows",
                d.len(),
                yields.nrows()
            )));
        }

        if let Some(dates) = &dates {
            validate_sorted_strict(dates, "YieldPanel observation dates")?;
        }
        for r in 0..yields.nrows() {
            for c in 0..yields.ncols() {
                if !yields[(r, c)].is_finite() {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Non-finite yield at row {r}, col {c}: {}",
                        yields[(r, c)]
                    )));
                }
            }
        }

        Ok(Self {
            yields,
            tenors,
            dates,
        })
    }

    /// Continuously compounded annual decimal yields by observation and tenor.
    #[must_use]
    pub fn yields(&self) -> &DMatrix<f64> {
        &self.yields
    }

    /// Ordered maturity years aligned with yield columns.
    #[must_use]
    pub fn tenors(&self) -> &[f64] {
        &self.tenors
    }

    /// Original ordered observations, absent for positional data.
    #[must_use]
    pub fn dates(&self) -> Option<&[finstack_quant_core::dates::Date]> {
        self.dates.as_deref()
    }

    /// Number of observation dates.
    #[must_use]
    pub fn num_dates(&self) -> usize {
        self.yields.nrows()
    }

    /// Number of tenors.
    #[must_use]
    pub fn num_tenors(&self) -> usize {
        self.tenors.len()
    }

    /// Compute first differences of yields (T-1 x N matrix).
    pub fn yield_changes(&self) -> finstack_quant_core::Result<DMatrix<f64>> {
        let t = self.yields.nrows();
        let n = self.yields.ncols();
        let mut changes = DMatrix::zeros(t - 1, n);
        for i in 0..(t - 1) {
            for j in 0..n {
                let change = self.yields[(i + 1, j)] - self.yields[(i, j)];
                if !change.is_finite() {
                    return Err(finstack_quant_core::Error::Internal(format!(
                        "unrepresentable yield change at interval {i}, tenor {j}"
                    )));
                }
                changes[(i, j)] = change;
            }
        }
        Ok(changes)
    }
}

/// Time series of extracted Nelson-Siegel factors.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RawFactorTimeSeries")]
#[schemars(!try_from)]
// Require the key without stripping the null branch from the mean's schema.
#[schemars(extend("required" = ["factors", "residuals", "r_squared", "r_squared_avg"]))]
pub struct FactorTimeSeries {
    /// Observation dates copied from the source [`YieldPanel`] (length T)
    /// when the panel carried them; `None` for unlabeled panels.
    #[schemars(with = "Option<Vec<finstack_quant_core::wire::DateWire>>")]
    pub dates: Option<Vec<finstack_quant_core::dates::Date>>,
    /// Factor matrix: T rows x 3 columns [beta1, beta2, beta3].
    /// beta1 = level, beta2 = slope, beta3 = curvature.
    #[schemars(with = "(Vec<f64>, usize, usize)")]
    pub factors: DMatrix<f64>,
    /// Residuals from OLS factor extraction: T x N.
    #[schemars(with = "(Vec<f64>, usize, usize)")]
    pub residuals: DMatrix<f64>,
    /// Time-series R-squared per tenor. A constant observed tenor has no score.
    pub r_squared: Vec<Option<f64>>,
    /// Unweighted mean when every tenor has a defined score.
    pub r_squared_avg: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFactorTimeSeries {
    dates: Option<Vec<finstack_quant_core::dates::Date>>,
    factors: DMatrix<f64>,
    residuals: DMatrix<f64>,
    r_squared: Vec<Option<f64>>,
    #[serde(deserialize_with = "Option::<f64>::deserialize")]
    r_squared_avg: Option<f64>,
}

impl TryFrom<RawFactorTimeSeries> for FactorTimeSeries {
    type Error = finstack_quant_core::Error;

    fn try_from(raw: RawFactorTimeSeries) -> finstack_quant_core::Result<Self> {
        let value = Self {
            dates: raw.dates,
            factors: raw.factors,
            residuals: raw.residuals,
            r_squared: raw.r_squared,
            r_squared_avg: raw.r_squared_avg,
        };
        value.validate()?;
        Ok(value)
    }
}

impl FactorTimeSeries {
    pub(super) fn mean_score(scores: &[Option<f64>]) -> finstack_quant_core::Result<Option<f64>> {
        if scores.iter().any(Option::is_none) {
            return Ok(None);
        }
        let n = scores.len() as f64;
        finstack_quant_core::math::summation::neumaier_sum(
            scores.iter().flatten().map(|score| score / n),
        )
        .map(Some)
    }

    pub(super) fn validate(&self) -> finstack_quant_core::Result<()> {
        let observations = self.factors.nrows();
        if let Some(dates) = &self.dates {
            validate_sorted_strict(dates, "FactorTimeSeries observation dates")?;
        }
        if observations < 2
            || self.factors.ncols() != 3
            || self.residuals.nrows() != observations
            || self.residuals.ncols() < 3
            || self.r_squared.len() != self.residuals.ncols()
            || self
                .dates
                .as_ref()
                .is_some_and(|dates| dates.len() != observations)
        {
            return Err(finstack_quant_core::Error::Validation(
                "FactorTimeSeries must have at least two aligned observations, three factor columns, and one residual/R-squared column per tenor".into(),
            ));
        }
        if self
            .factors
            .iter()
            .chain(self.residuals.iter())
            .any(|v| !v.is_finite())
            || self
                .r_squared
                .iter()
                .flatten()
                .any(|v| !v.is_finite() || *v > 1.0)
            || self.r_squared_avg != Self::mean_score(&self.r_squared)?
        {
            return Err(finstack_quant_core::Error::Validation(
                "FactorTimeSeries requires finite values and consistent tenor scores and mean"
                    .into(),
            ));
        }
        // Identical factor rows imply identical fitted curves. For a tenor
        // whose residual also never changes, the observed yield is constant
        // regardless of the loading matrix. Its score must be absent.
        let constant = |values: &[f64]| values.iter().all(|x| (*x - values[0]).abs() == 0.0);
        if self
            .factors
            .column_iter()
            .all(|col| constant(col.as_slice()))
            && self
                .residuals
                .column_iter()
                .zip(&self.r_squared)
                .any(|(col, score)| score.is_some() && constant(col.as_slice()))
        {
            return Err(finstack_quant_core::Error::Validation(
                "FactorTimeSeries requires null scores for constant tenors".into(),
            ));
        }
        Ok(())
    }

    /// Number of observation dates (rows of the factor matrix).
    #[must_use]
    pub fn num_dates(&self) -> usize {
        self.factors.nrows()
    }
}

/// h-step ahead yield curve forecast with confidence bands.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RawYieldForecast")]
#[schemars(!try_from)]
pub struct YieldForecast {
    /// Forecast horizon in periods.
    pub horizon: usize,
    /// Point forecast: zero rates at each tenor (length N).
    pub yields: Vec<f64>,
    /// Tenor grid (length N).
    pub tenors: Vec<f64>,
    /// Factor point forecast [beta1, beta2, beta3].
    pub factors: [f64; 3],
    /// 95% confidence band lower bound per tenor (length N).
    pub lower_95: Vec<f64>,
    /// 95% confidence band upper bound per tenor (length N).
    pub upper_95: Vec<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawYieldForecast {
    horizon: usize,
    yields: Vec<f64>,
    tenors: Vec<f64>,
    factors: [f64; 3],
    lower_95: Vec<f64>,
    upper_95: Vec<f64>,
}

impl TryFrom<RawYieldForecast> for YieldForecast {
    type Error = finstack_quant_core::Error;

    fn try_from(raw: RawYieldForecast) -> finstack_quant_core::Result<Self> {
        validate_tenors(&raw.tenors)?;
        let n = raw.tenors.len();
        if raw.horizon == 0
            || u32::try_from(raw.horizon).is_err()
            || raw.yields.len() != n
            || raw.lower_95.len() != n
            || raw.upper_95.len() != n
        {
            return Err(finstack_quant_core::Error::Validation(
                "YieldForecast requires a positive horizon and aligned yields, tenors, and confidence bands".into(),
            ));
        }
        if raw
            .yields
            .iter()
            .chain(raw.factors.iter())
            .chain(raw.lower_95.iter())
            .chain(raw.upper_95.iter())
            .any(|v| !v.is_finite())
        {
            return Err(finstack_quant_core::Error::Validation(
                "YieldForecast values must be finite".into(),
            ));
        }
        if (0..n).any(|i| raw.lower_95[i] > raw.yields[i] || raw.yields[i] > raw.upper_95[i]) {
            return Err(finstack_quant_core::Error::Validation(
                "YieldForecast confidence bands must contain the point forecasts".into(),
            ));
        }
        Ok(Self {
            horizon: raw.horizon,
            yields: raw.yields,
            tenors: raw.tenors,
            factors: raw.factors,
            lower_95: raw.lower_95,
            upper_95: raw.upper_95,
        })
    }
}

impl YieldPanel {
    /// Export the yield panel as a wide table with optional `date` column and one column per tenor.
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        let mut columns = Vec::with_capacity(self.tenors.len() + usize::from(self.dates.is_some()));
        if let Some(dates) = &self.dates {
            columns.push(TableColumn::new(
                "date",
                TableColumnData::Date(dates.clone()),
            ));
        }
        for (j, tenor) in self.tenors.iter().enumerate() {
            let column: Vec<f64> = (0..self.num_dates()).map(|i| self.yields[(i, j)]).collect();
            columns.push(TableColumn::new(
                tenor.to_string(),
                TableColumnData::Float64(column),
            ));
        }
        TableEnvelope::new(columns, Default::default())
    }
}

impl FactorTimeSeries {
    /// Export extracted Nelson-Siegel factors (`level`, `slope`, `curvature`) with optional `date` column.
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        let factor_col = |k: usize| -> Vec<f64> {
            (0..self.factors.nrows())
                .map(|i| self.factors[(i, k)])
                .collect()
        };
        let mut columns = Vec::with_capacity(3 + usize::from(self.dates.is_some()));
        if let Some(dates) = &self.dates {
            columns.push(TableColumn::new(
                "date",
                TableColumnData::Date(dates.clone()),
            ));
        }
        columns.push(TableColumn::float64("level", factor_col(0)));
        columns.push(TableColumn::float64("slope", factor_col(1)));
        columns.push(TableColumn::float64("curvature", factor_col(2)));
        TableEnvelope::new(columns, Default::default())
    }
}

impl YieldForecast {
    /// Export point forecasts and 95% confidence bands across tenors (`tenor`, `yield`, `lower_95`, `upper_95`).
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableEnvelope};
        TableEnvelope::new(
            vec![
                TableColumn::float64("tenor", self.tenors.clone()),
                TableColumn::float64("yield", self.yields.clone()),
                TableColumn::float64("lower_95", self.lower_95.clone()),
                TableColumn::float64("upper_95", self.upper_95.clone()),
            ],
            Default::default(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::Date;
    use time::Month;

    fn panel() -> DMatrix<f64> {
        DMatrix::from_row_slice(2, 2, &[0.01, 0.02, 0.011, 0.021])
    }

    fn date(day: u8) -> Date {
        Date::from_calendar_date(2025, Month::January, day).expect("valid test date")
    }

    #[test]
    fn tenor_labels_reject_nonfinite_and_non_rust_numbers() {
        for label in ["1_0", "NaN", "inf", "-inf"] {
            assert!(YieldPanel::parse_tenor_label(label).is_err());
        }
    }

    #[test]
    fn yield_panel_new_rejects_invalid_inputs() {
        assert!(YieldPanel::new(panel(), vec![2.0, 1.0], None).is_err());
        assert!(YieldPanel::new(panel(), vec![1.0, -2.0], None).is_err());
        assert!(YieldPanel::new(panel(), vec![1.0], None).is_err());

        let one_row = DMatrix::from_row_slice(1, 2, &[0.01, 0.02]);
        assert!(YieldPanel::new(one_row, vec![1.0, 2.0], None).is_err());

        assert!(YieldPanel::new(panel(), vec![1.0, 2.0], Some(vec![date(1)])).is_err());

        for dates in [vec![date(1), date(1)], vec![date(2), date(1)]] {
            assert!(YieldPanel::new(panel(), vec![1.0, 2.0], Some(dates)).is_err());
        }

        let with_nan = DMatrix::from_row_slice(2, 2, &[0.01, f64::NAN, 0.011, 0.021]);
        assert!(YieldPanel::new(with_nan, vec![1.0, 2.0], None).is_err());
    }

    #[test]
    fn yield_panel_from_rows_builds_valid_panel() {
        let panel = YieldPanel::from_rows(
            vec![1.0, 2.0],
            vec![vec![0.01, 0.02], vec![0.011, 0.021]],
            Some(vec![date(1), date(2)]),
        )
        .expect("valid rows should build");

        assert_eq!(panel.num_dates(), 2);
        assert_eq!(panel.num_tenors(), 2);
        assert_eq!(panel.yields[(1, 1)], 0.021);
    }

    #[test]
    fn yield_panel_from_rows_rejects_ragged_rows() {
        let err = YieldPanel::from_rows(vec![1.0, 2.0], vec![vec![0.01, 0.02], vec![0.011]], None)
            .expect_err("ragged rows should be rejected");

        assert!(err.to_string().contains("row 1"), "unexpected error: {err}");
    }
}
