//! Endpoint-assigned calendar/fiscal returns and descriptive occupied-bucket statistics.

use finstack_quant_core::dates::{Date, FiscalConfig, PeriodId, PeriodKind};
use finstack_quant_core::math::elementary::{exp, log};
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::wire::NonFiniteFields;
use serde::{Deserialize, Serialize};

#[cfg(test)]
use super::returns::comp_total;
use super::returns::comp_total_prevalidated;

fn invalid(message: impl Into<String>) -> finstack_quant_core::Error {
    finstack_quant_core::Error::Validation(message.into())
}

/// One occupied calendar bucket, labeled by its last actual return endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "PeriodicReturnWire")]
#[schemars(!try_from, deny_unknown_fields)]
pub struct PeriodicReturn {
    /// Last actual observed return endpoint in this bucket.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Finite compounded decimal simple return, at least `-1`.
    pub value: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PeriodicReturnWire {
    date: Date,
    value: f64,
}

impl TryFrom<PeriodicReturnWire> for PeriodicReturn {
    type Error = finstack_quant_core::Error;
    fn try_from(wire: PeriodicReturnWire) -> Result<Self, Self::Error> {
        if !wire.value.is_finite() || wire.value < -1.0 {
            return Err(invalid("periodic return must be finite and at least -1"));
        }
        Ok(Self {
            date: wire.date,
            value: wire.value,
        })
    }
}

/// Compact actual holding coverage for one selected lookback sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "LookbackSampleWire")]
#[schemars(!try_from, deny_unknown_fields)]
pub struct LookbackSample {
    /// Number of original return intervals selected, rather than calendar buckets.
    pub n_obs: usize,
    /// Actual valuation immediately before the first selected return; absent when empty.
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub holding_start: Option<Date>,
    /// Actual final selected return endpoint; absent when empty.
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub holding_end: Option<Date>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LookbackSampleWire {
    n_obs: usize,
    holding_start: Option<Date>,
    holding_end: Option<Date>,
}

impl TryFrom<LookbackSampleWire> for LookbackSample {
    type Error = finstack_quant_core::Error;
    fn try_from(wire: LookbackSampleWire) -> Result<Self, Self::Error> {
        let sample = Self {
            n_obs: wire.n_obs,
            holding_start: wire.holding_start,
            holding_end: wire.holding_end,
        };
        sample.validate()?;
        Ok(sample)
    }
}

impl LookbackSample {
    pub(crate) fn validate(&self) -> finstack_quant_core::Result<()> {
        match (self.n_obs, self.holding_start, self.holding_end) {
            (0, None, None) => Ok(()),
            (n, Some(start), Some(end)) if n > 0 && start < end => {
                let days = (end - start).whole_days();
                if n as u128 <= days as u128 {
                    Ok(())
                } else {
                    Err(invalid(
                        "lookback observation count exceeds its actual holding days",
                    ))
                }
            }
            _ => Err(invalid(
                "lookback count and actual holding bounds are inconsistent",
            )),
        }
    }
}

/// Equal-weight statistics of occupied aggregation buckets, including partial buckets.
#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "PeriodStatsAdmission")]
#[schemars(!try_from, deny_unknown_fields)]
pub struct PeriodStats {
    /// Number of occupied aggregation buckets, including neutral returns.
    pub n_obs: usize,
    /// Number of strictly positive bucket returns.
    pub wins: usize,
    /// Number of strictly negative bucket returns.
    pub losses: usize,
    /// Largest bucket return, or undefined for no buckets.
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    #[schemars(with = "finstack_quant_core::wire::NonFiniteF64Wire")]
    pub best: f64,
    /// Smallest bucket return, or undefined for no buckets.
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    #[schemars(with = "finstack_quant_core::wire::NonFiniteF64Wire")]
    pub worst: f64,
    /// Longest strictly positive run among successive occupied buckets; missing buckets do not interrupt it.
    pub consecutive_wins: usize,
    /// Longest strictly negative run among successive occupied buckets; observed zero interrupts it.
    pub consecutive_losses: usize,
    /// Positive bucket count divided by all occupied buckets; undefined when empty.
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    #[schemars(with = "finstack_quant_core::wire::NonFiniteF64Wire")]
    pub win_rate: f64,
    /// Arithmetic mean over all occupied bucket returns; undefined when empty.
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    #[schemars(with = "finstack_quant_core::wire::NonFiniteF64Wire")]
    pub avg_return: f64,
    /// Conditional positive-return mean; undefined when no positive bucket exists.
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    #[schemars(with = "finstack_quant_core::wire::NonFiniteF64Wire")]
    pub avg_win: f64,
    /// Conditional negative-return mean, retaining its negative sign; undefined when absent.
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    #[schemars(with = "finstack_quant_core::wire::NonFiniteF64Wire")]
    pub avg_loss: f64,
    /// Conditional mean gain divided by mean loss magnitude; undefined unless both groups exist.
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    #[schemars(with = "finstack_quant_core::wire::NonFiniteF64Wire")]
    pub payoff_ratio: f64,
    /// Sum of gains divided by loss magnitudes; positive infinity for gains without losses.
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    #[schemars(with = "finstack_quant_core::wire::NonFiniteF64Wire")]
    pub profit_factor: f64,
    /// Cardinal Profitability Construct adaptation `profit_factor * win_rate * payoff_ratio`; requires both groups.
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    #[schemars(with = "finstack_quant_core::wire::NonFiniteF64Wire")]
    pub cpc_index: f64,
    /// Signed loss-normalized binary risk fraction `p - q/payoff`, with decisive-bucket probabilities; requires both groups.
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    #[schemars(with = "finstack_quant_core::wire::NonFiniteF64Wire")]
    pub kelly_risk_fraction: f64,
}

#[derive(Serialize, Deserialize)]
#[serde(remote = "PeriodStats", deny_unknown_fields)]
struct PeriodStatsWire {
    n_obs: usize,
    wins: usize,
    losses: usize,
    consecutive_wins: usize,
    consecutive_losses: usize,
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    best: f64,
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    worst: f64,
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    win_rate: f64,
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    avg_return: f64,
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    avg_win: f64,
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    avg_loss: f64,
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    payoff_ratio: f64,
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    profit_factor: f64,
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    cpc_index: f64,
    #[serde(with = "finstack_quant_core::wire::non_finite_f64")]
    kelly_risk_fraction: f64,
}

impl Serialize for PeriodStats {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.validate().map_err(serde::ser::Error::custom)?;
        PeriodStatsWire::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for PeriodStatsAdmission {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        PeriodStatsWire::deserialize(deserializer).map(Self)
    }
}

struct PeriodStatsAdmission(PeriodStats);

impl TryFrom<PeriodStatsAdmission> for PeriodStats {
    type Error = finstack_quant_core::Error;
    fn try_from(value: PeriodStatsAdmission) -> Result<Self, Self::Error> {
        value.0.validate()?;
        Ok(value.0)
    }
}

impl NonFiniteFields for PeriodStats {
    const NON_FINITE_FIELDS: &'static [&'static str] = &[
        "best",
        "worst",
        "win_rate",
        "avg_return",
        "avg_win",
        "avg_loss",
        "payoff_ratio",
        "profit_factor",
        "cpc_index",
        "kelly_risk_fraction",
    ];
}

impl PeriodStats {
    /// Keep each rounded mean inside the observed values it averages.
    ///
    /// An exact mean always lies there. Rounding the sum and then the quotient
    /// can step one unit outside, for example for six returns of `0.006`.
    fn bound_means(&mut self, returns: &[f64]) {
        self.avg_return = self.avg_return.clamp(self.worst, self.best);
        if self.wins > 0 {
            let wins = returns.iter().copied().filter(|value| *value > 0.0);
            self.avg_win = self
                .avg_win
                .clamp(wins.fold(self.best, f64::min), self.best);
        }
        if self.losses > 0 {
            let losses = returns.iter().copied().filter(|value| *value < 0.0);
            self.avg_loss = self
                .avg_loss
                .clamp(self.worst, losses.fold(self.worst, f64::max));
        }
    }

