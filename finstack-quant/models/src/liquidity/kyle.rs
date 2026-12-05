//! Kyle (1985) linear price impact model.
//!
//! A simple model where price impact is proportional to signed order flow.
//! Useful for quick screening and as a calibration target.
//!
//! # References
//!
//! - Kyle, A.S. (1985). "Continuous Auctions and Insider Trading."
//!   *Econometrica*, 53(6). `docs/REFERENCES.md#kyle-1985`

use finstack_quant_core::Result;

use super::invalid_input;
use serde::{Deserialize, Serialize};

use super::impact::{ExecutionTrajectory, ImpactEstimate, TradeParams};

/// Kyle (1985) price impact model.
///
/// A simple linear model where price impact is proportional to
/// signed order flow:
///
/// ```text
/// delta_price = lambda * order_flow
/// ```
///
/// Supply a coefficient from signed-flow data or the unsigned volume proxy.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(try_from = "RawKyleLambdaModel")]
#[cfg_attr(feature = "json-schema", schemars(!try_from))]
pub struct KyleLambdaModel {
    /// Price impact per unit of order flow.
    lambda: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawKyleLambdaModel {
    lambda: f64,
}

impl TryFrom<RawKyleLambdaModel> for KyleLambdaModel {
    type Error = finstack_quant_core::Error;

    fn try_from(raw: RawKyleLambdaModel) -> Result<Self> {
        Self::new(raw.lambda)
    }
}

/// Estimate the unsigned volume proxy for Kyle impact in currency per traded unit squared.
///
/// # Arguments
///
/// * `returns` - Daily simple decimal returns in chronological order, each at least −1.
/// * `share_volumes` - Aligned positive daily quantities in shares or contracts.
/// * `reference_price` - Finite positive currency price per matching share or contract.
///
/// # Errors
///
/// Malformed samples, an invalid price, or an unrepresentable result produce a
/// validation error. Empty aligned samples return `Ok(None)`.
pub fn kyle_volume_proxy(
    returns: &[f64],
    share_volumes: &[f64],
    reference_price: f64,
) -> Result<Option<f64>> {
    super::estimators::mean_return_per_volume(returns, share_volumes, reference_price)
}

impl KyleLambdaModel {
    /// Create a new Kyle model with a given lambda.
    ///
    /// # Arguments
    ///
    /// * `lambda` - Finite non-negative price impact per unit of signed order flow,
    ///   in price units per share or contract.
    ///
    /// # Errors
    ///
    /// Returns `finstack_quant_core::Error::Validation` if `lambda` is negative or non-finite.
    pub fn new(lambda: f64) -> Result<Self> {
        if !lambda.is_finite() || lambda < 0.0 {
            return Err(invalid_input("lambda must be finite and non-negative"));
        }
        Ok(Self { lambda })
    }

    /// Get the lambda parameter.
    #[inline]
    pub fn lambda(&self) -> f64 {
        self.lambda
    }
}

impl KyleLambdaModel {
    /// Estimate the total execution cost of a trade.
    ///
    /// # Arguments
    ///
    /// * `params` - Trade parameters including size, urgency, and market data.
    ///
    /// # Returns
    ///
    /// Estimated total cost in the instrument's native currency.
    ///
    /// # Errors
    ///
    /// Returns a validation error for non-finite or non-positive trade inputs.
    pub fn estimate_cost(&self, params: &TradeParams) -> Result<ImpactEstimate> {
        params.validate()?;

        let q = params.quantity;

        // Kyle model: total price impact = lambda * |Q|
        // Cost = lambda * Q^2 / 2 (integrated impact over linear execution)
        let permanent_impact = (self.lambda * q * q * 0.5).abs();
        Ok(ImpactEstimate::from_components(
            params,
            permanent_impact,
            0.0,
        ))
    }

