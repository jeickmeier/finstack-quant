//! Almgren-Chriss (2001) market impact model.
//!
//! Decomposes market impact into permanent and temporary components
//! and solves for the optimal execution trajectory that minimizes
//! expected cost + risk aversion * cost variance.
//!
//! # References
//!
//! - Almgren, R. & Chriss, N. (2001). "Optimal Execution of Portfolio
//!   Transactions." *Journal of Risk*, 3(2). `docs/REFERENCES.md#almgren-chriss-2000`
//!

use finstack_quant_core::Result;

use super::invalid_input;
use serde::{Deserialize, Serialize};

use super::impact::{ExecutionTrajectory, ImpactEstimate, TradeParams};

/// Almgren-Chriss (2001) market impact model.
///
/// Decomposes market impact into permanent and temporary components:
///
/// **Permanent impact**: proportional to total volume traded.
/// ```text
/// g(v) = gamma * v
/// ```
///
/// **Temporary impact**: order-flow pressure following a power law.
/// ```text
/// h(v) = eta * sign(v) * |v|^delta
/// ```
///
/// where `v` is the trading rate, `gamma` is the permanent impact coefficient,
/// `eta` is the temporary impact coefficient, and `delta` is the power-law
/// exponent (typically 0.5-0.6).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RawAlmgrenChrissModel")]
#[schemars(!try_from, deny_unknown_fields)]
pub struct AlmgrenChrissModel {
    /// Permanent impact coefficient (gamma).
    #[schemars(range(min = 0.0))]
    gamma: f64,

    /// Temporary impact coefficient (eta).
    #[schemars(extend("exclusiveMinimum" = 0.0))]
    eta: f64,

    /// Power-law exponent for temporary impact (delta).
    /// Typically 0.5-0.6 for equities.
    #[schemars(extend("exclusiveMinimum" = 0.0, "maximum" = 1.0))]
    delta: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAlmgrenChrissModel {
    gamma: f64,
    eta: f64,
    delta: f64,
}

impl TryFrom<RawAlmgrenChrissModel> for AlmgrenChrissModel {
    type Error = finstack_quant_core::Error;

    fn try_from(raw: RawAlmgrenChrissModel) -> Result<Self> {
        Self::new(raw.gamma, raw.eta, raw.delta)
    }
}

impl AlmgrenChrissModel {
    /// Create a new Almgren-Chriss model.
    ///
    /// # Arguments
    ///
    /// * `gamma` - Nonnegative permanent impact in currency per squared traded unit.
    /// * `eta` - Positive temporary impact in price per (units per trading day)^delta.
    /// * `delta` - Power-law exponent. Must be in (0, 1].
    ///
    /// # Errors
    ///
    /// Returns `finstack_quant_core::Error::Validation` if parameters are out of valid range.
    pub fn new(gamma: f64, eta: f64, delta: f64) -> Result<Self> {
        if !gamma.is_finite() || gamma < 0.0 {
            return Err(invalid_input("gamma must be finite and non-negative"));
        }
        if !eta.is_finite() || eta <= 0.0 {
            return Err(invalid_input("eta must be finite and positive"));
        }
        if !delta.is_finite() || delta <= 0.0 || delta > 1.0 {
            return Err(invalid_input("delta must be in (0, 1]"));
        }

        Ok(Self { gamma, eta, delta })
    }

    /// Permanent impact coefficient (gamma).
    #[inline]
    #[must_use]
    pub fn gamma(&self) -> f64 {
        self.gamma
    }

    /// Temporary impact coefficient (eta).
    #[inline]
    #[must_use]
    pub fn eta(&self) -> f64 {
        self.eta
    }

    /// Power-law exponent of the temporary impact (delta), in `(0, 1]`.
    #[inline]
    #[must_use]
    pub fn delta(&self) -> f64 {
        self.delta
    }
}

impl AlmgrenChrissModel {
    /// Estimate integrated impact and timing risk for uniform execution.
    ///
    /// # Arguments
    ///
    /// * `params` - Validated quantity, horizon in trading days, daily decimal
    ///   return volatility and arrival price in currency per unit.
    pub fn estimate_cost(&self, params: &TradeParams) -> Result<ImpactEstimate> {
        ImpactEstimate::uniform(params, self.gamma, self.eta, self.delta)
    }

