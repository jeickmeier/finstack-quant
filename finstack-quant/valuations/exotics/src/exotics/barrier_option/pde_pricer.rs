//! Barrier option PDE pricer using 1D finite differences.
//!
//! Continuous barriers impose contractual rebate boundary values. Discrete
//! barriers use a wide domain and apply hit events only on observation dates.
//! Knock-ins use vanilla minus the zero-rebate knock-out, plus a discounted
//! no-hit rebate when one is contractual.
//!
//! # Time stepping (W-01)
//!
//! The solve uses **damped Crank-Nicolson startup** — a few fully-implicit steps before
//! switching to Crank-Nicolson. Plain CN oscillates in price and (worse) in
//! delta/gamma near the barrier because the payoff kink and the
//! knock-out/Dirichlet discontinuity excite high-frequency modes that CN does
//! not damp. The implicit start-up steps damp those modes; CN then provides
//! second-order accuracy for the remainder. See Rannacher (1984).
//!
//! # Knock-in parity grid consistency (W-08)
//!
//! Continuous knock-in valuation extends the knock-out grid across the barrier,
//! retaining its nodes around spot. Discrete knock-in and knock-out valuation
//! use the same wide spatial domain. Independent closed-form and observation-
//! date checks establish the numerical accuracy of each calculation.

use crate::exotics::barrier_option::types::{BarrierOption, BarrierPdeConfig};
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext, expect_inst,
};
use finstack_quant_valuations_core::results::ValuationResult;

use finstack_quant_core::types::PayoutTiming;
use finstack_quant_models::pde::{
    BlackScholesPde, BoundaryCondition, Grid1D, PdeProblem1D, Solver1D, ThetaStepper,
};

/// Black-Scholes PDE with barrier enforcement via boundary conditions.
///
/// Continuous barriers truncate the spatial domain and impose the contractual
/// rebate at its barrier boundary. Discrete barriers use a wide domain and
/// apply the hit condition only on observation dates.
#[derive(Clone, Copy)]
struct BarrierPde<'a> {
    vanilla: &'a BlackScholesPde,
    rate: f64,
    /// True if the barrier is at the upper boundary.
    barrier_is_upper: bool,
    maturity: f64,
    /// Knock-out rebate per unit with its payment timing; `None` without one.
    rebate: Option<(f64, PayoutTiming)>,
    /// Expiry-to-payment discount factor (`DF(as_of, payment_date) / DF(as_of, expiry)`),
    /// scaling terminal intrinsic and deferred (`AtExpiry`) rebates.
    pay_ratio: f64,
    terminal_cash: Option<f64>,
    continuous: bool,
    next_observation: Option<f64>,
}

impl BarrierPde<'_> {
    fn rebate_at(&self, time: f64) -> f64 {
        match self.rebate {
            None => 0.0,
            Some((rebate, PayoutTiming::AtHit)) => rebate,
            Some((rebate, PayoutTiming::AtExpiry)) => {
                rebate * self.pay_ratio * (-self.rate * (self.maturity - time)).exp()
            }
        }
    }

    fn barrier_boundary(&self, time: f64) -> Option<f64> {
        if self.continuous {
            return Some(self.rebate_at(time));
        }
        self.next_observation
            .map(|next| self.rebate_at(next) * (-self.rate * (next - time)).exp())
    }
}

