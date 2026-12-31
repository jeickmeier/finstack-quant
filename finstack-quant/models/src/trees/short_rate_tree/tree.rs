use crate::trees::tree_framework::ou_spacing;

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
    /// First maturity attaining the maximum, numbered from one.
    pub max_error_step: usize,
}

/// Short-rate tree for valuing bonds with embedded options
#[derive(Debug, Clone)]
pub struct ShortRateTree {
    pub(super) config: ShortRateTreeConfig,
    /// Declared uniform model interval.
    pub(super) interval: f64,
    /// One signed-index unit in the additive or log coordinate.
    spacing: f64,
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
    ///
    /// # Arguments
    ///
    /// * `config` - Model, quote basis and work limits validated on calibration.
    pub fn new(config: ShortRateTreeConfig) -> Self {
        Self {
            config,
            interval: 0.0,
            spacing: 0.0,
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
        let steps = self.config.steps;
        if steps > 1_000_000
            || steps >= self.config.max_pricing_nodes
            || self.config.max_calibration_work == 0
        {
            return Err(Error::Validation(
                "short-rate grid exceeds work or storage limits".into(),
            ));
        }
        let mut candidate = Self::new(self.config.clone());
        candidate.interval = dt;
        let sigma = self.config.volatility;
        let kappa = self.config.mean_reversion;
        let spacing = match self.config.model {
            ShortRateModel::BlackKarasinski => {
                if kappa <= 0.0 {
                    return Err(Error::Validation(
                        "Black-Karasinski mean reversion must be positive".into(),
                    ));
                }
                if sigma == 0.0 {
                    0.0
                } else {
                    let dx = ou_spacing(sigma, kappa, dt)?;
                    candidate.bk_trinomial =
                        Some(BkTrinomialLattice::prepare(steps, kappa, dt, dx)?);
                    dx
                }
            }
            model => {
                if kappa != 0.0 {
                    let name = if model == ShortRateModel::HoLee {
                        "Ho-Lee"
                    } else {
                        "Black-Derman-Toy"
                    };
                    return Err(Error::Validation(format!(
                        "{name} has no mean reversion; use Black-Karasinski for mean-reverting log rates"
                    )));
                }
                sigma * dt.sqrt()
            }
        };
        if !spacing.is_finite()
            || (sigma > 0.0 && spacing <= 0.0)
            || !(spacing * candidate.width(steps) as f64).is_finite()
        {
            return Err(Error::Validation(
                "unresolved short-rate lattice spacing".into(),
            ));
        }
        let mut remaining = self.config.max_pricing_nodes.min(10_000_000);
        for i in 0..=steps {
            remaining = remaining.checked_sub(candidate.width(i)).ok_or_else(|| {
                Error::Validation("short-rate lattice exceeds pricing node budget".into())
            })?;
        }
        let mut targets = Vec::with_capacity(steps + 1);
        for i in 0..=steps {
            let time = time_to_maturity * (i as f64 / steps as f64);
            if candidate
                .time_steps
                .last()
                .is_some_and(|&last| time <= last)
            {
                return Err(Error::Validation(
                    "short-rate tree grid is not strictly increasing".into(),
                ));
            }
            let target = discount_curve.df(time)?;
            if !target.is_finite()
                || target <= 0.0
                || (i == 0 && target.to_bits() != 1.0_f64.to_bits())
            {
                return Err(Error::Validation(format!(
                    "short-rate tree discount factor must be finite and positive and start at one, got {target} at {time}"
                )));
            }
            candidate.time_steps.push(time);
            targets.push(target);
        }
        candidate.spacing = spacing;
        candidate.fit(&targets)?;
        candidate.validate_lattice_geometry()?;
        *self = candidate;
        Ok(())
    }

    pub(super) fn dt(&self) -> f64 {
        self.interval
    }

    pub(super) fn width(&self, step: usize) -> usize {
        if self.config.volatility == 0.0 {
            1
        } else if let Some(bk) = &self.bk_trinomial {
            2 * step.min(bk.j_max) + 1
        } else {
            step + 1
        }
    }

    /// Return the centered state before applying the fitted drift.
    ///
    /// # Arguments
    ///
    /// * `step` - Calibrated grid level, including the terminal level.
    /// * `node` - Zero-based position in stored order, ascending for Ho–Lee and
    ///   Black–Karasinski, descending for Black–Derman–Toy.
    ///
    /// # Returns
    ///
    /// An additive decimal rate for Ho–Lee or a log-rate offset for the positive-rate models.
    pub fn centered_state(&self, step: usize, node: usize) -> Result<f64> {
        if step >= self.time_steps.len() || node >= self.width(step) {
            return Err(Error::Validation(format!(
                "invalid short-rate node at step {step}, node {node}"
            )));
        }
        let index = 2.0 * node as f64 - (self.width(step) - 1) as f64;
        Ok(self.spacing
            * match self.config.model {
                ShortRateModel::BlackDermanToy => -index,
                ShortRateModel::BlackKarasinski => 0.5 * index,
                ShortRateModel::HoLee => index,
            })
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
    ///
    /// # Arguments
    ///
    /// * `step` - Departing row, strictly before maturity.
    /// * `node` - Zero-based location in the model's stored order.
    pub fn rate_at_node(&self, step: usize, node: usize) -> Result<f64> {
        if step >= self.rates.len() || node >= self.rates[step].len() {
            return Err(Error::Internal(format!(
                "short-rate tree node out of bounds: step={step}, node={node}"
            )));
        }
        Ok(self.rates[step][node])
    }

    /// Captured time labels in model years, including origin and maturity.
    /// Before calibration there are no admitted times.
    pub fn time_grid(&self) -> &[f64] {
        &self.time_steps
    }

    /// Get time at step
    ///
    /// # Arguments
    ///
    /// * `step` - Grid index including the terminal level, in model years from origin.
    pub fn time_at_step(&self, step: usize) -> Result<f64> {
        if step >= self.time_steps.len() {
            return Err(Error::Internal(format!(
                "short-rate tree time step out of bounds: step={step}"
            )));
        }
        Ok(self.time_steps[step])
    }

    pub(super) fn validate_lattice_geometry(&self) -> Result<()> {
        if self.rates.len() != self.config.steps
            || self.time_steps.len() != self.config.steps + 1
            || self
                .rates
                .iter()
                .enumerate()
                .any(|(step, row)| row.len() != self.width(step))
        {
            return Err(Error::Internal(
                "short-rate tree lattice geometry mismatch".into(),
            ));
        }
        Ok(())
    }
}
