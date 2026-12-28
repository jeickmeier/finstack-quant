# COVENANTS-10: Path-consistent Monte Carlo, antithetic units and sampling error

**Decision status:** Accepted 2026-11-17 for fixed-grid Monte Carlo paths, explicit replay inputs and sampling uncertainty.

**Implementation status:** Implemented and reconciled on 2026-12-28. Explicit seed, shared Brownian path grid per metric across windows and waivers, even antithetic path counts, log-space comparison with checked arithmetic errors, sample counts, Monte Carlo standard errors, and zero-hit/all-hit endpoint flags are implemented and reconciled.

**Validation status:** Verified against the reconciled Rust, WASM, and Python suites recorded in the [covenants inventory](README.md#implementation-evidence). All covenant follow-up items for this record are closed.

On 2026-12-21 the reported standard error was checked against the spread across seeds: 100,000 paths, four quarterly dates, 3,000 seeds, plain and antithetic. The ratio was 0.99–1.02 and nominal 95% intervals missed the analytic probability in 4.4–5.8% of runs. Streams numbered directly by unit had given ratios up to 1.65 and misses up to 26% on the same fixture (300 seeds). This compares the simulation with the crate's own closed form on one fixture; it is not an independent qualification of the generator.

**Audit date / revision:** 2026-11-05 / `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`. See the [scope inventory and coverage ledger](README.md).

## Accepted decision

1. Apply the [accepted lognormal model](09-analytic-probability.md) on one chronological simulation grid per exact metric binding. Carry each Brownian path across the selected dates, including threshold changes and waivers. Require an explicit seed and stable metric and sampling-unit stream assignment using the [core RNG contract](../core-numerics/pseudorandom-and-bridge.md#accepted-decision-checked-random-draws-bridge-and-poisson-counts). Replay requires the same grid, inputs and numerical implementation. Published probabilities are marginal to one test date.
2. Use the requested path count and require at least two independent sampling units. Antithetic mode requires an even count, with each pair's indicator average treated as one unit. For example, 10,000 antithetic paths use 5,000 pair averages to estimate standard error.
3. Apply the analytic clock, domain and boundary rules. Compare simulated values with positive thresholds in log space. An unresolved numerical failure produces a computation error.
4. Report probability, standard error, executed path count and independent sampling-unit count. Flag samples with all hits or no hits. A zero standard-error estimate at those endpoints describes the observed sample and conveys no certainty about the model probability.

## Observed simulation and controls

Monte Carlo forecasting is selected explicitly via `ForecastMode::MonteCarlo { volatility, reference_date, num_paths, seed, antithetic }`. Configuration validation requires an explicit `seed` (serialized as a decimal string on JSON wire), finite non-negative annualized `volatility`, `reference_date` on or before all test dates, at least two independent sampling units (`num_paths >= 2` plain), and even `num_paths >= 4` when `antithetic == true`. Odd antithetic path counts are rejected rather than rounded up.

Eligible dates are active dates with finite positive base projections, positive volatility, and positive horizon; nonpositive/indeterminate/incomplete/unassessed dates follow the same domain rules as the [analytic model](09-analytic-probability.md). Batch forecasting builds a shared chronological Brownian path grid per exact metric binding across window replacements and waivers so equal metrics reuse identical Brownian paths.

For each independent sampling unit `u`, core `Pcg64Rng::new(seed, path_stream(u))` generates standard normal increments via cached Box–Muller over PCG64 uniforms (`path_stream` applies SplitMix64 mixing so adjacent units remain uncorrelated). Along the shared grid, each path accumulates `W_k = W_{k-1} + sqrt(T_k - T_{k-1}) * Z_k` (with antithetic pairs negating `Z_k`). Comparisons run in log space against `mc_brownian_cutoff(base, threshold, sigma, horizon)` built on `stable_log_ratio(stochastic_boundary, base)`, returning `Error::Computation` if an intermediate cutoff is undefined (`NaN`).

Each plain unit contributes `Y_u = I_u` and each antithetic pair contributes `Y_u = (I_u+ + I_u-) / 2`. Online statistics (`OnlineStats`) compute the sample mean `p` and unbiased unit-level standard error `sqrt(s^2 / N)` over `N = independent_samples` (`num_paths / 2` for antithetic, `num_paths` otherwise). Outputs attach `MonteCarloSamplingMeta { executed_paths, independent_samples, antithetic }` and per-date `SamplingEndpointFlag` (`Interior`, `ZeroHit`, or `AllHit`), making zero estimated standard error at all-miss/all-hit endpoints explicit.

## Observed reproducibility and interpretation

Repeated calls with identical inputs, grid, seed, and implementation reproduce bit-for-bit results on a given target. Shared per-metric grids keep paths consistent across window replacements and waivers for the same metric binding; changing the set of grid dates alters subsequent increments because increments step between consecutive grid dates. Published probabilities and standard errors remain marginal to each test date and do not represent joint portfolio, first-passage, or default probabilities.

## Rationale, alternatives and evidence

SplitMix64 stream mixing, even antithetic pairs, log-space comparisons via `stable_log_ratio`, and explicit `SamplingEndpointFlag` disclosure address adjacent-stream correlation, pair-variance underestimation, overflow/underflow in `exp(...)`, and misleading zero endpoint standard errors. Background references are [Glasserman](../../../REFERENCES.md#glasserman-2004-monte-carlo) and [O'Neill](../../../REFERENCES.md#o-neill-2014-pcg).

Owning [Monte Carlo simulation and `stable_log_ratio`](../../../../finstack-quant/covenants/src/forward/sim.rs), [shared-grid orchestration](../../../../finstack-quant/covenants/src/forward/forecast.rs), [sampling contracts](../../../../finstack-quant/covenants/src/forward/types.rs), and [core PCG/normal RNG](../../../../finstack-quant/core/src/math/random/pcg.rs). Evidence includes [forward unit tests](../../../../finstack-quant/covenants/src/tests/forward.rs) (including `mc_reported_standard_error_covers_the_analytic_probability`), [probability qualification tests](../../../../finstack-quant/covenants/tests/covenants/probability_qualification.rs) (`mc_shared_grid_preserves_paths_across_waivers_windows_and_discloses_endpoints` and `stochastic_forecasts_honor_comparison_rounding_boundaries`), and [audit regressions](../../../../finstack-quant/covenants/tests/covenants/audit_regressions.rs).

## Follow-up tracking

Closed on 2026-12-28 after implementation, cross-host reconciliation, and verification. See the [covenants inventory](README.md#implementation-evidence) for verified suites and the [coverage ledger](coverage.json) for current source fingerprints.