impl PdeProblem1D for BarrierPde<'_> {
    fn diffusion(&self, x: f64, t: f64) -> f64 {
        self.vanilla.diffusion(x, t)
    }
    fn convection(&self, x: f64, t: f64) -> f64 {
        self.vanilla.convection(x, t)
    }
    fn reaction(&self, x: f64, t: f64) -> f64 {
        self.vanilla.reaction(x, t)
    }
    fn terminal_condition(&self, x: f64) -> f64 {
        self.terminal_cash
            .map(|c| c * self.pay_ratio)
            .unwrap_or_else(|| self.vanilla.terminal_condition(x) * self.pay_ratio)
    }

    fn lower_boundary(&self, time: f64) -> BoundaryCondition {
        if !self.barrier_is_upper
            && let Some(value) = self.barrier_boundary(time)
        {
            return BoundaryCondition::Dirichlet(value);
        }
        if let Some(cash) = self.terminal_cash {
            BoundaryCondition::Dirichlet(
                cash * self.pay_ratio * (-self.rate * (self.maturity - time)).exp(),
            )
        } else {
            scale_boundary(self.vanilla.lower_boundary(time), self.pay_ratio)
        }
    }

    fn upper_boundary(&self, time: f64) -> BoundaryCondition {
        if self.barrier_is_upper
            && let Some(value) = self.barrier_boundary(time)
        {
            return BoundaryCondition::Dirichlet(value);
        }
        if let Some(cash) = self.terminal_cash {
            BoundaryCondition::Dirichlet(
                cash * self.pay_ratio * (-self.rate * (self.maturity - time)).exp(),
            )
        } else {
            scale_boundary(self.vanilla.upper_boundary(time), self.pay_ratio)
        }
    }

    fn is_time_homogeneous(&self) -> bool {
        false
    }
}

fn scale_boundary(bc: BoundaryCondition, scale: f64) -> BoundaryCondition {
    match bc {
        BoundaryCondition::Dirichlet(v) => BoundaryCondition::Dirichlet(v * scale),
        BoundaryCondition::Neumann(v) => BoundaryCondition::Neumann(v * scale),
        BoundaryCondition::Linear
        | BoundaryCondition::LinearInExp
        | BoundaryCondition::Degenerate => bc,
    }
}

/// Number of fully-implicit start-up steps before switching to
/// Crank-Nicolson. Two implicit steps are the Rannacher (1984) standard and
/// are sufficient to damp the high-frequency modes excited by the payoff kink
/// and the knock-out boundary discontinuity.
const DAMPING_IMPLICIT_STEPS: usize = 2;

/// Minimum number of time steps between consecutive barrier observations:
/// the damped Crank-Nicolson implicit steps that damp the re-introduced barrier jump
/// plus Crank-Nicolson steps after them.
const MIN_STEPS_PER_OBSERVATION_INTERVAL: usize = 16;

/// Grid nodes per diffusion length `sigma * sqrt(dt)` of the shortest
/// observation interval at the barrier of the discrete-monitoring grid.
const DISCRETE_BARRIER_NODES_PER_DIFFUSION_LENGTH: f64 = 4.0;

/// Barrier option pricer using a 1D PDE (damped Crank-Nicolson startup + Crank-Nicolson)
/// with explicit caller-supplied mesh, truncation, and work controls.
///
/// European exercise only. Continuous barriers impose rebate boundary values;
/// discrete barriers enforce observation-date events. Knock-in value is the
/// vanilla minus zero-rebate knock-out value plus the discounted no-hit rebate.
#[derive(Default)]
pub struct BarrierOptionPdePricer {
    /// Optional pricer-level PDE controls. When `None`, the instrument's
    /// `BarrierOption::pde_config` must supply explicit controls.
    config: Option<BarrierPdeConfig>,
}

struct KnockOutPdeInputs {
    spot: f64,
    strike: f64,
    barrier: f64,
    rate: f64,
    dividend: f64,
    sigma: f64,
    maturity: f64,
    is_call: bool,
    barrier_is_upper: bool,
    /// Knock-out rebate per unit with its payment timing; `None` without one.
    rebate: Option<(f64, PayoutTiming)>,
    /// Expiry-to-payment discount ratio (`DF(as_of, due) / DF(as_of, expiry)`).
    pay_ratio: f64,
    terminal_cash: Option<f64>,
    observation_times: Option<Vec<f64>>,
}

struct VanillaPdeInputs {
    spot: f64,
    strike: f64,
    rate: f64,
    dividend: f64,
    sigma: f64,
    maturity: f64,
    is_call: bool,
    pay_ratio: f64,
}

fn check_pde_work(
    nodes: usize,
    steps: usize,
    max_grid_work: usize,
) -> std::result::Result<(), PricingError> {
    let work = nodes.checked_mul(steps).ok_or_else(|| {
        PricingError::invalid_input_with_context(
            "barrier PDE grid work count overflows usize",
            PricingErrorContext::default(),
        )
    })?;
    if work > max_grid_work {
        return Err(PricingError::invalid_input_with_context(
            format!(
                "barrier PDE grid work ({nodes} nodes × {steps} steps = {work}) exceeds max_grid_work ({max_grid_work})"
            ),
            PricingErrorContext::default(),
        ));
    }
    Ok(())
}