    /// Divide signed inventory equally over the execution horizon and score its cost and variance.
    ///
    /// # Arguments
    ///
    /// * `params` - Trade parameters.
    /// * `num_buckets` - Number of time intervals to divide execution into.
    ///
    /// # Returns
    ///
    /// Uniform trajectory with signed quantities per bucket.
    ///
    /// # Errors
    ///
    /// Returns a validation error for invalid trade inputs or a zero bucket count.
    pub fn uniform_trajectory(
        &self,
        params: &TradeParams,
        num_buckets: usize,
    ) -> Result<ExecutionTrajectory> {
        if num_buckets == 0 {
            return Err(invalid_input("num_buckets must be > 0"));
        }
        params.validate()?;

        let q = params.quantity;
        let t = params.horizon_days;
        let dt = t / num_buckets as f64;
        let (quantities, remaining, time_points) =
            ExecutionTrajectory::uniform_steps(q, t, num_buckets);
        let expected_cost = (self.lambda * q * q * 0.5).abs();
        let sigma = params.daily_volatility * params.effective_reference_price();
        let cost_variance = ExecutionTrajectory::piecewise_linear_variance(&remaining, dt, sigma);

        Ok(ExecutionTrajectory {
            quantities,
            remaining,
            expected_cost,
            cost_variance,
            time_points,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::liquidity::types::LiquidityProfile;

    #[test]
    fn deserialization_revalidates_lambda() {
        let model = KyleLambdaModel::new(0.001).unwrap();
        let json = serde_json::to_string(&model).unwrap();
        assert_eq!(
            serde_json::from_str::<KyleLambdaModel>(&json).unwrap(),
            model
        );
        assert!(serde_json::from_str::<KyleLambdaModel>(r#"{"lambda":-1.0}"#).is_err());
    }

    #[test]
    fn cost_and_trajectory_reject_invalid_consumed_trade_inputs() {
        let model = KyleLambdaModel::new(0.001).unwrap();
        for volatility in [f64::NAN, f64::INFINITY, -0.01, 0.0] {
            let mut params = test_params(1000.0).unwrap();
            params.daily_volatility = volatility;
            assert!(model.estimate_cost(&params).is_err());
            assert!(model.uniform_trajectory(&params, 1).is_err());
        }
        for reference_price in [f64::NAN, f64::INFINITY, -1.0, 0.0] {
            let mut params = test_params(1000.0).unwrap();
            params.reference_price = Some(reference_price);
            assert!(model.estimate_cost(&params).is_err());
            assert!(model.uniform_trajectory(&params, 1).is_err());
        }
    }

    fn test_profile() -> std::result::Result<LiquidityProfile, Box<dyn std::error::Error>> {
        Ok(LiquidityProfile::new(
            "TEST",
            100.0,
            99.5,
            100.5,
            1_000_000.0,
            500.0,
            0.001,
        )?)
    }

    fn test_params(quantity: f64) -> std::result::Result<TradeParams, Box<dyn std::error::Error>> {
        Ok(TradeParams {
            quantity,
            horizon_days: 5.0,
            daily_volatility: 0.02,
            profile: test_profile()?,
            reference_price: None,
        })
    }

    #[test]
    fn construction_valid() {
        assert!(KyleLambdaModel::new(0.001).is_ok());
        assert!(KyleLambdaModel::new(0.0).is_ok()); // zero lambda is valid
    }

    #[test]
    fn construction_rejects_negative() {
        assert!(KyleLambdaModel::new(-0.001).is_err());
    }

    #[test]
    fn construction_rejects_nan() {
        assert!(KyleLambdaModel::new(f64::NAN).is_err());
    }

    #[test]
    fn cash_turnover_and_share_volume_have_distinct_units()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        assert_eq!(
            crate::liquidity::amihud_illiquidity(&[0.01], &[1_000_000.0])?,
            Some(1e-8)
        );
        let model = KyleLambdaModel::new(kyle_volume_proxy(&[0.01], &[10_000.0], 100.0)?.unwrap())?;
        assert!((model.lambda() - 1e-4).abs() < 1e-12);

        let params = test_params(10_000.0)?;
        let est = model.estimate_cost(&params)?;
        assert!((est.total_cost - 5_000.0).abs() < 1e-10);
        assert!((est.cost_bp - 50.0).abs() < 1e-10);
        Ok(())
    }

    #[test]
    fn kyle_lambda_calibrates_price_space_lambda() {
        let lambda = kyle_volume_proxy(&[0.01, -0.02], &[100.0, 200.0], 50.0)
            .unwrap()
            .expect("valid price-space inputs");
        assert!((lambda - 0.005).abs() < 1e-15);
        assert!(kyle_volume_proxy(&[0.01], &[100.0], 0.0).is_err());
    }

    #[test]
    fn proxy_scales_price_and_volume_before_restoring_the_mean() {
        assert_eq!(
            kyle_volume_proxy(&[f64::MAX], &[0.25], 0.25).unwrap(),
            Some(f64::MAX)
        );
        let tiny = f64::from_bits(1);
        assert_eq!(kyle_volume_proxy(&[tiny], &[4.0], 4.0).unwrap(), Some(tiny));
        assert!(kyle_volume_proxy(&[-1.01], &[1.0], 1.0).is_err());
        assert_eq!(kyle_volume_proxy(&[], &[], 100.0).unwrap(), None);
    }

    #[test]
    fn estimate_cost_nonnegative() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let model = KyleLambdaModel::new(0.001)?;
        let params = test_params(10_000.0)?;
        let est = model.estimate_cost(&params)?;

        assert!(est.total_cost >= 0.0);
        assert!(est.cost_bp >= 0.0);
        let expected_execution_risk = params.daily_volatility * params.horizon_days.sqrt()
            / 3.0_f64.sqrt()
            * params.quantity.abs()
            * params.effective_reference_price();
        assert!((est.execution_risk - expected_execution_risk).abs() < 1e-9);
        Ok(())
    }

    #[test]
    fn estimate_cost_matches_price_space_lambda()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        // Price impact for a trade of size Q is lambda * Q.
        // For Q=1000 shares at lambda=0.001:
        // price_impact = 0.001 * 1000 = 1.0
        // total_cost = 0.001 * 1000^2 / 2 = 500.0
        let model = KyleLambdaModel::new(0.001)?;
        let params = test_params(1_000.0)?;
        let est = model.estimate_cost(&params)?;
        assert!(
            (est.total_cost - 500.0).abs() < 1e-6,
            "expected 500.0, got {}",
            est.total_cost
        );
        Ok(())
    }

    #[test]
    fn trajectory_uniform_execution() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let model = KyleLambdaModel::new(0.001)?;
        let params = test_params(10_000.0)?;
        let traj = model.uniform_trajectory(&params, 5)?;

        assert_eq!(traj.quantities.len(), 5);
        let expected = 10_000.0 / 5.0;
        for q in &traj.quantities {
            assert!(
                (q - expected).abs() < 1e-6,
                "expected uniform {expected}, got {q}"
            );
        }

        let total: f64 = traj.quantities.iter().sum();
        assert!((total - 10_000.0).abs() < 1e-6);
        Ok(())
    }

    #[test]
    fn trajectory_remaining_monotone() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let model = KyleLambdaModel::new(0.001)?;
        let params = test_params(10_000.0)?;
        let traj = model.uniform_trajectory(&params, 10)?;

        for i in 1..traj.remaining.len() {
            assert!(
                traj.remaining[i] <= traj.remaining[i - 1] + 1e-10,
                "remaining should be monotonically decreasing"
            );
        }
        Ok(())
    }

