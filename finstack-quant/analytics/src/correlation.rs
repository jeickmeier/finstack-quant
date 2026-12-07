//! Common-sample Pearson correlation and its validated result carrier.

use finstack_quant_core::dates::Date;
use finstack_quant_core::math::linalg::validate_correlation_matrix;
use finstack_quant_core::math::summation::neumaier_sum;
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize, Serializer};
use std::collections::HashSet;

/// A finite common-sample Pearson matrix with its observation provenance.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(try_from = "CorrelationWire", deny_unknown_fields)]
#[cfg_attr(feature = "json-schema", schemars(!try_from, deny_unknown_fields))]
pub struct CorrelationResult {
    /// Ordered unique ticker labels for both matrix axes.
    pub tickers: Vec<String>,
    /// Symmetric positive-semidefinite Pearson matrix, with exact unit diagonal.
    pub matrix: Vec<Vec<f64>>,
    /// Number of shared return observations used for every entry.
    pub n_obs: usize,
    /// First included return-ending date, excluding the initial wealth date.
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub start_date: Date,
    /// Last included return-ending date.
    #[cfg_attr(
        feature = "json-schema",
        schemars(with = "finstack_quant_core::wire::DateWire")
    )]
    pub end_date: Date,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CorrelationWire {
    tickers: Vec<String>,
    matrix: Vec<Vec<f64>>,
    n_obs: usize,
    start_date: Date,
    end_date: Date,
}

#[derive(Serialize)]
struct CorrelationWireRef<'a> {
    tickers: &'a [String],
    matrix: &'a [Vec<f64>],
    n_obs: usize,
    start_date: Date,
    end_date: Date,
}

impl CorrelationResult {
    /// Construct a validated common-sample correlation result.
    ///
    /// # Arguments
    ///
    /// * `tickers` - Nonempty unique ticker labels in matrix-axis order.
    /// * `matrix` - Complete square finite Pearson matrix in `tickers` order;
    ///   entries must lie in `[-1, 1]`, mirror exactly and have unit diagonals.
    /// * `n_obs` - Shared return-observation count, at least two and no greater
    ///   than the inclusive number of calendar days between the date bounds.
    /// * `start_date` - First shared return-ending date, strictly before `end_date`.
    /// * `end_date` - Last shared return-ending date.
    ///
    /// # Errors
    ///
    /// Returns a validation error for malformed labels, dimensions, coefficients,
    /// numerical PSD, observation count or chronological date bounds.
    pub fn new(
        tickers: Vec<String>,
        matrix: Vec<Vec<f64>>,
        n_obs: usize,
        start_date: Date,
        end_date: Date,
    ) -> Result<Self> {
        let result = Self {
            tickers,
            matrix,
            n_obs,
            start_date,
            end_date,
        };
        result.validate()?;
        Ok(result)
    }

    fn validate(&self) -> Result<()> {
        let n = self.tickers.len();
        validate_tickers(&self.tickers)?;
        let days = (self.end_date - self.start_date).whole_days();
        if days <= 0 || self.n_obs < 2 || self.n_obs as u128 > (days as u128 + 1) {
            return Err(Error::Validation(
                "correlation observation count and date bounds disagree".into(),
            ));
        }
        if self.matrix.len() != n || self.matrix.iter().any(|row| row.len() != n) {
            return Err(Error::Validation(
                "correlation matrix dimensions must match tickers".into(),
            ));
        }
        let mut flat = Vec::with_capacity(n * n);
        for (i, row) in self.matrix.iter().enumerate() {
            for (j, &value) in row.iter().enumerate() {
                if !value.is_finite()
                    || !(-1.0..=1.0).contains(&value)
                    || (i == j && value.to_bits() != 1.0_f64.to_bits())
                    || (j < i && value.to_bits() != self.matrix[j][i].to_bits())
                {
                    return Err(Error::Validation("correlation matrix requires finite bounded symmetric entries and unit diagonals".into()));
                }
                flat.push(value);
            }
        }
        validate_correlation_matrix(&flat, n)
            .map_err(|error| Error::Validation(format!("invalid correlation matrix: {error}")))
    }
}

impl TryFrom<CorrelationWire> for CorrelationResult {
    type Error = Error;

    fn try_from(wire: CorrelationWire) -> Result<Self> {
        Self::new(
            wire.tickers,
            wire.matrix,
            wire.n_obs,
            wire.start_date,
            wire.end_date,
        )
    }
}

