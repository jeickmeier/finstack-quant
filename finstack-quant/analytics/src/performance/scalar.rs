//! Per-ticker metrics and the canonical fixed performance summary.

use finstack_quant_core::dates::DayCountContext;
use finstack_quant_core::math::elementary::powi;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableColumnRole, TableEnvelope};
use finstack_quant_core::validation::validate_tail_confidence;
use finstack_quant_core::{Error, Result};
use std::ops::RangeInclusive;

use super::Performance;
use crate::drawdown::{
    deepest, max_drawdown_duration, mean_drawdown, mean_episode_drawdown, pain_index, ulcer_index,
    worst_episode_depths,
};
use crate::returns::{comp_total, validate_cash};
use crate::risk_metrics::{self, CagrDayCount};

/// Fewest observations that define a metric, in the ticker's own sample or in
/// the one it shares with the benchmark.
enum Needs {
    Own(u64),
    Paired(u64),
}
use Needs::{Own, Paired};

const FINITE: RangeInclusive<f64> = f64::MIN..=f64::MAX;
const EXTENDED: RangeInclusive<f64> = f64::NEG_INFINITY..=f64::INFINITY;
const NONNEGATIVE: RangeInclusive<f64> = 0.0..=f64::MAX;
const ABOVE_TOTAL_LOSS: RangeInclusive<f64> = -1.0..=f64::MAX;
const UNIT: RangeInclusive<f64> = 0.0..=1.0;

/// Each summary metric in column order, with the sample it needs and the values
/// it may hold. Any metric may also be NaN.
const SUMMARY_METRICS: [(&str, Needs, RangeInclusive<f64>); 23] = [
    ("cagr", Own(1), ABOVE_TOTAL_LOSS),
    ("mean_return", Own(1), FINITE),
    ("volatility", Own(2), NONNEGATIVE),
    ("sharpe", Own(2), EXTENDED),
    ("sortino", Own(1), EXTENDED),
    ("calmar", Own(1), EXTENDED),
    ("max_drawdown", Own(1), -1.0..=0.0),
    ("value_at_risk", Own(1), ABOVE_TOTAL_LOSS),
    ("expected_shortfall", Own(1), ABOVE_TOTAL_LOSS),
    ("tracking_error", Paired(2), NONNEGATIVE),
    ("information_ratio", Paired(2), EXTENDED),
    ("skewness", Own(3), FINITE),
    ("kurtosis", Own(4), FINITE),
    ("geometric_mean", Own(1), ABOVE_TOTAL_LOSS),
    ("downside_deviation", Own(1), NONNEGATIVE),
    ("omega_ratio", Own(1), 0.0..=f64::INFINITY),
    ("gain_to_pain", Own(1), EXTENDED),
    ("ulcer_index", Own(1), UNIT),
    ("pain_index", Own(1), UNIT),
    ("recovery_factor", Own(1), EXTENDED),
    ("tail_ratio", Own(1), 0.0..=f64::INFINITY),
    ("r_squared", Paired(2), UNIT),
    ("total_return", Own(1), ABOVE_TOTAL_LOSS),
];

fn summary_units() -> serde_json::Value {
    serde_json::json!({
        "mean_return": "annual_arithmetic_decimal", "volatility": "annual_decimal",
        "downside_deviation": "annual_decimal", "sharpe": "annual_ratio", "sortino": "annual_ratio",
        "geometric_mean": "observation_decimal", "value_at_risk": "observation_signed_decimal",
        "expected_shortfall": "observation_signed_decimal", "drawdown": "signed_decimal",
        "kurtosis": "excess"
    })
}

/// Divide available finite reward by measured nonnegative risk without a cutoff.
fn reward_ratio(reward: f64, risk: f64) -> Result<f64> {
    if reward.is_nan() || risk.is_nan() {
        return Ok(f64::NAN);
    }
    if !reward.is_finite() || !risk.is_finite() || risk < 0.0 {
        return Err(Error::Internal(
            "drawdown reward or risk is not finite and valid".into(),
        ));
    }
    if risk == 0.0 {
        return Ok(if reward == 0.0 {
            f64::NAN
        } else {
            f64::INFINITY.copysign(reward)
        });
    }
    let value = reward / risk;
    if !value.is_finite() {
        return Err(Error::Internal(
            "drawdown reward/risk ratio is not representable".into(),
        ));
    }
    Ok(value)
}

fn excess_reward(growth: f64, cash: f64) -> Result<f64> {
    if growth.is_nan() {
        return Ok(f64::NAN);
    }
    let reward = growth - cash;
    if !reward.is_finite() {
        return Err(Error::Internal(
            "dated excess reward is not representable".into(),
        ));
    }
    Ok(reward)
}

impl Performance {
    /// Dated compounded annual growth for each ticker's active holding interval.
    ///
    /// # Arguments
    ///
    /// * `day_count` - Explicit annual clock; the canonical default is ACT/365F.
    /// * `context` - Complete convention-specific context, including calendar,
    ///   coupon frequency/reference boundaries and termination status when needed.
    ///
    /// # Returns
    ///
    /// Decimal dated CAGR in ticker order; empty or zero-year histories are NaN.
    ///
    /// # Errors
    ///
    /// Rejects missing day-count context and unrepresentable calculated growth.
    pub fn cagr(&self, day_count: CagrDayCount, context: DayCountContext<'_>) -> Result<Vec<f64>> {
        // Validate required context even when the selected window is empty.
        risk_metrics::validate_cagr_context(day_count, context)?;
        self.try_map_tickers(|i| {
            let Some((start, end)) = self.active_holding_period_for_ticker(i) else {
                return Ok(f64::NAN);
            };
            risk_metrics::cagr(self.active_returns(i), start, end, day_count, context)
        })
    }

