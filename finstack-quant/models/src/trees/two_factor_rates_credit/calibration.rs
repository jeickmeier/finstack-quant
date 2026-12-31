//! Calibration of the two-factor lattice: Ho-Lee theta fitting, hazard floors,
//! correlation feasibility and variance-retention diagnostics.

use super::tree::{FactorRow, NodeTerms, node_terms_table};
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::math::summation::{NeumaierAccumulator, log_add_exp, log_sum_exp};
use finstack_quant_core::{Error, Result};

use super::*;

use super::tree::Axis;
use finstack_quant_core::math::probability::{CorrelatedBernoulli, correlation_bounds};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

impl Axis {
    fn prepare(
        sigma: f64,
        kappa: f64,
        h: f64,
        steps: usize,
        minimum: f64,
        factor: &str,
    ) -> Result<Self> {
        if sigma == 0.0 {
            return Ok(Self::default());
        }
        let x = kappa * h;
        let decrement = -(-x).exp_m1();
        let integrated = if x == 0.0 {
            h
        } else if x > 350.0 {
            0.5 / kappa
        } else {
            h * (-(-2.0 * x).exp_m1() / (2.0 * x))
        };
        let shift = 2.0 * (sigma * integrated.sqrt());
        if !shift.is_finite() || shift <= 0.0 || !(shift * steps as f64).is_finite() {
            return Err(fit_error(factor, 0, "OU node spacing is not representable"));
        }
        let mut axis = Self {
            decrement,
            shift,
            retention: None,
        };
        // A row's probabilities are monotone in storage order. The minimum
        // of 4p(1-p) occurs at an endpoint even after rounding the weights.
        for step in 0..steps {
            for node in [0, step] {
                let p = axis.up(step, node);
                let retention = 4.0 * p * (1.0 - p);
                if !(p > 0.0 && p < 1.0 && retention >= minimum) {
                    return Err(fit_error(
                        factor,
                        step,
                        format_args!(
                            "unsupported binary law at node {node}, up probability {p}, variance retention {retention}, minimum {minimum}"
                        ),
                    ));
                }
                if axis
                    .retention
                    .is_none_or(|old| retention < old.min_retention)
                {
                    axis.retention = Some(VarianceRetention {
                        min_retention: retention,
                        worst_step: step,
                        worst_node: node,
                    });
                }
            }
        }
        Ok(axis)
    }
}
const BRENT_MAX_UPDATES: usize = 100;
const BRENT_RELATIVE_COORDINATE_TOLERANCE: f64 = 1e-12;

impl RatesCreditTree {
    /// Node hazard actually used by calibration and pricing.
    ///
    /// The additive-normal factor can go negative on a wide lattice; a
    /// negative hazard is not a credit state. Both the forward Arrow-Debreu
    /// recursion and the backward induction pass every node hazard through
    /// this same transform, which is what makes them exact duals and lets the
    /// tree reproduce the survival curve as the valuator sees it.
    #[inline]
    pub(super) fn effective_hazard(raw: f64) -> f64 {
        raw.max(0.0)
    }