impl BarrierOptionPdePricer {
    /// Create a new barrier option PDE pricer with explicit caller-supplied mesh,
    /// truncation, and work-limit controls.
    ///
    /// # Arguments
    ///
    /// * `config` - Validated spatial node count, time steps, log-spot truncation
    ///   bounds, sinh concentration, and maximum grid-work budget.
    ///
    /// # Errors
    ///
    /// Returns a validation error if any field of `config` is out of domain.
    pub fn new(config: BarrierPdeConfig) -> finstack_quant_core::Result<Self> {
        config.validate()?;
        Ok(Self {
            config: Some(config),
        })
    }

    /// Raw full-precision present value via the 1D PDE with barrier enforcement.
    fn price_raw_internal(
        &self,
        inst: &BarrierOption,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<f64, PricingError> {
        let wrap =
            |error| PricingError::from_core(error, PricingErrorContext::from_instrument(inst));
        if let Some(value) =
            super::pricer::settled_barrier_value(inst, market, as_of).map_err(wrap)?
        {
            return Ok(value.amount());
        }
        let cfg = inst.pde_config.or(self.config).ok_or_else(|| {
            wrap(finstack_quant_core::Error::Validation(format!(
                "BarrierOption '{}' PDE pricer requires explicit pde_config (mesh, truncation, and work controls)",
                inst.id
            )))
        })?;
        cfg.validate().map_err(wrap)?;
        if matches!(
            inst.monitoring,
            finstack_quant_valuations_core::instruments::Monitoring::Continuous
        ) && inst.monitoring_start_date.is_some_and(|d| d > as_of)
        {
            return Err(wrap(finstack_quant_core::Error::Validation(
                "deferred barrier monitoring requires Monte Carlo".into(),
            )));
        }
        let bs_inputs = super::pricer::collect_barrier_inputs(inst, market, as_of)?;
        if let Some(value) =
            super::pricer::vanilla_value(inst, market, as_of, &bs_inputs).map_err(wrap)?
        {
            return Ok(value.amount());
        }

        let spot = bs_inputs.spot;
        let q = bs_inputs.q;
        let sigma = bs_inputs.sigma;
        let t = bs_inputs.t;

        let r = bs_inputs.r_eff().map_err(wrap)?;
        let disc_curve = market
            .get_discount(inst.discount_curve_id.as_str())
            .map_err(wrap)?;
        super::pricer::verify_constant_or_elected_flat_carry(
            disc_curve.as_ref(),
            as_of,
            inst.expiry,
            inst.day_count,
            r,
            inst.flat_carry_policy,
            inst.id.as_str(),
        )
        .map_err(wrap)?;
        let pay_ratio =
            super::pricer::expiry_to_payment_df(inst, market, as_of, bs_inputs.df).map_err(wrap)?;

        let barrier_level = inst.barrier;
        let is_call = matches!(
            inst.option_type,
            finstack_quant_models::types::OptionType::Call
        );
        let is_knock_out = inst.barrier_type.is_knock_out();
        let barrier_is_upper = inst.barrier_type.is_up();

        let observation_times = match &inst.monitoring {
            finstack_quant_valuations_core::instruments::Monitoring::Continuous => None,
            finstack_quant_valuations_core::instruments::Monitoring::Discrete {
                observation_dates,
            } => Some(
                observation_dates
                    .iter()
                    .copied()
                    .filter(|date| *date >= as_of)
                    .map(|date| {
                        inst.day_count
                            .year_fraction(as_of, date, Default::default())
                    })
                    .collect::<finstack_quant_core::Result<Vec<_>>>()
                    .map_err(|error| {
                        PricingError::from_core(error, PricingErrorContext::from_instrument(inst))
                    })?,
            ),
        };
        let observed_now = observation_times
            .as_ref()
            .is_none_or(|times| times.first() == Some(&0.0));
        if observed_now
            && if barrier_is_upper {
                spot >= barrier_level
            } else {
                spot <= barrier_level
            }
        {
            if is_knock_out && inst.rebate_timing == Some(PayoutTiming::AtHit) {
                let rebate = inst.rebate.map_or(0.0, |m| m.amount()) * inst.position.sign();
                return Ok(rebate);
            }
            let mut observed = inst.clone();
            observed.observed_barrier_breached = Some(true);
            return self.price_raw_internal(&observed, market, as_of);
        }
        let mut ko_inputs = KnockOutPdeInputs {
            spot,
            strike: inst.strike,
            barrier: barrier_level,
            rate: r,
            dividend: q,
            sigma,
            maturity: t,
            is_call,
            barrier_is_upper,
            rebate: if is_knock_out {
                inst.rebate
                    .zip(inst.rebate_timing)
                    .map(|(money, timing)| (money.amount() / inst.quantity, timing))
            } else {
                None
            },
            pay_ratio,
            terminal_cash: None,
            observation_times,
        };

        // Build the barrier-truncated knock-out grid. The barrier sits exactly
        // on the truncated edge node.
        let ko_grid = if ko_inputs.observation_times.is_some() {
            Self::build_discrete_grid(
                &cfg,
                &ko_inputs,
                ko_inputs.observation_times.as_deref().unwrap_or_default(),
            )
            .map_err(|error| {
                PricingError::model_failure_with_context(
                    error.to_string(),
                    PricingErrorContext::from_instrument(inst),
                )
            })?
        } else {
            Self::build_barrier_grid(&cfg, &ko_inputs)?
        };

        // Compute knock-out price (knock-in will use parity).
        let ko_price = Self::price_knock_out(&cfg, &ko_grid, &ko_inputs)?;

        let unit_price = if is_knock_out {
            ko_price
        } else {
            // Knock-in = Vanilla - Knock-out. The vanilla solve genuinely needs
            // the domain on the far side of the barrier, so it cannot reuse the
            // barrier-truncated grid directly. Instead the vanilla grid EXTENDS
            // the knock-out grid: every node of the knock-out grid is also a
            // node of the vanilla grid (W-08). Both solves use the same PDE
            // operator and the same damped Crank-Nicolson stepper, so on the shared nodes
            // — which contain the spot — the KI = Vanilla - KO difference
            // cancels discretization error to leading order rather than
            // carrying the sum of two independent grid errors.
            let vanilla_inputs = VanillaPdeInputs {
                spot,
                strike: inst.strike,
                rate: r,
                dividend: q,
                sigma,
                maturity: t,
                is_call,
                pay_ratio,
            };
            let vanilla_price = if let Some(observations) = &ko_inputs.observation_times {
                let pde = finstack_quant_models::pde::BlackScholesPde::new(
                    sigma,
                    r,
                    q,
                    inst.strike,
                    is_call,
                )
                .map_err(|err| PricingError::from_core(err, PricingErrorContext::default()))?;
                Self::price_discrete(&cfg, &ko_grid, &ko_inputs, &pde, observations, None)?
                    * pay_ratio
            } else {
                let vanilla_grid = Self::build_vanilla_grid_extending(&cfg, &ko_grid, &ko_inputs)?;
                Self::price_vanilla(&cfg, &vanilla_grid, vanilla_inputs)?
            };
            let parity = vanilla_price - ko_price;
            let tolerance = 1e-6 * vanilla_price.abs().max(1.0);
            if parity < -tolerance {
                return Err(PricingError::model_failure_with_context(
                    format!("Barrier knock-in PDE parity is negative ({parity}); refine the grid"),
                    PricingErrorContext::from_instrument(inst),
                ));
            }
            // A knock-in rebate is paid only when monitoring finishes without
            // a hit. Price the discounted survival indicator on the same grid.
            ko_inputs.terminal_cash = Some(inst.rebate.map_or(0.0, |m| m.amount() / inst.quantity));
            let survival_rebate = if inst.rebate.is_some() {
                Self::price_knock_out(&cfg, &ko_grid, &ko_inputs)?
            } else {
                0.0
            };
            parity.max(0.0) + survival_rebate
        };

        Ok(unit_price * inst.quantity * inst.position.sign())
    }

    /// Price a barrier option via the 1D PDE with barrier enforcement.
    fn price_internal(
        &self,
        inst: &BarrierOption,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<Money, PricingError> {
        let raw = self.price_raw_internal(inst, market, as_of)?;
        Money::from_model_value(raw, inst.currency).map_err(|error| {
            finstack_quant_valuations_core::pricer::PricingError::from_core(
                error,
                finstack_quant_valuations_core::pricer::PricingErrorContext::from_instrument(inst),
            )
        })
    }

    /// Build the wide, barrier-concentrated grid for discrete monitoring with
    /// the log-barrier on a grid node.
    ///
    /// Each observation leaves a jump in the value function at the barrier.
    /// A barrier between two nodes moves that jump by up to one grid spacing,
    /// a first-order error that shifts the effective barrier and alternates
    /// in sign as the grid changes. The domain is symmetric about the
    /// log-barrier with an odd node count, and the middle node is set to the
    /// log-barrier; [`Self::price_discrete`] gives that node the mean of its
    /// one-sided limits.
    ///
    /// Between observations the jump diffuses over `sigma * sqrt(dt)` in log
    /// space, so the spacing at the barrier must resolve the shortest
    /// observation interval: the node count is raised until that spacing is
    /// at most [`DISCRETE_BARRIER_NODES_PER_DIFFUSION_LENGTH`] nodes per
    /// `sigma * sqrt(dt)` of that interval.
    fn build_discrete_grid(
        cfg: &BarrierPdeConfig,
        inputs: &KnockOutPdeInputs,
        observations: &[f64],
    ) -> finstack_quant_core::Result<Grid1D> {
        let spread = (cfg.truncation_std_devs * inputs.sigma * inputs.maturity.sqrt())
            .max(cfg.min_truncation_half_width);
        let center = inputs.barrier.ln();
        let half_width = [inputs.spot.ln(), inputs.strike.ln()]
            .iter()
            .map(|x| (x - center).abs())
            .fold(0.0, f64::max)
            + spread;
        let shortest_interval = observation_anchors(observations, inputs.maturity)
            .windows(2)
            .map(|pair| pair[1] - pair[0])
            .fold(inputs.maturity, f64::min);
        // Spacing at the centre of a sinh grid is d * a_range / (n - 1) with
        // d = intensity * width and a_range = 2 * asinh(half_width / d).
        let d = cfg.grid_concentration * 2.0 * half_width;
        let center_spacing_times_intervals = d * 2.0 * (half_width / d).asinh();
        let target_spacing =
            inputs.sigma * shortest_interval.sqrt() / DISCRETE_BARRIER_NODES_PER_DIFFUSION_LENGTH;
        let required = ((center_spacing_times_intervals / target_spacing).ceil() as usize)
            .checked_add(1)
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation("unrepresentable barrier PDE axis".into())
            })?;
        let nodes = cfg.space_points.max(required) | 1;
        let mut points = Grid1D::sinh_concentrated(
            center - half_width,
            center + half_width,
            nodes,
            center,
            cfg.grid_concentration,
        )?
        .points()
        .to_vec();
        points[nodes / 2] = center;
        Grid1D::from_points(points)
    }