    fn empty() -> Self {
        Self {
            n_obs: 0,
            wins: 0,
            losses: 0,
            best: f64::NAN,
            worst: f64::NAN,
            consecutive_wins: 0,
            consecutive_losses: 0,
            win_rate: f64::NAN,
            avg_return: f64::NAN,
            avg_win: f64::NAN,
            avg_loss: f64::NAN,
            payoff_ratio: f64::NAN,
            profit_factor: f64::NAN,
            cpc_index: f64::NAN,
            kelly_risk_fraction: f64::NAN,
        }
    }

    fn validate(&self) -> finstack_quant_core::Result<()> {
        if self
            .wins
            .checked_add(self.losses)
            .is_none_or(|n| n > self.n_obs)
            || self.consecutive_wins > self.wins
            || self.consecutive_losses > self.losses
            || (self.wins == 0) != (self.consecutive_wins == 0)
            || (self.losses == 0) != (self.consecutive_losses == 0)
        {
            return Err(invalid(
                "period statistics counts and streaks are inconsistent",
            ));
        }
        let min_winning_streak = if self.wins > 0 {
            self.wins.div_ceil(self.n_obs - self.wins + 1)
        } else {
            0
        };
        let min_losing_streak = if self.losses > 0 {
            self.losses.div_ceil(self.n_obs - self.losses + 1)
        } else {
            0
        };
        if self.consecutive_wins < min_winning_streak || self.consecutive_losses < min_losing_streak
        {
            return Err(invalid("period streak is shorter than its counts permit"));
        }
        if (self.wins == self.n_obs
            && self.n_obs > 0
            && (self.consecutive_wins != self.n_obs || self.worst <= 0.0))
            || (self.losses == self.n_obs
                && self.n_obs > 0
                && (self.consecutive_losses != self.n_obs || self.best >= 0.0))
        {
            return Err(invalid(
                "all-win/all-loss period statistics require their full occupied streak and strict extrema",
            ));
        }
        if self.n_obs == 0 {
            if [
                self.best,
                self.worst,
                self.win_rate,
                self.avg_return,
                self.avg_win,
                self.avg_loss,
                self.payoff_ratio,
                self.profit_factor,
                self.cpc_index,
                self.kelly_risk_fraction,
            ]
            .iter()
            .any(|value| !value.is_nan())
            {
                return Err(invalid(
                    "empty period statistics must have undefined floating estimates",
                ));
            }
            return Ok(());
        }
        if !self.best.is_finite()
            || !self.worst.is_finite()
            || self.worst < -1.0
            || self.best < self.worst
            || !self.avg_return.is_finite()
            || self.avg_return < self.worst
            || self.avg_return > self.best
            || self
                .win_rate
                .partial_cmp(&(self.wins as f64 / self.n_obs as f64))
                != Some(std::cmp::Ordering::Equal)
            || (self.wins == 0 && self.best > 0.0)
            || (self.losses == 0 && self.worst < 0.0)
            || (self.wins > 0 && self.best <= 0.0)
            || (self.losses > 0 && self.worst >= 0.0)
            || (self.n_obs - self.wins - self.losses > 0 && (self.best < 0.0 || self.worst > 0.0))
        {
            return Err(invalid(
                "period statistics extrema, mean or win rate are inconsistent",
            ));
        }
        if (self.wins == 0 && !self.avg_win.is_nan())
            || (self.wins > 0
                && (!self.avg_win.is_finite() || self.avg_win <= 0.0 || self.avg_win > self.best))
            || (self.losses == 0 && !self.avg_loss.is_nan())
            || (self.losses > 0
                && (!self.avg_loss.is_finite()
                    || self.avg_loss >= 0.0
                    || self.avg_loss < self.worst))
        {
            return Err(invalid(
                "period statistics conditional mean availability is inconsistent",
            ));
        }
        if self.wins > 0 && self.losses > 0 {
            if !self.payoff_ratio.is_finite()
                || self.payoff_ratio <= 0.0
                || !self.profit_factor.is_finite()
                || self.profit_factor <= 0.0
                || !self.cpc_index.is_finite()
                || self.cpc_index <= 0.0
                || !self.kelly_risk_fraction.is_finite()
                || self.kelly_risk_fraction > 1.0
            {
                return Err(invalid(
                    "two-sided period statistics require finite representable ratios",
                ));
            }
        } else {
            if !self.payoff_ratio.is_nan()
                || !self.cpc_index.is_nan()
                || !self.kelly_risk_fraction.is_nan()
            {
                return Err(invalid(
                    "two-sided period estimates are undefined without both groups",
                ));
            }
            let profit_ok = if self.wins > 0 {
                self.profit_factor == f64::INFINITY
            } else if self.losses > 0 {
                self.profit_factor == 0.0
            } else {
                self.profit_factor.is_nan()
            };
            if !profit_ok {
                return Err(invalid("profit-factor availability is inconsistent"));
            }
        }
        Ok(())
    }
}

/// Compound each occupied bucket and label it by its actual last endpoint.
pub(crate) fn group_period_buckets(
    dates: &[Date],
    returns: &[f64],
    frequency: PeriodKind,
    fiscal_config: Option<FiscalConfig>,
) -> finstack_quant_core::Result<Vec<PeriodicReturn>> {
    if dates.len() != returns.len() {
        return Err(invalid(
            "period grouping requires equal date/return lengths and strictly ascending dates",
        ));
    }
    if dates.is_empty() {
        return Ok(Vec::new());
    }
    let len = dates.len();
    for i in 0..len {
        if i > 0 && dates[i - 1] >= dates[i] {
            return Err(invalid(
                "period grouping requires equal date/return lengths and strictly ascending dates",
            ));
        }
        let r = returns[i];
        if !r.is_finite() || r < -1.0 || (r <= -1.0 && i + 1 != len) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "return {i} must be finite and greater than -1, except a final terminal -1"
            )));
        }
    }
    let mut result = Vec::new();
    let mut start = 0;
    if let Some(config) = fiscal_config {
        let mut current_pid = PeriodId::from_date(dates[0], frequency, Some(config))?;
        for i in 1..len {
            let pid = PeriodId::from_date(dates[i], frequency, Some(config))?;
            if pid != current_pid {
                result.push(PeriodicReturn {
                    date: dates[i - 1],
                    value: comp_total_prevalidated(&returns[start..i])?,
                });
                start = i;
                current_pid = pid;
            }
        }
        result.push(PeriodicReturn {
            date: dates[len - 1],
            value: comp_total_prevalidated(&returns[start..])?,
        });
        return Ok(result);
    }

    if frequency == PeriodKind::Daily {
        result.reserve(len);
        for i in 0..len {
            let _ = PeriodId::from_date(dates[i], PeriodKind::Daily, None)?;
            result.push(PeriodicReturn {
                date: dates[i],
                value: returns[i],
            });
        }
        return Ok(result);
    }

    let mut bucket_end = PeriodId::from_date(dates[0], frequency, None)?.bounds()?.1;
    for i in 1..len {
        if dates[i] >= bucket_end {
            result.push(PeriodicReturn {
                date: dates[i - 1],
                value: comp_total_prevalidated(&returns[start..i])?,
            });
            start = i;
            bucket_end = PeriodId::from_date(dates[i], frequency, None)?.bounds()?.1;
        }
    }
    result.push(PeriodicReturn {
        date: dates[len - 1],
        value: comp_total_prevalidated(&returns[start..])?,
    });
    Ok(result)
}