    fn validate_calibration_targets(&self, targets: &RatesCreditCalibrationTargets) -> Result<f64> {
        let steps = self.config.steps;
        if steps == 0 {
            return Err(Error::Validation(
                "rates-credit tree calibration requires at least one step".to_string(),
            ));
        }
        let expected_len = steps
            .checked_add(1)
            .filter(|n| n.checked_mul(*n).is_some())
            .ok_or_else(|| Error::Validation("rates-credit tree step count overflows".into()))?;
        for (name, len, expected) in [
            ("times", targets.times.len(), expected_len),
            (
                "discount_factors",
                targets.discount_factors.len(),
                expected_len,
            ),
            (
                "integrated_hazards",
                targets.integrated_hazards.len(),
                steps,
            ),
        ] {
            if len != expected {
                return Err(Error::Validation(format!(
                    "rates-credit calibration {name} must contain {expected} values, got {len}"
                )));
            }
        }

        let origin = targets.times[0];
        if origin != 0.0 {
            return Err(Error::Validation(format!(
                "rates-credit calibration times must start at 0.0, got {origin}"
            )));
        }
        let horizon = targets.times[steps];
        let dt = horizon / steps as f64;
        if !dt.is_finite() || dt <= 0.0 {
            return Err(Error::Validation(format!(
                "rates-credit calibration requires a positive finite time step, got {dt}"
            )));
        }
        for (step, pair) in targets.times.windows(2).enumerate() {
            let expected = horizon * ((step + 1) as f64 / steps as f64);
            if !pair[1].is_finite() || pair[1] <= pair[0] || pair[1].to_bits() != expected.to_bits()
            {
                return Err(Error::Validation(format!(
                    "rates-credit calibration requires an evenly spaced, strictly increasing \
                     time grid; coordinate {} is {}, expected {expected}",
                    step + 1,
                    pair[1]
                )));
            }
        }

        if targets.discount_factors[0].to_bits() != 1.0_f64.to_bits() {
            return Err(Error::Validation(
                "rates-credit discount factors must start at 1.0".into(),
            ));
        }
        for (step, &value) in targets.discount_factors.iter().enumerate() {
            if !value.is_finite() || value <= 0.0 {
                return Err(Error::Validation(format!(
                    "rates-credit discount_factors[{step}] must be positive and finite, got {value}"
                )));
            }
        }
        let mut cumulative_hazard = NeumaierAccumulator::default();
        for (step, &hazard) in targets.integrated_hazards.iter().enumerate() {
            if !hazard.is_finite() || hazard < 0.0 {
                return Err(fit_error(
                    "hazard",
                    step,
                    "target must be finite and nonnegative",
                ));
            }
            cumulative_hazard
                .add(hazard)
                .map_err(|err| fit_error("hazard", step, err))?;
        }
        if !targets.recovery_rate.is_finite() || !(0.0..=1.0).contains(&targets.recovery_rate) {
            return Err(Error::Validation(format!(
                "rates-credit recovery_rate must be finite and in [0, 1], got {}",
                targets.recovery_rate
            )));
        }

        for (name, value) in [
            ("rate_vol", self.config.rate_vol),
            ("hazard_vol", self.config.hazard_vol),
            ("rate_mean_reversion", self.config.rate_mean_reversion),
            ("hazard_mean_reversion", self.config.hazard_mean_reversion),
        ] {
            if !value.is_finite() || value < 0.0 {
                return Err(Error::Validation(format!(
                    "rates-credit {name} must be non-negative and finite, got {value}"
                )));
            }
        }
        let c = &self.config;
        if (c.rate_vol > 0.0 && c.hazard_vol > 0.0) != c.correlation.is_some() {
            return Err(Error::Validation(
                "rates-credit correlation is required exactly when both factors are stochastic"
                    .into(),
            ));
        }
        if !(c.min_retention > 0.0
            && c.min_retention <= 1.0
            && (0.0..=1.0).contains(&c.max_floor_mass)
            && c.discount_tolerance_bp > 0.0
            && c.discount_tolerance_bp.is_finite()
            && c.survival_tolerance_bp > 0.0
            && c.survival_tolerance_bp < 10000.0)
        {
            return Err(Error::Validation(
                "invalid rates-credit retention, floor or fit controls".into(),
            ));
        }
        let active = usize::from(c.rate_vol > 0.0) + usize::from(c.hazard_vol > 0.0);
        let work = (steps as u128) * (2 + (steps as u128 - 1) * active as u128) / 2;
        if work > 100_000_000 || steps > 1_000_000 {
            return Err(Error::Validation(
                "rates-credit marginal work exceeds allocation limit".into(),
            ));
        }
        cumulative_hazard
            .get_total()
            .map_err(|err| fit_error("hazard", steps - 1, err))?;
        Ok(dt)
    }