    /// Build the barrier-truncated, strike-concentrated spatial grid.
    ///
    /// The grid is built once and shared by the knock-out and vanilla solves
    /// so that the knock-in parity difference is consistent (W-08).
    fn build_barrier_grid(
        cfg: &BarrierPdeConfig,
        inputs: &KnockOutPdeInputs,
    ) -> std::result::Result<Grid1D, PricingError> {
        let ln_barrier = inputs.barrier.ln();
        let ln_spot = inputs.spot.ln();
        let spread = (cfg.truncation_std_devs * inputs.sigma * inputs.maturity.sqrt())
            .max(cfg.min_truncation_half_width);

        // Set grid bounds so the barrier is at one edge
        let (x_min, x_max) = if inputs.barrier_is_upper {
            // Barrier at upper end; lower end extends below spot
            let lower = (ln_spot - spread).min(ln_barrier - spread);
            (lower, ln_barrier)
        } else {
            // Barrier at lower end; upper end extends above spot
            let upper = (ln_spot + spread).max(ln_barrier + spread);
            (ln_barrier, upper)
        };

        // Concentrate grid near the strike
        let center = inputs.strike.ln();
        Grid1D::sinh_concentrated(
            x_min,
            x_max,
            cfg.space_points,
            center,
            cfg.grid_concentration,
        )
        .map_err(|e| {
            PricingError::model_failure_with_context(e.to_string(), PricingErrorContext::default())
        })
    }