    /// Arithmetic mean return in explicitly selected observation or annual units.
    ///
    /// # Arguments
    ///
    /// * `annualize` - True multiplies the mean by the required stored frequency;
    ///   false returns the unannualized observation-period mean.
    ///
    /// # Returns
    ///
    /// Decimal means in ticker order; empty histories are NaN.
    ///
    /// # Errors
    ///
    /// Rejects absent required frequency or unrepresentable calculated means.
    pub fn mean_return(&self, annualize: bool) -> Result<Vec<f64>> {
        let ann = if annualize { self.ann()? } else { 1.0 };
        self.try_map_tickers(|i| risk_metrics::mean_return(self.active_returns(i), annualize, ann))
    }

    /// Sample standard deviation in explicitly selected observation or annual units.
    ///
    /// # Arguments
    ///
    /// * `annualize` - True uses square-root stored-frequency scaling; false
    ///   returns observation-period sample standard deviation without frequency.
    ///
    /// # Returns
    ///
    /// Nonnegative risks in ticker order; fewer than two returns are NaN.
    ///
    /// # Errors
    ///
    /// Rejects absent required frequency and unrepresentable calculated risk.
    pub fn volatility(&self, annualize: bool) -> Result<Vec<f64>> {
        let ann = if annualize { self.ann()? } else { 1.0 };
        self.try_map_tickers(|i| crate::volatility(self.active_returns(i), ann))
    }

    /// Annualized arithmetic excess-return Sharpe using sample standard deviation.
    ///
    /// # Arguments
    ///
    /// * `risk_free_rate` - Explicit finite annual-effective decimal cash rate
    ///   strictly greater than -1, geometrically converted to one observation.
    ///
    /// # Returns
    ///
    /// Ratios in ticker order; insufficient history and 0/0 are NaN, while
    /// finite nonzero reward over exactly zero measured risk is signed infinity.
    ///
    /// # Errors
    ///
    /// Rejects invalid cash, missing frequency and numerical calculation failures.
    pub fn sharpe(&self, risk_free_rate: f64) -> Result<Vec<f64>> {
        validate_cash(risk_free_rate)?;
        let ann = self.ann()?;
        self.try_map_tickers(|i| crate::sharpe(self.active_returns(i), risk_free_rate, ann))
    }

    /// Annualized Sortino with all observations in its downside denominator.
    ///
    /// # Arguments
    ///
    /// * `mar` - Explicit finite decimal minimum acceptable return per observation;
    ///   accepts any finite threshold and receives no annual cash conversion.
    ///
    /// # Returns
    ///
    /// Ratios in ticker order with owner-defined sample and zero-downside outcomes.
    ///
    /// # Errors
    ///
    /// Rejects invalid MAR, missing frequency and numerical failures.
    pub fn sortino(&self, mar: f64) -> Result<Vec<f64>> {
        let ann = self.ann()?;
        self.try_map_tickers(|i| crate::sortino(self.active_returns(i), mar, ann))
    }

    /// ACT/365F CAGR divided by maximum drawdown magnitude over the active window.
    ///
    /// # Returns
    ///
    /// Ratios in ticker order, NaN for empty history or 0/0, signed infinity for
    /// nonzero reward over measured zero drawdown; no automatic 36-month cutoff.
    ///
    /// # Errors
    ///
    /// Propagates growth and requested-ratio calculation failures.
    pub fn calmar(&self) -> Result<Vec<f64>> {
        let growth = self.cagr(CagrDayCount::default(), DayCountContext::default())?;
        self.try_map_tickers(|i| {
            reward_ratio(growth[i], deepest(self.active_drawdown_values(i)).abs())
        })
    }

    /// Deepest signed decimal drawdown per ticker; empty histories are NaN.
    ///
    /// # Returns
    ///
    /// Values in `[-1, 0]` in ticker order, with zero for a valid loss-free path.
    pub fn max_drawdown(&self) -> Result<Vec<f64>> {
        Ok(self.map_tickers(|i| deepest(self.active_drawdown_values(i))))
    }

    /// Mean signed endpoint drawdown, including observed zeros equally.
    ///
    /// # Returns
    ///
    /// Nonpositive decimal means in ticker order; empty histories are NaN.
    pub fn mean_drawdown(&self) -> Result<Vec<f64>> {
        self.try_map_tickers(|i| mean_drawdown(self.active_drawdown_values(i)))
    }

    /// Signed historical R-7 return VaR in native observation-period units.
    ///
    /// # Arguments
    ///
    /// * `confidence` - Explicit finite confidence strictly between 0.5 and 1.
    ///
    /// # Returns
    ///
    /// Decimal return quantiles in ticker order; empty histories are NaN.
    ///
    /// # Errors
    ///
    /// Rejects invalid confidence and unrepresentable requested estimates.
    pub fn value_at_risk(&self, confidence: f64) -> Result<Vec<f64>> {
        validate_tail_confidence(confidence, "confidence")?;
        self.try_map_tickers(|i| {
            risk_metrics::value_at_risk_validated(self.active_returns(i), confidence)
        })
    }

    /// Signed exact fractional empirical lower-tail expected shortfall.
    ///
    /// # Arguments
    ///
    /// * `confidence` - Explicit finite confidence strictly between 0.5 and 1.
    ///
    /// # Returns
    ///
    /// Mean decimal tail returns in ticker order; ties do not expand selected
    /// mass and empty histories are NaN.
    ///
    /// # Errors
    ///
    /// Rejects invalid confidence and unrepresentable requested tail averages.
    pub fn expected_shortfall(&self, confidence: f64) -> Result<Vec<f64>> {
        validate_tail_confidence(confidence, "confidence")?;
        self.try_map_tickers(|i| {
            risk_metrics::expected_shortfall_validated(self.active_returns(i), confidence)
        })
    }

    /// Ratio of absolute upper and lower empirical R-7 quantiles.
    ///
    /// # Arguments
    ///
    /// * `confidence` - Explicit finite upper quantile strictly between 0.5 and 1.
    ///
    /// # Returns
    ///
    /// Observation-period magnitude ratios in ticker order; empty and 0/0
    /// results are NaN, and positive-over-zero is infinity.
    ///
    /// # Errors
    ///
    /// Rejects invalid confidence and numerical calculation failures.
    pub fn tail_ratio(&self, confidence: f64) -> Result<Vec<f64>> {
        validate_tail_confidence(confidence, "confidence")?;
        self.try_map_tickers(|i| risk_metrics::tail_ratio(self.active_returns(i), confidence))
    }

