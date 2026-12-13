//! Paired finite differences for a one-dimensional initial spot.
//!
//! All scenarios replay the same Philox draw slots. The sampling interval
//! conditions on the represented stencil and excludes discretization, model
//! and finite-bump errors. A sample with no strike crossings can have zero
//! realized gamma even when population curvature is positive.

use super::super::engine::{McEngine, NoiseHook, adaptive_chunk_size, dispatch, fill_shocks};
use crate::monte_carlo::convenience::{check_pricing_work, validate_estimator_count};
use crate::monte_carlo::estimate::{Estimate, interval_is_resolved, standard_error_matches};
use crate::monte_carlo::rng::philox::PhiloxRng;
use crate::monte_carlo::traits::{
    Discretization, PathState, Payoff, RandomStream, StepInterval, StochasticProcess,
};
use crate::types::invalid_input;
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::special_functions::student_t_inv_cdf;
use finstack_quant_core::math::stats::{
    OnlineStats,
    exact::{rational, rational_to_f64},
};
use finstack_quant_core::money::Money;
use finstack_quant_core::parallel::try_map_ordered;
use num_rational::BigRational;
use num_traits::Zero;
use serde::{Deserialize, Serialize};

/// Denominator of a finite spot sensitivity in the specified PV currency.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FiniteDiffUnit {
    /// Endpoint secant over the represented spot interval.
    CurrencyPerSpot,
    /// Curvature through the three represented spot nodes.
    CurrencyPerSpotSquared,
}

impl FiniteDiffUnit {
    fn scenarios(self) -> usize {
        match self {
            Self::CurrencyPerSpot => 2,
            Self::CurrencyPerSpotSquared => 3,
        }
    }
}

finstack_quant_core::wire_fields! {
    /// Fixed-sample spot sensitivity and its actual replay geometry and work.
    #[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
    #[schemars(deny_unknown_fields)]
    pub struct FiniteDiffEstimate {
        /// Mean of complete leg stencils, averaging paired legs within each group.
        pub mean: f64,
        /// Sample standard deviation of the independent groups, divisor N − 1.
        pub std_dev: f64,
        /// Standard error of the group mean.
        pub stderr: f64,
        /// Two-sided 95% Student-t bounds using N − 1 degrees of freedom.
        pub ci_95: (f64, f64),
        /// Count of independent Philox groups.
        pub num_paths: usize,
        /// Physical paths per spot scenario, including reflected trajectories.
        pub num_simulated_paths: usize,
        /// Physical trajectories across all two or three spot scenarios.
        pub num_valuations: usize,
        /// Requested decimal relative bump.
        pub bump_fraction: f64,
        /// Lower represented spot.
        pub down_spot: f64,
        /// Original unbumped spot.
        pub initial_spot: f64,
        /// Upper represented spot.
        pub up_spot: f64,
        /// Actual distance from the lower node to the original spot.
        pub down_width: f64,
        /// Actual distance from the original spot to the upper node.
        pub up_width: f64,
        /// PV currency of all payoff legs.
        pub currency: Currency,
        /// Sensitivity units, including the spot denominator.
        pub unit: FiniteDiffUnit,
        /// Exact time grid in year fractions, including zero and the horizon.
        pub grid: Vec<f64>,
        /// Root Philox key as an unsigned decimal string on the wire.
        #[schemars(with = "finstack_quant_core::wire::SeedWire")]
        #[serde(with = "finstack_quant_core::wire::seed")]
        pub seed: u64,
        /// Whether every primary path was paired with a reflected path.
        pub antithetic: bool,
        /// Whether deterministic chunks were scheduled in native parallel mode.
        pub use_parallel: bool,
        /// Effective number of independent groups per reduction chunk.
        pub chunk_size: usize,
    }

    #[serde(remote = "FiniteDiffEstimate", deny_unknown_fields)]
    struct EstimateWire;
}

impl Serialize for FiniteDiffEstimate {
    fn serialize<S: serde::Serializer>(
        &self,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        self.validate().map_err(serde::ser::Error::custom)?;
        EstimateWire::serialize(self, serializer)
    }
}

impl<'de> Deserialize<'de> for FiniteDiffEstimate {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        let result = EstimateWire::deserialize(deserializer)?;
        result.validate().map_err(serde::de::Error::custom)?;
        Ok(result)
    }
}

impl FiniteDiffEstimate {
    fn validate(&self) -> Result<()> {
        validate_estimator_count(self.num_paths)?;
        let legs = self.num_paths * (1 + usize::from(self.antithetic));
        if self.num_simulated_paths != legs
            || self.num_valuations != legs * self.unit.scenarios()
            || !(1..=self.num_paths).contains(&self.chunk_size)
        {
            return Err(invalid_input("inconsistent finite-difference work counts"));
        }
        let (down, up) = spot_nodes(self.initial_spot, self.bump_fraction)?;
        if self.down_spot.to_bits() != down.to_bits()
            || self.up_spot.to_bits() != up.to_bits()
            || self.down_width.to_bits() != (self.initial_spot - down).to_bits()
            || self.up_width.to_bits() != (up - self.initial_spot).to_bits()
        {
            return Err(invalid_input("inconsistent represented spot stencil"));
        }
        validate_grid(&self.grid)?;
        let (lo, hi) = self.ci_95;
        if ![self.mean, lo, hi].iter().all(|x| x.is_finite())
            || !standard_error_matches(self.num_paths, self.std_dev, self.stderr)
            || !interval_is_resolved(self.mean, self.stderr, self.ci_95)
        {
            return Err(invalid_input("unresolved finite-difference uncertainty"));
        }
        if self.stderr > 0.0 {
            let half_width = -student_t_inv_cdf(0.025, (self.num_paths - 1) as f64)? * self.stderr;
            // Native and WebAssembly quantile functions can differ in the
            // last places. Apply the cross-host relative tolerance to the
            // half-width before rounding the two endpoints about the mean.
            let narrow = half_width * (1.0 - 1e-9);
            let wide = half_width * (1.0 + 1e-9);
            if !half_width.is_finite()
                || !(self.mean - wide..=self.mean - narrow).contains(&lo)
                || !(self.mean + narrow..=self.mean + wide).contains(&hi)
            {
                return Err(invalid_input("inconsistent finite-difference uncertainty"));
            }
        }
        Ok(())
    }
}