impl Serialize for CorrelationResult {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        self.validate().map_err(serde::ser::Error::custom)?;
        CorrelationWireRef {
            tickers: &self.tickers,
            matrix: &self.matrix,
            n_obs: self.n_obs,
            start_date: self.start_date,
            end_date: self.end_date,
        }
        .serialize(serializer)
    }
}

fn validate_tickers(tickers: &[String]) -> Result<()> {
    let n = tickers.len();
    if n == 0 {
        return Err(Error::Validation(
            "correlation tickers must be nonempty and unique".into(),
        ));
    }
    if n <= 16 {
        if tickers
            .iter()
            .enumerate()
            .any(|(i, label)| label.trim().is_empty() || tickers[..i].contains(label))
        {
            return Err(Error::Validation(
                "correlation tickers must be nonempty and unique".into(),
            ));
        }
    } else {
        let mut seen = HashSet::with_capacity(n);
        for label in tickers {
            if label.trim().is_empty() || !seen.insert(label.as_str()) {
                return Err(Error::Validation(
                    "correlation tickers must be nonempty and unique".into(),
                ));
            }
        }
    }
    Ok(())
}

#[inline]
fn sum_4way(values: &[f64]) -> f64 {
    let mut s0 = 0.0_f64;
    let mut s1 = 0.0_f64;
    let mut s2 = 0.0_f64;
    let mut s3 = 0.0_f64;
    let chunks = values.chunks_exact(4);
    let rem = chunks.remainder();
    for c in chunks {
        s0 += c[0];
        s1 += c[1];
        s2 += c[2];
        s3 += c[3];
    }
    for &v in rem {
        s0 += v;
    }
    (s0 + s1) + (s2 + s3)
}

#[inline]
fn dot_4way(xs: &[f64], ys: &[f64]) -> f64 {
    let len = xs.len().min(ys.len());
    let xs = &xs[..len];
    let ys = &ys[..len];
    let mut s0 = 0.0_f64;
    let mut s1 = 0.0_f64;
    let mut s2 = 0.0_f64;
    let mut s3 = 0.0_f64;
    let mut xc = xs.chunks_exact(4);
    let mut yc = ys.chunks_exact(4);
    for (x, y) in (&mut xc).zip(&mut yc) {
        s0 += x[0] * y[0];
        s1 += x[1] * y[1];
        s2 += x[2] * y[2];
        s3 += x[3] * y[3];
    }
    for (&x, &y) in xc.remainder().iter().zip(yc.remainder()) {
        s0 += x * y;
    }
    (s0 + s1) + (s2 + s3)
}

#[inline]
fn gram_4x4_tile(a: [&[f64]; 4], b: [&[f64]; 4], t: usize) -> [[f64; 4]; 4] {
    let a0 = &a[0][..t];
    let a1 = &a[1][..t];
    let a2 = &a[2][..t];
    let a3 = &a[3][..t];
    let b0 = &b[0][..t];
    let b1 = &b[1][..t];
    let b2 = &b[2][..t];
    let b3 = &b[3][..t];

    let mut c = [[0.0_f64; 4]; 4];
    let mut k = 0;
    while k + 4 <= t {
        let x0 = [a0[k], a0[k + 1], a0[k + 2], a0[k + 3]];
        let x1 = [a1[k], a1[k + 1], a1[k + 2], a1[k + 3]];
        let x2 = [a2[k], a2[k + 1], a2[k + 2], a2[k + 3]];
        let x3 = [a3[k], a3[k + 1], a3[k + 2], a3[k + 3]];
        let y0 = [b0[k], b0[k + 1], b0[k + 2], b0[k + 3]];
        let y1 = [b1[k], b1[k + 1], b1[k + 2], b1[k + 3]];
        let y2 = [b2[k], b2[k + 1], b2[k + 2], b2[k + 3]];
        let y3 = [b3[k], b3[k + 1], b3[k + 2], b3[k + 3]];
        for lane in 0..4 {
            let y0l = y0[lane];
            let y1l = y1[lane];
            let y2l = y2[lane];
            let y3l = y3[lane];
            c[0][0] += x0[lane] * y0l;
            c[0][1] += x0[lane] * y1l;
            c[0][2] += x0[lane] * y2l;
            c[0][3] += x0[lane] * y3l;
            c[1][0] += x1[lane] * y0l;
            c[1][1] += x1[lane] * y1l;
            c[1][2] += x1[lane] * y2l;
            c[1][3] += x1[lane] * y3l;
            c[2][0] += x2[lane] * y0l;
            c[2][1] += x2[lane] * y1l;
            c[2][2] += x2[lane] * y2l;
            c[2][3] += x2[lane] * y3l;
            c[3][0] += x3[lane] * y0l;
            c[3][1] += x3[lane] * y1l;
            c[3][2] += x3[lane] * y2l;
            c[3][3] += x3[lane] * y3l;
        }
        k += 4;
    }
    while k < t {
        let (x0, x1, x2, x3) = (a0[k], a1[k], a2[k], a3[k]);
        let (y0, y1, y2, y3) = (b0[k], b1[k], b2[k], b3[k]);
        c[0][0] += x0 * y0;
        c[0][1] += x0 * y1;
        c[0][2] += x0 * y2;
        c[0][3] += x0 * y3;
        c[1][0] += x1 * y0;
        c[1][1] += x1 * y1;
        c[1][2] += x1 * y2;
        c[1][3] += x1 * y3;
        c[2][0] += x2 * y0;
        c[2][1] += x2 * y1;
        c[2][2] += x2 * y2;
        c[2][3] += x2 * y3;
        c[3][0] += x3 * y0;
        c[3][1] += x3 * y1;
        c[3][2] += x3 * y2;
        c[3][3] += x3 * y3;
        k += 1;
    }
    c
}

