//! Benchmark-relative statistics on exactly paired active observations.

use super::Performance;
use crate::benchmark::{
    BetaResult, GreeksResult, RollingGreeks, batting_average, beta, capture_ratio, down_capture,
    greeks, information_ratio, m_squared_from_returns, r_squared, rolling_greeks, tracking_error,
    treynor_from_returns, up_capture,
};
use crate::multi_factor::{MultiFactorResult, ReturnKind, multi_factor_greeks};
use crate::returns::validate_cash;
use finstack_quant_core::dates::Date;
use finstack_quant_core::{Error, FxHashMap, InputError, Result};

impl Performance {
    /// Annual arithmetic excess return per unit of intercept-OLS benchmark beta.
    ///
    /// Uses exactly paired observations; two pairs and varying benchmark are
    /// required. Zero beta gives signed infinite reward/risk for nonzero reward
    /// and undefined for zero reward, without a beta-magnitude cutoff.
    ///
    /// # Arguments
    ///
    /// * `risk_free_rate` - Explicit finite annual-effective decimal cash rate
    ///   greater than `-1`, geometrically converted at the observation frequency.
    ///
    /// # Errors
    ///
    /// Returns a validation error for missing benchmark/frequency or invalid
    /// cash, and a calculation error for unresolved numerical failure.
    pub fn treynor(&self, risk_free_rate: f64) -> Result<Vec<f64>> {
        let ann = self.ann()?;
        validate_cash(risk_free_rate)?;
        self.map_pair_returns(|r, bench| treynor_from_returns(r, bench, risk_free_rate, ann))
    }

    /// Signed annualized geometric capture on strictly positive benchmark periods.
    ///
    /// Uses the declared full observation frequency and selected observation
    /// count. Empty regimes are undefined; ratios are not multiplied by 100.
    /// Returns an error for missing frequency/benchmark or numerical failure.
    pub fn up_capture(&self) -> Result<Vec<f64>> {
        let ann = self.ann()?;
        self.map_pair_returns(|r, bench| up_capture(r, bench, ann))
    }

    /// Signed annualized geometric capture on strictly negative benchmark periods.
    ///
    /// Empty regimes are undefined. Negative values retain portfolio gains in
    /// declining benchmark periods. Errors identify missing required context or
    /// unresolved numerical evaluation.
    pub fn down_capture(&self) -> Result<Vec<f64>> {
        let ann = self.ann()?;
        self.map_pair_returns(|r, bench| down_capture(r, bench, ann))
    }

    /// Up capture divided by down capture on their respective strict regimes.
    ///
    /// Both regimes must be available and down capture nonzero; otherwise the
    /// result is undefined. Errors identify missing context or numerical failure.
    pub fn capture_ratio(&self) -> Result<Vec<f64>> {
        let ann = self.ann()?;
        self.map_pair_returns(|r, bench| capture_ratio(r, bench, ann))
    }

    /// Annualized centered sample SD of paired arithmetic active differences.
    ///
    /// Fewer than two paired observations is unavailable; observed constant
    /// differences have zero tracking error. Errors identify missing required
    /// frequency/benchmark or an unresolved calculation failure.
    pub fn tracking_error(&self) -> Result<Vec<f64>> {
        let ann = self.ann()?;
        self.map_pair_returns(|r, bench| tracking_error(r, bench, ann))
    }

    /// Arithmetic active reward divided by centered sample tracking risk.
    ///
    /// Requires two pairs. Genuine zero risk gives signed infinity for nonzero
    /// reward and undefined for zero reward. Errors identify missing required
    /// frequency/benchmark or an unresolved calculation failure.
    pub fn information_ratio(&self) -> Result<Vec<f64>> {
        let ann = self.ann()?;
        self.map_pair_returns(|r, bench| information_ratio(r, bench, ann))
    }

    /// Centered intercept-OLS R-squared on each ticker's benchmark overlap.
    ///
    /// Fewer than two pairs or either constant series gives undefined results.
    /// No cash or observation frequency is required. Missing benchmark and
    /// numerical evaluation failures return errors.
    pub fn r_squared(&self) -> Result<Vec<f64>> {
        self.map_pair_returns(r_squared)
    }

    /// Intercept-OLS beta and fixed 95% classical Student-t uncertainty.
    ///
    /// Two pairs and a varying benchmark suffice for beta; uncertainty requires
    /// three pairs. Unavailable fields preserve NaN independently and retain the
    /// actual sample count. No cash/frequency is required. Errors identify missing
    /// benchmark and unresolved numerical evaluation.
    pub fn beta(&self) -> Result<Vec<BetaResult>> {
        self.map_pair_returns(beta)
    }

