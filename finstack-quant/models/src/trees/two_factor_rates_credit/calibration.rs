//! Calibration of the two-factor lattice: Ho-Lee theta fitting, hazard floors,
//! correlation feasibility and variance-retention diagnostics.

use super::tree::{FactorRow, NodeTerms, node_terms_table};
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::{Error, Result};

use super::*;

// The marginal regression tolerance is 1e-8 cash per 100 cash of exposure.
const DISCOUNT_FIT_BP: f64 = 1e-6;
const SURVIVAL_FIT_BP: f64 = 1e-6;
const BRENT_MAX_UPDATES: usize = 100;
const BRENT_RELATIVE_COORDINATE_TOLERANCE: f64 = 1e-12;

impl RatesCreditTree {
    /// Scan one calibrated factor's lattice for conditional-variance loss.
    ///
    /// Visits exactly the `(step, node)` pairs the backward induction visits
    /// (`step in 0..steps`, matching [`Self::scan_correlation_feasibility`] and
    /// `price_with_node_coupons`), evaluating the same per-node marginal
    /// probability pricing uses. Without mean reversion (`scale == 0`) every
    /// `p` is exactly ½ and retention is uniformly `1.0`, so the scan is
    /// skipped.
    pub(super) fn variance_retention(
        &self,
        levels: &[FactorRow],
        reference: f64,
        scale: f64,
    ) -> VarianceRetention {
        let mut out = VarianceRetention::default();
        if scale == 0.0 {
            return out;
        }
        for (step, row) in levels.iter().enumerate().take(self.config.steps) {
            for x in row.values() {
                let p = Self::up_prob_from_scale(x, reference, scale);
                let retention = 4.0 * p * (1.0 - p);
                out.total_nodes += 1;
                if p <= 0.0 || p >= 1.0 {
                    out.clamped_nodes += 1;
                }
                if retention < out.min_retention {
                    out.min_retention = retention;
                    out.worst_step = step;
                }
            }
        }
        out
    }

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
            let tolerance = (8.0 * f64::EPSILON * expected).max(dt * 1e-10);
            if !pair[1].is_finite() || pair[1] <= pair[0] || (pair[1] - expected).abs() > tolerance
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
        if !self.config.correlation.is_finite() || !(-1.0..=1.0).contains(&self.config.correlation)
        {
            return Err(Error::Validation(format!(
                "rates-credit correlation must be finite and in [-1, 1], got {}",
                self.config.correlation
            )));
        }

        for (name, kappa) in [
            ("rate_mean_reversion", self.config.rate_mean_reversion),
            ("hazard_mean_reversion", self.config.hazard_mean_reversion),
        ] {
            if kappa > KAPPA_MAX {
                return Err(Error::Validation(format!(
                    "{name} = {kappa:.4} exceeds the binomial-lattice limit \
                     (KAPPA_MAX = {KAPPA_MAX}). At this speed the conditional variance of \
                     the factor collapses to a fraction of its intended value, which \
                     degrades option-value accuracy for callable bonds and term loans. \
                     Use HullWhiteTree for mean reversion above this threshold."
                )));
            }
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
        candidate.rate_ref = -log_discounts[1] / dt;
        candidate.hazard_ref = targets.integrated_hazards[0] / dt;
        candidate.rate_prob_scale =
            Self::prob_scale(self.config.rate_mean_reversion, self.config.rate_vol, dt);
        candidate.hazard_prob_scale = Self::prob_scale(
            self.config.hazard_mean_reversion,
            self.config.hazard_vol,
            dt,
        );
        candidate.calibrated_rates = candidate.fit_rates(&log_discounts, dt)?;
        candidate.calibrated_hazards = candidate.fit_hazards(&targets.integrated_hazards, dt)?;
        let (fit, saturation) =
            candidate.replay_marginals(&log_discounts, &targets.integrated_hazards, dt)?;
        candidate.fit = Some(Box::new(fit));
        candidate.hazard_floor_saturation = saturation;

        candidate.validate_correlation_feasibility()?;

        candidate.rate_terms = node_terms_table(&candidate.calibrated_rates, |step, rate| {
            candidate.rate_node_terms(step, rate, dt)
        });
        candidate.hazard_terms = node_terms_table(&candidate.calibrated_hazards, |step, hazard| {
            candidate.hazard_node_terms(step, hazard, dt)
        });

        *self = candidate;
        Ok(())
    }