    /// Almgren-Chriss (2001), eq. (7): `Var = σ² ∫₀ᵀ x(t)² dt`. Kyle's
    /// trajectory is always uniform, `x(t) = Q(1 − t/T)`, so the closed form
    /// is `σ²Q²T/3` — exactly `estimate_cost`'s `execution_risk` squared.
    /// The old right-endpoint Riemann sum used `remaining[j+1]` with
    /// `remaining[n] == 0`, so the last bucket contributed zero: the variance
    /// was exactly `0.0` at `n = 1` and `−15%` biased at `n = 5`.
    #[test]
    fn trajectory_cost_variance_matches_execution_risk_squared()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let model = KyleLambdaModel::new(0.001)?;
        let params = test_params(10_000.0)?;
        let expected = model.estimate_cost(&params)?.execution_risk.powi(2);
        assert!(expected > 0.0);
        for n in [1_usize, 5] {
            let traj = model.uniform_trajectory(&params, n)?;
            assert!(
                ((traj.cost_variance - expected) / expected).abs() < 1e-9,
                "n={n}: cost_variance {} must reproduce execution_risk^2 {expected}",
                traj.cost_variance
            );
        }
        Ok(())
    }

    #[test]
    fn trajectory_rejects_zero_buckets() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let model = KyleLambdaModel::new(0.001)?;
        assert!(model.uniform_trajectory(&test_params(1000.0)?, 0).is_err());
        Ok(())
    }
}