    /// Sample the continuous linear-impact optimum and score the resulting
    /// piecewise-linear inventory. Requires exactly unit `delta`.
    ///
    /// # Arguments
    ///
    /// * `params` - Validated signed trade, trading horizon, daily volatility and arrival price.
    /// * `num_buckets` - Positive interval count within a 512,000,000 byte workspace.
    /// * `risk_aversion` - Nonnegative inverse-currency weight on cost variance.
    pub fn optimal_trajectory(
        &self,
        params: &TradeParams,
        num_buckets: usize,
        risk_aversion: f64,
    ) -> Result<ExecutionTrajectory> {
        if self.delta < 1.0 {
            return Err(invalid_input("optimal_trajectory requires delta = 1"));
        }
        if !risk_aversion.is_finite() || risk_aversion < 0.0 {
            return Err(invalid_input(
                "risk_aversion must be finite and non-negative",
            ));
        }
        ExecutionTrajectory::sample(params, num_buckets, self.gamma, self.eta, risk_aversion)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserialization_revalidates_model_parameters() {
        let model = AlmgrenChrissModel::new(0.0, 0.001, 1.0).unwrap();
        let json = serde_json::to_string(&model).unwrap();
        assert_eq!(
            serde_json::from_str::<AlmgrenChrissModel>(&json).unwrap(),
            model
        );
        for invalid in [
            r#"{"gamma":-1.0,"eta":-1.0,"delta":1.0}"#,
            r#"{"gamma":0.0,"eta":0.0,"delta":1.0}"#,
            r#"{"gamma":0.0,"eta":0.001,"delta":2.0}"#,
        ] {
            assert!(serde_json::from_str::<AlmgrenChrissModel>(invalid).is_err());
        }
    }

    fn test_params(quantity: f64) -> Result<TradeParams> {
        TradeParams::new(quantity, 5.0, 0.02, 100.0)
    }

    #[test]
    fn construction_rejects_negative_gamma() {
        assert!(AlmgrenChrissModel::new(-0.001, 0.01, 0.5).is_err());
    }

    #[test]
    fn construction_rejects_zero_eta() {
        assert!(AlmgrenChrissModel::new(0.001, 0.0, 0.5).is_err());
    }

    #[test]
    fn construction_rejects_delta_out_of_range() {
        assert!(AlmgrenChrissModel::new(0.001, 0.01, 0.0).is_err());
        assert!(AlmgrenChrissModel::new(0.001, 0.01, 1.5).is_err());
    }

    #[test]
    fn estimate_cost_nonnegative() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let model = AlmgrenChrissModel::new(0.001, 0.01, 0.5)?;
        let params = test_params(10_000.0)?;
        let est = model.estimate_cost(&params)?;

        assert!(est.total_cost() >= 0.0);
        assert!(est.permanent_impact() >= 0.0);
        assert!(est.temporary_impact() >= 0.0);
        assert!(est.cost_bp().unwrap() >= 0.0);
        assert!(est.execution_risk() >= 0.0);
        // Independent continuous uniform inventory integral (AC 2001, eq. 7).
        let expected_execution_risk = 25819.888974716113;
        assert!((est.execution_risk() - expected_execution_risk).abs() < 1e-9);
        Ok(())
    }

    #[test]
    fn estimate_cost_sell_side() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let model = AlmgrenChrissModel::new(0.001, 0.01, 0.5)?;
        let params = test_params(-10_000.0)?;
        let est = model.estimate_cost(&params)?;
        assert!(
            est.total_cost() >= 0.0,
            "sell-side cost should be non-negative"
        );
        Ok(())
    }

