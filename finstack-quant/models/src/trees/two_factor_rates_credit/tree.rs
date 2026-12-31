//! Core [`RatesCreditTree`] types, grid structures, and accessors.

use super::band_table::BandTable;
use finstack_quant_cashflows::builder::RateControls;
use finstack_quant_core::{Error, Result};

/// Conditional discount and local hazard targets for rates-credit calibration.
///
/// Every target is measured from the pricing origin represented by
/// `times[0]`. In particular, callers valuing after a curve's base date must
/// pass discounts relative to the model origin and integrate the intensity
/// directly over each model interval using the curve's own time convention.
/// Do not infer local hazard from rounded cumulative survival probabilities.
///
/// The current recombining additive-normal lattice requires an evenly spaced
/// grid. `times` and `discount_factors` contain `steps + 1` values;
/// `integrated_hazards` contains `steps` values. Discount factors may exceed
/// one when rates are negative; integrated hazards must be finite and
/// nonnegative.
#[derive(Debug, Clone, PartialEq)]
pub struct RatesCreditCalibrationTargets {
    /// Evenly spaced year-fraction coordinates, starting at `0.0`.
    pub times: Vec<f64>,
    /// Conditional risk-free discount factors, with the first value equal to
    /// `1.0`.
    pub discount_factors: Vec<f64>,
    /// Integral of continuous decimal hazard over each departing interval,
    /// in chronological order. Exactly zero means no default in the interval.
    pub integrated_hazards: Vec<f64>,
    /// Fractional recovery of principal in `[0, 1]`.
    pub recovery_rate: f64,
}

/// Factor coordinates and any outgoing interval on a rates-credit path.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RatesCreditPathState {
    /// Zero-based lattice step.
    pub step: usize,
    /// Year fraction from the calibration origin.
    pub time: f64,
    /// Rate-node index within this step.
    pub rate_node: usize,
    /// Hazard-node index within this step.
    pub hazard_node: usize,
    /// Centered raw rate innovation in decimal units.
    pub rate_factor: f64,
    /// Centered raw intensity innovation before the floor.
    pub hazard_factor: f64,
    /// Outgoing terms, absent at the terminal node.
    pub interval: Option<RatesCreditInterval>,
    pub(super) checkpoint: Option<RatesCreditPathCheckpoint>,
}

/// Fitted quantities on one departing interval.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RatesCreditInterval {
    /// Signed short rate in decimal units.
    pub short_rate: f64,
    /// Effective intensity per model year.
    pub hazard_rate: f64,
    /// Base discount to the following node.
    pub discount_to_next: f64,
    /// Conditional survival to the following node.
    pub survival_to_next: f64,
    /// Conditional default probability preserving small positive intensities.
    pub default_to_next: f64,
}

impl RatesCreditPathState {
    /// Return departing terms or fail if this is a terminal state.
    pub fn departing(&self) -> Result<RatesCreditInterval> {
        self.interval
            .ok_or_else(|| Error::Validation("terminal factor state has no interval".into()))
    }

    /// Resume token for this sampled state. Direct node queries have no path.
    pub fn checkpoint(&self) -> Result<RatesCreditPathCheckpoint> {
        self.checkpoint
            .ok_or_else(|| Error::Validation("unsampled node has no path checkpoint".into()))
    }
}

/// Opaque position on a particular calibrated path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RatesCreditPathCheckpoint {
    pub(super) step: usize,
    pub(super) rate_node: usize,
    pub(super) hazard_node: usize,
    pub(super) model: u64,
    pub(super) seed: u64,
    pub(super) path: u64,
    pub(super) antithetic: bool,
}