/// Fast path returning only bucketed returns from already-validated dates & returns.
pub(crate) fn group_period_bucket_values_prevalidated(
    dates: &[Date],
    returns: &[f64],
    frequency: PeriodKind,
    fiscal_config: Option<FiscalConfig>,
) -> finstack_quant_core::Result<Vec<f64>> {
    if fiscal_config.is_some() || frequency == PeriodKind::Daily {
        let grouped = group_period_buckets(dates, returns, frequency, fiscal_config)?;
        return Ok(grouped.into_iter().map(|p| p.value).collect());
    }
    if dates.is_empty() {
        return Ok(Vec::new());
    }
    let len = dates.len();
    let mut bucket_end = PeriodId::from_date(dates[0], frequency, None)?.bounds()?.1;
    let mut values = Vec::with_capacity((len / 16).max(8));
    let mut start = 0;
    let r0 = returns[0];
    if r0 <= -1.0 {
        return Ok(vec![-1.0]);
    }
    let mut d = r0;
    let mut fast_ok = r0.abs() <= 0.5 && (r0 == 0.0 || r0.is_normal());

    for i in 1..len {
        let date = dates[i];
        let r = returns[i];
        if date >= bucket_end {
            let bucket_val = if fast_ok {
                d
            } else {
                comp_total_prevalidated(&returns[start..i])?
            };
            values.push(bucket_val);
            start = i;
            bucket_end = PeriodId::from_date(date, frequency, None)?.bounds()?.1;
            if r <= -1.0 {
                values.push(-1.0);
                return Ok(values);
            }
            d = r;
            fast_ok = r.abs() <= 0.5 && (r == 0.0 || r.is_normal());
            continue;
        }
        if r <= -1.0 {
            values.push(-1.0);
            return Ok(values);
        }
        if fast_ok {
            if r.abs() > 0.5 {
                fast_ok = false;
            } else {
                let new_d = (d + r) + d * r;
                let scale = d.abs() + r.abs();
                if !new_d.is_finite()
                    || new_d <= -0.5
                    || (scale > 0.0 && new_d.abs() <= 1e-13 * scale && new_d != 0.0)
                    || (new_d != 0.0 && !new_d.is_normal())
                {
                    fast_ok = false;
                } else {
                    d = new_d;
                }
            }
        }
    }
    let last_val = if fast_ok {
        d
    } else {
        comp_total_prevalidated(&returns[start..])?
    };
    values.push(last_val);
    Ok(values)
}

