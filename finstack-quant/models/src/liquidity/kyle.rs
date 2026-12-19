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
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RawKyleLambdaModel")]
#[schemars(!try_from, deny_unknown_fields)]
pub struct KyleLambdaModel {
    /// Price impact per unit of order flow.
    #[schemars(range(min = 0.0))]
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
/// Invalid samples or prices fail validation. Unrepresentable estimates raise a
/// computation error. Empty aligned samples return `Ok(None)`.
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
    /// Estimate integrated impact and timing risk for uniform execution.
    ///
    /// # Arguments
    ///
    /// * `params` - Validated quantity, horizon in trading days, daily decimal
    ///   return volatility and arrival price in currency per unit.
    pub fn estimate_cost(&self, params: &TradeParams) -> Result<ImpactEstimate> {
        ImpactEstimate::uniform(params, self.lambda, 0.0, 1.0)
    }

    /// Score uniform execution using the actual bucket widths.
    ///
    /// # Arguments
    ///
    /// * `params` - Validated signed trade, trading horizon, daily volatility and arrival price.
    /// * `num_buckets` - Positive interval count within a 512,000,000 byte workspace.
    pub fn uniform_trajectory(
        &self,
        params: &TradeParams,
        num_buckets: usize,
    ) -> Result<ExecutionTrajectory> {
        ExecutionTrajectory::sample(params, num_buckets, self.lambda, 0.0, 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn test_params(quantity: f64) -> Result<TradeParams> {
        TradeParams::new(quantity, 5.0, 0.02, 100.0)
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
        assert!((est.total_cost() - 5_000.0).abs() < 1e-10);
        assert!((est.cost_bp().unwrap() - 50.0).abs() < 1e-10);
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

        assert!(est.total_cost() >= 0.0);
        assert!(est.cost_bp().unwrap() >= 0.0);
        // Independent continuous uniform inventory integral (AC 2001, eq. 7).
        let expected_execution_risk = 25819.888974716113;
        assert!((est.execution_risk() - expected_execution_risk).abs() < 1e-9);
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
            (est.total_cost() - 500.0).abs() < 1e-6,
            "expected 500.0, got {}",
            est.total_cost()
        );
        Ok(())
    }

    #[test]
    fn trajectory_uniform_execution() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let model = KyleLambdaModel::new(0.001)?;
        let params = test_params(10_000.0)?;
        let traj = model.uniform_trajectory(&params, 5)?;

        assert_eq!(traj.quantities().len(), 5);
        let expected = 2_000.0;
        for q in traj.quantities() {
            assert!(
                (q - expected).abs() < 1e-6,
                "expected uniform {expected}, got {q}"
            );
        }

        assert_eq!(traj.remaining().len(), 6);
        for (x, expected) in traj
            .remaining()
            .iter()
            .zip([10000.0, 8000.0, 6000.0, 4000.0, 2000.0, 0.0])
        {
            assert!((x - expected).abs() < 1e-7);
        }
        Ok(())
    }

    #[test]
    fn trajectory_remaining_monotone() -> std::result::Result<(), Box<dyn std::error::Error>> {
        let model = KyleLambdaModel::new(0.001)?;
        let params = test_params(10_000.0)?;
        let traj = model.uniform_trajectory(&params, 10)?;

        for i in 1..traj.remaining().len() {
            assert!(
                traj.remaining()[i] <= traj.remaining()[i - 1] + 1e-10,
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
        // Offline 50-digit inventory integral, price volatility 2 per day.
        let expected = 666666666.6666666;
        assert!((model.estimate_cost(&params)?.execution_risk() - 25819.888974716113).abs() < 1e-9);
        for n in [1_usize, 5] {
            let traj = model.uniform_trajectory(&params, n)?;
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
        let model = KyleLambdaModel::new(0.001)?;
        assert!(model.uniform_trajectory(&test_params(1000.0)?, 0).is_err());
        Ok(())
    }
}