    /// Verify the configured correlation is attainable at every node pair.
    ///
    /// Two Bernoulli marginals admit a correlation only inside their Fréchet
    /// bounds. With both mean reversions zero every marginal is exactly ½ and
    /// the whole range `[-1, 1]` is attainable, so the scan is skipped. Mean
    /// reversion skews the corner nodes' marginals away from ½ and shrinks the
    /// attainable interval sharply: with both speeds at [`KAPPA_MAX`] over a
    /// five-year lattice the feasible `|ρ|` measures about `0.12`
    /// (σ_r = 0.012, σ_λ = 0.05, 40 steps). The exact bound depends on the
    /// volatilities and step count as well — the skew scales like
    /// `κ·(x − x_ref)·√Δt / (2σ)` — so callers should read it from
    /// [`Self::max_feasible_correlation`] rather than assume a fixed number.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] naming the offending step and node pair,
    /// their marginal probabilities, and the largest `|ρ|` feasible across the
    /// whole lattice.
    pub(super) fn validate_correlation_feasibility(&self) -> Result<()> {
        let rho = self.config.correlation;
        if rho == 0.0 {
            return Ok(());
        }
        // Without mean reversion every marginal is ½ and any |ρ| ≤ 1 is
        // attainable, so there is nothing to scan.
        if self.config.rate_mean_reversion == 0.0 && self.config.hazard_mean_reversion == 0.0 {
            return Ok(());
        }

        let (lattice_lo, lattice_hi, worst) = self.scan_correlation_feasibility(Some(rho));
        let Some((step, i, j, p_r, p_h, node_lo, node_hi)) = worst else {
            return Ok(());
        };
        let max_feasible_abs = lattice_lo.abs().min(lattice_hi.abs()).max(0.0);
        Err(Error::Validation(format!(
            "rate_credit_correlation = {rho:.4} is not attainable on this lattice. \
             At step {step}, rate node {i} / hazard node {j}, the marginal \
             up-probabilities are p_r = {p_r:.4} and p_h = {p_h:.4}, whose Fréchet \
             bounds admit only ρ ∈ [{node_lo:.4}, {node_hi:.4}]. Across the whole \
             lattice the attainable interval is [{lattice_lo:.4}, {lattice_hi:.4}], \
             so the largest usable |ρ| is {max_feasible_abs:.4}. Mean reversion is \
             what narrows this: it skews the corner nodes' marginals away from ½. \
             Reduce |ρ|, or reduce the mean-reversion speeds \
             (rate κ = {kappa_r}, hazard κ = {kappa_h}).",
            kappa_r = self.config.rate_mean_reversion,
            kappa_h = self.config.hazard_mean_reversion,
        )))
    }

    /// Non-degenerate minimum and maximum marginal up-probabilities in a row.
    ///
    /// Degenerate marginals carry no correlation and therefore impose no
    /// Fréchet constraint. The returned indices preserve a useful diagnostic
    /// node when an extrema pair rejects the requested correlation.
    pub(super) fn marginal_probability_extrema(
        row: FactorRow,
        reference: f64,
        scale: f64,
    ) -> Option<((usize, f64), (usize, f64))> {
        let mut minimum: Option<(usize, f64)> = None;
        let mut maximum: Option<(usize, f64)> = None;
        for (index, level) in row.values().enumerate() {
            let probability = Self::up_prob_from_scale(level, reference, scale);
            if probability <= 0.0 || probability >= 1.0 {
                continue;
            }
            if minimum.is_none_or(|(_, current)| probability < current) {
                minimum = Some((index, probability));
            }
            if maximum.is_none_or(|(_, current)| probability > current) {
                maximum = Some((index, probability));
            }
        }
        minimum.zip(maximum)
    }

    /// Lattice-wide Fréchet-admissible correlation interval.
    ///
    /// For Bernoulli marginals, the upper correlation bound decreases with
    /// the absolute distance between their logits, so a cross-extrema pair is
    /// binding. The lower bound is least negative at either the joint minima
    /// or the joint maxima. Checking all four combinations of the two
    /// marginal extrema is therefore exactly equivalent to the Cartesian
    /// node-pair scan, while reducing a `steps`-row scan from cubic to
    /// quadratic work.
    ///
    /// Returns the intersection over those binding pairs together with one
    /// pair (if any) at which `probe` falls outside the admissible interval.
    #[allow(clippy::type_complexity)]
    pub(super) fn scan_correlation_feasibility(
        &self,
        probe: Option<f64>,
    ) -> (f64, f64, Option<(usize, usize, usize, f64, f64, f64, f64)>) {
        let mut lattice_lo = -1.0_f64;
        let mut lattice_hi = 1.0_f64;
        let mut worst = None;

        for step in 0..self.config.steps {
            let Some((rate_min, rate_max)) = Self::marginal_probability_extrema(
                self.calibrated_rates[step],
                self.rate_ref,
                self.rate_prob_scale,
            ) else {
                continue;
            };
            let Some((hazard_min, hazard_max)) = Self::marginal_probability_extrema(
                self.calibrated_hazards[step],
                self.hazard_ref,
                self.hazard_prob_scale,
            ) else {
                continue;
            };

            for (i, p_r) in [rate_min, rate_max] {
                for (j, p_h) in [hazard_min, hazard_max] {
                    let Some((node_lo, node_hi)) = Self::node_correlation_range(p_r, p_h) else {
                        continue;
                    };
                    lattice_lo = lattice_lo.max(node_lo);
                    lattice_hi = lattice_hi.min(node_hi);
                    if probe.is_some_and(|rho| rho < node_lo || rho > node_hi) {
                        worst.get_or_insert((step, i, j, p_r, p_h, node_lo, node_hi));
                    }
                }
            }
        }
        (lattice_lo, lattice_hi, worst)
    }