    /// Root-mean-square endpoint drawdown, excluding the opening baseline.
    ///
    /// # Returns
    ///
    /// Nonnegative decimal Ulcer indices in ticker order; empty histories are NaN.
    pub fn ulcer_index(&self) -> Result<Vec<f64>> {
        self.try_map_tickers(|i| ulcer_index(self.active_drawdown_values(i)))
    }

    /// Fisher-adjusted Type-2 sample skewness for each ticker.
    ///
    /// # Returns
    ///
    /// Shape estimates in ticker order; fewer than three observations or zero
    /// variance is undefined (NaN).
    ///
    /// # Errors
    ///
    /// Propagates numerical failures while evaluating the requested statistic.
    pub fn skewness(&self) -> Result<Vec<f64>> {
        self.try_map_tickers(|i| risk_metrics::skewness(self.active_returns(i)))
    }

    /// Fisher-adjusted Type-2 sample excess kurtosis for each ticker.
    ///
    /// # Returns
    ///
    /// Excess shape estimates in ticker order; fewer than four observations or
    /// zero variance is undefined (NaN).
    ///
    /// # Errors
    ///
    /// Propagates numerical failures while evaluating the requested statistic.
    pub fn kurtosis(&self) -> Result<Vec<f64>> {
        self.try_map_tickers(|i| risk_metrics::kurtosis(self.active_returns(i)))
    }

    /// Geometric mean simple investment return per observation.
    ///
    /// # Returns
    ///
    /// Decimal geometric means in ticker order; terminal loss is -1 and empty
    /// histories are undefined (NaN). No annualization is applied.
    ///
    /// # Errors
    ///
    /// Propagates unrepresentable requested growth calculations.
    pub fn geometric_mean(&self) -> Result<Vec<f64>> {
        self.try_map_tickers(|i| risk_metrics::geometric_mean(self.active_returns(i)))
    }

    /// Annualized RMS shortfall from the explicit observation-period MAR.
    ///
    /// # Arguments
    ///
    /// * `mar` - Any finite decimal hurdle per observation, including values
    ///   below -1; all observations remain in the denominator.
    ///
    /// # Returns
    ///
    /// Nonnegative annualized downside deviations in ticker order; empty is NaN.
    ///
    /// # Errors
    ///
    /// Rejects invalid MAR, missing frequency and unrepresentable risk.
    pub fn downside_deviation(&self, mar: f64) -> Result<Vec<f64>> {
        let ann = self.ann()?;
        self.try_map_tickers(|i| risk_metrics::downside_deviation(self.active_returns(i), mar, ann))
    }

    /// Longest drawdown episode in actual calendar days over all episodes.
    ///
    /// # Returns
    ///
    /// Nullable day counts in ticker order; empty histories are absent and
    /// valid histories without a decline have zero duration.
    ///
    /// # Errors
    ///
    /// Rejects malformed date alignment or invalid cached paths.
    pub fn max_drawdown_duration(&self) -> Result<Vec<Option<i64>>> {
        self.try_map_tickers(|i| {
            max_drawdown_duration(
                self.active_drawdown_values(i),
                self.active_valuation_dates(i),
            )
        })
    }

    /// Empirical gain/shortfall Omega around a supplied observation hurdle.
    ///
    /// # Arguments
    ///
    /// * `threshold` - Any finite decimal threshold per observation; no
    ///   annualization or cash conversion is applied.
    ///
    /// # Returns
    ///
    /// Ratios in ticker order; empty or 0/0 is NaN, positive-over-zero is infinity.
    ///
    /// # Errors
    ///
    /// Rejects invalid thresholds and numerical calculation failures.
    pub fn omega_ratio(&self, threshold: f64) -> Result<Vec<f64>> {
        self.try_map_tickers(|i| risk_metrics::omega_ratio(self.active_returns(i), threshold))
    }

    /// Arithmetic net return sum divided by negative-return magnitudes.
    ///
    /// # Returns
    ///
    /// Unannualized ratios in ticker order; empty and 0/0 are NaN.
    ///
    /// # Errors
    ///
    /// Propagates unrepresentable requested ratio calculations.
    pub fn gain_to_pain(&self) -> Result<Vec<f64>> {
        self.try_map_tickers(|i| risk_metrics::gain_to_pain(self.active_returns(i)))
    }

    /// Cash-adjusted dated CAGR divided by endpoint Ulcer index.
    ///
    /// # Arguments
    ///
    /// * `risk_free_rate` - Explicit finite annual-effective decimal cash rate
    ///   strictly greater than -1, subtracted directly from ACT/365F CAGR.
    ///
    /// # Returns
    ///
    /// Martin ratios in ticker order with undefined and exact-zero-risk outcomes.
    ///
    /// # Errors
    ///
    /// Rejects invalid cash and propagates growth or ratio calculation failures.
    pub fn martin_ratio(&self, risk_free_rate: f64) -> Result<Vec<f64>> {
        validate_cash(risk_free_rate)?;
        let growth = self.cagr(CagrDayCount::default(), DayCountContext::default())?;
        self.try_map_tickers(|i| {
            reward_ratio(
                excess_reward(growth[i], risk_free_rate)?,
                ulcer_index(self.active_drawdown_values(i))?,
            )
        })
    }

