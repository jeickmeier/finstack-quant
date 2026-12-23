use std::ops::Range;

use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::{Error, Result};

use super::black_karasinski::BkTrinomialLattice;
use super::{ShortRateModel, ShortRateTreeConfig};

/// Result of short-rate tree calibration with quality metrics.
///
/// Provides diagnostic information about calibration quality, allowing
/// users to assess whether the tree is suitable for their use case.
#[derive(Debug, Clone, Default)]
pub struct TreeCalibrationResult {
    /// Maximum calibration error in basis points.
    pub max_error_bp: f64,
    /// Step at which maximum error occurred.
    pub max_error_step: usize,
}

impl TreeCalibrationResult {
    /// Returns true when the maximum fitted-curve error is below one basis point.
    #[must_use]
    pub fn is_acceptable(&self) -> bool {
        self.max_error_bp < 1.0
    }

    /// Keep the largest relative curve error, in basis points, and return this
    /// step's.
    pub(super) fn record(&mut self, step: usize, model_df: f64, target_df: f64) -> f64 {
        let error_bp = ((model_df - target_df) / target_df).abs() * 10_000.0;
        if error_bp > self.max_error_bp {
            self.max_error_bp = error_bp;
            self.max_error_step = step;
        }
        error_bp
    }
}

/// Nodes a level's drift solve needs: each tail left out holds less than
/// `1e-22` of the target, far below the rounding of the sum it belongs to.
pub(super) fn active_nodes(state_prices: &[f64], target_df: f64) -> Range<usize> {
    fn tail<'a>(prices: impl Iterator<Item = &'a f64>, budget: f64) -> usize {
        let mut mass = 0.0;
        prices
            .take_while(|&&price| {
                mass += price;
                mass <= budget
            })
            .count()
    }
    let budget = 1e-22 * target_df;
    let low = tail(state_prices.iter(), budget);
    let high = tail(state_prices[low..].iter().rev(), budget);
    low..state_prices.len() - high
}

/// Short-rate tree for valuing bonds with embedded options
#[derive(Debug, Clone)]
pub struct ShortRateTree {
    pub(super) config: ShortRateTreeConfig,
    /// Calibrated short rates at each node: `rates[step][node]`
    pub(super) rates: Vec<Vec<f64>>,
    /// Time steps in years
    pub(super) time_steps: Vec<f64>,
    /// Calibration quality metrics (populated after calibration).
    pub(super) calibration_quality: Option<TreeCalibrationResult>,
    /// Trinomial lattice of a calibrated Black-Karasinski tree; `None` for
    /// the binomial models.
    pub(super) bk_trinomial: Option<BkTrinomialLattice>,
}

impl ShortRateTree {
    /// Create a new short-rate tree with the given configuration.
    pub fn new(config: ShortRateTreeConfig) -> Self {
        Self {
            config,
            rates: Vec::new(),
            time_steps: Vec::new(),
            calibration_quality: None,
            bk_trinomial: None,
        }
    }

    /// Returns the calibration result if calibration has been performed.
    ///
    /// # Returns
    ///
    /// - `Some(TreeCalibrationResult)` with quality metrics if calibrated
    /// - `None` if not yet calibrated
    #[must_use]
    pub fn calibration_result(&self) -> Option<&TreeCalibrationResult> {
        self.calibration_quality.as_ref()
    }

    /// Calibrate the tree to match a given discount curve.
    ///
    /// Fitting commits atomically. A failed calibration preserves the previous
    /// rates, time coordinates, transition lattice, and calibration diagnostics.
    ///
    /// # Arguments
    ///
    /// * `discount_curve` - Risk-free discount curve the lattice must reprice
    ///   at every step (Arrow-Debreu forward induction). Discount factors on
    ///   the calibration grid must be finite and strictly positive.
    /// * `time_to_maturity` - Positive lattice horizon in years; the step
    ///   width is `time_to_maturity / steps`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `steps == 0`, if `time_to_maturity`
    /// is not finite and positive, if the configured model rejects its
    /// parameters (Ho-Lee or Black-Derman-Toy with non-zero mean reversion,
    /// Black-Karasinski without a positive mean reversion), a discount
    /// target is non-finite or non-positive, or the calibrated lattice fails
    /// to reprice the curve within `curve_fit_tolerance_bp`.
    pub fn calibrate(
        &mut self,
        discount_curve: &dyn Discounting,
        time_to_maturity: f64,
    ) -> Result<()> {
        if self.config.steps == 0 {
            return Err(Error::Validation(
                "short-rate tree requires at least one step".into(),
            ));
        }
        if !time_to_maturity.is_finite() || time_to_maturity <= 0.0 {
            return Err(Error::Validation(format!(
                "short-rate tree requires a finite, positive time to maturity, got {time_to_maturity}"
            )));
        }
        for (name, value) in [
            ("volatility", self.config.volatility),
            ("mean_reversion", self.config.mean_reversion),
        ] {
            if !value.is_finite() || value < 0.0 {
                return Err(Error::Validation(format!(
                    "short-rate tree {name} must be finite and non-negative, got {value}"
                )));
            }
        }
        if !self.config.curve_fit_tolerance_bp.is_finite()
            || self.config.curve_fit_tolerance_bp <= 0.0
        {
            return Err(Error::Validation(format!(
                "short-rate tree curve-fit tolerance must be finite and positive, got {}",
                self.config.curve_fit_tolerance_bp
            )));
        }

        let dt = time_to_maturity / self.config.steps as f64;
        if !dt.is_finite() || dt <= 0.0 {
            return Err(Error::Validation(
                "short-rate tree step size must be finite and positive".into(),
            ));
        }
        let mut candidate = Self::new(self.config.clone());
        candidate.time_steps = (0..=self.config.steps).map(|i| i as f64 * dt).collect();
        let mut target_dfs = Vec::with_capacity(self.config.steps + 1);
        for &time in &candidate.time_steps {
            let target = discount_curve.df(time)?;
            if !target.is_finite() || target <= 0.0 {
                return Err(Error::Validation(format!(
                    "short-rate tree discount factor must be finite and positive at time {time}, got {target}"
                )));
            }
            target_dfs.push(target);
        }

        let mut rates = vec![Vec::new(); self.config.steps + 1];

        match self.config.model {
            ShortRateModel::HoLee => candidate.calibrate_ho_lee(&mut rates, &target_dfs, dt)?,
            ShortRateModel::BlackDermanToy => {
                if self.config.mean_reversion != 0.0 {
                    return Err(Error::Validation(format!(
                        "Black-Derman-Toy has no mean reversion, got {}; use \
                         ShortRateModel::BlackKarasinski for a mean-reverting lognormal \
                         short rate",
                        self.config.mean_reversion
                    )));
                }
                candidate.calibrate_bdt(&mut rates, &target_dfs, dt)?;
            }
            ShortRateModel::BlackKarasinski => {
                if self.config.volatility <= 0.0 {
                    return Err(Error::Validation(format!(
                        "Black-Karasinski volatility must be positive, got {}",
                        self.config.volatility
                    )));
                }
                let kappa = self.config.mean_reversion;
                if kappa <= 0.0 {
                    return Err(Error::Validation(format!(
                        "Black-Karasinski mean reversion must be positive, got {kappa}; \
                         use ShortRateModel::BlackDermanToy for a lognormal short rate \
                         without mean reversion"
                    )));
                }
                candidate.calibrate_bk_trinomial(&mut rates, &target_dfs, dt, kappa)?;
            }
        }

        candidate.rates = rates;
        *self = candidate;

        Ok(())
    }