    /// Fréchet-admissible correlation interval for two Bernoulli marginals.
    ///
    /// With `±1` coding the joint law is pinned by the single joint-up
    /// probability `a = P(up, up)`, which must satisfy
    /// `max(0, p_r + p_h − 1) ≤ a ≤ min(p_r, p_h)`, and the realized
    /// correlation is `ρ = (a − p_r·p_h) / √(var_r·var_h)`. Mapping the bounds
    /// on `a` through that relation gives the attainable `ρ` interval.
    ///
    /// Returns `None` when either marginal is degenerate (`p = 0` or `1`):
    /// that factor does not move at the node, so no correlation is
    /// expressible and the joint is the independent product.
    #[inline]
    pub(super) fn node_correlation_range(p_r: f64, p_h: f64) -> Option<(f64, f64)> {
        let var_r = p_r * (1.0 - p_r);
        let var_h = p_h * (1.0 - p_h);
        let denom = (var_r * var_h).sqrt();
        if denom.is_nan() || denom <= 0.0 {
            return None;
        }
        let a_lo = (p_r + p_h - 1.0).max(0.0);
        let a_hi = p_r.min(p_h);
        Some(((a_lo - p_r * p_h) / denom, (a_hi - p_r * p_h) / denom))
    }

    /// Precomputed probability slope `-kappa * sqrt(dt) / (2 * sigma)`.
    #[inline]
    pub(super) fn prob_scale(kappa: f64, sigma: f64, dt: f64) -> f64 {
        if kappa <= 0.0 || dt <= 0.0 {
            0.0
        } else {
            -kappa * dt.sqrt() / (2.0 * sigma.max(1e-12))
        }
    }

    /// Evaluate moment-matched up-probability using a precomputed [`Self::prob_scale`].
    #[inline]
    pub(super) fn up_prob_from_scale(x: f64, x_ref: f64, scale: f64) -> f64 {
        if scale == 0.0 {
            0.5
        } else {
            (0.5 + (x - x_ref) * scale).clamp(0.0, 1.0)
        }
    }

    fn fit_rates(&self, targets: &[f64], dt: f64) -> Result<Vec<FactorRow>> {
        let shift = node_shift(self.config.rate_vol, dt, "discount")?;
        let mut rows = Vec::with_capacity(targets.len());
        let mut weights = MarginalWeights::new(targets.len(), shift);
        let mut log_discount = NeumaierAccumulator::default();
        for (step, &target) in targets.iter().skip(1).enumerate() {
            let zero_anchor = FactorRow {
                anchor: 0.0,
                anchor_node: 0,
                shift,
                nodes: step + 1,
            };
            let log_base = weights.log_average(zero_anchor, |rate| -rate * dt);
            let row = FactorRow {
                anchor: (log_base + (log_discount.get_total()? - target)) / dt,
                ..zero_anchor
            };
            log_discount.add(weights.advance(row, dt, step, false, |rate| {
                self.rate_node_terms(step, rate, dt)
            })?)?;
            rows.push(row);
        }
        append_terminal(&mut rows, false)?;
        Ok(rows)
    }

