# Monte Carlo source layout

Navigation aid for people working *inside* this crate. It maps directories and
files to responsibilities and records which items are public.

Crate purpose, usage examples, conventions, determinism guarantees, runtime
validation, and verification commands are in [`../../README.md`](../../README.md).
Per-item detail is in the rustdoc (`cargo doc -p finstack-quant-models --open`).

## Directories

| Path | Role | Public modules |
|------|------|----------------|
| `discretization/` | Time-stepping and exact transitions | all except `qe_common` (`pub(crate)`); no flat re-exports |
| `engine/` | Generic simulation loop, config, path capture, fractional-noise path loop | files are private `mod`s; `McEngine`, `McPricingInputs`, `McEngineConfig`, `MAX_NUM_PATHS`, `MAX_CAPTURED_PATHS`, `FractionalPath`, `simulate_path_fractional` are re-exported from `engine/mod.rs` |
| `greeks/` | Likelihood-ratio and paired spot estimators | `lrm`, `finite_diff` (explicit grids and `FiniteDiffEstimate`), `gbm_european` (one exact step) |
| `payoff/` | Contract definitions evaluated on `PathState`; `barrier` also owns the Brownian-bridge crossing test and `GOBET_MIRI_BETA` | `vanilla`, `asian`, `barrier`, `lookback`, `autocallable`, `cliquet`, `range_accrual` |
| `pricer/` | Higher-level workflows over `McEngine` | `european`, `path_dependent`, `lsmc`, `heston`, `basis`, `lsq`, `polynomial` |
| `process/` | SDE definitions | all model modules (including Dupire `local_vol`); no flat re-exports |
| `rng/` | Random and quasi-random generation | `philox`, `fbm`, `volterra` and core Sobol points via `pricer::path_dependent::SobolProfile`; `poisson` lives in `finstack_quant_core::math::random`; Brownian-bridge construction is in `pricer/path_dependent/sobol_bridge.rs` |

## Top-level files

| File | Role |
|------|------|
| `mod.rs` | Module declarations and Monte Carlo usage documentation |
| `traits.rs` | `RandomStream`, `StochasticProcess`, `ProcessMetadata`, `Discretization`, `Payoff`, `PathState`, `StateKey`, `state_keys`, `ProportionalDiffusion` |
| `control_variate.rs` | `apply_control_variate` — antithetic pairing lives in the engine loop, not here |
| `estimate.rs` | `Estimate` with raw f64 mean, standard error, interval, counts and standard deviation |
| `results.rs` | `MoneyEstimate`, `Sampling`, `MonteCarloResult`, `RunMetadata` — currency-tagged outputs and sampling diagnostics |
| `paths.rs` | `ProcessParams` metadata supplied by each model |
| `registry.rs` | Crate-internal (`pub(crate)`): embedded runtime defaults from `../data/defaults/pricer_defaults.v1.json` |
| `seed.rs` | `derive_seed` — FNV-1a seed derivation from instrument id + scenario name |
| `simulate.rs` | `simulate_paths`: one entry point returning a compact `PathSummary` for any built-in process (Markov, LMM or rough-volatility) and scheme named by a serializable `PathSimulationSpec` (`ProcessSpec`, `SchemeSpec`, `TimeGridSpec`) |
| `crate::capture::DistributionSummary` | Retained-path and full estimator-group quantiles with currency and count |
| `mc_process_params_serialization.rs` | `#[cfg(test)]` only |

## Where behavior lives inside `engine/`

| File | Contents |
|------|----------|
| `mod.rs` | Engine-module docs plus the `pub use` list that forms the crate's `engine` surface |
| `config.rs` | `McEngineConfig`, `MAX_NUM_PATHS`, `MAX_CAPTURED_PATHS` |
| `crate::capture` | Shared selection, storage checks, physical identities, events, cashflows and columnar projections |
| `pricing.rs` | `McEngine`, `McPricingInputs`, `price`, all runtime validation, `adaptive_chunk_size`, result finalization |
| `fractional.rs` | `simulate_path_fractional` — per-path loop that injects pre-generated fractional noise, for rough-volatility processes the generic engine rejects |
| `simulation.rs` | Engine-internal per-path loops, none re-exported publicly: `run_path_loop`, `NoiseHook`, `dispatch` and `fill_shocks` (`pub(crate)`, shared with fractional paths and paired replay) |
| `tests.rs` | Engine unit tests, including the bit-identical serial/parallel and thread-pool-invariance pins |

## Restoring simulation results

A `MonteCarloResult` can omit `run` when execution details are unavailable.
A supplied record requires `use_parallel`, `antithetic`, positive `chunk_size`
and positive `num_steps`. A Sobol run also records the profile's seed and uses
the block size as its chunk size. Captures use physical path IDs and must
match the full simulated count, the selection seed and the requested sample.
Use `result.capture` to inspect a diagnostic error, streamed path count or
retained dataset. Physical trajectories keep their original IDs, including
when a selected antithetic leg’s partner is outside the sample. Collect
the complete pricing distribution with `PathRequest::all()` and use
`capture::with_path_chunks` to deliver large exports in simulation order.

`apply_control_variate` returns a `Result<Estimate>`. Supply at least two
observations and finite, consistent variances and covariance. A constant
control leaves the target estimate unchanged.

## Adding to the crate

Adding a process, scheme, or payoff means adding a leaf file plus a `pub mod`
line in the matching `mod.rs`. Each item has one public path: in `process/`,
`discretization/` and `payoff/` it is the child module path (no flat
re-exports); in `engine/` the files are private and `engine/mod.rs` re-exports.
Import types from their owning domain modules; no wildcard prelude is provided.
