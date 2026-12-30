//! Probability that a soft-call trigger is met at a tree node.
//!
//! A soft call is allowed only when the share price closed at or above the
//! trigger level on at least `k` of the `n` trading days of the observation
//! window that ends on the call date. A tree node knows its spot but not the
//! path that reached it, so the node uses the probability of that condition
//! given its spot, and the issuer's call is weighted by it.
//!
//! The past window, read backward from the node, is a random walk in log price
//! with daily standard deviation `σ √(1/252)`. Its drift over a 30-day window
//! is second order and is left out. The node's own close is the first
//! observation; `n − 1` earlier closes follow. The probability is found by
//! backward induction over the days and the count of closes above the trigger,
//! on a grid of log-moneyness `x = ln(S / H)` whose cell edges include `x = 0`,
//! with transition probabilities integrated over each cell. A single step is
//! therefore exact: the probability of closing above the trigger one day
//! earlier, from a cell centre `x`, is `Φ(x / (σ √(1/252)))`.

use crate::PriceTrigger;
use finstack_quant_core::{Result, math::special_functions::norm_cdf};

/// Trading days per year of the daily observations.
const TRADING_DAYS_PER_YEAR: f64 = 252.0;
/// Grid cells per daily standard deviation.
const CELLS_PER_DAILY_SD: f64 = 4.0;
/// Daily standard deviations covered by one transition.
const KERNEL_DAILY_SDS: f64 = 6.0;
/// Window standard deviations covered by the grid on each side of the trigger.
const GRID_WINDOW_SDS: f64 = 6.0;

/// Trigger probability as a function of the node's spot.
#[derive(Debug, Clone)]
pub(super) struct SoftCallProbability {
    /// Trigger level `H` in currency per share.
    level: f64,
    /// Width of one grid cell in log-moneyness; zero for a deterministic walk.
    cell: f64,
    /// Probability at the cell centres `(i + 1/2) · cell`, for
    /// `i = −half_cells .. half_cells − 1`, stored from the lowest centre.
    centres: Vec<f64>,
}

impl SoftCallProbability {
    /// Build the trigger probability of a soft call.
    ///
    /// # Arguments
    ///
    /// * `trigger` - Trigger terms: level as a percent of the conversion price
    ///   and the `required_days_above` of `observation_days` rule.
    /// * `conversion_price` - Conversion price in currency per share; the
    ///   trigger level is `conversion_price × threshold_pct / 100`.
    /// * `volatility` - Annualised lognormal equity volatility as a decimal
    ///   (`0.25` = 25%). Zero makes the past window flat at the node's spot.
    pub(super) fn new(
        trigger: &PriceTrigger,
        conversion_price: f64,
        volatility: f64,
    ) -> Result<Self> {
        let level = trigger.level(conversion_price);
        let days = trigger.observation_days.max(1) as usize;
        let required = trigger.required_days_above.clamp(1, days as u32) as usize;
        let daily_sd = volatility.max(0.0) / TRADING_DAYS_PER_YEAR.sqrt();
        if daily_sd <= f64::EPSILON || days == 1 {
            return Ok(Self {
                level,
                cell: 0.0,
                centres: Vec::new(),
            });
        }

        /// For `observation_days <= 1_000`, `half_cells` is at most 783.
        const MAX_HALF_CELLS: usize = 1024;
        let cell = daily_sd / CELLS_PER_DAILY_SD;
        let half_width =
            GRID_WINDOW_SDS * daily_sd * (days as f64).sqrt() + KERNEL_DAILY_SDS * daily_sd;
        let half_cells = ((half_width / cell).ceil() as usize).min(MAX_HALF_CELLS);
        let size = 2 * half_cells;
        let reach = (KERNEL_DAILY_SDS * CELLS_PER_DAILY_SD).ceil() as isize;
        // Probability of moving `offset` cells in one day, integrated over the
        // landing cell.
        let kernel: Vec<f64> = (-reach..=reach)
            .map(|offset| {
                let upper = (offset as f64 + 0.5) / CELLS_PER_DAILY_SD;
                let lower = (offset as f64 - 0.5) / CELLS_PER_DAILY_SD;
                Ok(norm_cdf(upper)? - norm_cdf(lower)?)
            })
            .collect::<Result<_>>()?;
        let above = |index: usize| index >= half_cells;

        // value[count][index]: probability of reaching `required` closes above
        // the trigger, given `count` so far and the walk at cell `index` after
        // the current number of observations.
        let mut value = vec![vec![0.0; size]; required + 1];
        for row in &mut value[required..] {
            row.fill(1.0);
        }
        let mut next = value.clone();
        for observed in (1..days).rev() {
            // `observed` closes are counted; the next earlier close comes next.
            let remaining = days - observed;
            for (count, row) in next.iter_mut().enumerate().take(required) {
                if count + remaining < required {
                    row.fill(0.0);
                    continue;
                }
                for (index, slot) in row.iter_mut().enumerate() {
                    let mut total = 0.0;
                    for (k, weight) in kernel.iter().enumerate() {
                        let landing = (index as isize + k as isize - reach)
                            .clamp(0, size as isize - 1)
                            as usize;
                        let after = (count + usize::from(above(landing))).min(required);
                        total += weight * value[after][landing];
                    }
                    *slot = total;
                }
            }
            next[required].fill(1.0);
            std::mem::swap(&mut value, &mut next);
        }
        let centres = (0..size)
            .map(|index| value[usize::from(above(index)).min(required)][index])
            .collect();
        Ok(Self {
            level,
            cell,
            centres,
        })
    }