fn checked_positive_exp(log_value: f64, label: &str) -> finstack_quant_core::Result<f64> {
    let value = exp(log_value);
    if !value.is_finite() || value == 0.0 {
        Err(finstack_quant_core::Error::Internal(format!(
            "{label} is not representable"
        )))
    } else {
        Ok(value)
    }
}

pub(crate) fn period_stats_slice(returns: &[f64]) -> finstack_quant_core::Result<PeriodStats> {
    // Bucket reports can round positive wealth to -1 without terminating later source buckets.
    if returns
        .iter()
        .any(|value| !value.is_finite() || *value < -1.0)
    {
        return Err(invalid(
            "period statistics require finite bucket returns at least -1",
        ));
    }
    if returns.is_empty() {
        return Ok(PeriodStats::empty());
    }
    let mut stats = PeriodStats::empty();
    stats.n_obs = returns.len();
    stats.best = f64::NEG_INFINITY;
    stats.worst = f64::INFINITY;
    let mut raw_total = NeumaierAccumulator::new();
    let mut raw_gains = NeumaierAccumulator::new();
    let mut raw_losses = NeumaierAccumulator::new();
    let mut raw_total_ok = true;
    let mut raw_gains_ok = true;
    let mut raw_losses_ok = true;
    let mut win_streak = 0;
    let mut loss_streak = 0;
    for &value in returns {
        if value > stats.best {
            stats.best = value;
        }
        if value < stats.worst {
            stats.worst = value;
        }
        raw_total_ok &= raw_total.add(value).is_ok();
        if value > 0.0 {
            stats.wins += 1;
            win_streak += 1;
            loss_streak = 0;
            stats.consecutive_wins = stats.consecutive_wins.max(win_streak);
            raw_gains_ok &= raw_gains.add(value).is_ok();
        } else if value < 0.0 {
            stats.losses += 1;
            loss_streak += 1;
            win_streak = 0;
            stats.consecutive_losses = stats.consecutive_losses.max(loss_streak);
            raw_losses_ok &= raw_losses.add(-value).is_ok();
        } else {
            win_streak = 0;
            loss_streak = 0;
        }
    }
    if raw_total_ok
        && raw_gains_ok
        && raw_losses_ok
        && let Ok(net) = raw_total.get_total()
        && net.is_finite()
        && let Ok(gain_sum) = raw_gains.get_total()
        && gain_sum.is_finite()
        && let Ok(loss_sum) = raw_losses.get_total()
        && loss_sum.is_finite()
    {
        let n_f = stats.n_obs as f64;
        stats.avg_return = net / n_f;
        stats.win_rate = stats.wins as f64 / n_f;
        let avg_ok = !(stats.avg_return == 0.0 && net != 0.0);
        let win_ok = if stats.wins > 0 {
            stats.avg_win = gain_sum / stats.wins as f64;
            stats.avg_win != 0.0 && stats.avg_win.is_finite()
        } else {
            true
        };
        let loss_ok = if stats.losses > 0 {
            stats.avg_loss = -loss_sum / stats.losses as f64;
            stats.avg_loss != 0.0 && stats.avg_loss.is_finite()
        } else {
            true
        };
        if avg_ok && win_ok && loss_ok {
            stats.bound_means(returns);
            if stats.wins > 0 && stats.losses > 0 {
                let pf = gain_sum / loss_sum;
                let pr = stats.avg_win / -stats.avg_loss;
                let cpc = pf * (pf * (stats.losses as f64 / n_f));
                let p = stats.wins as f64 / (stats.wins + stats.losses) as f64;
                let kelly = p * (net / gain_sum);
                if pf.is_finite()
                    && pf > 0.0
                    && pr.is_finite()
                    && pr > 0.0
                    && cpc.is_finite()
                    && cpc > 0.0
                    && kelly.is_finite()
                    && !(kelly == 0.0 && net != 0.0)
                {
                    stats.profit_factor = pf;
                    stats.payoff_ratio = pr;
                    stats.cpc_index = cpc;
                    stats.kelly_risk_fraction = kelly;
                    stats.validate()?;
                    return Ok(stats);
                }
            } else {
                if stats.wins > 0 {
                    stats.profit_factor = f64::INFINITY;
                } else if stats.losses > 0 {
                    stats.profit_factor = 0.0;
                }
                stats.validate()?;
                return Ok(stats);
            }
        }
    }
    period_stats_scaled(returns)
}

