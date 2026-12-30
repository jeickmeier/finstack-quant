//! Loss of a finite homogeneous pool, without a tranche contract or a market.

use super::pool::{HomogeneousPool, PoolPayoff};
use super::pricer::{CdsTranchePricer, PoolExposure};
use finstack_quant_core::validation::validate_f64_unit_interval;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::correlation::CopulaSpec;

/// A finite pool of equally weighted names that share one default probability,
/// one recovery rate and one correlation.
///
/// The correlation is the effective one and is used exactly as given.
/// [`CdsTranchePricer`] smooths a correlation near 0.01 and 0.99 before it
/// reaches the same pool calculation, so results differ from a tranche priced
/// on a correlation in those boundary bands.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields, remote = "Self")]
pub struct PoolLossParams {
    /// Number of names in the pool, at least one. Each carries an equal share of pool notional.
    #[schemars(range(min = 1))]
    pub num_constituents: u16,
    /// Default probability of each name over the horizon, as a decimal in [0, 1].
    #[schemars(range(min = 0.0, max = 1.0))]
    pub default_probability: f64,
    /// Recovery on each defaulted name, as a decimal in [0, 1] of its notional.
    #[schemars(range(min = 0.0, max = 1.0))]
    pub recovery_rate: f64,
    /// Effective pairwise latent correlation, as a decimal in [0, 1).
    #[schemars(range(min = 0.0), extend("exclusiveMaximum" = 1.0))]
    pub correlation: f64,
    /// Dependence model of the defaults. It has no default value.
    pub copula: CopulaSpec,
}

impl serde::Serialize for PoolLossParams {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        Self::serialize(self, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for PoolLossParams {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let params = Self::deserialize(deserializer)?;
        params.validate().map_err(serde::de::Error::custom)?;
        Ok(params)
    }
}

impl PoolLossParams {
    /// Check every input against its documented range.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for an empty pool, a default probability
    /// or recovery outside [0, 1], a correlation outside [0, 1), or copula
    /// parameters outside their family's range.
    pub fn validate(&self) -> Result<()> {
        if self.num_constituents == 0 {
            return Err(Error::Validation(
                "num_constituents must be at least 1".into(),
            ));
        }
        validate_f64_unit_interval(self.default_probability, "default_probability")?;
        validate_f64_unit_interval(self.recovery_rate, "recovery_rate")?;
        if !(0.0..1.0).contains(&self.correlation) {
            return Err(Error::Validation(format!(
                "correlation must be in [0, 1), got {}",
                self.correlation
            )));
        }
        self.copula
            .validate()
            .map_err(|error| Error::Validation(error.to_string()))
    }