    /// Calibrate both factors to explicit conditional targets using
    /// Arrow-Debreu forward induction.
    ///
    /// The rate factor matches `discount_factors`, and the hazard factor
    /// matches `integrated_hazards`. Local and cumulative factor fits are
    /// checked by replay before publication. On failure any earlier successful
    /// calibration on this instance remains unchanged.
    ///
    /// # Arguments
    ///
    /// * `targets` - evenly spaced year coordinates, valuation-origin-relative
    ///   discount factors, one integrated hazard per interval, and fractional
    ///   principal recovery used by the product.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when the grid, targets, recovery, or model
    /// configuration is invalid, a fitted marginal cannot reprice its targets,
    /// or the requested correlation is not attainable on the lattice.
    pub fn calibrate(&mut self, targets: &RatesCreditCalibrationTargets) -> Result<()> {
        let dt = self.validate_calibration_targets(targets)?;

        // A failed recalibration must not leave mixed old/new factors.
        let mut candidate = Self::new(self.config.clone());
        candidate.recovery_rate = targets.recovery_rate;
        candidate.calibration_times = targets.times.clone();

        let log_discounts: Vec<_> = targets.discount_factors.iter().map(|d| d.ln()).collect();
        let c = &self.config;
        candidate.rate_axis = Axis::prepare(
            c.rate_vol,
            c.rate_mean_reversion,
            dt,
            c.steps,
            c.min_retention,
            "rate",
        )?;
        candidate.hazard_axis = Axis::prepare(
            c.hazard_vol,
            c.hazard_mean_reversion,
            dt,
            c.steps,
            c.min_retention,
            "hazard",
        )?;
        candidate.calibrated_rates = candidate.fit_rates(&log_discounts, dt)?;
        candidate.calibrated_hazards = candidate.fit_hazards(&targets.integrated_hazards, dt)?;
        let (fit, saturation) =
            candidate.replay_marginals(&log_discounts, &targets.integrated_hazards, dt)?;
        candidate.fit = Some(Box::new(fit));
        candidate.hazard_floor_saturation = saturation;

        candidate.correlation_range = candidate.scan_correlation_feasibility()?;
        candidate.cache_radius =
            if candidate.rate_axis.decrement == 0.0 && candidate.hazard_axis.decrement == 0.0 {
                0
            } else {
                self.config.steps.min(96)
            };
        candidate.laws = (0..(candidate.cache_radius * 2 + 1).pow(2))
            .map(|_| std::sync::OnceLock::new())
            .collect();
        candidate.model_id = NEXT_ID
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
            .map_err(|_| Error::Internal("rates-credit model identifiers exhausted".into()))?;

        candidate.rate_terms = node_terms_table(&candidate.calibrated_rates, |step, node, rate| {
            candidate.rate_node_terms(step, node, rate, dt)
        });
        candidate.hazard_terms =
            node_terms_table(&candidate.calibrated_hazards, |step, node, hazard| {
                candidate.hazard_node_terms(step, node, hazard, dt)
            });

        *self = candidate;
        Ok(())
    }

    fn scan_correlation_feasibility(&self) -> Result<Option<(f64, f64)>> {
        let Some(rho) = self.config.correlation else {
            return Ok(None);
        };
        let (mut lo, mut hi) = (-1.0_f64, 1.0_f64);
        for step in 0..self.config.steps {
            for i in [0, step] {
                for j in [0, step] {
                    let (p, q) = (self.rate_axis.up(step, i), self.hazard_axis.up(step, j));
                    let (lower, upper) = correlation_bounds(p, q)?.ok_or_else(|| {
                        fit_error("correlation", step, "missing stochastic bounds")
                    })?;
                    CorrelatedBernoulli::new(p,q,Some(rho)).map_err(|err|fit_error("correlation",step,format_args!("infeasible correlation {rho} at ({i},{j}), attainable [{lower},{upper}]: {err}")))?;
                    lo = lo.max(lower);
                    hi = hi.min(upper);
                }
            }
        }
        Ok(Some((lo, hi)))
    }