    /// Annual Jensen alpha, beta and centered OLS fit statistics on paired spans.
    ///
    /// # Arguments
    ///
    /// * `risk_free_rate` - Explicit finite annual-effective decimal cash rate
    ///   greater than `-1`, converted geometrically to each observation period.
    ///
    /// # Errors
    ///
    /// Returns errors for missing benchmark/frequency, invalid cash and
    /// unresolved numerical evaluation. Unavailable fields remain NaN.
    pub fn greeks(&self, risk_free_rate: f64) -> Result<Vec<GreeksResult>> {
        let ann = self.ann()?;
        validate_cash(risk_free_rate)?;
        self.map_pair_returns(|r, bench| greeks(r, bench, ann, risk_free_rate))
    }

    /// Compact trailing-window Jensen alpha and beta on exact paired dates.
    ///
    /// Complete windows are labelled by their final observation date; oversized
    /// windows return empty arrays, and one-observation windows retain undefined
    /// point estimates without dropping their dates.
    ///
    /// # Arguments
    ///
    /// * `ticker_idx` - Zero-based ticker column in the loaded panel.
    /// * `window` - Explicit positive count of paired observations per window.
    /// * `risk_free_rate` - Explicit finite annual-effective decimal cash rate
    ///   greater than `-1`, converted geometrically at the declared frequency.
    ///
    /// # Errors
    ///
    /// Returns errors for invalid ticker/window/cash, missing benchmark/frequency,
    /// malformed alignment, or unresolved numerical evaluation.
    pub fn rolling_greeks(
        &self,
        ticker_idx: usize,
        window: usize,
        risk_free_rate: f64,
    ) -> Result<RollingGreeks> {
        self.ensure_ticker_idx(ticker_idx)?;
        Self::ensure_window(window)?;
        let ann = self.ann()?;
        validate_cash(risk_free_rate)?;
        let benchmark_idx = self.benchmark()?;
        let span = self.active_two_ticker_span(ticker_idx, benchmark_idx);
        rolling_greeks(
            self.returns_for_span(ticker_idx, span),
            self.returns_for_span(benchmark_idx, span),
            self.dates_for_span(span),
            window,
            ann,
            risk_free_rate,
        )
    }

    /// Fraction of paired observations with strict ticker outperformance.
    ///
    /// Ties remain in the denominator; empty overlap is undefined. No frequency
    /// or cash is required. Missing benchmark or numeric failure returns an error.
    pub fn batting_average(&self) -> Result<Vec<f64>> {
        self.map_pair_returns(batting_average)
    }

    /// Absolute arithmetic annual risk-matched return, including annual cash.
    ///
    /// Uses the same paired span for portfolio and benchmark sample SD. Zero
    /// portfolio SD is undefined; positive portfolio SD and zero benchmark SD
    /// returns arithmetic annual cash. No volatility floor is applied.
    ///
    /// # Arguments
    ///
    /// * `risk_free_rate` - Explicit finite annual-effective decimal cash rate
    ///   greater than `-1`; annual cash is `A * expm1(log1p(rate) / A)`.
    ///
    /// # Errors
    ///
    /// Returns errors for missing benchmark/frequency, invalid cash or unresolved
    /// calculation failure. Insufficient paired history remains undefined.
    pub fn m_squared(&self, risk_free_rate: f64) -> Result<Vec<f64>> {
        let ann = self.ann()?;
        validate_cash(risk_free_rate)?;
        self.map_pair_returns(|r, bench| m_squared_from_returns(r, bench, risk_free_rate, ann))
    }

    /// Multifactor intercept OLS for a ticker's total investment returns.
    ///
    /// The panel response is total returns; only the response has geometric
    /// period cash subtracted. Factor arrays already carry their caller-selected
    /// interpretation. Use the raw canonical multifactor function for an
    /// explicitly excess-return response.
    ///
    /// # Arguments
    ///
    /// * `ticker_idx` - Zero-based panel ticker column.
    /// * `factor_returns` - Finite factor arrays exactly matching the ticker's
    ///   active return dates and lengths, prealigned by the caller.
    /// * `risk_free_rate` - Explicit finite annual-effective decimal cash rate
    ///   greater than `-1`, converted geometrically at the declared frequency.
    ///
    /// # Errors
    ///
    /// Returns errors for invalid ticker/cash, missing frequency, malformed factor
    /// inputs, deficient design rank or unresolved numerical evaluation.
    pub fn multi_factor_greeks(
        &self,
        ticker_idx: usize,
        factor_returns: &[&[f64]],
        risk_free_rate: f64,
    ) -> Result<MultiFactorResult> {
        self.ensure_ticker_idx(ticker_idx)?;
        multi_factor_greeks(
            self.active_returns(ticker_idx),
            factor_returns,
            self.ann()?,
            ReturnKind::Total { risk_free_rate },
        )
    }