/// Shared fixed-budget inputs for a frozen-coefficient spot sensitivity.
pub struct FiniteDiffInputs<'a, P, D, F> {
    /// Engine supplying count, explicit grid, pairing and execution mode.
    pub engine: &'a McEngine,
    /// Root Philox seed. A group ID identifies one independent substream.
    pub seed: u64,
    /// One-dimensional process whose initial spot alone is varied.
    pub process: &'a P,
    /// Discretization compatible with the process and grid.
    pub disc: &'a D,
    /// Payoff with a fixed event and uniform draw schedule.
    pub payoff: &'a F,
    /// Required currency of all realized payoffs.
    pub currency: Currency,
    /// Positive finite PV multiplier applied once to each complete leg.
    pub discount_factor: f64,
}

fn validate_grid(grid: &[f64]) -> Result<()> {
    if grid.len() < 2
        || grid[0] != 0.0
        || grid.windows(2).any(|w| !w[1].is_finite() || w[1] <= w[0])
    {
        return Err(invalid_input(
            "finite differences require a positive-horizon grid starting at zero",
        ));
    }
    Ok(())
}

fn spot_nodes(initial_spot: f64, bump_fraction: f64) -> Result<(f64, f64)> {
    if !initial_spot.is_finite() || initial_spot <= 0.0 {
        return Err(invalid_input(
            "finite-difference initial_spot must be finite and positive",
        ));
    }
    if !(0.0 < bump_fraction && bump_fraction < 1.0) {
        return Err(invalid_input(
            "finite-difference bump_fraction must be strictly between zero and one",
        ));
    }
    let h = initial_spot * bump_fraction;
    let down = initial_spot - h;
    let up = initial_spot + h;
    if !(0.0 < down && down < initial_spot && initial_spot < up && up.is_finite()) {
        return Err(invalid_input(
            "finite-difference spot stencil collapsed or left the positive finite range",
        ));
    }
    Ok((down, up))
}

// Combine the two endpoint contributions with a common exact denominator.
// Cash is lifted to integer multiples of 10^-28, retaining every stored digit.
// The base term in gamma is implicit in the two signed differences. All
// divisions, including the leg average, round only once at group completion.
struct Stencil {
    down: BigRational,
    up: BigRational,
}

impl Stencil {
    fn new(unit: FiniteDiffUnit, down: f64, base: f64, up: f64, paired: bool) -> Result<Self> {
        let scale = BigRational::from_integer((10_i128.pow(28) * (1 + i128::from(paired))).into());
        let secant = (rational(up - down)? * scale).recip();
        let (down, up) = match unit {
            FiniteDiffUnit::CurrencyPerSpot => (-&secant, secant),
            FiniteDiffUnit::CurrencyPerSpotSquared => {
                let twice = &secant + &secant;
                (
                    &twice / rational(base - down)?,
                    twice / rational(up - base)?,
                )
            }
        };
        Ok(Self { down, up })
    }

    fn observation(&self, legs: &[[Money; 3]]) -> Result<f64> {
        let cash = |money: Money| {
            let d = money.amount_decimal();
            let mantissa = BigRational::from_integer(d.mantissa().into());
            mantissa.numer() * 10_i128.pow(28 - d.scale())
        };
        let mut total = Zero::zero();
        for &[down, base, up] in legs {
            let base = cash(base);
            let down_term = (cash(down) - &base) * self.down.numer() * self.up.denom();
            let up_term = (cash(up) - base) * self.up.numer() * self.down.denom();
            total += down_term + up_term;
        }
        rational_to_f64(&BigRational::new_raw(
            total,
            self.down.denom() * self.up.denom(),
        ))
    }
}

struct ReplayContext<'a, P, D> {
    times: &'a [f64],
    dts: &'a [f64],
    process: &'a P,
    disc: &'a D,
    shocks: &'a [f64],
    uniforms: &'a [Option<f64>],
    currency: Currency,
    discount_factor: f64,
}

struct ReplayScratch<F> {
    payoff: F,
    z_step: Vec<f64>,
    work: Vec<f64>,
    path_state: PathState,
}

fn replay_single_leg<P, D, F>(
    ctx: &ReplayContext<'_, P, D>,
    spot: f64,
    reflected: bool,
    scratch: &mut ReplayScratch<F>,
) -> Result<Money>
where
    P: StochasticProcess,
    D: Discretization<P>,
    F: Payoff,
{
    let nf = ctx.shocks.len() / ctx.dts.len();
    if ctx.process.num_factors() != nf {
        return Err(invalid_input(
            "process changed its innovation count during replay",
        ));
    }
    scratch.payoff.reset();
    scratch.work.fill(0.0);
    let mut state = [spot];
    for (node, &time) in ctx.times.iter().enumerate() {
        scratch.path_state.reset(node, time);
        if node > 0 {
            let step = node - 1;
            let shocks = &ctx.shocks[step * nf..node * nf];
            let z = if reflected {
                for (dst, &src) in scratch.z_step.iter_mut().zip(shocks) {
                    *dst = -src;
                }
                &scratch.z_step[..]
            } else {
                shocks
            };
            ctx.disc
                .step_at_with_state(
                    StepInterval {
                        index: step,
                        t: ctx.times[step],
                        dt: ctx.dts[step],
                    },
                    ctx.process,
                    &mut state,
                    z,
                    &mut scratch.work,
                    &mut scratch.path_state,
                )
                .map_err(|e| invalid_input(format!("node {node}: {e}")))?;
        }
        let uniform = ctx.uniforms.get(node).copied().flatten();
        if scratch.payoff.needs_uniform_at(node) != uniform.is_some() {
            return Err(invalid_input(format!(
                "state-dependent uniform demand at node {node}"
            )));
        }
        dispatch(
            ctx.process,
            &state,
            &mut scratch.path_state,
            &mut scratch.payoff,
            uniform.map(|u| if reflected { 1.0 - u } else { u }),
        )
        .map_err(|e| invalid_input(format!("node {node}: {e}")))?;
    }
    let cash = scratch.payoff.value(ctx.currency)?;
    if cash.currency() != ctx.currency {
        return Err(invalid_input("payoff currency differs from PV currency"));
    }
    cash.checked_mul_f64(ctx.discount_factor)
}