    fn fit_rates(&self, targets: &[f64], dt: f64) -> Result<Vec<FactorRow>> {
        let shift = self.rate_axis.shift;
        let mut rows = Vec::with_capacity(targets.len());
        let mut weights = MarginalWeights::new(targets.len(), shift);
        let mut log_discount = NeumaierAccumulator::default();
        for (step, &target) in targets.iter().skip(1).enumerate() {
            let zero_anchor = FactorRow {
                anchor: 0.0,
                anchor_node: 0,
                shift,
                nodes: self.rate_axis.width(step),
            };
            let log_base = weights.log_average(zero_anchor, |rate| -rate * dt);
            let row = FactorRow {
                anchor: (log_base + (log_discount.get_total()? - target)) / dt,
                ..zero_anchor
            };
            log_discount.add(weights.advance(row, dt, step, false, |node, rate| {
                self.rate_node_terms(step, node, rate, dt)
            })?)?;
            rows.push(row);
        }
        append_terminal(&mut rows, self.rate_axis)?;
        Ok(rows)
    }

    fn fit_hazards(&self, targets: &[f64], dt: f64) -> Result<Vec<FactorRow>> {
        let shift = self.hazard_axis.shift;
        let mut rows = Vec::with_capacity(targets.len() + 1);
        let mut weights = MarginalWeights::new(targets.len() + 1, shift);
        for (step, &target) in targets.iter().enumerate() {
            let mut row = FactorRow {
                anchor: 0.0,
                anchor_node: self.hazard_axis.width(step) - 1,
                shift,
                nodes: self.hazard_axis.width(step),
            };
            row.anchor = solve_hazard_top(
                &weights,
                row,
                dt,
                target,
                step,
                BRENT_MAX_UPDATES,
                self.config.survival_tolerance_bp,
            )?;
            weights.advance(row, dt, step, true, |node, hazard| {
                self.hazard_node_terms(step, node, hazard, dt)
            })?;
            rows.push(row);
        }
        append_terminal(&mut rows, self.hazard_axis)?;
        Ok(rows)
    }

    fn replay_marginals(
        &self,
        discounts: &[f64],
        hazards: &[f64],
        dt: f64,
    ) -> Result<(RatesCreditFit, HazardFloorSaturation)> {
        let mut discount_weights =
            MarginalWeights::new(discounts.len(), self.calibrated_rates[0].shift);
        let mut survival_weights =
            MarginalWeights::new(discounts.len(), self.calibrated_hazards[0].shift);
        let mut discount_log = NeumaierAccumulator::default();
        let mut survival_log_error = NeumaierAccumulator::default();
        let mut largest_local_discount = (0.0, 0);
        let mut largest_discount = (0.0, 1);
        let mut largest_local_hazard = (0.0, 0);
        let mut largest_survival = (0.0, 1);
        let mut saturation = HazardFloorSaturation::default();

        for (step, &target_hazard) in hazards.iter().enumerate() {
            let rate_row = self.calibrated_rates[step];
            let local_discount_log =
                discount_weights.advance(rate_row, dt, step, false, |node, rate| {
                    self.rate_node_terms(step, node, rate, dt)
                })?;
            discount_log.add(local_discount_log)?;
            let target_local_log = discounts[step + 1] - discounts[step];
            check_residual(
                "local discount",
                step,
                relative_bp(local_discount_log - target_local_log),
                self.config.discount_tolerance_bp,
                &mut largest_local_discount,
            )?;
            check_residual(
                "cumulative discount",
                step + 1,
                relative_bp(discount_log.get_total()? - discounts[step + 1]),
                self.config.discount_tolerance_bp,
                &mut largest_discount,
            )?;

            let hazard_row = self.calibrated_hazards[step];
            let fitted_hazard = local_hazard(&survival_weights, hazard_row, dt, step)?;
            check_residual(
                "local hazard",
                step,
                hazard_error_bp(fitted_hazard, target_hazard),
                self.config.survival_tolerance_bp,
                &mut largest_local_hazard,
            )?;
            saturation.zero_loss_steps += usize::from(target_hazard == 0.0);
            let (at_floor, below_floor) = survival_weights.floor_mass(hazard_row);
            if target_hazard > 0.0
                && hazard_row.shift > 0.0
                && at_floor > self.config.max_floor_mass
            {
                return Err(fit_error(
                    "hazard",
                    step,
                    "zero intensity mass exceeds the admitted maximum",
                ));
            }
            if at_floor > saturation.max_mass_at_floor {
                saturation.max_mass_at_floor = at_floor;
                saturation.worst_step = step;
            }
            saturation.max_mass_below_floor = saturation.max_mass_below_floor.max(below_floor);
            survival_weights.advance(hazard_row, dt, step, true, |node, hazard| {
                self.hazard_node_terms(step, node, hazard, dt)
            })?;
            // Accumulate differences rather than subtracting two rounded tail logs.
            survival_log_error.add(target_hazard - fitted_hazard)?;
            check_residual(
                "cumulative survival",
                step + 1,
                relative_bp(survival_log_error.get_total()?),
                self.config.survival_tolerance_bp,
                &mut largest_survival,
            )?;
        }

        Ok((
            RatesCreditFit {
                local_discount_error_bp: largest_local_discount.0,
                local_discount_step: largest_local_discount.1,
                discount_error_bp: largest_discount.0,
                discount_step: largest_discount.1,
                local_hazard_error_bp: largest_local_hazard.0,
                local_hazard_step: largest_local_hazard.1,
                survival_error_bp: largest_survival.0,
                survival_step: largest_survival.1,
            },
            saturation,
        ))
    }
}