/// Configuration for the centered rates-credit tree.
#[derive(Debug, Clone)]
pub struct RatesCreditConfig {
    /// Number of time steps
    pub steps: usize,
    /// Short-rate volatility (annualized, normal / Ho-Lee convention)
    pub rate_vol: f64,
    /// Credit hazard volatility (annualized, normal convention)
    pub hazard_vol: f64,
    /// Conditional innovation correlation, required exactly when both volatilities are positive.
    pub correlation: Option<f64>,
    /// Annual speed of mean reversion of the centered rate factor.
    pub rate_mean_reversion: f64,
    /// Annual speed of mean reversion of the centered hazard factor.
    pub hazard_mean_reversion: f64,
    /// Minimum represented conditional variance fraction on either stochastic axis.
    pub min_retention: f64,
    /// Maximum zero intensity mass on stochastic positive-loss rows.
    pub max_floor_mass: f64,
    /// Maximum relative discount error in basis points.
    pub discount_tolerance_bp: f64,
    /// Maximum relative local intensity and survival errors in basis points.
    pub survival_tolerance_bp: f64,
}

impl Default for RatesCreditConfig {
    /// Deterministic in both factors.
    ///
    /// The default deliberately carries **zero** volatility on each factor:
    /// the lattice still reprices the discount and survival curves exactly,
    /// it just carries no diffusion. A stochastic default would make
    /// `..Default::default()` construction silently price optionality that
    /// the caller never asked for, which is exactly how the bond path
    /// inherited a `0.20` hazard vol it never declared. Callers that want a
    /// stochastic factor must say so explicitly.
    fn default() -> Self {
        Self {
            steps: 100,
            rate_vol: 0.0,
            hazard_vol: 0.0,
            correlation: None,
            min_retention: f64::EPSILON,
            max_floor_mass: 1.0,
            discount_tolerance_bp: 1e-6,
            survival_tolerance_bp: 1e-6,
            rate_mean_reversion: 0.0,
            hazard_mean_reversion: 0.0,
        }
    }
}

/// Two-factor correlated binomial tree (short rate + hazard rate).
///
/// Both factors are calibrated to explicit conditional targets via
/// [`Self::calibrate`]. Calling `price()` without prior calibration returns an
/// error.
#[derive(Debug, Clone)]
pub struct RatesCreditTree {
    /// Rates-credit tree configuration
    pub(super) config: RatesCreditConfig,
    /// Calibrated short-rate affine rows. Populated by `calibrate()`.
    pub(super) calibrated_rates: Vec<FactorRow>,
    /// Calibrated hazard-rate affine rows. Populated by `calibrate()`.
    pub(super) calibrated_hazards: Vec<FactorRow>,
    /// Recovery target supplied to `calibrate()`.
    pub(super) recovery_rate: f64,
    pub(super) model_id: u64,
    pub(super) cache_radius: usize,
    pub(super) laws: std::sync::Arc<
        [std::sync::OnceLock<finstack_quant_core::math::probability::CorrelatedBernoulli>],
    >,
    pub(super) rate_axis: Axis,
    pub(super) hazard_axis: Axis,
    pub(super) correlation_range: Option<(f64, f64)>,
    /// Hazard floor-saturation diagnostic from the most recent `calibrate()`.
    pub(super) hazard_floor_saturation: HazardFloorSaturation,
    /// Largest checked marginal replay errors from the most recent fit.
    pub(super) fit: Option<Box<RatesCreditFit>>,
    /// Explicit calibration coordinates. Empty until calibration succeeds.
    pub(super) calibration_times: Vec<f64>,
    /// One-step rate terms of the nodes sampled paths usually visit.
    pub(super) rate_terms: BandTable<NodeTerms>,
    /// One-step hazard terms of the nodes sampled paths usually visit.
    pub(super) hazard_terms: BandTable<NodeTerms>,
}

/// How much of the calibrated hazard lattice sits on the zero floor.
///
/// The hazard factor is additive-normal, so a wide lattice drives low nodes
/// negative. A negative hazard is not a credit state, so those nodes are
/// floored at zero — consistently in calibration and in pricing. Where the
/// floor binds, the lattice cannot spread as far downward as the configured
/// volatility asks, so the **realized** hazard volatility is lower than the
/// configured `hazard_vol`, and the calibrated theta compensates on the
/// upside to keep repricing the survival curve exactly.
///
/// The survival curve is still reproduced; what degrades is the dispersion
/// that drives credit optionality. Heavy saturation means the configured
/// `hazard_vol` is too large for the hazard level, which usually indicates a
/// **relative** spread volatility was supplied where an **absolute** hazard
/// volatility belongs (see
/// [`models::credit::market_anchored`](crate::credit::market_anchored)).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct HazardFloorSaturation {
    /// Largest share of step-conditional state-price mass sitting at the
    /// zero floor across all calibrated steps, in `[0, 1]`.
    pub max_mass_at_floor: f64,
    /// Step index at which `max_mass_at_floor` occurred.
    pub worst_step: usize,
    /// Number of departing intervals whose target integrated hazard is zero.
    pub zero_loss_steps: usize,
    /// Largest incoming mass share at strictly negative raw hazard, in `[0, 1]`.
    pub max_mass_below_floor: f64,
}