#[cold]
fn period_stats_scaled(returns: &[f64]) -> finstack_quant_core::Result<PeriodStats> {
    let scale = returns.iter().copied().map(f64::abs).fold(0.0, f64::max);
    let mut stats = PeriodStats::empty();
    stats.n_obs = returns.len();
    stats.best = returns.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    stats.worst = returns.iter().copied().fold(f64::INFINITY, f64::min);
    let mut total_sum = NeumaierAccumulator::new();
    let mut gains = NeumaierAccumulator::new();
    let mut losses = NeumaierAccumulator::new();
    let mut raw_total = NeumaierAccumulator::new();
    let mut raw_gains = NeumaierAccumulator::new();
    let mut raw_losses = NeumaierAccumulator::new();
    let gain_scale = stats.best.max(0.0);
    let loss_scale = (-stats.worst).max(0.0);
    let mut raw_total_ok = true;
    let mut raw_gains_ok = true;
    let mut raw_losses_ok = true;
    let mut win_streak = 0;
    let mut loss_streak = 0;
    for &value in returns {
        raw_total_ok &= raw_total.add(value).is_ok();
        if scale > 0.0 {
            total_sum.add(value / scale)?;
        }
        if value > 0.0 {
            stats.wins += 1;
            win_streak += 1;
            loss_streak = 0;
            stats.consecutive_wins = stats.consecutive_wins.max(win_streak);
            gains.add(value / gain_scale)?;
            raw_gains_ok &= raw_gains.add(value).is_ok();
        } else if value < 0.0 {
            stats.losses += 1;
            loss_streak += 1;
            win_streak = 0;
            stats.consecutive_losses = stats.consecutive_losses.max(loss_streak);
            losses.add(-value / loss_scale)?;
            raw_losses_ok &= raw_losses.add(-value).is_ok();
        } else {
            win_streak = 0;
            loss_streak = 0;
        }
    }
    let net = if raw_total_ok {
        raw_total.get_total().ok().filter(|v| v.is_finite())
    } else {
        None
    };
    let scaled_total = total_sum.get_total()?;
    stats.avg_return = if let Some(net) = net {
        net / stats.n_obs as f64
    } else {
        scale * (scaled_total / stats.n_obs as f64)
    };
    if stats.avg_return == 0.0
        && (net.is_some_and(|v| v != 0.0) || (net.is_none() && scaled_total != 0.0))
    {
        return Err(finstack_quant_core::Error::Internal(
            "mean bucket return underflowed".into(),
        ));
    }
    stats.win_rate = stats.wins as f64 / stats.n_obs as f64;
    let raw_gain_sum = if raw_gains_ok {
        raw_gains.get_total().ok().filter(|v| v.is_finite())
    } else {
        None
    };
    let scaled_gains = gains.get_total()?;
    if stats.wins > 0 {
        stats.avg_win = if let Some(gain_sum) = raw_gain_sum {
            gain_sum / stats.wins as f64
        } else {
            gain_scale * (scaled_gains / stats.wins as f64)
        };
    }
    let raw_loss_sum = if raw_losses_ok {
        raw_losses.get_total().ok().filter(|v| v.is_finite())
    } else {
        None
    };
    let scaled_losses = losses.get_total()?;
    if stats.losses > 0 {
        stats.avg_loss = if let Some(loss_sum) = raw_loss_sum {
            -loss_sum / stats.losses as f64
        } else {
            -loss_scale * (scaled_losses / stats.losses as f64)
        };
    }
    if (stats.wins > 0 && stats.avg_win == 0.0) || (stats.losses > 0 && stats.avg_loss == 0.0) {
        return Err(finstack_quant_core::Error::Internal(
            "conditional mean is not representable".into(),
        ));
    }
    stats.bound_means(returns);
    if stats.wins > 0 && stats.losses > 0 {
        let direct_pf = match (raw_gain_sum, raw_loss_sum) {
            (Some(g), Some(l)) => g / l,
            _ => f64::NAN,
        };
        stats.profit_factor = if direct_pf.is_finite() && direct_pf > 0.0 {
            direct_pf
        } else {
            // Scale only when raw gross sums or intermediate quotients exceed
            // binary64 range; ordinary direct division preserves adjacent ratios.
            let direct = (gain_scale / loss_scale) * (scaled_gains / scaled_losses);
            if direct.is_finite() && direct > 0.0 {
                direct
            } else {
                checked_positive_exp(
                    log(gain_scale) - log(loss_scale) + log(scaled_gains) - log(scaled_losses),
                    "profit factor",
                )?
            }
        };
        stats.payoff_ratio = stats.avg_win / -stats.avg_loss;
        if !stats.payoff_ratio.is_finite() || stats.payoff_ratio == 0.0 {
            return Err(finstack_quant_core::Error::Internal(
                "payoff ratio is not representable".into(),
            ));
        }
        // The inner factor L/N is at most one, so this order cannot overflow
        // an intermediate when the requested final CPC is representable.
        stats.cpc_index = stats.profit_factor
            * (stats.profit_factor * (stats.losses as f64 / stats.n_obs as f64));
        if !stats.cpc_index.is_finite() || stats.cpc_index == 0.0 {
            return Err(finstack_quant_core::Error::Internal(
                "CPC index is not representable".into(),
            ));
        }
        let p = stats.wins as f64 / (stats.wins + stats.losses) as f64;
        // K = p * (G-D)/G. A compensated direct net retains a tiny signed
        // Kelly estimate when gains and losses nearly cancel.
        stats.kelly_risk_fraction = match (net, raw_gain_sum) {
            (Some(net), Some(gain_sum)) => p * (net / gain_sum),
            _ => p * ((scaled_total / scaled_gains) * (scale / gain_scale)),
        };
        if !stats.kelly_risk_fraction.is_finite()
            || (stats.kelly_risk_fraction == 0.0
                && (net.is_some_and(|v| v != 0.0) || (net.is_none() && scaled_total != 0.0)))
        {
            return Err(finstack_quant_core::Error::Internal(
                "Kelly risk fraction is not representable".into(),
            ));
        }
    } else if stats.wins > 0 {
        stats.profit_factor = f64::INFINITY;
    } else if stats.losses > 0 {
        stats.profit_factor = 0.0;
    }
    stats.validate()?;
    Ok(stats)
}
#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::PeriodKind;
    use time::Month;

    fn d(y: i32, m: u8, day: u8) -> Date {
        finstack_quant_core::dates::create_date(y, Month::try_from(m).expect("valid month"), day)
            .expect("valid date")
    }

    #[test]
    fn group_period_buckets_monthly_reconciles() {
        let dates = vec![
            d(2021, 1, 5),
            d(2021, 1, 20),
            d(2021, 2, 10),
            d(2021, 2, 25),
        ];
        let rets = vec![0.01, 0.02, -0.01, 0.03];
        let out = group_period_buckets(&dates, &rets, PeriodKind::Monthly, None)
            .expect("representable calendar periods");

        assert_eq!(out.len(), 2);
        assert_eq!(out[0].date, d(2021, 1, 20));
        assert_eq!(out[1].date, d(2021, 2, 25));
        // Decimal gross factors over January, February and all four observations.
        assert!((out[0].value - 0.0302).abs() < 1e-12);
        assert!((out[1].value - 0.0197).abs() < 1e-12);
        assert!((comp_total(&rets).unwrap() - 0.05049494).abs() < 1e-12);
    }

    #[test]
    fn group_period_buckets_empty_is_empty() {
        let out = group_period_buckets(&[], &[], PeriodKind::Monthly, None)
            .expect("representable calendar periods");
        assert!(out.is_empty());
    }

    #[test]
    fn period_stats_non_finite_fields_match_serde_sentinels() {
        let stats = PeriodStats {
            n_obs: 0,
            wins: 0,
            losses: 0,
            best: f64::NAN,
            worst: f64::NAN,
            consecutive_wins: 0,
            consecutive_losses: 0,
            win_rate: f64::NAN,
            avg_return: f64::NAN,
            avg_win: f64::NAN,
            avg_loss: f64::NAN,
            payoff_ratio: f64::NAN,
            profit_factor: f64::NAN,
            cpc_index: f64::NAN,
            kelly_risk_fraction: f64::NAN,
        };
        crate::test_support::assert_non_finite_fields(&stats);
    }

    #[test]
    fn group_by_monthly() {
        let dates = vec![d(2025, 1, 2), d(2025, 1, 3), d(2025, 2, 3), d(2025, 2, 4)];
        let returns = vec![0.01, 0.02, -0.01, 0.03];
        let grouped = group_period_buckets(&dates, &returns, PeriodKind::Monthly, None)
            .expect("representable calendar periods");
        assert_eq!(grouped.len(), 2);
        assert_eq!(grouped[0].date, d(2025, 1, 3));
        assert_eq!(grouped[1].date, d(2025, 2, 4));
    }

    #[test]
    fn period_stats_basic() {
        let stats = period_stats_slice(&[0.05, -0.02, 0.03, 0.01]).unwrap();
        assert!((stats.best - 0.05).abs() < 1e-12);
        assert!((stats.worst - (-0.02)).abs() < 1e-12);
        assert!((stats.win_rate - 0.75).abs() < 1e-12);
    }

    #[test]
    fn period_stats_empty() {
        let stats = period_stats_slice(&[]).unwrap();
        assert!(stats.win_rate.is_nan());
    }

    #[test]
    fn period_stats_all_winning_has_only_defined_empirical_profit_factor() {
        let stats = period_stats_slice(&[0.02, 0.01, 0.03]).unwrap();
        assert!(stats.payoff_ratio.is_nan());
        assert!(stats.profit_factor.is_infinite());
        assert!(stats.cpc_index.is_nan());
        assert!(stats.kelly_risk_fraction.is_nan());
    }

    #[test]
    fn period_stats_without_gains_or_losses_has_undefined_ratios() {
        let stats = period_stats_slice(&[0.0, 0.0]).unwrap();
        assert!(stats.payoff_ratio.is_nan());
        assert!(stats.profit_factor.is_nan());
        assert!(stats.cpc_index.is_nan());
        assert!(stats.kelly_risk_fraction.is_nan());
    }

    #[test]
    fn neutral_bucket_changes_cpc_but_not_loss_normalized_kelly() {
        let three = period_stats_slice(&[0.02, -0.01, 0.0]).unwrap();
        let two = period_stats_slice(&[0.02, -0.01]).unwrap();
        assert_eq!((three.n_obs, three.wins, three.losses), (3, 1, 1));
        assert!((three.payoff_ratio - 2.0).abs() < 1e-14);
        assert!((three.profit_factor - 2.0).abs() < 1e-14);
        assert!((three.cpc_index - 1.3333333333333333).abs() < 1e-14);
        assert!((two.cpc_index - 2.0).abs() < 1e-14);
        assert!((three.kelly_risk_fraction - 0.25).abs() < 1e-14);
        assert!((two.kelly_risk_fraction - 0.25).abs() < 1e-14);
    }

    #[test]
    fn losses_without_gains_preserve_defined_zero_profit_factor() {
        let stats = period_stats_slice(&[-0.01, -0.03]).unwrap();
        assert_eq!(stats.profit_factor, 0.0);
        assert!(stats.avg_win.is_nan());
        assert!((stats.avg_loss + 0.02).abs() < 1e-16);
        assert!(stats.kelly_risk_fraction.is_nan());
    }

    #[test]
    fn period_stat_wire_preserves_all_undefined_fields_and_rejects_bad_counts() {
        let stats = period_stats_slice(&[]).unwrap();
        let json = serde_json::to_value(&stats).unwrap();
        assert_eq!(json["best"], "nan");
        let restored: PeriodStats = serde_json::from_value(json.clone()).unwrap();
        assert!(restored.avg_return.is_nan());
        let mut invalid = json;
        invalid["wins"] = serde_json::json!(1);
        assert!(serde_json::from_value::<PeriodStats>(invalid).is_err());
    }

    #[test]
    fn period_grouping_never_truncates_or_reorders_input() {
        let dates = [d(2025, 1, 2), d(2025, 1, 3)];
        assert!(group_period_buckets(&dates, &[0.01], PeriodKind::Monthly, None).is_err());
        assert!(
            group_period_buckets(
                &[dates[1], dates[0]],
                &[0.01, 0.02],
                PeriodKind::Monthly,
                None
            )
            .is_err()
        );
    }

    #[test]
    fn rounded_bucket_loss_does_not_terminate_original_history() {
        let dates = [d(2025, 1, 2), d(2025, 1, 3), d(2025, 2, 3)];
        let returns = [-0.999999999, -0.999999999, 0.02];
        let buckets = group_period_buckets(&dates, &returns, PeriodKind::Monthly, None).unwrap();
        assert_eq!(buckets[0].value, -1.0);
        assert!((buckets[1].value - 0.02).abs() < 1e-16);
        let values: Vec<f64> = buckets.iter().map(|bucket| bucket.value).collect();
        assert!(period_stats_slice(&values).is_ok());
    }

    #[test]
    fn scaled_means_do_not_overflow_defined_one_sided_statistics() {
        let stats = period_stats_slice(&[f64::MAX, f64::MAX]).unwrap();
        assert_eq!(stats.avg_return, f64::MAX);
        assert_eq!(stats.avg_win, f64::MAX);
        assert_eq!(stats.profit_factor, f64::INFINITY);
        assert!(stats.cpc_index.is_nan());
    }

    #[test]
    fn missing_calendar_bucket_does_not_interrupt_occupied_streak() {
        let buckets = group_period_buckets(
            &[d(2025, 1, 3), d(2025, 3, 3)],
            &[0.01, 0.02],
            PeriodKind::Monthly,
            None,
        )
        .unwrap();
        let values: Vec<f64> = buckets.iter().map(|bucket| bucket.value).collect();
        let stats = period_stats_slice(&values).unwrap();
        assert_eq!(stats.n_obs, 2);
        assert_eq!(stats.consecutive_wins, 2);
    }

    #[test]
    fn unrepresentable_nonzero_bucket_mean_is_a_calculation_failure() {
        let error = period_stats_slice(&[f64::from_bits(1), 0.0]).unwrap_err();
        assert!(matches!(error, finstack_quant_core::Error::Internal(_)));
    }

    #[test]
    fn adjacent_gain_loss_ratio_retains_signed_kelly_difference() {
        // Exact adjacent binary64 inputs and the 70-digit decimal loss-normalized fraction.
        let stats = period_stats_slice(&[0.010000000000000002, -0.01]).unwrap();
        assert_eq!(stats.profit_factor, 1.0000000000000002);
        assert_eq!(stats.payoff_ratio, 1.0000000000000002);
        assert_eq!(stats.kelly_risk_fraction, 8.673617379884034e-17);
        assert!(stats.kelly_risk_fraction > 0.0);
    }

    #[test]
    fn restoration_rejects_impossible_unanimous_streak() {
        let stats = period_stats_slice(&[0.02, 0.03]).unwrap();
        let mut wire = serde_json::to_value(stats).unwrap();
        wire["consecutive_wins"] = serde_json::json!(1);
        assert!(serde_json::from_value::<PeriodStats>(wire).is_err());
    }

    #[test]
    fn restoration_enforces_streak_count_feasibility_with_mixed_outcomes() {
        let stats = period_stats_slice(&[0.02, 0.03, -0.01, 0.04]).unwrap();
        let mut wire = serde_json::to_value(stats).unwrap();
        wire["consecutive_wins"] = serde_json::json!(1);
        assert!(serde_json::from_value::<PeriodStats>(wire).is_err());
    }

    #[test]
    fn weekly_grouping_uses_iso_week_boundaries_across_year_end() {
        let dates = vec![d(2024, 12, 30), d(2024, 12, 31), d(2025, 1, 2)];
        let returns = vec![0.01, 0.02, 0.03];

        let grouped = group_period_buckets(&dates, &returns, PeriodKind::Weekly, None)
            .expect("representable calendar periods");

        assert_eq!(
            grouped.len(),
            1,
            "all observations should fall in one ISO week"
        );
        assert_eq!(grouped[0].date, d(2025, 1, 2));
        assert!((grouped[0].value - 0.061106).abs() < 1e-12);
    }
}

