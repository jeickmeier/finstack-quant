//! Paired, discretely monitored equity outcomes at one election.
use finstack_quant_core::math::{
    MAX_WORKSPACE_BYTES, random::Pcg64Rng, summation::NeumaierAccumulator, time_grid::TimeGrid,
};
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};

/// Explicit nested GBM and replay controls for one eligible coupon.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EquityComparisonParams {
    /// Positive number of paired paths.
    #[schemars(range(min = 1))]
    pub paths: usize,
    /// Positive number of discrete observation intervals including maturity.
    #[schemars(range(min = 1))]
    pub steps: usize,
    /// Positive horizon in model years.
    #[schemars(extend("exclusiveMinimum" = 0.0))]
    pub horizon: f64,
    /// Finite continuously compounded annual decimal risk-free rate.
    pub risk_free_rate: f64,
    /// Nonnegative annual decimal volatility of assets.
    #[schemars(range(min = 0.0))]
    pub asset_vol: f64,
    /// Exact PCG seed, serialized as a decimal string.
    #[serde(with = "finstack_quant_core::wire::seed")]
    #[schemars(with = "finstack_quant_core::wire::SeedWire")]
    pub seed: u64,
    /// Exact PCG stream, serialized as a decimal string.
    #[serde(with = "finstack_quant_core::wire::seed")]
    #[schemars(with = "finstack_quant_core::wire::SeedWire")]
    pub stream: u64,
    /// Maximum admitted path-step pairs per decision, a positive safe integer.
    #[schemars(range(min = 1))]
    pub work_budget: usize,
}

/// Validated comparison of two actions under a common discretely monitored GBM.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "EquityComparisonParams")]
pub struct EquityComparison(EquityComparisonParams);

/// One paired comparison, with amounts on the original monetary basis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EquityDecision {
    /// True only for a strictly positive paired mean.
    pub should_pik: bool,
    /// Mean undiscounted PIK equity minus cash equity.
    pub mean_difference: f64,
    /// Whether the cash action touched or breached its barrier at origin.
    pub cash_breached: bool,
    /// Whether the PIK action touched or breached its barrier at origin.
    pub pik_breached: bool,
    /// Supplied model assumptions, work limit and actual PCG replay identity.
    pub controls: EquityComparisonParams,
}

impl TryFrom<EquityComparisonParams> for EquityComparison {
    type Error = Error;

    fn try_from(params: EquityComparisonParams) -> Result<Self> {
        if params.paths == 0
            || params.steps == 0
            || params.work_budget == 0
            || params.work_budget as u64 >= 1_u64 << 53
            || params
                .paths
                .checked_mul(params.steps)
                .is_none_or(|work| work > params.work_budget)
        {
            return Err(Error::Validation("equity comparison requires positive paths and steps with paths * steps within a positive safe-integer work_budget".into()));
        }
        // TimeGrid retains steps + 1 knots and one width per interval.
        if params.steps >= MAX_WORKSPACE_BYTES / (2 * size_of::<f64>()) {
            return Err(Error::Validation(format!(
                "equity comparison grid exceeds the {MAX_WORKSPACE_BYTES}-byte storage limit"
            )));
        }
        if !params.horizon.is_finite()
            || params.horizon <= 0.0
            || !params.asset_vol.is_finite()
            || params.asset_vol < 0.0
            || !params.risk_free_rate.is_finite()
        {
            return Err(Error::Validation("equity comparison requires a finite positive horizon, finite risk_free_rate and nonnegative finite asset_vol".into()));
        }
        Ok(Self(params))
    }
}

fn checked(value: f64) -> Result<f64> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(Error::Validation(
            "unrepresentable equity comparison arithmetic".into(),
        ))
    }
}

// Work with the origin cushion instead of comparing independently rounded
// V-C against N and V against N+P. Subtract the larger liability first.
fn cushion(assets: f64, debt: f64, amount: f64) -> f64 {
    (assets - debt.max(amount)) - debt.min(amount)
}

fn log_distance(excess: f64, barrier: f64) -> Result<f64> {
    if excess <= 0.0 {
        return Ok(0.0);
    }
    let ratio = excess / barrier;
    let distance = if ratio.is_finite() {
        ratio.ln_1p()
    } else {
        excess.ln() - barrier.ln()
    };
    if distance <= 0.0 {
        return Err(Error::Validation(
            "positive origin equity is below log-distance resolution".into(),
        ));
    }
    checked(distance)
}

// Evaluate x*exp(y)-strike near y=0 without subtracting two nearly equal
// rounded products. Restore in log space if exp(y) alone loses range.
fn scaled_payoff(x: f64, y: f64, strike: f64) -> Result<f64> {
    if x == 0.0 {
        return Ok(-strike);
    }
    if y.abs() <= 0.5 {
        let value = x.mul_add(y.exp_m1(), x - strike);
        if value == 0.0 && y != 0.0 && x.to_bits() == strike.to_bits() {
            return Err(Error::Validation(
                "nonzero paired difference underflowed".into(),
            ));
        }
        return checked(value);
    }
    let factor = y.exp();
    if factor.is_finite() && factor.is_normal() {
        return checked(x.mul_add(factor, -strike));
    }
    let restored = (x.ln() + y).exp();
    if restored == 0.0 && strike == 0.0 {
        return Err(Error::Validation("positive equity underflowed".into()));
    }
    checked(restored - strike)
}