/// Largest marginal fit errors measured by replaying a successful calibration.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RatesCreditFit {
    /// Largest relative one-step discount factor error in basis points.
    pub local_discount_error_bp: f64,
    /// Earliest departing interval with the largest local discount error.
    pub local_discount_step: usize,
    /// Largest relative cumulative discount factor error in basis points.
    pub discount_error_bp: f64,
    /// Earliest maturity step with the largest cumulative discount error.
    pub discount_step: usize,
    /// Largest relative positive local integrated hazard error in basis points.
    pub local_hazard_error_bp: f64,
    /// Earliest departing interval with the largest local hazard error.
    pub local_hazard_step: usize,
    /// Largest relative cumulative survival error in basis points.
    pub survival_error_bp: f64,
    /// Earliest maturity step with the largest cumulative survival error.
    pub survival_step: usize,
}

/// Worst represented conditional variance retention of a stochastic axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VarianceRetention {
    /// Smallest fraction of the OU innovation variance.
    pub min_retention: f64,
    /// Earliest departing step with this retention.
    pub worst_step: usize,
    /// First attaining node in storage order.
    pub worst_node: usize,
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Axis {
    pub(super) decrement: f64,
    pub(super) shift: f64,
    pub(super) retention: Option<VarianceRetention>,
}

impl Axis {
    pub(super) fn width(self, step: usize) -> usize {
        if self.shift == 0.0 { 1 } else { step + 1 }
    }
    pub(super) fn centered(self, step: usize, node: usize) -> f64 {
        (node as f64 - 0.5 * step as f64) * self.shift
    }
    pub(super) fn up(self, step: usize, node: usize) -> f64 {
        if self.shift == 0.0 {
            0.0
        } else {
            0.5 * (-self.decrement).mul_add(2.0 * node as f64 - step as f64, 1.0)
        }
    }
}

/// Full signed cash of one term coupon, replaced once by its fixing-node value.
#[derive(Debug, Clone)]
pub struct NodeCoupon {
    /// Unique ordinal in the owner's original coupon ledger.
    pub parent: usize,
    /// Exact observation node.
    pub reset_step: usize,
    /// Index deposit effective node.
    pub index_start: usize,
    /// Index deposit maturity node.
    pub index_end: usize,
    /// Exact cash settlement node.
    pub payment_step: usize,
    /// Positive contractual year fraction of the deposit.
    pub index_accrual: f64,
    /// Positive parent coupon year fraction.
    pub accrual: f64,
    /// Constant principal in settlement currency.
    pub notional: finstack_quant_core::money::Money,
    /// Whether the holder pays this coupon.
    pub payer: bool,
    /// Uncomposed market index quote, annual decimal.
    pub base_index_rate: f64,
    /// Parent rate controls.
    pub params: RateControls,
}