    /// Keep the fit of a finished calibration, or reject a lattice that misses
    /// the curve by more than the configured tolerance.
    pub(super) fn accept_fit(
        &mut self,
        model: &str,
        fit: TreeCalibrationResult,
        note: &str,
    ) -> Result<()> {
        let tolerance = self.config.curve_fit_tolerance_bp;
        if !fit.max_error_bp.is_finite() || fit.max_error_bp > tolerance {
            return Err(Error::Validation(format!(
                "{model} calibration did not converge: max curve error {:.4} bp at step {}, \
                 tolerance {tolerance:.4} bp.{note}",
                fit.max_error_bp, fit.max_error_step
            )));
        }
        self.calibration_quality = Some(fit);
        Ok(())
    }

    /// Get the short rate at a specific node.
    ///
    /// # Node Ordering
    ///
    /// The ordering convention differs by model:
    ///
    /// | Model | Node 0 | Node N |
    /// |-------|--------|--------|
    /// | Ho-Lee | **lowest** rate | **highest** rate |
    /// | Black-Derman-Toy (binomial) | **highest** rate (`α·u^(n-1)`) | **lowest** rate (`α·u^(-(n-1))`) |
    /// | Black-Karasinski (trinomial) | **lowest** rate (j = −j_max) | **highest** rate (j = +j_max) |
    pub fn rate_at_node(&self, step: usize, node: usize) -> Result<f64> {
        if step >= self.rates.len() || node >= self.rates[step].len() {
            return Err(Error::Internal(format!(
                "short-rate tree node out of bounds: step={step}, node={node}"
            )));
        }
        Ok(self.rates[step][node])
    }

    /// Get time at step
    pub fn time_at_step(&self, step: usize) -> Result<f64> {
        if step >= self.time_steps.len() {
            return Err(Error::Internal(format!(
                "short-rate tree time step out of bounds: step={step}"
            )));
        }
        Ok(self.time_steps[step])
    }

    pub(super) fn validate_lattice_geometry(&self) -> Result<()> {
        if self.rates.len() != self.config.steps + 1 {
            return Err(Error::Internal(format!(
                "short-rate tree lattice geometry mismatch: expected {} rate rows, got {}",
                self.config.steps + 1,
                self.rates.len()
            )));
        }

        // Black-Karasinski trinomial lattice: width grows 2·step+1 until the
        // j_max cap, then stays at 2·j_max+1. Binomial lattices grow step+1.
        let j_max = match self.config.model {
            ShortRateModel::BlackKarasinski => Some(
                self.bk_trinomial
                    .as_ref()
                    .ok_or_else(|| {
                        Error::Internal(
                            "Black-Karasinski tree has no calibrated trinomial lattice".into(),
                        )
                    })?
                    .j_max,
            ),
            ShortRateModel::HoLee | ShortRateModel::BlackDermanToy => None,
        };
        let expected_width = |step: usize| match j_max {
            Some(j_max) => 2 * step.min(j_max) + 1,
            None => step + 1,
        };
        for (step, rates_at_step) in self.rates.iter().enumerate() {
            let expected = expected_width(step);
            if rates_at_step.len() != expected {
                return Err(Error::Internal(format!(
                    "short-rate tree lattice geometry mismatch: step {} expected {} nodes, got {}",
                    step,
                    expected,
                    rates_at_step.len()
                )));
            }
        }

        Ok(())
    }
}