    /// Additive i.i.d. Gaussian return VaR over whole observation periods.
    ///
    /// # Arguments
    ///
    /// * `confidence` - Explicit finite confidence strictly between 0.5 and 1.
    /// * `horizon_periods` - Positive exact integer observation count no larger
    ///   than 2^53-1; absent means one observation. No frequency is required.
    ///
    /// # Returns
    ///
    /// Signed decimal model quantiles in ticker order; fewer than two returns is
    /// unavailable. Additive model outputs need not lie in the investment domain.
    ///
    /// # Errors
    ///
    /// Rejects invalid requests and unrepresentable requested model quantiles.
    pub fn parametric_var(
        &self,
        confidence: f64,
        horizon_periods: Option<u64>,
    ) -> Result<Vec<f64>> {
        validate_tail_confidence(confidence, "confidence")?;
        self.try_map_tickers(|i| {
            risk_metrics::parametric_var(self.active_returns(i), confidence, horizon_periods)
        })
    }

    /// Classical plug-in Cornish-Fisher VaR with a global quantile-ordering gate.
    ///
    /// # Arguments
    ///
    /// * `confidence` - Explicit finite confidence strictly between 0.5 and 1.
    /// * `horizon_periods` - Positive exact integer observation count no larger
    ///   than 2^53-1; absent means one. Shapes scale with the same additive horizon.
    ///
    /// # Returns
    ///
    /// Signed decimal model estimates in ticker order. A series is NaN when its
    /// history has fewer than four returns or zero variance, or when its fitted
    /// CF polynomial at the requested horizon is not globally nondecreasing; the
    /// other series are unaffected. No automatic Gaussian substitution is performed.
    ///
    /// # Errors
    ///
    /// Rejects invalid requests and unrepresentable requested estimates.
    pub fn cornish_fisher_var(
        &self,
        confidence: f64,
        horizon_periods: Option<u64>,
    ) -> Result<Vec<f64>> {
        validate_tail_confidence(confidence, "confidence")?;
        self.try_map_tickers(|i| {
            Ok(risk_metrics::cornish_fisher_quantile(
                self.active_returns(i),
                confidence,
                horizon_periods,
            )?
            .unwrap_or(f64::NAN))
        })
    }

    /// Compounded total investment return per unit of maximum drawdown.
    ///
    /// # Returns
    ///
    /// Unannualized recovery factors in ticker order; empty and 0/0 are NaN.
    ///
    /// # Errors
    ///
    /// Propagates growth and requested-ratio calculation failures.
    pub fn recovery_factor(&self) -> Result<Vec<f64>> {
        self.try_map_tickers(|i| {
            reward_ratio(
                comp_total(self.active_returns(i))?,
                deepest(self.active_drawdown_values(i)).abs(),
            )
        })
    }

    /// Cash-adjusted ACT/365F CAGR per mean magnitude of the worst episodes.
    ///
    /// # Arguments
    ///
    /// * `risk_free_rate` - Explicit finite annual-effective decimal cash greater
    ///   than -1, subtracted directly from dated CAGR.
    /// * `n` - Positive number of worst episode valleys; use all available when
    ///   fewer exist, including open episodes, with no zero padding or penalty.
    ///
    /// # Returns
    ///
    /// Sterling ratios in ticker order with metric-specific unavailability and
    /// exact-zero-risk outcomes.
    ///
    /// # Errors
    ///
    /// Rejects invalid cash or zero count and propagates calculation failures.
    pub fn sterling_ratio(&self, risk_free_rate: f64, n: usize) -> Result<Vec<f64>> {
        validate_cash(risk_free_rate)?;
        if n == 0 {
            return Err(Error::Validation(
                "Sterling episode count must be positive".into(),
            ));
        }
        let growth = self.cagr(CagrDayCount::default(), DayCountContext::default())?;
        self.try_map_tickers(|i| {
            if self.active_returns(i).is_empty() {
                return Ok(f64::NAN);
            }
            reward_ratio(
                excess_reward(growth[i], risk_free_rate)?,
                mean_episode_drawdown(self.active_drawdown_values(i), n)?.abs(),
            )
        })
    }

    /// Modified Burke using every episode and normalization by return count.
    ///
    /// # Arguments
    ///
    /// * `risk_free_rate` - Explicit finite annual-effective decimal cash greater
    ///   than -1, subtracted directly from ACT/365F CAGR.
    ///
    /// # Returns
    ///
    /// `(CAGR-cash)/sqrt(sum(episode_depth^2)/return_count)` in ticker order;
    /// empty and 0/0 are NaN, and nonzero-over-zero is signed infinity.
    ///
    /// # Errors
    ///
    /// Rejects invalid cash and propagates growth or ratio calculation failures.
    pub fn burke_ratio(&self, risk_free_rate: f64) -> Result<Vec<f64>> {
        validate_cash(risk_free_rate)?;
        let growth = self.cagr(CagrDayCount::default(), DayCountContext::default())?;
        self.try_map_tickers(|i| {
            let path = self.active_drawdown_values(i);
            if path.is_empty() {
                return Ok(f64::NAN);
            }
            let depths = worst_episode_depths(path, usize::MAX);
            let scale = depths.iter().copied().map(f64::abs).fold(0.0, f64::max);
            let risk = if scale == 0.0 {
                0.0
            } else {
                let mut normalized =
                    finstack_quant_core::math::summation::NeumaierAccumulator::new();
                for depth in depths {
                    normalized.add(powi(depth / scale, 2))?;
                }
                scale * (normalized.get_total()? / path.len() as f64).sqrt()
            };
            if scale > 0.0 && risk == 0.0 {
                return Err(Error::Internal(
                    "nonzero Burke risk is not representable".into(),
                ));
            }
            reward_ratio(excess_reward(growth[i], risk_free_rate)?, risk)
        })
    }

    /// Mean absolute observed endpoint drawdown, with observed zeros included.
    ///
    /// # Returns
    ///
    /// Nonnegative decimal Pain indices in ticker order; empty is NaN.
    pub fn pain_index(&self) -> Result<Vec<f64>> {
        self.try_map_tickers(|i| pain_index(self.active_drawdown_values(i)))
    }