    /// Validate the inputs and prepare the pool the tranche pricer uses.
    fn prepare(&self) -> Result<(CdsTranchePricer, HomogeneousPool)> {
        self.validate()?;
        let pricer = CdsTranchePricer::with_copula(self.copula.clone())?;
        let pool = HomogeneousPool::new(
            &pricer,
            usize::from(self.num_constituents),
            self.default_probability,
            self.recovery_rate,
        )?;
        Ok((pricer, pool))
    }
}

/// Expected pool loss up to a cap, `E[min(L, cap)]`, as a fraction of pool notional.
///
/// `L` is the loss on the whole pool: each default loses `(1 − recovery_rate)`
/// of one name's equal share. This is the calculation the tranche pricer uses
/// for an equity tranche. The expected loss between two attachment points is
/// the difference of two capped losses. Pass `1 − recovery_rate` as the
/// recovery to get the expected capped recovered amount instead.
///
/// # Arguments
///
/// * `params` - Pool size, default probability, recovery, effective correlation and copula.
/// * `cap` - Largest loss counted, as a finite non-negative fraction of pool notional (0.03 for a 3% equity tranche). A cap at or above `1 − recovery_rate` gives the uncapped expected loss.
///
/// # Errors
///
/// Returns [`Error::Validation`] when an input is outside its range, and a
/// solver convergence error when the factor integration cannot meet its
/// absolute error budget of 1e-10 of pool notional. A Student-t copula with
/// few degrees of freedom often cannot: 6 at a 5% default probability fails.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_models::correlation::CopulaSpec;
/// use finstack_quant_valuations_credit::cds_tranche::{PoolLossParams, expected_pool_loss};
///
/// let params = PoolLossParams {
///     num_constituents: 125,
///     default_probability: 0.01,
///     recovery_rate: 0.4,
///     correlation: 0.3,
///     copula: CopulaSpec::Gaussian,
/// };
/// let equity = expected_pool_loss(&params, 0.03)?;
/// assert!((equity - 0.004849053828).abs() < 1e-9);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// - Laurent and Gregory (2005): `docs/REFERENCES.md#laurent-gregory-2005-factor-copulas`
pub fn expected_pool_loss(params: &PoolLossParams, cap: f64) -> Result<f64> {
    if !cap.is_finite() || cap < 0.0 {
        return Err(Error::Validation(format!(
            "cap must be finite and non-negative, got {cap}"
        )));
    }
    let (pricer, pool) = params.prepare()?;
    pool.expectation(
        &pricer,
        PoolPayoff::Cap(cap),
        params.correlation,
        PoolExposure::Loss,
    )
}

/// Loss levels of a finite homogeneous pool and their probabilities.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PoolLossDistribution {
    /// Pool loss after 0, 1, … N defaults, in increasing order, as fractions of pool notional.
    pub losses: Vec<f64>,
    /// Probability of each loss, as decimals in the order of `losses`.
    pub probabilities: Vec<f64>,
}

/// Probability of every possible loss on a finite homogeneous pool.
///
/// Entry `k` is the loss after `k` defaults, `(1 − recovery_rate) · k / N`, and
/// its probability. Probabilities are differences of the cumulative default
/// distribution, the conditional binomial averaged over the copula factors.
/// Each cumulative probability has an absolute error budget of 1e-10, so an
/// entry can be off by 2e-10 and a smaller one can be reported as zero.
///
/// The cost is one factor integration per name. Random factor loading and
/// two-factor copulas integrate two factors, which takes tens of seconds for
/// an index-sized pool.
///
/// # Arguments
///
/// * `params` - Pool size, default probability, recovery, effective correlation and copula.
///
/// # Errors
///
/// Returns [`Error::Validation`] when an input is outside its range, and a
/// solver convergence error when the factor integration cannot meet its
/// absolute error budget. A Student-t copula with few degrees of freedom
/// often cannot: 6 at a 5% default probability fails.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_models::correlation::CopulaSpec;
/// use finstack_quant_valuations_credit::cds_tranche::{PoolLossParams, pool_loss_distribution};
///
/// let distribution = pool_loss_distribution(&PoolLossParams {
///     num_constituents: 10,
///     default_probability: 0.05,
///     recovery_rate: 0.4,
///     correlation: 0.3,
///     copula: CopulaSpec::Gaussian,
/// })?;
/// assert_eq!(distribution.losses.len(), 11);
/// assert!((distribution.probabilities.iter().sum::<f64>() - 1.0).abs() < 1e-9);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// - Laurent and Gregory (2005): `docs/REFERENCES.md#laurent-gregory-2005-factor-copulas`
pub fn pool_loss_distribution(params: &PoolLossParams) -> Result<PoolLossDistribution> {
    let (pricer, pool) = params.prepare()?;
    let loss_given_default = pool.amount(PoolExposure::Loss);
    let mut losses = Vec::with_capacity(pool.count + 1);
    let mut probabilities = Vec::with_capacity(pool.count + 1);
    let mut below = 0.0;
    for defaults in 0..=pool.count {
        let cumulative = if defaults == pool.count {
            1.0
        } else {
            pool.cumulative_probability(&pricer, defaults, params.correlation)?
        };
        losses.push(loss_given_default * defaults as f64 / pool.count as f64);
        // Two estimates of a negligible mass can cross inside their budgets.
        probabilities.push((cumulative - below).max(0.0));
        below = cumulative;
    }
    Ok(PoolLossDistribution {
        losses,
        probabilities,
    })
}