    /// Build the vanilla-option grid by extending the knock-out grid across the
    /// barrier (W-08).
    fn build_vanilla_grid_extending(
        cfg: &BarrierPdeConfig,
        ko_grid: &Grid1D,
        inputs: &KnockOutPdeInputs,
    ) -> std::result::Result<Grid1D, PricingError> {
        let ln_barrier = inputs.barrier.ln();
        let ln_spot = inputs.spot.ln();
        let ln_strike = inputs.strike.ln();
        let spread = (cfg.truncation_std_devs * inputs.sigma * inputs.maturity.sqrt())
            .max(cfg.min_truncation_half_width);
        let barrier_is_upper = inputs.barrier_is_upper;
        let ko_points = ko_grid.points();

        // How far the vanilla domain must reach on the far side of the barrier.
        let extra_count = cfg.space_points.max(3);
        let mut points: Vec<f64> = Vec::with_capacity(ko_points.len() + extra_count);

        if barrier_is_upper {
            // Knock-out grid is [.., ln_barrier]. Vanilla needs nodes ABOVE the
            // barrier up to x_max_wide.
            let x_max_wide = ln_spot.max(ln_strike).max(ln_barrier) + spread;
            points.extend_from_slice(ko_points);
            // Uniform extension above the barrier; step matches the KO grid's
            // last interval for a smooth join.
            let last = ko_points.len() - 1;
            let h = (ko_points[last] - ko_points[last - 1]).max(1e-6);
            let n_extra = (((x_max_wide - ln_barrier) / h).ceil() as usize).max(2);
            for k in 1..=n_extra {
                points.push(ln_barrier + h * k as f64);
            }
        } else {
            // Knock-out grid is [ln_barrier, ..]. Vanilla needs nodes BELOW the
            // barrier down to x_min_wide.
            let x_min_wide = ln_spot.min(ln_strike).min(ln_barrier) - spread;
            let h = (ko_points[1] - ko_points[0]).max(1e-6);
            let n_extra = (((ln_barrier - x_min_wide) / h).ceil() as usize).max(2);
            // Prepend nodes below the barrier in increasing order.
            for k in (1..=n_extra).rev() {
                points.push(ln_barrier - h * k as f64);
            }
            points.extend_from_slice(ko_points);
        }

        Grid1D::from_points(points).map_err(|e| {
            PricingError::model_failure_with_context(e.to_string(), PricingErrorContext::default())
        })
    }