    /// Cash-adjusted ACT/365F CAGR per mean absolute endpoint drawdown.
    ///
    /// # Arguments
    ///
    /// * `risk_free_rate` - Explicit finite annual-effective decimal cash greater
    ///   than -1, subtracted directly from dated CAGR.
    ///
    /// # Returns
    ///
    /// Pain ratios in ticker order with undefined and exact-zero-risk outcomes.
    ///
    /// # Errors
    ///
    /// Rejects invalid cash and propagates growth or ratio calculation failures.
    pub fn pain_ratio(&self, risk_free_rate: f64) -> Result<Vec<f64>> {
        validate_cash(risk_free_rate)?;
        let growth = self.cagr(CagrDayCount::default(), DayCountContext::default())?;
        self.try_map_tickers(|i| {
            reward_ratio(
                excess_reward(growth[i], risk_free_rate)?,
                pain_index(self.active_drawdown_values(i))?,
            )
        })
    }

    /// Signed fractional empirical lower-tail average of endpoint drawdowns.
    ///
    /// # Arguments
    ///
    /// * `confidence` - Explicit finite confidence strictly between 0.5 and 1;
    ///   includes all endpoints and excludes the additional opening zero.
    ///
    /// # Returns
    ///
    /// Nonpositive decimal CDaR in ticker order; empty is NaN and valid
    /// loss-free histories give zero, without an annualization multiplier.
    ///
    /// # Errors
    ///
    /// Rejects invalid confidence and propagates requested-estimator failures.
    pub fn cdar(&self, confidence: f64) -> Result<Vec<f64>> {
        validate_tail_confidence(confidence, "confidence")?;
        self.try_map_tickers(|i| {
            let path = self.active_drawdown_values(i);
            // A displayed -1 drawdown may be rounded positive wealth, so it
            // is not an investment-return terminal event for path validation.
            risk_metrics::expected_shortfall_validated(path, confidence)
        })
    }

    /// Observation-period arithmetic excess return divided by total-return CF loss.
    ///
    /// # Arguments
    ///
    /// * `risk_free_rate` - Explicit finite annual-effective decimal cash greater
    ///   than -1, converted geometrically using the required stored frequency.
    /// * `confidence` - Explicit finite CF confidence strictly between 0.5 and 1;
    ///   the denominator uses one observation and receives no annualization.
    ///
    /// # Returns
    ///
    /// Modified Sharpe ratios in ticker order. A series is NaN when its CF
    /// quantile is unavailable (fewer than four returns, zero variance, or a
    /// fitted CF polynomial that is not globally nondecreasing) or is not a
    /// loss; the other series are unaffected.
    ///
    /// # Errors
    ///
    /// Rejects invalid requests, missing frequency and numerical failures
    /// without substituting another tail model.
    pub fn modified_sharpe(&self, risk_free_rate: f64, confidence: f64) -> Result<Vec<f64>> {
        validate_cash(risk_free_rate)?;
        validate_tail_confidence(confidence, "confidence")?;
        let ann = self.ann()?;
        self.try_map_tickers(|i| {
            risk_metrics::modified_sharpe(self.active_returns(i), risk_free_rate, confidence, ann)
        })
    }