fn unit_centered_into(values: &[f64], out: &mut [f64]) -> Result<()> {
    let anchor = values[0];
    let scale = values
        .iter()
        .map(|&value| (value - anchor).abs())
        .fold(0.0, f64::max);
    if scale <= 0.0 {
        return Err(Error::Validation(
            "correlation is undefined for a constant common-sample column".into(),
        ));
    }
    if !scale.is_finite() {
        return Err(Error::Internal(
            "correlation centering exceeded the numeric range".into(),
        ));
    }
    for (dst, &value) in out.iter_mut().zip(values) {
        *dst = (value - anchor) / scale;
    }
    let inv_t = 1.0 / (values.len() as f64);
    let mean = sum_4way(out) * inv_t;
    let mut ss0 = 0.0_f64;
    let mut ss1 = 0.0_f64;
    let mut ss2 = 0.0_f64;
    let mut ss3 = 0.0_f64;
    let mut chunks = out.chunks_exact_mut(4);
    for c in &mut chunks {
        let d0 = c[0] - mean;
        let d1 = c[1] - mean;
        let d2 = c[2] - mean;
        let d3 = c[3] - mean;
        c[0] = d0;
        c[1] = d1;
        c[2] = d2;
        c[3] = d3;
        ss0 += d0 * d0;
        ss1 += d1 * d1;
        ss2 += d2 * d2;
        ss3 += d3 * d3;
    }
    for c in chunks.into_remainder() {
        let d = *c - mean;
        *c = d;
        ss0 += d * d;
    }
    let norm = ((ss0 + ss1) + (ss2 + ss3)).sqrt();
    if !norm.is_finite() || norm <= 0.0 {
        return Err(Error::Internal(
            "correlation normalization failed for a varying column".into(),
        ));
    }
    let inv_norm = 1.0 / norm;
    for value in out.iter_mut() {
        *value *= inv_norm;
    }
    Ok(())
}