    fn fit_hazards(&self, targets: &[f64], dt: f64) -> Result<Vec<FactorRow>> {
        let shift = node_shift(self.config.hazard_vol, dt, "hazard")?;
        let mut rows = Vec::with_capacity(targets.len() + 1);
        let mut weights = MarginalWeights::new(targets.len() + 1, shift);
        for (step, &target) in targets.iter().enumerate() {
            let mut row = FactorRow {
                anchor: 0.0,
                anchor_node: step,
                shift,
                nodes: step + 1,
            };
            row.anchor = solve_hazard_top(&weights, row, dt, target, step, BRENT_MAX_UPDATES)?;
            weights.advance(row, dt, step, true, |hazard| {
                self.hazard_node_terms(step, hazard, dt)
            })?;
            rows.push(row);
        }
        append_terminal(&mut rows, true)?;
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
                discount_weights.advance(rate_row, dt, step, false, |rate| {
                    self.rate_node_terms(step, rate, dt)
                })?;
            discount_log.add(local_discount_log)?;
            let target_local_log = discounts[step + 1] - discounts[step];
            check_residual(
                "local discount",
                step,
                relative_bp(local_discount_log - target_local_log),
                DISCOUNT_FIT_BP,
                &mut largest_local_discount,
            )?;
            check_residual(
                "cumulative discount",
                step + 1,
                relative_bp(discount_log.get_total()? - discounts[step + 1]),
                DISCOUNT_FIT_BP,
                &mut largest_discount,
            )?;

            let hazard_row = self.calibrated_hazards[step];
            let fitted_hazard = local_hazard(&survival_weights, hazard_row, dt, step)?;
            check_residual(
                "local hazard",
                step,
                hazard_error_bp(fitted_hazard, target_hazard),
                SURVIVAL_FIT_BP,
                &mut largest_local_hazard,
            )?;
            saturation.zero_loss_steps += usize::from(target_hazard == 0.0);
            let (at_floor, below_floor) = survival_weights.floor_mass(hazard_row);
            if at_floor > saturation.max_mass_at_floor {
                saturation.max_mass_at_floor = at_floor;
                saturation.worst_step = step;
            }
            saturation.max_mass_below_floor = saturation.max_mass_below_floor.max(below_floor);
            survival_weights.advance(hazard_row, dt, step, true, |hazard| {
                self.hazard_node_terms(step, hazard, dt)
            })?;
            // Accumulate differences rather than subtracting two rounded tail logs.
            survival_log_error.add(target_hazard - fitted_hazard)?;
            check_residual(
                "cumulative survival",
                step + 1,
                relative_bp(survival_log_error.get_total()?),
                SURVIVAL_FIT_BP,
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

fn node_shift(sigma: f64, dt: f64, factor: &str) -> Result<f64> {
    let shift = 2.0 * (sigma * dt.sqrt());
    if !shift.is_finite() || (sigma > 0.0 && shift == 0.0) {
        return Err(fit_error(factor, 0, "node spacing is not representable"));
    }
    Ok(shift)
}

fn append_terminal(rows: &mut Vec<FactorRow>, hazard: bool) -> Result<()> {
    let step = rows.len();
    let last = rows[step - 1];
    let terminal = FactorRow {
        anchor: last.anchor + if hazard { 0.5 } else { -0.5 } * last.shift,
        anchor_node: if hazard { step } else { 0 },
        nodes: step + 1,
        ..last
    };
    if !terminal.value_unchecked(0).is_finite() || !terminal.value_unchecked(step).is_finite() {
        return Err(fit_error(
            if hazard { "hazard" } else { "discount" },
            step,
            "terminal levels are not finite",
        ));
    }
    rows.push(terminal);
    Ok(())
}

fn log_add(a: f64, b: f64) -> f64 {
    if a == f64::NEG_INFINITY {
        b
    } else if b == f64::NEG_INFINITY {
        a
    } else {
        let hi = a.max(b);
        hi + (a.min(b) - hi).exp().ln_1p()
    }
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
        self.current
            .iter()
            .enumerate()
            .filter(|&(_, &log_weight)| log_weight.is_finite())
            .map(|(node, &log_weight)| {
                (log_weight - self.log_mass) + log_factor(row.value_unchecked(node))
            })
            .fold(f64::NEG_INFINITY, log_add)
    }

    fn floor_mass(&self, row: FactorRow) -> (f64, f64) {
        let mut log_at = f64::NEG_INFINITY;
        let mut log_below = f64::NEG_INFINITY;
        for (node, &weight) in self.current.iter().enumerate() {
            let hazard = row.value_unchecked(node);
            if hazard <= 0.0 {
                log_at = log_add(log_at, weight);
                if hazard < 0.0 {
                    log_below = log_add(log_below, weight);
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
        terms: impl Fn(f64) -> NodeTerms,
    ) -> Result<f64> {
        let factor = if hazard { "hazard" } else { "discount" };
        let mut scale = f64::NEG_INFINITY;
        self.exponents.clear();
        self.up_probs.clear();
        for (node, &weight) in self.current.iter().enumerate() {
            let level = row.value_unchecked(node);
            let terms = terms(level);
            let exponent = if hazard {
                -terms.level * dt
            } else {
                terms.decay_to_next.ln()
            };
            if !level.is_finite()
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
                self.next[node] = log_add(self.next[node], down_weight);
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
        let log_mass = self.next.iter().copied().fold(f64::NEG_INFINITY, log_add);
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
            if top_only <= row.shift && hazard_error_bp(fitted, target) <= SURVIVAL_FIT_BP {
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
        if hazard_error_bp(lower_value, target) <= SURVIVAL_FIT_BP {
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
        let error = solve_hazard_top(&weights, row, 1.0, 0.15, 2, 1)
            .expect_err("one Brent update cannot fit the interior root");
        assert!(error.to_string().contains("max iterations"), "{error}");
    }
}