    /// Fixed 23-metric report with owner-specific samples and explicit context.
    ///
    /// The last metric, `total_return`, is each ticker's compounded simple
    /// return `Π(1 + r_t) − 1` over its own active span, as a decimal.
    ///
    /// # Arguments
    ///
    /// * `risk_free_rate` - Finite annual-effective decimal cash greater than -1;
    ///   affects Sharpe and is retained in report metadata.
    /// * `mar` - Finite decimal hurdle per observation for Sortino and downside.
    /// * `omega_threshold` - Independent finite decimal Omega hurdle per observation.
    /// * `confidence` - Finite confidence strictly between 0.5 and 1 for historical
    ///   R-7 VaR, fractional empirical ES and tail ratio.
    ///
    /// # Returns
    ///
    /// One row per supplied ticker with fixed ordered metric keys, explicit
    /// units/context and each row's own and paired observation provenance.
    /// Undefined and intentional signed-infinite cells preserve their meanings.
    ///
    /// # Errors
    ///
    /// Rejects invalid inputs, absent frequency or benchmark and every request,
    /// metric calculation or table-construction failure atomically.
    pub fn summary(
        &self,
        risk_free_rate: f64,
        mar: f64,
        omega_threshold: f64,
        confidence: f64,
    ) -> Result<TableEnvelope> {
        validate_cash(risk_free_rate)?;
        validate_tail_confidence(confidence, "confidence")?;
        if !mar.is_finite() || !omega_threshold.is_finite() {
            return Err(Error::Validation(
                "summary MAR and Omega threshold must be finite".into(),
            ));
        }
        let ann = self.ann()?;
        let benchmark = self.benchmark()?;
        let n = self.ticker_names.len();
        let mut metrics: [Vec<f64>; 23] = std::array::from_fn(|_| Vec::with_capacity(n));
        for i in 0..n {
            let rets = self.active_returns(i);
            let dd = self.active_drawdown_values(i);
            let max_dd = deepest(dd);
            let hold = self.active_holding_period_for_ticker(i);
            let (cagr_i, geom_i) =
                crate::risk_metrics::return_based::cagr_and_geom_mean(rets, hold)?;
            let mean_i = risk_metrics::mean_return(rets, true, ann)?;
            let vol_i = crate::volatility(rets, ann)?;
            let sharpe_i = crate::sharpe(rets, risk_free_rate, ann)?;
            let (sortino_i, downside_i) =
                crate::risk_metrics::return_based::sortino_and_downside(rets, mar, ann)?;
            let calmar_i = reward_ratio(cagr_i, max_dd.abs())?;
            let (var_i, es_i, tail_i) = risk_metrics::historical_tail_summary(rets, confidence)?;
            let (pair_lhs, pair_rhs) = self.active_two_ticker_returns(i, benchmark);
            let (te_i, ir_i, r2_i) =
                crate::benchmark::regression::pair_summary_metrics(pair_lhs, pair_rhs, ann)?;
            let skew_i = risk_metrics::skewness(rets)?;
            let kurt_i = risk_metrics::kurtosis(rets)?;
            let omega_i = risk_metrics::omega_ratio(rets, omega_threshold)?;
            let gtp_i = risk_metrics::gain_to_pain(rets)?;
            let ulcer_i = ulcer_index(dd)?;
            let pain_i = pain_index(dd)?;
            let total_i = comp_total(rets)?;
            let rec_i = reward_ratio(total_i, max_dd.abs())?;
            let row_vals = [
                cagr_i, mean_i, vol_i, sharpe_i, sortino_i, calmar_i, max_dd, var_i, es_i, te_i,
                ir_i, skew_i, kurt_i, geom_i, downside_i, omega_i, gtp_i, ulcer_i, pain_i, rec_i,
                tail_i, r2_i, total_i,
            ];
            for (col, val) in metrics.iter_mut().zip(row_vals) {
                col.push(val);
            }
        }
        let mut columns = Vec::with_capacity(24);
        columns.push(
            TableColumn::new("ticker", TableColumnData::String(self.ticker_names.clone()))
                .with_role(TableColumnRole::Dimension),
        );
        for ((name, _, _), values) in SUMMARY_METRICS.into_iter().zip(metrics) {
            columns.push(
                TableColumn::new(name, TableColumnData::Float64(values))
                    .with_role(TableColumnRole::Measure),
            );
        }
        let rows = (0..self.ticker_names.len()).map(|i| {
            let own = self.active_span_for_ticker(i);
            let pair = self.active_two_ticker_span(i, benchmark);
            let own_dates = self.dates_for_span(own);
            let pair_dates = self.dates_for_span(pair);
            serde_json::json!({
                "ticker": self.ticker_names[i],
                "own_sample_count": own.len(),
                "own_start": own_dates.first().map(ToString::to_string),
                "own_end": own_dates.last().map(ToString::to_string),
                "holding_start": (!own.is_empty()).then(|| self.price_dates[own.start].to_string()),
                "paired_sample_count": pair.len(),
                "paired_start": pair_dates.first().map(ToString::to_string),
                "paired_end": pair_dates.last().map(ToString::to_string),
                "paired_holding_start": (!pair.is_empty()).then(|| self.price_dates[pair.start].to_string())
            })
        }).collect::<Vec<_>>();
        let metadata = [
            ("kind".into(), "analytics_summary".into()),
            ("risk_free_rate".into(), risk_free_rate.into()),
            ("mar".into(), mar.into()),
            ("omega_threshold".into(), omega_threshold.into()),
            ("confidence".into(), confidence.into()),
            (
                "frequency".into(),
                self.frequency.map(|f| f.to_string()).into(),
            ),
            (
                "benchmark".into(),
                self.ticker_names[benchmark].clone().into(),
            ),
            ("cagr_day_count".into(), "act_365f".into()),
            ("units".into(), summary_units()),
            ("rows".into(), rows.into()),
        ]
        .into();
        let table = TableEnvelope::new(columns, metadata)?;
        validate_summary(&table)?;
        Ok(table)
    }
}