    /// Price a knock-out barrier option via PDE on the supplied grid.
    fn price_knock_out(
        cfg: &BarrierPdeConfig,
        grid: &Grid1D,
        inputs: &KnockOutPdeInputs,
    ) -> std::result::Result<f64, PricingError> {
        let ln_spot = inputs.spot.ln();

        let vanilla = BlackScholesPde::new(
            inputs.sigma,
            inputs.rate,
            inputs.dividend,
            inputs.strike,
            inputs.is_call,
        )
        .map_err(|err| PricingError::from_core(err, PricingErrorContext::default()))?;
        let pde = BarrierPde {
            vanilla: &vanilla,
            rate: inputs.rate,
            barrier_is_upper: inputs.barrier_is_upper,
            maturity: inputs.maturity,
            rebate: inputs.rebate,
            pay_ratio: inputs.pay_ratio,
            terminal_cash: inputs.terminal_cash,
            continuous: inputs.observation_times.is_none(),
            next_observation: None,
        };
        if let Some(observations) = &inputs.observation_times {
            return Self::price_discrete(cfg, grid, inputs, &vanilla, observations, Some(pde));
        }

        check_pde_work(grid.n(), cfg.time_steps, cfg.max_grid_work)?;

        // damped Crank-Nicolson startup: a few fully-implicit steps damp the price and
        // delta/gamma oscillations that plain Crank-Nicolson produces at the
        // payoff kink and the knock-out Dirichlet discontinuity (W-01).
        let solver = Solver1D::builder()
            .grid(grid.clone())
            .damped_crank_nicolson(DAMPING_IMPLICIT_STEPS, cfg.time_steps)
            .build()
            .map_err(|e| {
                PricingError::model_failure_with_context(
                    e.to_string(),
                    PricingErrorContext::default(),
                )
            })?;

        let solution = solver.solve(&pde, inputs.maturity).map_err(|e| {
            PricingError::model_failure_with_context(e.to_string(), PricingErrorContext::default())
        })?;
        solution
            .interpolate(ln_spot)
            .map_err(|err| PricingError::from_core(err, PricingErrorContext::default()))
    }

