//! Paired finite differences for a one-dimensional initial spot.
//!
//! All scenarios replay the same Philox draw slots. The sampling interval
//! conditions on the represented stencil and excludes discretization, model
//! and finite-bump errors. A sample with no strike crossings can have zero
//! realized gamma even when population curvature is positive.

use super::super::engine::{
    McEngine, McPricingInputs, NoiseHook, PathBuffers, PathLoop, adaptive_chunk_size, fill_shocks,
    run_path_events,
};
use crate::monte_carlo::convenience::{check_pricing_work, validate_estimator_count};
use crate::monte_carlo::estimate::{Estimate, interval_is_resolved, standard_error_matches};
use crate::monte_carlo::rng::philox::PhiloxRng;
use crate::monte_carlo::traits::{
    Discretization, PathState, Payoff, RandomStream, StochasticProcess,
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
    /// Weights of the down, base and up prices in the represented stencil.
    fn node_weights(self, down: f64, base: f64, up: f64) -> [f64; 3] {
        let width = up - down;
        match self {
            Self::CurrencyPerSpot => [-1.0 / width, 0.0, 1.0 / width],
            Self::CurrencyPerSpotSquared => {
                let lower = 2.0 / (width * (base - down));
                let upper = 2.0 / (width * (up - base));
                [lower, -(lower + upper), upper]
            }
        }
    }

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
        /// Standard error the same stencil would have if each spot were priced
        /// on its own independent draws with the same group count: the
        /// stencil weights applied to each spot's own price standard error,
        /// combined as independent. Its ratio to `stderr` is what the shared
        /// draws save.
        pub independent_stderr: f64,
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

finstack_quant_core::checked_wire!(
    FiniteDiffEstimate,
    EstimateWire,
    FiniteDiffEstimate::validate
);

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
            || !(self.independent_stderr.is_finite() && self.independent_stderr >= 0.0)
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

// Running summaries of one chunk: the stencil observation and each spot
// node's leg-averaged price, in down, base, up order.
type ChunkStats = (OnlineStats, [OnlineStats; 3]);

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
    let steps = cfg.time_grid.get_num_steps();
    let nodes = cfg.time_grid.get_times().len();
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
    // permutation and column buffer before `prepare` requests the matrix.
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
        .and_then(|n| n.checked_add(size_of_val(cfg.time_grid.get_times())))
        .and_then(|n| n.checked_add(CHUNKS_PER_BATCH * size_of::<Result<ChunkStats>>()))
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

/// Estimate a spot sensitivity with shared draws at every represented spot:
/// the endpoint secant for [`FiniteDiffUnit::CurrencyPerSpot`] and the
/// nonuniform three-point curvature for [`FiniteDiffUnit::CurrencyPerSpotSquared`].
///
/// # Arguments
///
/// * `inputs` - Frozen model, scheme, grid, payoff, currency, positive
///   discount factor, Philox seed and explicit fixed-budget settings.
/// * `initial_spot` - Positive initial underlying price in payoff units.
/// * `bump_fraction` - Decimal relative bump strictly between zero and one.
/// * `unit` - Sensitivity to estimate, named by its unit.
///
/// # Errors
///
/// Rejects collapsed or non-finite nodes, invalid simulation inputs, unsupported
/// capture or parallel mode, and unresolved path, discount or sampling arithmetic.
pub fn finite_diff_from_inputs<P, D, F>(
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
    let times = cfg.time_grid.get_times();
    let dts = cfg.time_grid.get_dts();
    let nf = process.num_factors();
    let scenarios = unit.scenarios();
    let rng = PhiloxRng::with_stream(inputs.seed, 0);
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
    for spot in [down, initial_spot, up] {
        engine.validate_runtime(process, &[spot], inputs.discount_factor)?;
        let mut opening = PathState::new(0, 0.0);
        process.populate_path_state(&[spot], &mut opening)?;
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
    let (disc, correlation) = engine.prepare(&McPricingInputs {
        rng: &rng,
        process,
        disc: inputs.disc,
        initial_state: &[initial_spot],
        payoff,
        currency: inputs.currency,
        discount_factor: inputs.discount_factor,
    })?;
    disc.validate_grid(process, &cfg.time_grid)?;
    let workspace = disc.work_size(process);
    let num_simulated_paths = check(workspace)?;
    let stencil = Stencil::new(unit, down, initial_spot, up, cfg.antithetic)?;
    let currency = inputs.currency;
    let num_legs = 1 + usize::from(cfg.antithetic);

    let run_chunk = |chunk: usize| -> Result<ChunkStats> {
        let mut shocks = vec![0.0; dts.len() * nf];
        let mut uniforms = if needs_uniform {
            (0..times.len())
                .map(|i| payoff.needs_uniform_at(i).then_some(0.0))
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        let mut z_raw = vec![0.0; if correlation.is_some() { nf } else { 0 }];
        let mut z = vec![0.0; nf];
        let mut work = vec![0.0; workspace];
        let mut payoff = payoff.clone();
        let hook = NoiseHook::Correlation(correlation.as_ref());
        let mut stats = OnlineStats::new();
        let mut nodes = [OnlineStats::new(), OnlineStats::new(), OnlineStats::new()];
        let start = chunk * chunk_size;
        for group in start..(start + chunk_size).min(cfg.num_paths) {
            let mut stream = rng
                .split(group as u64)
                .ok_or_else(|| invalid_input(format!("Philox split failed for group {group}")))?;
            if let Some(Some(u)) = uniforms.first_mut() {
                *u = stream.next_u01()?;
            }
            for (step, z) in shocks.chunks_exact_mut(nf).enumerate() {
                fill_shocks(&mut stream, z, &mut z_raw, step, &hook)
                    .map_err(|e| invalid_input(format!("group {group}, node {}: {e}", step + 1)))?;
                if let Some(Some(u)) = uniforms.get_mut(step + 1) {
                    *u = stream.next_u01()?;
                }
            }
            let mut replay = |spot: f64, reflected: bool| -> Result<Money> {
                let path = PathLoop {
                    time_grid: &cfg.time_grid,
                    process,
                    disc: &disc,
                    initial_state: &[spot],
                    uniform_plan: None,
                    hook: NoiseHook::Replay {
                        shocks: &shocks,
                        uniforms: &uniforms,
                        reflected,
                    },
                    currency,
                };
                let buffers = PathBuffers {
                    state: &mut [spot],
                    z: &mut z,
                    z_raw: &mut [],
                    work: &mut work,
                };
                payoff.reset();
                run_path_events(&mut stream, &path, &mut payoff, buffers, None)?;
                let cash = payoff.value(currency)?;
                if cash.currency() != currency {
                    return Err(invalid_input("payoff currency differs from PV currency"));
                }
                cash.checked_mul_f64(inputs.discount_factor)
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
                    values[index] = replay(spot, leg == 1).map_err(|e| {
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
            for (index, node) in nodes.iter_mut().enumerate() {
                let price = legs[..num_legs]
                    .iter()
                    .map(|values| values[index].amount())
                    .sum::<f64>()
                    / num_legs as f64;
                node.update(price).map_err(|e| {
                    finstack_quant_core::Error::Internal(format!("group {group}: {e}"))
                })?;
            }
        }
        Ok((stats, nodes))
    };
    let mut stats = OnlineStats::new();
    let mut nodes = [OnlineStats::new(), OnlineStats::new(), OnlineStats::new()];
    let mut merge = |(summary, chunk_nodes): ChunkStats| -> Result<()> {
        stats.merge(&summary)?;
        for (node, chunk_node) in nodes.iter_mut().zip(&chunk_nodes) {
            node.merge(chunk_node)?;
        }
        Ok(())
    };
    if cfg.use_parallel {
        for start in (0..chunks).step_by(CHUNKS_PER_BATCH) {
            let end = (start + CHUNKS_PER_BATCH).min(chunks);
            for summary in try_map_ordered(start..end, run_chunk)? {
                merge(summary)?;
            }
        }
    } else {
        for chunk in 0..chunks {
            merge(run_chunk(chunk)?)?;
        }
    }
    let estimate = Estimate::from_stats(&stats)?;
    let weights = unit.node_weights(down, initial_spot, up);
    let mut independent_variance = 0.0;
    for (node, weight) in nodes.iter().zip(weights) {
        if weight != 0.0 {
            let node_stderr = node
                .get_stderr()?
                .ok_or_else(|| invalid_input("missing spot-node standard error"))?;
            independent_variance += (weight * node_stderr).powi(2);
        }
    }
    let result = FiniteDiffEstimate {
        mean: estimate.mean,
        std_dev: estimate
            .std_dev
            .ok_or_else(|| invalid_input("missing group sample deviation"))?,
        stderr: estimate.stderr,
        ci_95: estimate.ci_95,
        independent_stderr: independent_variance.sqrt(),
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

#[cfg(test)]
#[path = "tests/finite_diff.rs"]
mod tests;