// A chunk owns one path of draws, one payoff workspace and a running summary.
// Bound the number of simultaneous chunks independently of the group count.
const CHUNKS_PER_BATCH: usize = 64;

fn replay_budget(
    cfg: &crate::monte_carlo::engine::McEngineConfig,
    factors: usize,
    uniforms: bool,
    workspace: usize,
    workers: usize,
    scenarios: usize,
) -> Result<usize> {
    let steps = cfg.time_grid.num_steps();
    let nodes = cfg.time_grid.times().len();
    let overflow = || invalid_input("finite-difference replay work or storage overflow");
    let shock_slots = steps.checked_mul(factors).ok_or_else(overflow)?;
    let uniform_bytes = if uniforms {
        nodes
            .checked_mul(size_of::<Option<f64>>())
            .ok_or_else(overflow)?
    } else {
        0
    };
    // A generic process can allocate its correlation matrix when queried.
    // Budget the dense input, Schur workspace, pivoted and unpivoted factors,
    // permutation and column buffer before prepare_run requests the matrix.
    let correlation_bytes = factors
        .checked_mul(4 * size_of::<f64>())
        .and_then(|n| n.checked_add(size_of::<usize>() + size_of::<f64>()))
        .and_then(|n| n.checked_mul(factors))
        .ok_or_else(overflow)?;
    let scratch = shock_slots
        .checked_add(workspace)
        .and_then(|n| n.checked_add(factors)) // raw correlation shocks
        .and_then(|n| n.checked_add(if cfg.antithetic { factors } else { 0 }))
        .and_then(|n| n.checked_mul(size_of::<f64>()))
        .and_then(|n| n.checked_add(uniform_bytes))
        .and_then(|n| n.checked_mul(workers))
        .and_then(|n| n.checked_add(correlation_bytes))
        .and_then(|n| n.checked_add(size_of_val(cfg.time_grid.times())))
        .and_then(|n| n.checked_add(CHUNKS_PER_BATCH * size_of::<Result<OnlineStats>>()))
        .ok_or_else(overflow)?;
    let paths = check_pricing_work(
        cfg.num_paths,
        steps,
        cfg.antithetic,
        factors,
        uniforms,
        scratch,
    )?;
    let valuations = paths.checked_mul(scenarios).ok_or_else(overflow)?;
    valuations.checked_mul(nodes).ok_or_else(overflow)?;
    valuations.checked_mul(shock_slots).ok_or_else(overflow)?;
    Ok(paths)
}