    fn price_discrete(
        cfg: &BarrierPdeConfig,
        grid: &Grid1D,
        inputs: &KnockOutPdeInputs,
        vanilla: &BlackScholesPde,
        observations: &[f64],
        barrier: Option<BarrierPde<'_>>,
    ) -> std::result::Result<f64, PricingError> {
        let invalid = |msg: &str| {
            PricingError::model_failure_with_context(msg, PricingErrorContext::default())
        };
        if cfg.time_steps == 0
            || observations.windows(2).any(|t| t[1] <= t[0])
            || observations
                .iter()
                .any(|t| !(0.0..=inputs.maturity).contains(t))
        {
            return Err(invalid("invalid discrete PDE monitoring grid"));
        }
        let max_step = inputs.maturity / cfg.time_steps as f64;
        let anchors = observation_anchors(observations, inputs.maturity);
        let mut levels = Vec::new();
        for interval in anchors.windows(2) {
            let length = interval[1] - interval[0];
            let steps =
                ((length / max_step).ceil() as usize).max(MIN_STEPS_PER_OBSERVATION_INTERVAL);
            if levels.len().saturating_add(steps)
                >= finstack_quant_core::math::MAX_WORKSPACE_BYTES / size_of::<f64>()
            {
                return Err(invalid("discrete PDE time grid exceeds workspace"));
            }
            levels
                .try_reserve(steps + 1)
                .map_err(|_| invalid("PDE time allocation failed"))?;
            levels.extend((0..steps).map(|step| interval[0] + length * step as f64 / steps as f64));
        }
        levels.extend(anchors.last().copied());
        check_pde_work(grid.n(), levels.len().saturating_sub(1), cfg.max_grid_work)?;
        let timeline = finstack_quant_core::math::time_grid::TimeGrid::from_times(levels)
            .map_err(|err| PricingError::from_core(err, PricingErrorContext::default()))?;
        let levels: Vec<_> = timeline.get_times().iter().rev().copied().collect();
        // `build_discrete_grid` puts the log-barrier on the middle node; the
        // interior vector starts one node later.
        let barrier_node = grid.n() / 2 - 1;
        let points = &grid.points()[1..grid.n() - 1];
        let cash = barrier.and_then(|edge| edge.terminal_cash);
        let pay_ratio = barrier.map_or(1.0, |edge| edge.pay_ratio);
        let mut values: Vec<f64> = points
            .iter()
            .map(|&x| {
                cash.map(|c| c * pay_ratio)
                    .unwrap_or_else(|| vanilla.terminal_condition(x) * pay_ratio)
            })
            .collect();
        let apply_observation = |time: f64, values: &mut [f64]| {
            if !observations.contains(&time) {
                return false;
            }
            if let Some(edge) = barrier {
                let rebate = edge.rebate_at(time);
                values[barrier_node] = 0.5 * (values[barrier_node] + rebate);
                let beyond = if inputs.barrier_is_upper {
                    &mut values[barrier_node + 1..]
                } else {
                    &mut values[..barrier_node]
                };
                beyond.fill(rebate);
            }
            true
        };
        apply_observation(inputs.maturity, &mut values);
        let stepper = ThetaStepper::damped_crank_nicolson(DAMPING_IMPLICIT_STEPS, levels.len() - 1);
        let mut since_observation = 0;
        for times in levels.windows(2) {
            // The receiving edge is sampled before projection. Both endpoints
            // of this interval see the same next observation, including an
            // event at the departing knot and excluding one at the receiver.
            let interval = barrier.map(|edge| BarrierPde {
                next_observation: observations
                    .get(observations.partition_point(|&t| t < times[0]))
                    .copied(),
                ..edge
            });
            let pde: &dyn PdeProblem1D = match &interval {
                Some(edge) => edge,
                None => vanilla,
            };
            stepper
                .step(
                    pde,
                    grid,
                    &mut values,
                    times[0],
                    times[1],
                    since_observation,
                )
                .map_err(|error| {
                    PricingError::model_failure_with_context(
                        error.to_string(),
                        PricingErrorContext::default(),
                    )
                })?;
            since_observation += 1;
            if apply_observation(times[1], &mut values) {
                since_observation = 0;
            }
        }
        // Spot lies strictly inside the wide grid, so interpolate the interior
        // solution directly without reconstructing remote boundary values.
        let interior = Grid1D::from_points(points.to_vec()).map_err(|error| {
            PricingError::model_failure_with_context(
                error.to_string(),
                PricingErrorContext::default(),
            )
        })?;
        interior
            .interpolate(&values, inputs.spot.ln())
            .map_err(|err| PricingError::from_core(err, PricingErrorContext::default()))
    }