fn fit_error(factor: &str, step: usize, reason: impl std::fmt::Display) -> Error {
    Error::Validation(format!(
        "rates-credit {factor} fit at step {step}: {reason}"
    ))
}

fn relative_bp(log_ratio: f64) -> f64 {
    log_ratio.exp_m1().abs() * 10_000.0
}

fn hazard_error_bp(actual: f64, target: f64) -> f64 {
    if target > 0.0 {
        ((actual - target) / target).abs() * 10_000.0
    } else if actual == 0.0 {
        0.0
    } else {
        f64::INFINITY
    }
}

fn check_residual(
    factor: &str,
    step: usize,
    error: f64,
    tolerance: f64,
    largest: &mut (f64, usize),
) -> Result<()> {
    if !error.is_finite() || error > tolerance {
        return Err(fit_error(
            factor,
            step,
            format_args!(
                "replay error {error:.6e} relative bp exceeds {tolerance:.6e} relative bp"
            ),
        ));
    }
    if error > largest.0 {
        *largest = (error, step);
    }
    Ok(())
}

fn append_terminal(rows: &mut Vec<FactorRow>, axis: Axis) -> Result<()> {
    let step = rows.len();
    let anchor = axis.centered(step, 0);
    if !anchor.is_finite() {
        return Err(fit_error("terminal", step, "non-finite centered factor"));
    }
    rows.push(FactorRow {
        anchor,
        anchor_node: 0,
        nodes: axis.width(step),
        shift: axis.shift,
    });
    Ok(())
}

struct MarginalWeights {
    current: Vec<f64>,
    next: Vec<f64>,
    exponents: Vec<f64>,
    up_probs: Vec<f64>,
    log_mass: f64,
}

impl MarginalWeights {
    fn new(max_nodes: usize, shift: f64) -> Self {
        let width = if shift == 0.0 { 1 } else { max_nodes };
        Self {
            current: vec![0.0],
            next: Vec::with_capacity(width),
            exponents: Vec::with_capacity(width),
            up_probs: Vec::with_capacity(width),
            log_mass: 0.0,
        }
    }

    fn log_average(&self, row: FactorRow, log_factor: impl Fn(f64) -> f64) -> f64 {
        let terms = self
            .current
            .iter()
            .enumerate()
            .filter(|&(_, &log_weight)| log_weight.is_finite())
            .map(|(node, &log_weight)| {
                (log_weight - self.log_mass) + log_factor(row.value_unchecked(node))
            });
        log_sum_exp(terms)
    }

    fn floor_mass(&self, row: FactorRow) -> (f64, f64) {
        let mut log_at = f64::NEG_INFINITY;
        let mut log_below = f64::NEG_INFINITY;
        for (node, &weight) in self.current.iter().enumerate() {
            let hazard = row.value_unchecked(node);
            if hazard <= 0.0 {
                log_at = log_add_exp(log_at, weight);
                if hazard < 0.0 {
                    log_below = log_add_exp(log_below, weight);
                }
            }
        }
        (
            (log_at - self.log_mass).exp(),
            (log_below - self.log_mass).exp(),
        )
    }