fn surviving_equity(barrier: f64, distance: f64, growth: f64) -> Result<f64> {
    let log_ratio = checked(distance + growth)?;
    let value = scaled_payoff(barrier, log_ratio, barrier)?;
    if value <= 0.0 {
        return Err(Error::Validation("unresolved surviving equity".into()));
    }
    Ok(value)
}

/// Scale by a power of two at least as large as the number of paths.
/// The sum stays in range without resetting compensation when a larger
/// sample arrives. Validated path counts fit the exact binary64 index range.
struct PairedMean {
    scale: f64,
    count: usize,
    sum: NeumaierAccumulator,
}

impl PairedMean {
    fn new(count: usize) -> Self {
        Self {
            scale: (count as u64).next_power_of_two() as f64,
            count,
            sum: NeumaierAccumulator::new(),
        }
    }

    fn add(&mut self, value: f64) -> Result<()> {
        let scaled = value / self.scale;
        if (scaled * self.scale).to_bits() != value.to_bits() {
            return Err(Error::Validation(
                "paired mean scaling lost sample precision".into(),
            ));
        }
        self.sum.add(scaled)
    }

    fn finish(self) -> Result<f64> {
        checked(self.sum.get_total()? * (self.scale / self.count as f64))
    }
}

impl EquityComparison {
    /// Read the validated controls, including the PCG seed and current stream.
    pub fn get_params(&self) -> EquityComparisonParams {
        self.0
    }

    pub(super) fn advance_stream(&mut self, offset: u64) -> Result<()> {
        self.0.stream =
            self.0.stream.checked_add(offset).ok_or_else(|| {
                Error::Validation("equity comparison stream offset overflow".into())
            })?;
        Ok(())
    }

    pub(super) fn evaluate(
        &self,
        assets: f64,
        debt: f64,
        cash: f64,
        pik: f64,
    ) -> Result<EquityDecision> {
        let p = self.0;
        let cash_cushion = cushion(assets, debt, cash);
        let pik_cushion = if cash.to_bits() == pik.to_bits() {
            cash_cushion
        } else {
            cushion(assets, debt, pik)
        };
        let cash_breached = cash_cushion <= 0.0;
        let pik_breached = pik_cushion <= 0.0;
        let decision = |mean_difference| EquityDecision {
            should_pik: mean_difference > 0.0,
            mean_difference,
            cash_breached,
            pik_breached,
            controls: p,
        };
        if (cash_breached && pik_breached) || (cash == 0.0 && pik == 0.0) {
            return Ok(decision(0.0));
        }
        let cash_distance = log_distance(cash_cushion, debt)?;
        let pik_barrier = checked(debt + pik)?;
        let pik_distance = log_distance(pik_cushion, pik_barrier)?;
        let drift = checked((-0.5 * p.asset_vol).mul_add(p.asset_vol, p.risk_free_rate))?;
        let grid = TimeGrid::uniform(p.horizon, p.steps)?;
        let paths = if p.asset_vol == 0.0 { 1 } else { p.paths };
        let mut rng = Pcg64Rng::new(p.seed, p.stream);
        let mut mean = PairedMean::new(paths);
        for _ in 0..paths {
            let (mut live_cash, mut live_pik) = (!cash_breached, !pik_breached);
            let mut growth = NeumaierAccumulator::new();
            for &dt in grid.get_dts() {
                // Keep drawing even after both actions hit. Every following
                // path starts at a fixed position in the decision stream.
                let shock = if p.asset_vol == 0.0 {
                    0.0
                } else {
                    let scale = checked(p.asset_vol * dt.sqrt())?;
                    if scale == 0.0 {
                        return Err(Error::Validation(
                            "equity step volatility underflowed".into(),
                        ));
                    }
                    checked(scale * rng.normal(0.0, 1.0)?)?
                };
                let increment = checked(drift.mul_add(dt, shock))?;
                if increment == 0.0 && drift != 0.0 && shock == 0.0 {
                    return Err(Error::Validation("equity log drift underflowed".into()));
                }
                growth.add(increment)?;
                let y = growth.get_total()?;
                live_cash &= y > -cash_distance;
                live_pik &= y > -pik_distance;
            }
            let y = growth.get_total()?;
            mean.add(match (live_cash, live_pik) {
                (true, true) => scaled_payoff(cash, y, pik)?,
                (false, true) => surviving_equity(pik_barrier, pik_distance, y)?,
                (true, false) => -surviving_equity(debt, cash_distance, y)?,
                (false, false) => 0.0,
            })?;
        }
        Ok(decision(mean.finish()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paired_mean_retains_compensation_when_sample_magnitudes_change() {
        let mut mean = PairedMean::new(4);
        for value in [1e16, 1.0, 2e16, -3e16] {
            mean.add(value).expect("paired sample");
        }
        assert_eq!(mean.finish().expect("mean"), 0.25);
        let mut huge = PairedMean::new(2);
        huge.add(f64::MAX).expect("first");
        huge.add(f64::MAX).expect("second");
        assert_eq!(huge.finish().expect("huge mean"), f64::MAX);
    }
}