    /// Price a vanilla option via PDE (for knock-in parity) on the supplied grid.
    ///
    /// Uses the same grid and damped Crank-Nicolson stepper as [`Self::price_knock_out`] so
    /// that `KI = Vanilla - KO` is a consistent finite-difference difference.
    fn price_vanilla(
        cfg: &BarrierPdeConfig,
        grid: &Grid1D,
        inputs: VanillaPdeInputs,
    ) -> std::result::Result<f64, PricingError> {
        check_pde_work(grid.n(), cfg.time_steps, cfg.max_grid_work)?;
        let pde = BlackScholesPde::new(
            inputs.sigma,
            inputs.rate,
            inputs.dividend,
            inputs.strike,
            inputs.is_call,
        )
        .map_err(|err| PricingError::from_core(err, PricingErrorContext::default()))?;

        // Same grid + same damped Crank-Nicolson stepper as the knock-out solve (W-08).
        let solver = Solver1D::builder()
            .grid(grid.clone())
            .damped_crank_nicolson(DAMPING_IMPLICIT_STEPS, cfg.time_steps)
            .build()
            .map_err(|e| {
                PricingError::model_failure_with_context(
                    e.to_string(),
                    PricingErrorContext::default(),
                )
            })?;

        let solution = solver.solve(&pde, inputs.maturity).map_err(|e| {
            PricingError::model_failure_with_context(e.to_string(), PricingErrorContext::default())
        })?;
        let unit = solution
            .interpolate(inputs.spot.ln())
            .map_err(|err| PricingError::from_core(err, PricingErrorContext::default()))?;
        Ok(unit * inputs.pay_ratio)
    }
}

/// Valuation time, observation times and maturity in increasing order
/// without duplicates: the fixed time levels of the discrete-monitoring solve.
fn observation_anchors(observations: &[f64], maturity: f64) -> Vec<f64> {
    let mut anchors: Vec<f64> = observations.to_vec();
    anchors.extend([0.0, maturity]);
    anchors.sort_by(f64::total_cmp);
    anchors.dedup();
    anchors
}

impl Pricer for BarrierOptionPdePricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::BarrierOption, ModelKey::PdeCrankNicolson1D)
    }

    #[tracing::instrument(
        name = "barrier_option.pde1d.price_dyn",
        level = "debug",
        skip(self, instrument, market),
        fields(
            inst_id = %instrument.id(),
            as_of = %as_of,
        ),
        err,
    )]
    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let barrier_opt = expect_inst::<BarrierOption>(instrument, InstrumentType::BarrierOption)?;

        let pv = self.price_internal(barrier_opt, market, as_of)?;

        Ok(ValuationResult::stamped(barrier_opt.id(), as_of, pv))
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let barrier_opt = expect_inst::<BarrierOption>(instrument, InstrumentType::BarrierOption)?;
        let raw = self.price_raw_internal(barrier_opt, market, as_of)?;
        Ok((raw, barrier_opt.currency))
    }
}

#[cfg(test)]
#[path = "tests/pde_pricer.rs"]
mod tests;