    #[test]
    fn estimate_cost_scales_with_quantity() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let model = AlmgrenChrissModel::new(0.001, 0.01, 0.5)?;
        let small = model.estimate_cost(&test_params(1_000.0)?)?;
        let large = model.estimate_cost(&test_params(100_000.0)?)?;
        assert!(
            large.total_cost() > small.total_cost(),
            "larger trade should cost more"
        );
        Ok(())
    }

    #[test]
    fn trajectory_sums_to_quantity() -> std::result::Result<(), Box<dyn std::error::Error>> {
        // Closed-form trajectory is only defined for delta = 1 (linear impact);
        // see `optimal_trajectory` rejection contract.
        let model = AlmgrenChrissModel::new(0.001, 0.01, 1.0)?;
        let params = test_params(50_000.0)?;
        let traj = model.optimal_trajectory(&params, 10, 1e-6)?;

        assert_eq!(traj.quantities().len(), 10);
        assert_eq!(traj.remaining().len(), 11);
        assert_eq!(traj.time_points().len(), 11);

        // Decimal hyperbolic inventory at each half day (kappa = 0.02).
        let trades = [
            5014.23915663775,
            5009.740543065154,
            5005.742907721664,
            5002.245850840411,
            4999.249022712795,
            4996.752123653504,
            4994.754903970554,
            4993.257163940309,
            4992.258753787521,
            4991.75957367034,
        ];
        for (trade, expected) in traj.quantities().iter().zip(trades) {
            assert!((trade - expected).abs() < 1e-8);
        }
        assert!((traj.remaining()[0] - 50_000.0).abs() < 1e-10);
        assert!(traj.remaining()[10].abs() < 1e-10);
        Ok(())
    }

    #[test]
    fn trajectory_zero_risk_aversion_is_uniform()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let model = AlmgrenChrissModel::new(0.001, 0.01, 1.0)?;
        let params = test_params(10_000.0)?;
        let traj = model.optimal_trajectory(&params, 5, 0.0)?;

        let urgent = model.optimal_trajectory(&params, 5, 0.01)?;
        assert!(urgent.quantities()[0] > traj.quantities()[0]);

        // With zero risk aversion, kappa = 0 => uniform execution
        let expected_per_bucket = 2_000.0;
        for q in traj.quantities() {
            assert!(
                (q - expected_per_bucket).abs() < 1e-6,
                "expected uniform {expected_per_bucket}, got {q}"
            );
        }
        Ok(())
    }

    /// For the zero-risk-aversion (uniform) trajectory with linear impact
    /// (`delta = 1`), the expected cost has a closed form:
    ///   permanent = 0.5 * gamma * Q^2   (trajectory-independent)
    ///   temporary = eta * Q^2 / T       (uniform rate Q/T over the horizon)
    /// The permanent component is independent of the schedule.
    #[test]
    fn trajectory_cost_matches_closed_form_uniform()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let gamma = 0.001;
        let eta = 0.01;
        let model = AlmgrenChrissModel::new(gamma, eta, 1.0)?;
        let params = test_params(10_000.0)?;
        let traj = model.optimal_trajectory(&params, 5, 0.0)?;

        let est = model.estimate_cost(&params)?;
        assert!((est.permanent_impact() - 50_000.0).abs() < 1e-6);
        assert!((est.temporary_impact() - 200_000.0).abs() < 1e-6);
        let expected_total = 250_000.0;
        assert!(
            (traj.expected_cost() - expected_total).abs() < 1e-6,
            "expected closed-form cost {expected_total}, got {}",
            traj.expected_cost()
        );
        Ok(())
    }

    /// Almgren-Chriss (2001), eq. (7): `Var = σ² ∫₀ᵀ x(t)² dt`. For the
    /// zero-risk-aversion (uniform, `x(t) = Q(1 − t/T)`) trajectory the
    /// closed form is `σ²Q²T/3` — exactly `estimate_cost`'s `execution_risk`
    /// squared. The old right-endpoint Riemann sum (`remaining[j+1]`, with
    /// `remaining[n] == 0`) contributed zero for the last bucket: exactly
    /// `0.0` at `n = 1`, `−15%` biased at `n = 5`.
    #[test]
    fn trajectory_cost_variance_matches_execution_risk_squared_for_uniform()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let model = AlmgrenChrissModel::new(0.001, 0.01, 1.0)?;
        let params = test_params(10_000.0)?;
        // Offline 50-digit inventory integral, price volatility 2 per day.
        let expected = 666666666.6666666;
        assert!((model.estimate_cost(&params)?.execution_risk() - 25819.888974716113).abs() < 1e-9);
        for n in [1_usize, 5] {
            let traj = model.optimal_trajectory(&params, n, 0.0)?;
            assert!(
                ((traj.cost_variance() - expected) / expected).abs() < 1e-9,
                "n={n}: cost_variance {} must reproduce execution_risk^2 {expected}",
                traj.cost_variance()
            );
        }
        Ok(())
    }

    #[test]
    fn trajectory_rejects_zero_buckets() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let model = AlmgrenChrissModel::new(0.001, 0.01, 1.0)?;
        let params = test_params(10_000.0)?;
        assert!(model.optimal_trajectory(&params, 0, 1e-6).is_err());
        Ok(())
    }

    #[test]
    fn trajectory_rejects_negative_risk_aversion()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let model = AlmgrenChrissModel::new(0.001, 0.01, 1.0)?;
        let params = test_params(10_000.0)?;
        assert!(model.optimal_trajectory(&params, 5, -1.0).is_err());
        Ok(())
    }

    #[test]
    fn trajectory_large_kappa_t_stays_finite() -> std::result::Result<(), Box<dyn std::error::Error>>
    {
        let model = AlmgrenChrissModel::new(0.001, 1e-6, 1.0)?;
        let params = test_params(10_000.0)?;
        let traj = model.optimal_trajectory(&params, 5, 1e8)?;
        assert!(traj.quantities().iter().all(|v| v.is_finite()));
        assert!(traj.remaining().iter().all(|v| v.is_finite()));
        assert!(traj.expected_cost().is_finite());
        assert!(traj.cost_variance().is_finite());
        Ok(())
    }

    #[test]
    fn trajectory_rejects_non_linear_delta() -> std::result::Result<(), Box<dyn std::error::Error>>
    {
        // delta != 1 => closed-form sinh schedule is not optimal; the function
        // must error out instead of returning a sub-optimal plan silently.
        let model = AlmgrenChrissModel::new(0.001, 0.01, 0.5)?;
        let params = test_params(10_000.0)?;
        assert!(model.optimal_trajectory(&params, 5, 1e-6).is_err());
        Ok(())
    }

    #[test]
    fn trajectory_requires_exact_linear_impact() -> Result<()> {
        let model = AlmgrenChrissModel::new(0.001, 0.01, 1.0_f64.next_down())?;
        let params = test_params(10_000.0)?;
        assert!(model.estimate_cost(&params).is_ok());
        assert!(model.optimal_trajectory(&params, 4, 1e-6).is_err());
        Ok(())
    }
}