impl NodeCoupon {
    pub(super) fn validate(&self, steps: usize) -> Result<()> {
        if self.reset_step > self.index_start
            || self.index_start >= self.index_end
            || self.index_end > steps
            || self.reset_step >= self.payment_step
            || self.payment_step > steps
        {
            return Err(Error::Validation(
                "node coupon requires ordered fixing, index endpoints and payment within the tree"
                    .into(),
            ));
        }
        if !self.accrual.is_finite() || self.accrual <= 0.0 || self.notional.amount() < 0.0 {
            return Err(Error::Validation(
                "invalid node coupon accrual or principal".into(),
            ));
        }
        self.cash(self.base_index_rate)?;
        Ok(())
    }
    pub(super) fn cash(&self, index: f64) -> Result<f64> {
        let cash = self
            .params
            .term_interest(self.notional, index, self.index_accrual, self.accrual)?
            .amount();
        Ok(if self.payer { -cash } else { cash })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct FactorRow {
    pub(super) anchor: f64,
    pub(super) anchor_node: usize,
    pub(super) shift: f64,
    pub(super) nodes: usize,
}

impl FactorRow {
    #[inline]
    pub(super) fn value(self, node: usize) -> Option<f64> {
        (node < self.nodes).then(|| self.value_unchecked(node))
    }

    #[inline]
    pub(super) fn value_unchecked(self, node: usize) -> f64 {
        debug_assert!(node < self.nodes);
        self.anchor + (node as f64 - self.anchor_node as f64) * self.shift
    }

    #[inline]
    pub(super) fn values(self) -> impl ExactSizeIterator<Item = f64> {
        (0..self.nodes).map(move |node| self.value_unchecked(node))
    }
}

/// One-step terms of one factor node, as sampling consumes them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct NodeTerms {
    /// Short rate, or the non-negative effective hazard.
    pub(super) level: f64,
    /// Marginal up-probability of the factor from this node.
    pub(super) up_prob: f64,
    /// `exp(-level * dt)` to the next slice.
    pub(super) decay_to_next: f64,
    /// `1 - decay_to_next`, accurate for small exponents.
    pub(super) complement_to_next: f64,
}

/// Nodes of row `step` that sampled paths usually visit.
///
/// A daily lattice has about `steps² / 2` nodes per factor, but a binomial walk
/// stays near the centre of each row, so sampling a path spends almost all its
/// time in a band four standard deviations of a driftless walk (`√step / 2`)
/// either side of the centre, plus a small margin. A factor with zero
/// volatility has one level per row, held at node zero.
pub(super) fn usual_band(row: FactorRow, step: usize) -> std::ops::Range<usize> {
    if row.shift == 0.0 {
        return 0..1;
    }
    let half_width = 2 * (step as f64).sqrt().ceil() as usize + 2;
    let centre = step / 2;
    centre.saturating_sub(half_width)..(centre + half_width + 1).min(row.nodes)
}

/// [`NodeTerms`] of every row's [`usual_band`], three transcendental calls per
/// path step turned into a lookup.
pub(super) fn node_terms_table(
    rows: &[FactorRow],
    terms_at: impl Fn(usize, usize, f64) -> NodeTerms,
) -> BandTable<NodeTerms> {
    let bands = rows
        .iter()
        .take(rows.len().saturating_sub(1)) // Last row supplies geometry only.
        .enumerate()
        .map(|(step, &row)| usual_band(row, step));
    let Ok(table) = BandTable::build::<std::convert::Infallible>(bands, |step, node| {
        Ok(terms_at(step, node, rows[step].value_unchecked(node)))
    });
    table
}

impl RatesCreditTree {
    /// Create a new rates-credit tree with the given configuration.
    ///
    /// `calibrate()` must be called before `price()`.
    ///
    /// # Arguments
    /// * `config` - Grid size, annual factor dynamics and numerical admission controls.
    pub fn new(config: RatesCreditConfig) -> Self {
        Self {
            config,
            calibrated_rates: Vec::new(),
            calibrated_hazards: Vec::new(),
            recovery_rate: 0.0,
            model_id: 0,
            cache_radius: 0,
            laws: std::sync::Arc::new([]),
            rate_axis: Axis::default(),
            hazard_axis: Axis::default(),
            correlation_range: None,
            hazard_floor_saturation: HazardFloorSaturation::default(),
            fit: None,
            calibration_times: Vec::new(),
            rate_terms: BandTable::default(),
            hazard_terms: BandTable::default(),
        }
    }