/// Validate an analytics summary after restoring its shared table envelope.
///
/// Generic table deserialization validates columns and row counts; this check
/// additionally admits only the canonical metric layout and financial metadata.
/// It verifies reported structure and availability, not source-data accuracy.
///
/// # Arguments
///
/// * `table` - Restored or constructed fixed analytics summary with numeric
///   result sentinels retained and complete per-row observation provenance.
///
/// # Errors
///
/// Returns [`Error::Validation`] for wrong keys/types/order, invalid required
/// inputs, inconsistent ticker/sample/date metadata or impossible metric results.
pub fn validate_summary(table: &TableEnvelope) -> Result<()> {
    use finstack_quant_core::dates::{Date, PeriodKind, parse_iso_date};
    use serde_json::Value;
    let bad = || Error::Validation("malformed canonical analytics summary".into());
    table.validate()?;
    if table.get_columns().len() != SUMMARY_METRICS.len() + 1 || table.get_row_count() == 0 {
        return Err(bad());
    }
    let ticker_column = &table.get_columns()[0];
    let tickers = ticker_column
        .get_strings()
        .and_then(|column| column.get_plain())
        .map_err(|_| bad())?;
    if ticker_column.name != "ticker" || ticker_column.role != Some(TableColumnRole::Dimension) {
        return Err(bad());
    }
    if super::engine::find_invalid_ticker(tickers).is_some() {
        return Err(bad());
    }
    let mut metrics = Vec::with_capacity(SUMMARY_METRICS.len());
    for (column, (name, needs, range)) in table.get_columns()[1..].iter().zip(SUMMARY_METRICS) {
        if column.name != name || column.role != Some(TableColumnRole::Measure) {
            return Err(bad());
        }
        // Preserve NaN sentinels for the metric-specific checks below.
        let values = column
            .get_float64()
            .and_then(|column| column.get_plain())
            .map_err(|_| bad())?;
        metrics.push((needs, range, values));
    }
    let metadata = table.get_metadata();
    const KEYS: [&str; 10] = [
        "kind",
        "risk_free_rate",
        "mar",
        "omega_threshold",
        "confidence",
        "frequency",
        "benchmark",
        "cagr_day_count",
        "units",
        "rows",
    ];
    if metadata.len() != KEYS.len() || KEYS.iter().any(|key| !metadata.contains_key(*key)) {
        return Err(bad());
    }
    if metadata["kind"].as_str() != Some("analytics_summary")
        || metadata["cagr_day_count"].as_str() != Some("act_365f")
    {
        return Err(bad());
    }
    validate_cash(metadata["risk_free_rate"].as_f64().ok_or_else(bad)?)?;
    for key in ["mar", "omega_threshold"] {
        if !metadata[key].as_f64().is_some_and(f64::is_finite) {
            return Err(bad());
        }
    }
    validate_tail_confidence(
        metadata["confidence"].as_f64().ok_or_else(bad)?,
        "confidence",
    )?;
    metadata["frequency"]
        .as_str()
        .ok_or_else(bad)?
        .parse::<PeriodKind>()?;
    let benchmark = metadata["benchmark"].as_str().ok_or_else(bad)?;
    if !tickers.iter().any(|ticker| ticker == benchmark) {
        return Err(bad());
    }
    if metadata["units"] != summary_units() {
        return Err(bad());
    }
    let rows = metadata["rows"].as_array().ok_or_else(bad)?;
    if rows.len() != tickers.len() {
        return Err(bad());
    }
    let date = |value: &Value| -> Result<Option<Date>> {
        if value.is_null() {
            return Ok(None);
        }
        parse_iso_date(value.as_str().ok_or_else(bad)?).map(Some)
    };
    for (i, row) in rows.iter().enumerate() {
        let row = row.as_object().ok_or_else(bad)?;
        const ROW_KEYS: [&str; 9] = [
            "ticker",
            "own_sample_count",
            "own_start",
            "own_end",
            "holding_start",
            "paired_sample_count",
            "paired_start",
            "paired_end",
            "paired_holding_start",
        ];
        if row.len() != ROW_KEYS.len()
            || ROW_KEYS.iter().any(|key| !row.contains_key(*key))
            || row["ticker"].as_str() != Some(&tickers[i])
        {
            return Err(bad());
        }
        let count = row["own_sample_count"].as_u64().ok_or_else(bad)?;
        let paired = row["paired_sample_count"].as_u64().ok_or_else(bad)?;
        if paired > count {
            return Err(bad());
        }
        let own_bounds = [
            date(&row["holding_start"])?,
            date(&row["own_start"])?,
            date(&row["own_end"])?,
        ];
        let pair_bounds = [
            date(&row["paired_holding_start"])?,
            date(&row["paired_start"])?,
            date(&row["paired_end"])?,
        ];
        for (n, bounds) in [(count, own_bounds), (paired, pair_bounds)] {
            match bounds {
                [None, None, None] if n == 0 => {}
                [Some(open), Some(start), Some(end)]
                    if n > 0
                        && open < start
                        && start <= end
                        && (n == 1) == (start == end)
                        && n <= (end - start).whole_days() as u64 + 1 => {}
                _ => return Err(bad()),
            }
        }
        if paired > 0
            && (pair_bounds[0] < own_bounds[0]
                || pair_bounds[1] < own_bounds[1]
                || pair_bounds[2] > own_bounds[2])
        {
            return Err(bad());
        }
        if tickers[i] == benchmark && (paired != count || pair_bounds != own_bounds) {
            return Err(bad());
        }
        for (needs, range, values) in &metrics {
            let defined = match *needs {
                Own(least) => count >= least,
                Paired(least) => paired >= least,
            };
            let value = values[i];
            if !value.is_nan() && !(defined && range.contains(&value)) {
                return Err(bad());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn perf() -> Performance {
        use finstack_quant_core::dates::{Date, PeriodKind};
        use time::Month;
        let mut dates = (1..=7)
            .map(|day| Date::from_calendar_date(2025, Month::January, day).unwrap())
            .collect::<Vec<_>>();
        dates.push(Date::from_calendar_date(2026, Month::January, 1).unwrap());
        Performance::new(&crate::PerformancePanel {
            dates,
            series: vec![vec![-0.5, 0.0, 1.0, -0.75, 0.0, 3.0, 0.1]],
            kind: crate::PanelSeriesKind::Returns,
            ticker_names: vec!["A".into()],
            benchmark_ticker: Some("A".into()),
            frequency: Some(PeriodKind::Daily),
        })
        .unwrap()
    }

    #[test]
    fn drawdown_reward_population_and_cash_match_independent_arithmetic() {
        let perf = perf();
        // Two episodes, depths 50% and 75%, each observed twice across
        // seven returns. The full year gains 10% before the 2% cash hurdle.
        assert!(
            (perf
                .cagr(CagrDayCount::default(), DayCountContext::default())
                .unwrap()[0]
                - 0.1)
                .abs()
                < 1e-14
        );
        assert!((perf.max_drawdown().unwrap()[0] + 0.75).abs() < 1e-14);
        assert!((perf.ulcer_index().unwrap()[0] - 0.48181205582971576).abs() < 1e-14);
        assert!((perf.burke_ratio(0.02).unwrap()[0] - 0.2348158034257097).abs() < 1e-14);
        assert!((perf.martin_ratio(0.02).unwrap()[0] - 0.16603984693208668).abs() < 1e-14);
        assert!((perf.sterling_ratio(0.02, 1).unwrap()[0] - 0.10666666666666667).abs() < 1e-14);
        assert!((perf.sterling_ratio(0.02, 5).unwrap()[0] - 0.128).abs() < 1e-14);
        assert!(perf.sterling_ratio(0.02, 0).is_err());
        assert!(perf.martin_ratio(-1.0).is_err());
        assert!(perf.burke_ratio(f64::INFINITY).is_err());
    }

    #[test]
    fn cdar_does_not_mistake_rounded_loss_for_terminal_event() {
        use finstack_quant_core::dates::parse_iso_date;
        let perf = Performance::new(&crate::PerformancePanel {
            dates: ["2025-01-01", "2025-01-02", "2025-01-03", "2025-01-04"]
                .iter()
                .map(|s| parse_iso_date(s).unwrap())
                .collect(),
            series: vec![vec![-0.9999999999999999, -0.9999999999999999, 0.0]],
            kind: crate::PanelSeriesKind::Returns,
            ticker_names: vec!["A".into()],
            benchmark_ticker: None,
            frequency: None,
        })
        .unwrap();
        assert_eq!(perf.cdar(0.95).unwrap(), [-1.0]);
        assert!(perf.summary(0.0, 0.0, 0.0, 0.95).is_err());
    }

    #[test]
    fn summary_rejects_nullable_storage_even_with_complete_cells() {
        let summary = perf().summary(0.02, -0.01, 0.005, 0.95).expect("summary");
        for (index, kind) in [(0, "nullable_string"), (1, "nullable_float64")] {
            let mut wire = serde_json::to_value(&summary).expect("serialized summary");
            wire["columns"][index]["data"]["type"] = kind.into();
            let table: TableEnvelope = serde_json::from_value(wire).expect("valid envelope");
            assert!(matches!(validate_summary(&table),
                Err(Error::Validation(message)) if message == "malformed canonical analytics summary"));
        }
    }

    #[test]
    fn summary_retains_inputs_provenance_and_lossless_undefined_cells() {
        let mut perf = perf();
        let table = perf.summary(0.02, -0.01, 0.005, 0.95).unwrap();
        assert_eq!(table.get_metadata()["mar"], -0.01);
        assert_eq!(table.get_metadata()["omega_threshold"], 0.005);
        assert_eq!(table.get_metadata()["rows"][0]["own_sample_count"], 7);
        assert_eq!(table.get_metadata()["rows"][0]["paired_sample_count"], 7);
        assert_eq!(
            table.get_metadata()["rows"][0]["holding_start"],
            "2025-01-01"
        );
        let (columns, mut metadata) = table.into_parts();
        metadata.get_mut("rows").unwrap()[0]["paired_sample_count"] = 8.into();
        let invalid = TableEnvelope::new(columns, metadata).unwrap();
        assert!(validate_summary(&invalid).is_err());
        let later = finstack_quant_core::dates::parse_iso_date("2027-01-01").unwrap();
        perf.reset_date_range(later, later).unwrap();
        let empty = perf.summary(0.02, 0.0, 0.0, 0.95).unwrap();
        assert_eq!(empty.get_row_count(), 1);
        let wire = serde_json::to_string(&empty).unwrap();
        assert!(wire.contains("\"nan\""));
        let restored: TableEnvelope = serde_json::from_str(&wire).unwrap();
        validate_summary(&restored).unwrap();
        assert_eq!(perf.max_drawdown_duration().unwrap(), [None]);
        assert!(perf.summary(0.02, f64::NAN, 0.0, 0.95).is_err());
    }

    #[test]
    fn drawdown_reward_zero_and_numerical_failures_are_distinct() {
        assert!(reward_ratio(0.0, 0.0).unwrap().is_nan());
        assert_eq!(reward_ratio(0.1, 0.0).unwrap(), f64::INFINITY);
        assert_eq!(reward_ratio(-0.1, 0.0).unwrap(), f64::NEG_INFINITY);
        assert!(reward_ratio(f64::MAX, f64::MIN_POSITIVE).is_err());
        assert!(excess_reward(f64::MAX, -f64::MAX).is_err());
        assert!(reward_ratio(f64::NAN, 0.0).unwrap().is_nan());
    }

    #[test]
    fn summary_all_23_metrics_match_standalone_scalar_calls_with_open_episodes() {
        use finstack_quant_core::dates::{Date, PeriodKind};
        use time::Month;
        let dates: Vec<Date> = (1..=8)
            .map(|day| Date::from_calendar_date(2025, Month::January, day).unwrap())
            .collect();
        let perf = Performance::new(&crate::PerformancePanel {
            dates,
            series: vec![
                vec![0.10, -0.20, 0.05, 0.20, -0.15, 0.02, -0.05],
                vec![0.04, -0.03, 0.02, 0.06, -0.02, 0.01, 0.03],
            ],
            kind: crate::PanelSeriesKind::Returns,
            ticker_names: vec!["FUND".into(), "BENCH".into()],
            benchmark_ticker: Some("BENCH".into()),
            frequency: Some(PeriodKind::Daily),
        })
        .unwrap();
        let rf = 0.02;
        let mar = -0.01;
        let omega = 0.005;
        let conf = 0.90;
        let table = perf.summary(rf, mar, omega, conf).unwrap();
        let expected: [Vec<f64>; 23] = [
            perf.cagr(CagrDayCount::default(), DayCountContext::default())
                .unwrap(),
            perf.mean_return(true).unwrap(),
            perf.volatility(true).unwrap(),
            perf.sharpe(rf).unwrap(),
            perf.sortino(mar).unwrap(),
            perf.calmar().unwrap(),
            perf.max_drawdown().unwrap(),
            perf.value_at_risk(conf).unwrap(),
            perf.expected_shortfall(conf).unwrap(),
            perf.tracking_error().unwrap(),
            perf.information_ratio().unwrap(),
            perf.skewness().unwrap(),
            perf.kurtosis().unwrap(),
            perf.geometric_mean().unwrap(),
            perf.downside_deviation(mar).unwrap(),
            perf.omega_ratio(omega).unwrap(),
            perf.gain_to_pain().unwrap(),
            perf.ulcer_index().unwrap(),
            perf.pain_index().unwrap(),
            perf.recovery_factor().unwrap(),
            perf.tail_ratio(conf).unwrap(),
            perf.r_squared().unwrap(),
            perf.cumulative_returns()
                .unwrap()
                .iter()
                .map(|path| *path.last().unwrap())
                .collect(),
        ];
        for (idx, exp_col) in expected.iter().enumerate() {
            let TableColumnData::Float64(actual) = &table.get_columns()[idx + 1].data else {
                panic!("expected Float64 column");
            };
            for (t, (&a, &b)) in actual.iter().zip(exp_col).enumerate() {
                if a.is_nan() && b.is_nan() {
                    continue;
                }
                assert_eq!(
                    a.to_bits(),
                    b.to_bits(),
                    "metric {idx} ticker {t}: {a} != {b}"
                );
            }
        }
        // Max drawdown duration handles open tail episode cleanly without full sort.
        let episodes = perf.drawdown_details(0, usize::MAX).unwrap();
        let max_ep_days = episodes.iter().map(|e| e.duration_days).max();
        assert_eq!(perf.max_drawdown_duration().unwrap()[0], max_ep_days);
    }
}