fn paired_estimate<P, D, F>(
    inputs: &FiniteDiffInputs<'_, P, D, F>,
    initial_spot: f64,
    bump_fraction: f64,
    unit: FiniteDiffUnit,
) -> Result<FiniteDiffEstimate>
where
    P: StochasticProcess,
    D: Discretization<P> + Clone,
    F: Payoff,
{
    let (down, up) = spot_nodes(initial_spot, bump_fraction)?;
    let engine = inputs.engine;
    let cfg = engine.config();
    let process = inputs.process;
    let payoff = inputs.payoff;
    let times = cfg.time_grid.times();
    let dts = cfg.time_grid.dts();
    let nf = process.num_factors();
    let scenarios = unit.scenarios();
    let rng = PhiloxRng::new(inputs.seed);
    if cfg.capture.is_some() || (cfg.use_parallel && cfg!(target_arch = "wasm32")) {
        return Err(invalid_input(
            "paired Greeks require disabled capture and native-only parallel execution",
        ));
    }
    if inputs.discount_factor == 0.0 {
        return Err(invalid_input("discount_factor must be finite and positive"));
    }
    if process.dim() != 1 {
        return Err(invalid_input(
            "paired Greeks require a one-dimensional spot process with fixed factors",
        ));
    }
    validate_grid(times)?;
    engine.validate_rng(&rng)?;
    McEngine::validate_scheme_pairing(process, inputs.disc)?;
    engine.validate_payoff_schedule(payoff)?;
    for spot in [down, initial_spot, up] {
        engine.validate_runtime(process, &[spot], inputs.discount_factor, None)?;
        let mut opening = PathState::new(0, 0.0);
        process.populate_path_state(&[spot], &mut opening);
        if opening.spot() != Some(spot) {
            return Err(invalid_input(
                "initial state must map directly to the spot observable",
            ));
        }
    }
    let chunk_size = cfg
        .chunk_size
        .unwrap_or_else(|| adaptive_chunk_size(cfg.num_paths))
        .min(cfg.num_paths);
    let chunks = cfg.num_paths.div_ceil(chunk_size);
    let workers = if cfg.use_parallel {
        chunks.min(CHUNKS_PER_BATCH)
    } else {
        1
    };
    let needs_uniform = (0..times.len()).any(|i| payoff.needs_uniform_at(i));
    let check = |workspace| replay_budget(cfg, nf, needs_uniform, workspace, workers, scenarios);
    check(inputs.disc.work_size(process))?;
    inputs.disc.validate_grid(process, &cfg.time_grid)?;
    let (disc, correlation) = engine.prepare_run(process, inputs.disc)?;
    disc.validate_grid(process, &cfg.time_grid)?;
    let workspace = disc.work_size(process);
    let num_simulated_paths = check(workspace)?;
    let stencil = Stencil::new(unit, down, initial_spot, up, cfg.antithetic)?;
    let currency = inputs.currency;
    let num_legs = 1 + usize::from(cfg.antithetic);

    let run_chunk = |chunk: usize| -> Result<OnlineStats> {
        let mut shocks = vec![0.0; dts.len() * nf];
        let mut uniforms = if needs_uniform {
            (0..times.len())
                .map(|i| payoff.needs_uniform_at(i).then_some(0.0))
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        let mut z_raw = vec![0.0; if correlation.is_some() { nf } else { 0 }];
        let mut scratch = ReplayScratch {
            payoff: payoff.clone(),
            z_step: vec![0.0; if cfg.antithetic { nf } else { 0 }],
            work: vec![0.0; workspace],
            path_state: PathState::new(0, 0.0),
        };
        let hook = NoiseHook::Correlation(correlation.as_ref());
        let mut stats = OnlineStats::new();
        let start = chunk * chunk_size;
        for group in start..(start + chunk_size).min(cfg.num_paths) {
            let mut stream = rng
                .split(group as u64)
                .ok_or_else(|| invalid_input(format!("Philox split failed for group {group}")))?;
            if let Some(Some(u)) = uniforms.first_mut() {
                *u = stream.next_u01();
            }
            for (step, z) in shocks.chunks_exact_mut(nf).enumerate() {
                fill_shocks(&mut stream, z, &mut z_raw, step, &hook)
                    .map_err(|e| invalid_input(format!("group {group}, node {}: {e}", step + 1)))?;
                if let Some(Some(u)) = uniforms.get_mut(step + 1) {
                    *u = stream.next_u01();
                }
            }
            let ctx = ReplayContext {
                times,
                dts,
                process,
                disc: &disc,
                shocks: &shocks,
                uniforms: &uniforms,
                currency,
                discount_factor: inputs.discount_factor,
            };
            let mut legs = [[Money::zero(currency); 3]; 2];
            for (index, (scenario, spot)) in [("down", down), ("base", initial_spot), ("up", up)]
                .into_iter()
                .enumerate()
            {
                if index == 1 && unit == FiniteDiffUnit::CurrencyPerSpot {
                    continue;
                }
                for (leg, values) in legs[..num_legs].iter_mut().enumerate() {
                    values[index] =
                        replay_single_leg(&ctx, spot, leg == 1, &mut scratch).map_err(|e| {
                            invalid_input(format!(
                                "group {group}, scenario {scenario}, leg {leg}: {e}"
                            ))
                        })?;
                }
            }
            stencil
                .observation(&legs[..num_legs])
                .and_then(|value| stats.update(value))
                .map_err(|e| finstack_quant_core::Error::Internal(format!("group {group}: {e}")))?;
        }
        Ok(stats)
    };
    let mut stats = OnlineStats::new();
    if cfg.use_parallel {
        for start in (0..chunks).step_by(CHUNKS_PER_BATCH) {
            let end = (start + CHUNKS_PER_BATCH).min(chunks);
            for summary in try_map_ordered(start..end, run_chunk)? {
                stats.merge(&summary)?;
            }
        }
    } else {
        for chunk in 0..chunks {
            stats.merge(&run_chunk(chunk)?)?;
        }
    }
    let estimate = Estimate::from_stats(&stats)?;
    let result = FiniteDiffEstimate {
        mean: estimate.mean,
        std_dev: estimate
            .std_dev
            .ok_or_else(|| invalid_input("missing group sample deviation"))?,
        stderr: estimate.stderr,
        ci_95: estimate.ci_95,
        num_paths: estimate.num_paths,
        num_simulated_paths,
        num_valuations: num_simulated_paths * scenarios,
        bump_fraction,
        down_spot: down,
        initial_spot,
        up_spot: up,
        down_width: initial_spot - down,
        up_width: up - initial_spot,
        currency,
        unit,
        grid: times.to_vec(),
        seed: inputs.seed,
        antithetic: cfg.antithetic,
        use_parallel: cfg.use_parallel,
        chunk_size,
    };
    result.validate()?;
    Ok(result)
}

/// Estimate the endpoint secant with shared draws at both represented spots.
///
/// # Arguments
///
/// * `inputs` - Frozen model, scheme, grid, payoff, currency, positive
///   discount factor, Philox seed and explicit fixed-budget settings.
/// * `initial_spot` - Positive initial underlying price in payoff units.
/// * `bump_fraction` - Decimal relative bump strictly between zero and one.
///
/// # Errors
///
/// Rejects collapsed or non-finite nodes, invalid simulation inputs, unsupported
/// capture or parallel mode, and unresolved path, discount or sampling arithmetic.
pub fn finite_diff_delta_from_inputs<P, D, F>(
    inputs: &FiniteDiffInputs<'_, P, D, F>,
    initial_spot: f64,
    bump_fraction: f64,
) -> Result<FiniteDiffEstimate>
where
    P: StochasticProcess,
    D: Discretization<P> + Clone,
    F: Payoff,
{
    paired_estimate(
        inputs,
        initial_spot,
        bump_fraction,
        FiniteDiffUnit::CurrencyPerSpot,
    )
}

/// Estimate the nonuniform three-point curvature with shared scenario draws.
///
/// # Arguments
///
/// * `inputs` - Frozen model, scheme, grid, payoff, currency, positive
///   discount factor, Philox seed and explicit fixed-budget settings.
/// * `initial_spot` - Positive initial underlying price in payoff units.
/// * `bump_fraction` - Decimal relative bump strictly between zero and one.
///
/// # Errors
///
/// Rejects invalid nodes, inputs and unresolved arithmetic as in
/// [`finite_diff_delta_from_inputs`].
pub fn finite_diff_gamma_from_inputs<P, D, F>(
    inputs: &FiniteDiffInputs<'_, P, D, F>,
    initial_spot: f64,
    bump_fraction: f64,
) -> Result<FiniteDiffEstimate>
where
    P: StochasticProcess,
    D: Discretization<P> + Clone,
    F: Payoff,
{
    paired_estimate(
        inputs,
        initial_spot,
        bump_fraction,
        FiniteDiffUnit::CurrencyPerSpotSquared,
    )
}

#[cfg(test)]
mod tests {
    use super::super::super::engine::McEngineConfig;
    use super::*;
    use crate::monte_carlo::discretization::exact::ExactGbm;
    use crate::monte_carlo::payoff::vanilla::European;
    use crate::monte_carlo::process::gbm::{GbmParams, GbmProcess};
    use crate::types::OptionType;
    use finstack_quant_core::math::special_functions::{norm_cdf, norm_pdf};
    use finstack_quant_core::math::time_grid::TimeGrid;

    const SPOT: f64 = 100.0;
    const STRIKE: f64 = 100.0;
    const RATE: f64 = 0.05;
    const DIVIDEND_YIELD: f64 = 0.0;
    const VOLATILITY: f64 = 0.2;
    const EXPIRY: f64 = 1.0;

    #[test]
    fn decimal_pv_residual_and_tiny_width_survive_until_final_quotient() {
        let money = |s| Money::from_decimal_str(s, Currency::USD).unwrap();
        let zero = Money::zero(Currency::USD);
        let delta = Stencil::new(FiniteDiffUnit::CurrencyPerSpot, 1.0, 2.0, 3.0, false).unwrap();
        let low = money("1000000000000000000");
        let high = money("1000000000000000000.01");
        assert_eq!(low.amount(), high.amount());
        assert_eq!(delta.observation(&[[low, zero, high]]).unwrap(), 0.005);
        let gamma = Stencil::new(
            FiniteDiffUnit::CurrencyPerSpotSquared,
            1e-163,
            2e-163,
            3e-163,
            false,
        )
        .unwrap();
        let tiny = money("0.0000000000000000000000000001");
        assert!((gamma.observation(&[[zero, zero, tiny]]).unwrap() / 1e298 - 1.0).abs() < 1e-14);
    }

    #[test]
    fn reflected_leg_cancellation_happens_before_binary64_conversion() {
        let zero = Money::zero(Currency::USD);
        let low = Money::from_decimal_str("1000000000000000000", Currency::USD).unwrap();
        let high = Money::from_decimal_str("1000000000000000000.01", Currency::USD).unwrap();
        let paired = Stencil::new(FiniteDiffUnit::CurrencyPerSpot, 1.0, 2.0, 3.0, true).unwrap();
        assert_eq!(
            paired
                .observation(&[[zero, zero, high], [low, zero, zero]])
                .unwrap(),
            0.0025
        );
        let tiny = Stencil::new(
            FiniteDiffUnit::CurrencyPerSpot,
            1e-300,
            2e-300,
            3e-300,
            true,
        )
        .unwrap();
        assert_eq!(
            tiny.observation(&[[zero, zero, low], [low, zero, zero]])
                .unwrap(),
            0.0
        );
    }

    #[test]
    fn state_dependent_uniform_schedule_fails_at_first_group_and_node() {
        #[derive(Clone)]
        struct VariableDraws(bool);
        impl Payoff for VariableDraws {
            fn reset(&mut self) {
                self.0 = false;
            }
            fn needs_uniform_random(&self) -> bool {
                self.0
            }
            fn on_event(&mut self, state: &mut PathState) -> Result<()> {
                self.0 = state.spot().is_some_and(|spot| spot < SPOT);
                Ok(())
            }
            fn value(&self, currency: Currency) -> Result<Money> {
                Ok(Money::zero(currency))
            }
        }
        let inputs = FiniteDiffInputs {
            engine: &test_engine(8),
            seed: 42,
            process: &GbmProcess::new(GbmParams::new(RATE, DIVIDEND_YIELD, VOLATILITY).unwrap()),
            disc: &ExactGbm::new(),
            payoff: &VariableDraws(false),
            currency: Currency::USD,
            discount_factor: 1.0,
        };
        let error = finite_diff_delta_from_inputs(&inputs, SPOT, 0.01)
            .unwrap_err()
            .to_string();
        assert!(error.contains("group 0, scenario down, leg 0"), "{error}");
        assert!(
            error.contains("state-dependent uniform demand at node 1"),
            "{error}"
        );
    }

    #[test]
    fn replay_workspace_is_checked_before_allocation() {
        let engine = test_engine(2);
        for workspace in [64_000_000, usize::MAX] {
            assert!(replay_budget(engine.config(), 1, true, workspace, 1, 3).is_err());
        }
        assert!(replay_budget(engine.config(), usize::MAX, false, 0, 1, 2).is_err());
        assert!(replay_budget(engine.config(), 4_000, false, 0, 1, 2).is_err());
        assert!(replay_budget(engine.config(), 1, true, 1_000_000, 64, 3).is_err());
    }

    fn test_engine(num_paths: usize) -> McEngine {
        let time_grid = TimeGrid::uniform(EXPIRY, 1).expect("valid time grid");
        McEngine::new(
            McEngineConfig::new(num_paths, time_grid)
                .parallel(false)
                .antithetic(false),
        )
    }

    fn bs_call(spot: f64) -> f64 {
        crate::closed_form::bs_price(&crate::types::OptionMarketParams {
            spot,
            strike: STRIKE,
            rate: RATE,
            dividend_yield: DIVIDEND_YIELD,
            volatility: VOLATILITY,
            time_to_expiry: EXPIRY,
            option_type: crate::types::OptionType::Call,
        })
        .expect("valid Black-Scholes inputs")
    }

    fn deterministic_stencil(bump_fraction: f64) -> (f64, f64) {
        let base = SPOT;
        let h = base * bump_fraction;
        let (down, up) = (base - h, base + h);
        let up_value = bs_call(up);
        let base_value = bs_call(base);
        let down_value = bs_call(down);
        (
            (up_value - down_value) / (2.0 * h),
            (up_value - 2.0 * base_value + down_value) / (h * h),
        )
    }

    fn analytic_bs_greeks() -> (f64, f64) {
        let root_t = EXPIRY.sqrt();
        let d1 = ((SPOT / STRIKE).ln()
            + (RATE - DIVIDEND_YIELD + 0.5 * VOLATILITY * VOLATILITY) * EXPIRY)
            / (VOLATILITY * root_t);
        let carry_discount = (-DIVIDEND_YIELD * EXPIRY).exp();
        (
            carry_discount * norm_cdf(d1).expect("valid Gaussian variate"),
            carry_discount * norm_pdf(d1).expect("valid Gaussian variate")
                / (SPOT * VOLATILITY * root_t),
        )
    }

    fn assert_within_reported_error(label: &str, estimate: f64, reference: f64, stderr: f64) {
        assert!(
            stderr.is_finite() && stderr >= 0.0,
            "{label} reported invalid stderr {stderr}"
        );
        let tolerance = 5.0 * stderr + 1e-10 * reference.abs().max(1.0);
        assert!(
            (estimate - reference).abs() <= tolerance,
            "{label} estimate {estimate} differs from reference {reference} by {}, tolerance {tolerance}, stderr {stderr}",
            (estimate - reference).abs()
        );
    }

    fn assert_validation_contains(result: Result<FiniteDiffEstimate>, expected: &str) {
        match result {
            Err(finstack_quant_core::Error::Validation(message)) => assert!(
                message.contains(expected),
                "validation message {message:?} did not contain {expected:?}"
            ),
            other => panic!("expected validation error containing {expected:?}, got {other:?}"),
        }
    }

    #[test]
    fn deterministic_central_stencil_converges_to_analytic_greeks() {
        let (analytic_delta, analytic_gamma) = analytic_bs_greeks();
        let mut previous_delta_error = f64::INFINITY;
        let mut previous_gamma_error = f64::INFINITY;

        for bump_fraction in [0.02, 0.01, 0.005] {
            let (delta, gamma) = deterministic_stencil(bump_fraction);
            let delta_error = (delta - analytic_delta).abs();
            let gamma_error = (gamma - analytic_gamma).abs();
            assert!(
                delta_error < previous_delta_error,
                "delta error did not decrease at bump {bump_fraction}: {delta_error} >= {previous_delta_error}"
            );
            assert!(
                gamma_error < previous_gamma_error,
                "gamma error did not decrease at bump {bump_fraction}: {gamma_error} >= {previous_gamma_error}"
            );
            previous_delta_error = delta_error;
            previous_gamma_error = gamma_error;
        }

        assert!(
            previous_delta_error < 2.5e-5,
            "delta error {previous_delta_error}"
        );
        assert!(
            previous_gamma_error < 7e-7,
            "gamma error {previous_gamma_error}"
        );
    }

    #[test]
    fn monte_carlo_estimators_match_the_black_scholes_stencil() {
        let engine = test_engine(20_000);
        let rng = PhiloxRng::new(42);
        let gbm = GbmProcess::new(
            GbmParams::new(RATE, DIVIDEND_YIELD, VOLATILITY).expect("valid GBM parameters"),
        );
        let disc = ExactGbm::new();
        let call = European::new(OptionType::Call, STRIKE, EXPIRY, 1);
        let discount_factor = (-RATE * EXPIRY).exp();
        let bump_fraction = 0.01;
        let (reference_delta, reference_gamma) = deterministic_stencil(bump_fraction);
        let inputs = FiniteDiffInputs {
            engine: &engine,
            seed: 42,
            process: &gbm,
            disc: &disc,
            payoff: &call,
            currency: Currency::USD,
            discount_factor,
        };

        let FiniteDiffEstimate {
            mean: delta,
            stderr: delta_stderr,
            ..
        } = finite_diff_delta_from_inputs(&inputs, SPOT, bump_fraction).expect("paired delta");
        let FiniteDiffEstimate {
            mean: gamma,
            stderr: gamma_stderr,
            ..
        } = finite_diff_gamma_from_inputs(&inputs, SPOT, bump_fraction).expect("paired gamma");

        assert_within_reported_error("paired delta", delta, reference_delta, delta_stderr);
        assert_within_reported_error("paired gamma", gamma, reference_gamma, gamma_stderr);

        // The paired standard errors must sit below the bound obtained by
        // combining the three valuations' standard errors as if independent.
        let stencil_stderr = |spot: f64| {
            engine
                .price(crate::monte_carlo::engine::McPricingInputs {
                    rng: &rng,
                    process: &gbm,
                    disc: &disc,
                    initial_state: &[spot],
                    payoff: &call,
                    currency: Currency::USD,
                    discount_factor,
                })
                .expect("stencil valuation")
                .estimate
                .stderr
                .expect("independent groups")
        };
        let (down, base, up, h) = (99.0, SPOT, 101.0, 1.0);
        let (se_down, se_base, se_up) = (
            stencil_stderr(down),
            stencil_stderr(base),
            stencil_stderr(up),
        );
        let delta_bound = (se_up * se_up + se_down * se_down).sqrt() / (2.0 * h);
        let gamma_bound =
            (se_up * se_up + 4.0 * se_base * se_base + se_down * se_down).sqrt() / (h * h);
        assert!(
            delta_stderr < delta_bound,
            "paired delta stderr {delta_stderr} should be below independence bound {delta_bound}"
        );
        assert!(
            gamma_stderr < gamma_bound,
            "paired gamma stderr {gamma_stderr} should be below independence bound {gamma_bound}"
        );
        assert!(delta > 0.0);
        assert!(gamma > 0.0);
    }

    #[test]
    fn estimators_reject_invalid_or_collapsed_stencils() {
        let engine = test_engine(8);
        let gbm = GbmProcess::new(
            GbmParams::new(RATE, DIVIDEND_YIELD, VOLATILITY).expect("valid GBM parameters"),
        );
        let disc = ExactGbm::new();
        let call = European::new(OptionType::Call, STRIKE, EXPIRY, 1);
        let discount_factor = (-RATE * EXPIRY).exp();
        let inputs = FiniteDiffInputs {
            engine: &engine,
            seed: 42,
            process: &gbm,
            disc: &disc,
            payoff: &call,
            currency: Currency::USD,
            discount_factor,
        };
        let cases = [
            (0.0, 0.01, "initial_spot"),
            (-1.0, 0.01, "initial_spot"),
            (f64::NAN, 0.01, "initial_spot"),
            (f64::INFINITY, 0.01, "initial_spot"),
            (SPOT, 0.0, "bump_fraction"),
            (SPOT, -0.01, "bump_fraction"),
            (SPOT, f64::NAN, "bump_fraction"),
            (SPOT, f64::INFINITY, "bump_fraction"),
            (f64::MAX, 0.5, "stencil"),
            (1e9, 1e-18, "stencil"),
            (1e-8, 2.0, "bump_fraction"),
        ];

        for (spot, bump_fraction, expected) in cases {
            assert_validation_contains(
                finite_diff_delta_from_inputs(&inputs, spot, bump_fraction),
                expected,
            );
            assert_validation_contains(
                finite_diff_gamma_from_inputs(&inputs, spot, bump_fraction),
                expected,
            );
        }
    }

    #[test]
    fn paired_greeks_preserve_engine_validation() {
        let gbm =
            crate::monte_carlo::process::gbm::GbmParams::new(RATE, DIVIDEND_YIELD, VOLATILITY)
                .map(GbmProcess::new)
                .unwrap();
        let disc = ExactGbm::new();
        for (paths, maturity_step, discount_factor, message) in [
            (0, 1, 1.0, "num_paths"),
            (1, 1, 1.0, "num_paths"),
            (8, 2, 1.0, "event at step 2"),
            (8, 1, -1.0, "discount_factor"),
            (8, 1, 0.0, "discount_factor"),
        ] {
            let engine = test_engine(paths);
            let payoff = European::new(OptionType::Call, STRIKE, 1.0, maturity_step);
            let inputs = FiniteDiffInputs {
                engine: &engine,
                seed: 42,
                process: &gbm,
                disc: &disc,
                payoff: &payoff,
                currency: Currency::USD,
                discount_factor,
            };
            for result in [
                finite_diff_delta_from_inputs(&inputs, SPOT, 0.01),
                finite_diff_gamma_from_inputs(&inputs, SPOT, 0.01),
            ] {
                assert_validation_contains(result, message);
            }
        }
    }

    #[test]
    fn paired_greeks_reject_missing_dedicated_dividend_scheme() {
        use crate::monte_carlo::discretization::euler::EulerMaruyama;
        use crate::monte_carlo::process::gbm_dividends::GbmWithDividends;

        let engine = test_engine(8);
        let process = crate::monte_carlo::process::gbm::GbmParams::new(RATE, 0.0, VOLATILITY)
            .and_then(|params| GbmWithDividends::new(params, vec![]))
            .unwrap();
        let disc = EulerMaruyama::new();
        let payoff = European::new(OptionType::Call, STRIKE, 1.0, 1);
        let inputs = FiniteDiffInputs {
            engine: &engine,
            seed: 42,
            process: &process,
            disc: &disc,
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: 1.0,
        };
        assert_validation_contains(
            finite_diff_delta_from_inputs(&inputs, SPOT, 0.01),
            "dedicated discretization",
        );
    }

    #[test]
    fn paired_greeks_honor_the_same_antithetic_estimator_as_engine_prices() {
        let engine = McEngine::new(
            McEngineConfig::uniform(64, EXPIRY, 1)
                .unwrap()
                .parallel(false)
                .antithetic(true),
        );
        let rng = PhiloxRng::new(42);
        let process =
            crate::monte_carlo::process::gbm::GbmParams::new(RATE, DIVIDEND_YIELD, VOLATILITY)
                .map(GbmProcess::new)
                .unwrap();
        let disc = ExactGbm::new();
        let payoff = European::new(OptionType::Call, STRIKE, 1.0, 1);
        let inputs = FiniteDiffInputs {
            engine: &engine,
            seed: 42,
            process: &process,
            disc: &disc,
            payoff: &payoff,
            currency: Currency::USD,
            discount_factor: (-RATE * EXPIRY).exp(),
        };
        // The paired estimates must equal the finite difference of the
        // engine's own antithetic prices at the stencil points.
        let (down, base, up, h) = (99.0, SPOT, 101.0, 1.0);
        let price = |spot: f64| {
            engine
                .price(crate::monte_carlo::engine::McPricingInputs {
                    rng: &rng,
                    process: &process,
                    disc: &disc,
                    initial_state: &[spot],
                    payoff: &payoff,
                    currency: Currency::USD,
                    discount_factor: inputs.discount_factor,
                })
                .unwrap()
                .estimate
                .mean
                .amount()
        };
        let (v_down, v_base, v_up) = (price(down), price(base), price(up));
        let delta = (v_up - v_down) / (2.0 * h);
        let gamma = (v_up - 2.0 * v_base + v_down) / (h * h);
        let delta_paired = finite_diff_delta_from_inputs(&inputs, SPOT, 0.01)
            .unwrap()
            .mean;
        let gamma_paired = finite_diff_gamma_from_inputs(&inputs, SPOT, 0.01)
            .unwrap()
            .mean;
        assert!((delta - delta_paired).abs() < 1e-12);
        assert!((gamma - gamma_paired).abs() < 1e-12);
    }

    #[test]
    fn crn_replay_matches_independent_engine_across_plain_antithetic_and_barrier() {
        use crate::monte_carlo::engine::{PathInputs, PathScratch};
        use crate::monte_carlo::payoff::barrier::{
            BarrierBridge, BarrierMonitoring, BarrierOptionParams, BarrierOptionPayoff,
        };
        use finstack_quant_core::types::BarrierType;

        let grid = TimeGrid::uniform(EXPIRY, 12).expect("12-step grid");
        let process = GbmProcess::new(
            GbmParams::new(RATE, DIVIDEND_YIELD, VOLATILITY).expect("valid GBM parameters"),
        );
        let disc = ExactGbm::new();
        let discount_factor = (-RATE * EXPIRY).exp();
        let bump_fraction = 0.01;
        let (down, base, up, h) = (99.0, SPOT, 101.0, 1.0);
        let rng = PhiloxRng::new(0xC0DE_51DE);

        let barrier_payoff = BarrierOptionPayoff::new(BarrierOptionParams {
            strike: STRIKE,
            barrier: 85.0,
            barrier_type: BarrierType::DownAndOut,
            option_type: OptionType::Call,
            rebate: Some(Money::new(2.0, Currency::USD).unwrap()),
            notional: 1.0,
            maturity_step: 12,
            bridge: BarrierBridge::Gbm { sigma: VOLATILITY },
            time_grid: &grid,
            monitoring: BarrierMonitoring::Continuous { start_step: 0 },
        });
        assert!(barrier_payoff.needs_uniform_random());
        let european_payoff = European::new(OptionType::Call, STRIKE, EXPIRY, 12);

        for antithetic in [false, true] {
            let engine = McEngine::new(
                McEngineConfig::new(64, grid.clone())
                    .parallel(false)
                    .antithetic(antithetic),
            );
            let (prepared_disc, correlation) = engine
                .prepare_run(&process, &disc)
                .expect("prepare discretization");

            // Check both European (no uniforms) and Continuous Barrier (uniforms + 1 - u antithetic).
            // European check
            let mut ref_delta_eu = OnlineStats::new();
            let mut ref_gamma_eu = OnlineStats::new();
            let base_inputs = PathInputs {
                process: &process,
                disc: &prepared_disc,
                initial_state: &[base],
                correlation: correlation.as_ref(),
                currency: Currency::USD,
                discount_factor,
            };
            let mut scratch = PathScratch::new(base_inputs, &european_payoff, antithetic);
            for path_id in 0..64 {
                let split = rng.split(path_id as u64).expect("split");
                let mut eval = |s0: f64| {
                    let mut r = split.clone();
                    let inp = PathInputs {
                        initial_state: &[s0],
                        ..base_inputs
                    };
                    engine
                        .simulate_discounted(&mut r, inp, &mut scratch, path_id, None)
                        .expect("ref eval")
                };
                let vu = eval(up);
                let vb = eval(base);
                let vd = eval(down);
                ref_delta_eu.update((vu - vd) / (2.0 * h)).unwrap();
                ref_gamma_eu.update((vu - 2.0 * vb + vd) / (h * h)).unwrap();
            }
            let fd_eu = FiniteDiffInputs {
                engine: &engine,
                seed: 0xC0DE_51DE,
                process: &process,
                disc: &disc,
                payoff: &european_payoff,
                currency: Currency::USD,
                discount_factor,
            };
            let delta =
                finite_diff_delta_from_inputs(&fd_eu, SPOT, bump_fraction).expect("eu delta");
            let gamma =
                finite_diff_gamma_from_inputs(&fd_eu, SPOT, bump_fraction).expect("eu gamma");
            // The independent engine takes binary64 views of leg cash before
            // discounting. The stencil retains the exact stored decimal PVs.
            for (estimate, reference) in [(delta, ref_delta_eu), (gamma, ref_gamma_eu)] {
                assert!((estimate.mean - reference.get_mean().unwrap().unwrap()).abs() < 1e-13);
                assert!((estimate.stderr - reference.get_stderr().unwrap().unwrap()).abs() < 1e-13);
                assert_eq!(estimate.grid, grid.times());
            }

            // Continuous Barrier check (exercises uniform recording & antithetic 1 - u replay)
            let mut ref_delta_bar = OnlineStats::new();
            let mut ref_gamma_bar = OnlineStats::new();
            let mut scratch_bar = PathScratch::new(base_inputs, &barrier_payoff, antithetic);
            for path_id in 0..64 {
                let split = rng.split(path_id as u64).expect("split");
                let mut eval = |s0: f64| {
                    let mut r = split.clone();
                    let inp = PathInputs {
                        initial_state: &[s0],
                        ..base_inputs
                    };
                    engine
                        .simulate_discounted(&mut r, inp, &mut scratch_bar, path_id, None)
                        .expect("ref barrier eval")
                };
                let vu = eval(up);
                let vb = eval(base);
                let vd = eval(down);
                ref_delta_bar.update((vu - vd) / (2.0 * h)).unwrap();
                ref_gamma_bar
                    .update((vu - 2.0 * vb + vd) / (h * h))
                    .unwrap();
            }
            let fd_bar = FiniteDiffInputs {
                engine: &engine,
                seed: 0xC0DE_51DE,
                process: &process,
                disc: &disc,
                payoff: &barrier_payoff,
                currency: Currency::USD,
                discount_factor,
            };
            let delta =
                finite_diff_delta_from_inputs(&fd_bar, SPOT, bump_fraction).expect("bar delta");
            let gamma =
                finite_diff_gamma_from_inputs(&fd_bar, SPOT, bump_fraction).expect("bar gamma");
            // The independent engine takes binary64 views of leg cash before
            // discounting. The stencil retains the exact stored decimal PVs.
            for (estimate, reference) in [(delta, ref_delta_bar), (gamma, ref_gamma_bar)] {
                assert!((estimate.mean - reference.get_mean().unwrap().unwrap()).abs() < 1e-13);
                assert!((estimate.stderr - reference.get_stderr().unwrap().unwrap()).abs() < 1e-13);
                assert_eq!(estimate.grid, grid.times());
            }
        }
    }
}