    // Propagate scaled log weights so tiny survival and state-price tails do
    // not vanish before the next fit. A held coordinate has one marginal
    // state even though the joint rollback retains its existing topology.
    fn advance(
        &mut self,
        row: FactorRow,
        dt: f64,
        step: usize,
        hazard: bool,
        terms: impl Fn(usize, f64) -> NodeTerms,
    ) -> Result<f64> {
        let factor = if hazard { "hazard" } else { "discount" };
        let mut scale = f64::NEG_INFINITY;
        self.exponents.clear();
        self.up_probs.clear();
        for (node, &weight) in self.current.iter().enumerate() {
            let level = row.value_unchecked(node);
            let terms = terms(node, level);
            // Credit propagates the integrated intensity directly, preserving
            // tiny default probabilities. Discounting consumes the stored
            // factor, so replay must include its binary64 rounding.
            let exponent = if hazard {
                -terms.level * dt
            } else {
                terms.decay_to_next.ln()
            };
            if (!hazard && (!terms.decay_to_next.is_finite() || terms.decay_to_next <= 0.0))
                || !level.is_finite()
                || !exponent.is_finite()
                || !(0.0..=1.0).contains(&terms.up_prob)
                || (hazard && terms.level > 0.0 && exponent == 0.0)
            {
                return Err(fit_error(
                    factor,
                    step,
                    format_args!("node {node} has unrepresentable departing terms"),
                ));
            }
            if row.shift == 0.0 {
                return Ok(exponent);
            }
            if weight.is_finite() {
                scale = scale.max(exponent);
            }
            self.exponents.push(exponent);
            self.up_probs.push(terms.up_prob);
        }

        self.next.clear();
        self.next.resize(row.nodes + 1, f64::NEG_INFINITY);
        for (node, &weight) in self.current.iter().enumerate() {
            if weight == f64::NEG_INFINITY {
                continue;
            }
            let w = (weight - self.log_mass) + (self.exponents[node] - scale);
            if !w.is_finite() {
                return Err(fit_error(
                    factor,
                    step,
                    "state-price weight is not representable in log scale",
                ));
            }
            let up = self.up_probs[node];
            if up < 1.0 {
                let down_weight = w + (-up).ln_1p();
                if !down_weight.is_finite() {
                    return Err(fit_error(
                        factor,
                        step,
                        "down branch weight is not representable in log scale",
                    ));
                }
                self.next[node] = log_add_exp(self.next[node], down_weight);
            }
            if up > 0.0 {
                let up_weight = w + up.ln();
                if !up_weight.is_finite() {
                    return Err(fit_error(
                        factor,
                        step,
                        "up branch weight is not representable in log scale",
                    ));
                }
                self.next[node + 1] = up_weight;
            }
        }
        let log_mass = log_sum_exp(self.next.iter().copied());
        let log_factor = scale + log_mass;
        if !log_factor.is_finite() {
            return Err(fit_error(factor, step, "marginal mass is not finite"));
        }
        std::mem::swap(&mut self.current, &mut self.next);
        self.log_mass = log_mass;
        Ok(log_factor)
    }
}

fn local_hazard(weights: &MarginalWeights, row: FactorRow, dt: f64, step: usize) -> Result<f64> {
    let integrated = |raw| RatesCreditTree::effective_hazard(raw) * dt;
    let max_hazard = integrated(row.anchor);
    if !max_hazard.is_finite() {
        return Err(fit_error(
            "hazard",
            step,
            "node integrated hazard overflowed",
        ));
    }
    if row.nodes == 1 || row.shift == 0.0 || row.anchor == 0.0 {
        return Ok(max_hazard);
    }
    let log_loss = if row.anchor <= row.shift {
        weights.current[row.anchor_node] - weights.log_mass + (-(-max_hazard).exp_m1()).ln()
    } else {
        weights.log_average(row, |raw| (-(-integrated(raw)).exp_m1()).ln())
    };
    let hazard = if log_loss <= -std::f64::consts::LN_2 {
        -(-log_loss.exp()).ln_1p()
    } else {
        -weights.log_average(row, |raw| -integrated(raw))
    };
    if !hazard.is_finite() || hazard < 0.0 {
        return Err(fit_error(
            "hazard",
            step,
            "local integrated hazard is not finite and nonnegative",
        ));
    }
    Ok(hazard)
}