    /// Return the immutable configuration used to construct and calibrate the tree.
    ///
    /// Construct and calibrate a new tree to change model parameters. Keeping
    /// this configuration fixed ensures pricing and sampling use the same
    /// transition law that fitted the discount and survival curves.
    ///
    /// ```compile_fail
    /// use finstack_quant_models::trees::two_factor_rates_credit::{RatesCreditConfig, RatesCreditTree};
    /// let mut tree = RatesCreditTree::new(RatesCreditConfig::default());
    /// tree.config.rate_mean_reversion = 0.15;
    /// ```
    ///
    /// ```compile_fail
    /// use finstack_quant_models::trees::two_factor_rates_credit::{RatesCreditConfig, RatesCreditTree};
    /// let tree = RatesCreditTree::new(RatesCreditConfig::default());
    /// tree.get_config().correlation = 1.0;
    /// ```
    pub fn get_config(&self) -> &RatesCreditConfig {
        &self.config
    }

    /// Hazard floor-saturation diagnostic from the most recent `calibrate()`.
    ///
    /// See [`HazardFloorSaturation`] for how to read it.
    pub fn hazard_floor_saturation(&self) -> HazardFloorSaturation {
        self.hazard_floor_saturation
    }

    /// Marginal replay errors from the last successful calibration, or `None`
    /// before the tree has been calibrated.
    pub fn fit(&self) -> Option<RatesCreditFit> {
        self.fit.as_deref().copied()
    }

    /// Worst retention on a prepared stochastic rate axis.
    pub fn rate_variance_retention(&self) -> Option<VarianceRetention> {
        self.rate_axis.retention
    }

    /// Worst retention on a prepared stochastic hazard axis.
    pub fn hazard_variance_retention(&self) -> Option<VarianceRetention> {
        self.hazard_axis.retention
    }

    /// Return the recovery rate from the most recent `calibrate()` call.
    pub fn recovery_rate(&self) -> f64 {
        self.recovery_rate
    }

    /// Departing short rate in annual decimal units.
    ///
    /// # Arguments
    ///
    /// * `step` - Zero-based interval index. Maturity has no departing level.
    /// * `node` - Ascending factor index, zero for a deterministic axis.
    ///
    /// # Errors
    ///
    /// Rejects an uncalibrated tree or an index outside the prepared row.
    pub fn rate_at_node(&self, step: usize, node: usize) -> Result<f64> {
        self.calibrated_rates
            .get(step)
            .filter(|_| step < self.config.steps)
            .and_then(|row| row.value(node))
            .ok_or_else(|| {
                Error::Internal(format!(
                    "rates-credit tree rate node out of bounds: step={step}, node={node}"
                ))
            })
    }

    /// Departing raw intensity before the zero floor in annual decimal units.
    ///
    /// # Arguments
    ///
    /// * `step` - Zero-based interval index. Maturity has no departing level.
    /// * `node` - Ascending factor index, zero for a deterministic axis.
    ///
    /// # Errors
    ///
    /// Rejects an uncalibrated tree or an index outside the prepared row.
    pub fn hazard_at_node(&self, step: usize, node: usize) -> Result<f64> {
        self.calibrated_hazards
            .get(step)
            .filter(|_| step < self.config.steps)
            .and_then(|row| row.value(node))
            .ok_or_else(|| {
                Error::Internal(format!(
                    "rates-credit tree hazard node out of bounds: step={step}, node={node}"
                ))
            })
    }

    /// Explicit time grid used by the most recent successful calibration.
    ///
    /// # Errors
    ///
    /// Returns an error when the tree has not been calibrated.
    pub fn time_grid(&self) -> Result<&[f64]> {
        if self.calibration_times.is_empty() {
            return Err(Error::Internal(
                "rates-credit tree must be calibrated before reading its time grid".into(),
            ));
        }
        Ok(&self.calibration_times)
    }

    /// Return the calibrated uniform step size.
    pub(super) fn calibrated_dt(&self) -> Result<f64> {
        let times = self.time_grid()?;
        Ok(times[self.config.steps] / self.config.steps as f64)
    }

    /// Intersection of signed feasible intervals if both axes are stochastic.
    pub fn feasible_correlation(&self) -> Option<(f64, f64)> {
        self.correlation_range
    }
}