pub(crate) fn estimate(
    tickers: &[String],
    columns: &[&[f64]],
    dates: &[Date],
) -> Result<CorrelationResult> {
    let t = dates.len();
    if t < 2 || tickers.is_empty() {
        return Err(Error::Validation(
            "correlation requires at least two common observations and one ticker".into(),
        ));
    }
    if columns.len() != tickers.len()
        || columns
            .iter()
            .any(|column| column.len() != t || column.iter().any(|value| !value.is_finite()))
    {
        return Err(Error::Validation(
            "correlation requires matched finite common-sample columns".into(),
        ));
    }
    validate_tickers(tickers)?;
    let n = tickers.len();
    let days = (dates[t - 1] - dates[0]).whole_days();
    if days <= 0 || t as u128 > (days as u128 + 1) {
        return Err(Error::Validation(
            "correlation observation count and date bounds disagree".into(),
        ));
    }

    let mut unit_buf = vec![0.0_f64; n * t];
    for (i, column) in columns.iter().enumerate() {
        unit_centered_into(column, &mut unit_buf[i * t..(i + 1) * t])?;
    }

    let mut flat = vec![0.0_f64; n * n];
    // Blocked 4x4 upper-triangular Gram accumulation over unit-centered columns.
    let mut bi = 0;
    while bi + 4 <= n {
        let i0 = bi;
        let i1 = bi + 1;
        let i2 = bi + 2;
        let i3 = bi + 3;
        let a0 = &unit_buf[i0 * t..(i0 + 1) * t];
        let a1 = &unit_buf[i1 * t..(i1 + 1) * t];
        let a2 = &unit_buf[i2 * t..(i2 + 1) * t];
        let a3 = &unit_buf[i3 * t..(i3 + 1) * t];
        flat[i0 * n + i1] = dot_4way(a0, a1);
        flat[i0 * n + i2] = dot_4way(a0, a2);
        flat[i0 * n + i3] = dot_4way(a0, a3);
        flat[i1 * n + i2] = dot_4way(a1, a2);
        flat[i1 * n + i3] = dot_4way(a1, a3);
        flat[i2 * n + i3] = dot_4way(a2, a3);

        let mut bj = bi + 4;
        while bj + 4 <= n {
            let b0 = &unit_buf[bj * t..(bj + 1) * t];
            let b1 = &unit_buf[(bj + 1) * t..(bj + 2) * t];
            let b2 = &unit_buf[(bj + 2) * t..(bj + 3) * t];
            let b3 = &unit_buf[(bj + 3) * t..(bj + 4) * t];
            let tile = gram_4x4_tile([a0, a1, a2, a3], [b0, b1, b2, b3], t);
            for (di, tile_row) in tile.iter().enumerate() {
                let row = (bi + di) * n + bj;
                flat[row] = tile_row[0];
                flat[row + 1] = tile_row[1];
                flat[row + 2] = tile_row[2];
                flat[row + 3] = tile_row[3];
            }
            bj += 4;
        }
        for j in bj..n {
            let col = &unit_buf[j * t..(j + 1) * t];
            flat[i0 * n + j] = dot_4way(a0, col);
            flat[i1 * n + j] = dot_4way(a1, col);
            flat[i2 * n + j] = dot_4way(a2, col);
            flat[i3 * n + j] = dot_4way(a3, col);
        }
        bi += 4;
    }
    for i in bi..n {
        let a = &unit_buf[i * t..(i + 1) * t];
        for j in i + 1..n {
            flat[i * n + j] = dot_4way(a, &unit_buf[j * t..(j + 1) * t]);
        }
    }

    // By Cauchy-Schwarz on unit vectors, sum_k |u_i[k] * u_j[k]| <= 1, so only
    // near-zero entries need the cancellation/exact-Pearson refinement check.
    let cancel_gate = 2.0 * f64::EPSILON.sqrt();
    for i in 0..n {
        flat[i * n + i] = 1.0;
        let ui = &unit_buf[i * t..(i + 1) * t];
        for j in i + 1..n {
            let mut coefficient = flat[i * n + j];
            if coefficient.abs() <= cancel_gate {
                let uj = &unit_buf[j * t..(j + 1) * t];
                coefficient = neumaier_sum(ui.iter().zip(uj).map(|(x, y)| x * y))?;
                let absolute_products =
                    neumaier_sum(ui.iter().zip(uj).map(|(x, y)| (x * y).abs()))?;
                if coefficient.abs() <= f64::EPSILON.sqrt() * absolute_products {
                    coefficient =
                        finstack_quant_core::math::stats::exact::pearson(columns[i], columns[j])?
                            .ok_or_else(|| {
                            Error::Validation(
                                "correlation is undefined for a constant common-sample column"
                                    .into(),
                            )
                        })?;
                }
            }
            if !coefficient.is_finite() || coefficient.abs() > 1.0 + 1e-12 {
                return Err(Error::Internal(
                    "Pearson coefficient failed numerical bounds".into(),
                ));
            }
            if coefficient.abs() > 1.0 {
                coefficient = coefficient.signum();
            }
            flat[i * n + j] = coefficient;
            flat[j * n + i] = coefficient;
        }
    }

    if validate_correlation_matrix(&flat, n).is_ok() {
        let matrix = flat.chunks_exact(n).map(|row| row.to_vec()).collect();
        return Ok(CorrelationResult {
            tickers: tickers.to_vec(),
            matrix,
            n_obs: t,
            start_date: dates[0],
            end_date: dates[t - 1],
        });
    }

    // Reconstruct this same Pearson matrix before reporting an unresolved
    // numerical failure. Projection would change the empirical estimator.
    let mut matrix = vec![vec![0.0; n]; n];
    for i in 0..n {
        matrix[i][i] = 1.0;
        for j in i + 1..n {
            let coefficient =
                finstack_quant_core::math::stats::exact::pearson(columns[i], columns[j])?
                    .ok_or_else(|| {
                        Error::Validation(
                            "correlation is undefined for a constant common-sample column".into(),
                        )
                    })?;
            matrix[i][j] = coefficient;
            matrix[j][i] = coefficient;
        }
    }
    CorrelationResult::new(tickers.to_vec(), matrix, t, dates[0], dates[t - 1]).map_err(|error| {
        Error::Internal(format!("common-sample Pearson validation failed: {error}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::Month;

    fn dates() -> Vec<Date> {
        (1..=3)
            .map(|day| Date::from_calendar_date(2025, Month::January, day).unwrap())
            .collect()
    }

    #[test]
    fn tiny_variation_and_singular_inverse_columns_remain_eligible() {
        let a = [1e-200, 2e-200, 3e-200];
        let b = [-1e-200, -2e-200, -3e-200];
        let result = estimate(&["A".into(), "B".into()], &[&a, &b], &dates()).unwrap();
        assert!((result.matrix[0][1] + 1.0).abs() < 1e-14);
        assert_eq!(result.n_obs, 3);
        assert!(estimate(&["A".into()], &[&[1.0, 1.0, 1.0]], &dates()).is_err());
    }

    #[test]
    fn anchored_centering_preserves_small_variation_at_high_offsets() {
        let offset = 2.0_f64.powi(600);
        let step = 2.0_f64.powi(550);
        let a = [offset, offset + step, offset + 2.0 * step];
        let b = [offset, offset + 2.0 * step, offset + step];
        // Centered patterns [-1,0,1] and [-1,1,0] have Pearson rho = 1/2.
        let result = estimate(&["A".into(), "B".into()], &[&a, &b], &dates()).unwrap();
        assert!((result.matrix[0][1] - 0.5).abs() < 1e-14);
    }

    #[test]
    fn severe_covariance_cancellation_preserves_tiny_correlation() {
        let a = [1e308, 0.0, 1.0];
        let b = [0.0, 1.0, -1.0];
        let result = estimate(&["A".into(), "B".into()], &[&a, &b], &dates()).unwrap();
        let expected = -(3.0_f64.sqrt() / 2.0) / 1e308;
        assert!(result.matrix[0][1] < 0.0);
        assert!((result.matrix[0][1] / expected - 1.0).abs() < 1e-14);
    }

    #[test]
    fn panel_uses_every_tickers_common_span_without_frequency_or_benchmark() {
        use crate::{PanelSeriesKind, Performance, PerformancePanel};
        let dates: Vec<_> = (1..=5)
            .map(|day| Date::from_calendar_date(2025, Month::January, day).unwrap())
            .collect();
        let mut panel = PerformancePanel {
            dates: dates.clone(),
            series: vec![
                vec![0.01, 0.02, 0.03, 0.04],
                vec![f64::NAN, 0.02, 0.01, f64::NAN],
            ],
            kind: PanelSeriesKind::Returns,
            ticker_names: vec!["A".into(), "B".into()],
            benchmark_ticker: None,
            frequency: None,
        };
        let result = Performance::new(&panel)
            .unwrap()
            .correlation_matrix()
            .unwrap();
        assert_eq!(result.n_obs, 2);
        assert_eq!(result.start_date, dates[2]);
        assert_eq!(result.end_date, dates[3]);
        assert!((result.matrix[0][1] + 1.0).abs() < 1e-14);
        panel.ticker_names.push("C".into());
        panel.series.push(vec![f64::NAN, f64::NAN, 0.02, 0.03]);
        assert!(
            Performance::new(&panel)
                .unwrap()
                .correlation_matrix()
                .is_err()
        );
    }

    #[test]
    fn carrier_rejects_invalid_provenance_unknown_fields_and_non_psd() {
        let result = estimate(&["A".into()], &[&[0.01, 0.02, 0.03]], &dates()).unwrap();
        let json = serde_json::to_value(&result).unwrap();
        assert_eq!(
            serde_json::from_value::<CorrelationResult>(json.clone()).unwrap(),
            result
        );
        let mut invalid = json.clone();
        invalid["n_obs"] = serde_json::json!(4);
        assert!(serde_json::from_value::<CorrelationResult>(invalid).is_err());
        let mut invalid = json;
        invalid["repaired"] = serde_json::json!(false);
        assert!(serde_json::from_value::<CorrelationResult>(invalid).is_err());
        let mut invalid = result;
        invalid.matrix[0][0] = f64::INFINITY;
        assert!(serde_json::to_value(invalid).is_err());
        let dates = dates();
        assert!(
            CorrelationResult::new(
                vec!["A".into(), "B".into(), "C".into()],
                vec![
                    vec![1., -0.9, -0.9],
                    vec![-0.9, 1., -0.9],
                    vec![-0.9, -0.9, 1.]
                ],
                3,
                dates[0],
                dates[2]
            )
            .is_err()
        );
    }
}