fn solve_hazard_top(
    weights: &MarginalWeights,
    row: FactorRow,
    dt: f64,
    target: f64,
    step: usize,
    max_updates: usize,
    tolerance_bp: f64,
) -> Result<f64> {
    if target == 0.0 {
        return Ok(0.0);
    }
    let average = target / dt;
    if !average.is_finite() || average <= 0.0 {
        return Err(fit_error(
            "hazard",
            step,
            "positive target intensity is not representable",
        ));
    }
    if row.shift == 0.0 || row.nodes == 1 {
        return Ok(average);
    }
    let distance = -row.value_unchecked(0);
    if !distance.is_finite() {
        return Err(fit_error("hazard", step, "node distances are not finite"));
    }
    let with_top = |anchor| FactorRow { anchor, ..row };
    let mut upper = None;
    let log_top_weight = weights.current[row.anchor_node] - weights.log_mass;
    let log_loss_to_top = (-(-target).exp_m1()).ln() - log_top_weight;
    if log_loss_to_top < 0.0 {
        let top_only = -(-log_loss_to_top.exp()).ln_1p() / dt;
        if top_only >= average && top_only < distance {
            let fitted = local_hazard(weights, with_top(top_only), dt, step)?;
            if top_only <= row.shift && hazard_error_bp(fitted, target) <= tolerance_bp {
                return Ok(top_only);
            }
            if fitted > target {
                upper = Some(top_only);
            }
        }
    }
    let upper = if let Some(top) = upper {
        top
    } else {
        let floor_boundary = local_hazard(weights, with_top(distance), dt, step)?;
        if floor_boundary <= target {
            // Above this boundary every node is active, so a uniform shift
            // increases the modeled integrated hazard by exactly shift * dt.
            let top = distance + (target - floor_boundary) / dt;
            if !top.is_finite() {
                return Err(fit_error(
                    "hazard",
                    step,
                    "unfloored top intensity is not finite",
                ));
            }
            return Ok(top);
        }
        // Every node is at most A at the lower bound and at least A at
        // A+d_max. Here the checked floor boundary gives a tighter upper bound.
        distance
    };
    let lower_value = local_hazard(weights, with_top(average), dt, step)?;
    if lower_value >= target {
        if hazard_error_bp(lower_value, target) <= tolerance_bp {
            return Ok(average);
        }
        return Err(fit_error(
            "hazard",
            step,
            "lower bracket exceeds the target",
        ));
    }
    let objective = |top| Ok(local_hazard(weights, with_top(top), dt, step)? - target);
    // Do not impose an absolute intensity tolerance large enough to erase
    // positive near-zero targets. The replay still checks the returned root.
    let tolerance = (average * BRENT_RELATIVE_COORDINATE_TOLERANCE).max(f64::from_bits(1));
    BrentSolver::new(tolerance, max_updates)?
        .solve_in_bracket(objective, average, upper)
        .map_err(|err| fit_error("hazard", step, err))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_hazard_solver_returns_iteration_failure() {
        // Two fair moves give 1/4, 1/2, 1/4 incoming weights. The target
        // is an interior root with two active nodes, not an analytic case.
        let weights = MarginalWeights {
            current: vec![
                -std::f64::consts::LN_2 * 2.0,
                -std::f64::consts::LN_2,
                -std::f64::consts::LN_2 * 2.0,
            ],
            next: Vec::new(),
            exponents: Vec::new(),
            up_probs: Vec::new(),
            log_mass: 0.0,
        };
        let row = FactorRow {
            anchor: 0.0,
            anchor_node: 2,
            shift: 0.2,
            nodes: 3,
        };
        let error = solve_hazard_top(&weights, row, 1.0, 0.15, 2, 1, 1e-6)
            .expect_err("one Brent update cannot fit the interior root");
        assert!(error.to_string().contains("max iterations"), "{error}");
    }
}