#[cfg(test)]
mod fiscal_reconciliation {
    use super::*;
    use finstack_quant_core::dates::parse_iso_date;

    #[test]
    fn fiscal_buckets_reconcile_at_every_frequency() {
        let dates = [
            "2024-04-05",
            "2024-04-06",
            "2024-05-05",
            "2024-05-06",
            "2024-10-06",
        ]
        .map(|value| parse_iso_date(value).unwrap());
        let returns = [0.01, -0.02, 0.03, 0.04, -0.01];
        // Calendar ledger for an April 6 fiscal start. Week five contains
        // both May observations, while May 6 begins fiscal month two.
        type ExpectedBuckets = &'static [(usize, f64)];
        let by_frequency: [(PeriodKind, ExpectedBuckets); 6] = [
            (
                PeriodKind::Daily,
                &[(0, 0.01), (1, -0.02), (2, 0.03), (3, 0.04), (4, -0.01)],
            ),
            (
                PeriodKind::Weekly,
                &[(0, 0.01), (1, -0.02), (3, 0.0712), (4, -0.01)],
            ),
            (
                PeriodKind::Monthly,
                &[(0, 0.01), (2, 0.0094), (3, 0.04), (4, -0.01)],
            ),
            (
                PeriodKind::Quarterly,
                &[(0, 0.01), (3, 0.049776), (4, -0.01)],
            ),
            (
                PeriodKind::SemiAnnual,
                &[(0, 0.01), (3, 0.049776), (4, -0.01)],
            ),
            (PeriodKind::Annual, &[(0, 0.01), (4, 0.03927824)]),
        ];
        assert!((comp_total(&returns).unwrap() - 0.0496710224).abs() < 1e-12);
        for (kind, ledger) in by_frequency {
            let grouped = group_period_buckets(
                &dates,
                &returns,
                kind,
                Some(FiscalConfig::new(4, 6).expect("valid fiscal start")),
            )
            .unwrap();
            assert_eq!(grouped.len(), ledger.len(), "{kind}");
            for (bucket, &(index, amount)) in grouped.iter().zip(ledger) {
                assert_eq!(bucket.date, dates[index], "{kind}");
                assert!((bucket.value - amount).abs() < 1e-12, "{kind}");
            }
        }
    }
}