    /// Fit multifactor intercept OLS after aligning factors by observation date.
    ///
    /// Uses only dates in the ticker's active return sample. Off-sample factor
    /// values are ignored. Factor order is preserved.
    ///
    /// # Arguments
    ///
    /// * `ticker_idx` - Zero-based panel ticker column.
    /// * `factor_dates` - Unique observation dates, in the same row order as
    ///   every factor column. Rows may be in any order.
    /// * `factor_returns` - One column per factor with one decimal return per
    ///   date. Values selected for the active sample must be finite. Factor
    ///   returns retain their supplied convention while cash is subtracted
    ///   from the investment return.
    /// * `risk_free_rate` - Finite annual-effective decimal cash rate greater
    ///   than `-1`, converted geometrically to the declared frequency.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid date alignment, malformed factor columns,
    /// unavailable frequency, invalid cash, or an unresolved regression.
    pub fn multi_factor_greeks_dated(
        &self,
        ticker_idx: usize,
        factor_dates: &[Date],
        factor_returns: &[&[f64]],
        risk_free_rate: f64,
    ) -> Result<MultiFactorResult> {
        let positions = self.factor_row_indices(ticker_idx, factor_dates)?;
        let aligned: Vec<Vec<f64>> = factor_returns
            .iter()
            .enumerate()
            .map(|(index, column)| {
                if column.len() != factor_dates.len() {
                    return Err(Error::Validation(format!(
                        "factor column {index} has {} rows but factor_dates contains {} dates",
                        column.len(),
                        factor_dates.len(),
                    )));
                }
                Ok(positions.iter().map(|&row| column[row]).collect())
            })
            .collect::<Result<_>>()?;
        let factors: Vec<&[f64]> = aligned.iter().map(Vec::as_slice).collect();
        self.multi_factor_greeks(ticker_idx, &factors, risk_free_rate)
    }

    /// Resolve factor row indices in the order of the ticker's active dates.
    ///
    /// Host bindings can use these indices to select rows before coercing
    /// factor values to Rust floats.
    ///
    /// # Arguments
    ///
    /// * `ticker_idx` - Zero-based ticker column whose active return sample sets
    ///   the required dates and result order.
    /// * `factor_dates` - Observation dates in source row order. Dates outside
    ///   the active sample can be present but all dates must be unique.
    ///
    /// # Errors
    ///
    /// Returns a validation error for an invalid ticker or a duplicate date,
    /// and [`InputError::NotFound`] for a missing active date.
    pub fn factor_row_indices(
        &self,
        ticker_idx: usize,
        factor_dates: &[Date],
    ) -> Result<Vec<usize>> {
        let active_dates = self.get_active_dates_for_ticker(ticker_idx)?;
        let mut rows = FxHashMap::default();
        for (row, date) in factor_dates.iter().enumerate() {
            if rows.insert(*date, row).is_some() {
                return Err(Error::Validation(format!("duplicate factor date {date}")));
            }
        }
        active_dates
            .iter()
            .map(|date| {
                rows.get(date).copied().ok_or_else(|| {
                    InputError::NotFound {
                        id: format!("factor_returns is missing active date {date}"),
                    }
                    .into()
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PanelSeriesKind, PerformancePanel};
    use finstack_quant_core::dates::PeriodKind;
    use time::Month;

    #[test]
    fn dated_factors_use_active_dates_and_ignore_off_sample_values() {
        let dates = (1..=6)
            .map(|day| Date::from_calendar_date(2025, Month::January, day).expect("valid date"))
            .collect::<Vec<_>>();
        let performance = Performance::new(&PerformancePanel {
            dates: dates.clone(),
            series: vec![vec![f64::NAN, 0.03, -0.04, 0.01, 0.02]],
            kind: PanelSeriesKind::Returns,
            ticker_names: vec!["A".into()],
            benchmark_ticker: None,
            frequency: Some(PeriodKind::Daily),
        })
        .expect("valid performance panel");

        let factor_dates = [dates[5], dates[4], dates[3], dates[2], dates[1]];
        let dated = [0.013, 0.002, -0.01, 0.021, f64::NAN];
        let aligned = [0.021, -0.01, 0.002, 0.013];
        let by_date = performance
            .multi_factor_greeks_dated(0, &factor_dates, &[&dated], 0.0)
            .expect("valid dated regression");
        let positional = performance
            .multi_factor_greeks(0, &[&aligned], 0.0)
            .expect("valid positional regression");
        assert_eq!(by_date.alpha.to_bits(), positional.alpha.to_bits());
        assert_eq!(by_date.betas, positional.betas);
    }
}