    /// Probability that the trigger is met on the window ending at a node.
    ///
    /// # Arguments
    ///
    /// * `spot` - Node share price in currency per share.
    pub(super) fn at_spot(&self, spot: f64) -> f64 {
        if spot <= 0.0 {
            return 0.0;
        }
        self.at_log_moneyness((spot / self.level).ln())
    }

    /// Probability at log-moneyness `x = ln(S / H)`.
    ///
    /// The node's own close counts, so the probability jumps at `x = 0`; values
    /// are interpolated between cell centres on the same side of the trigger.
    ///
    /// # Arguments
    ///
    /// * `x` - Natural log of node spot over trigger level.
    pub(super) fn at_log_moneyness(&self, x: f64) -> f64 {
        if self.centres.is_empty() {
            return if x >= 0.0 { 1.0 } else { 0.0 };
        }
        let half = self.centres.len() / 2;
        // Fractional centre index: centre i sits at (i − half + 1/2) · cell.
        let position = x / self.cell + half as f64 - 0.5;
        let (low, high) = if x >= 0.0 {
            (half, self.centres.len() - 1)
        } else {
            (0, half - 1)
        };
        let position = position.clamp(low as f64, high as f64);
        let below = position.floor() as usize;
        let above = (below + 1).min(high);
        let weight = position - below as f64;
        self.centres[below] * (1.0 - weight) + self.centres[above] * weight
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trigger(required_days_above: u32, observation_days: u32) -> PriceTrigger {
        PriceTrigger {
            threshold_pct: 130.0,
            observation_days,
            required_days_above,
        }
    }

    // σ = 25.2% gives a daily standard deviation of 0.252 / √252 = √252 / 1000.
    const VOL: f64 = 0.252;

    #[test]
    fn two_day_windows_match_the_normal_distribution() {
        // One earlier close; from 1.125 daily standard deviations away the
        // probability of that close being above the trigger is Φ(±1.125).
        // Standard normal table: Φ(1.125) = 0.869705, Φ(−1.125) = 0.130295.
        let both = SoftCallProbability::new(&trigger(2, 2), 100.0, VOL).expect("valid soft call");
        let either = SoftCallProbability::new(&trigger(1, 2), 100.0, VOL).expect("valid soft call");
        let x = 0.017_858_821_349_685_985;
        assert!((both.at_log_moneyness(x) - 0.869_705).abs() < 1e-6);
        assert!((either.at_log_moneyness(-x) - 0.130_295).abs() < 1e-6);
        assert_eq!(both.at_log_moneyness(-x), 0.0);
        assert_eq!(either.at_log_moneyness(x), 1.0);
    }

    #[test]
    fn more_required_days_lower_the_probability_at_every_spot() {
        let probabilities: Vec<_> = [10, 20, 30]
            .iter()
            .map(|&k| SoftCallProbability::new(&trigger(k, 30), 100.0, 0.25))
            .collect::<Result<_>>()
            .expect("valid soft calls");
        for spot in [110.0, 125.0, 130.0, 135.0, 150.0, 180.0] {
            let p: Vec<f64> = probabilities.iter().map(|q| q.at_spot(spot)).collect();
            assert!(p[0] >= p[1] && p[1] >= p[2], "spot {spot}: {p:?}");
            assert!(p.iter().all(|v| (0.0..=1.0).contains(v)));
        }
        let twenty = &probabilities[1];
        assert!(twenty.at_spot(110.0) < 0.05);
        assert!(twenty.at_spot(200.0) > 0.99);
        assert!(twenty.at_spot(135.0) > twenty.at_spot(131.0));
    }

    #[test]
    fn zero_volatility_reads_the_node_spot_only() {
        let flat = SoftCallProbability::new(&trigger(20, 30), 100.0, 0.0).expect("valid soft call");
        assert_eq!(flat.at_spot(129.99), 0.0);
        assert_eq!(flat.at_spot(130.0), 1.0);
    }
}
