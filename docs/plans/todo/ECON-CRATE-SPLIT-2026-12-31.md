# Split finstack-quant-econ into usage-based crates

**Status:** Proposed. Written on 31 December 2026 against `master` at
`dbe32867c3`.

This plan proposes splitting `finstack-quant-econ` into a small shared core,
seven usage-based family crates, and a thin umbrella crate — mirroring the
structure of `finstack-quant/valuations/`. It does not change engine code or
manifests.

[Master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md) ·
[Core crate split plan](CORE-CRATE-SPLIT-2026-12-31.md) ·
[Architecture](../../../ARCHITECTURE.md) ·
[Econ validation plan](ECON-2026-12-31-VALIDATION.md) ·
[Feature flags plan](FEATURE-FLAGS-2026-12-31.md) ·
[Econ notebook guide](../../../finstack-quant-py/examples/notebooks/08_econometrics/README.md)

## Summary and motivation

`finstack-quant-econ` is the single largest crate in the workspace: ~176k lines
of non-test Rust across ~100 top-level modules (~180k including tests and
binaries). That makes it larger than `core` (110k) and `models` (132k), and
comparable to ~52% of all `valuations/*` crates combined (335k).

Compiling it as a single crate creates two recurring costs:

1. **Full rebuilds on local edits.** Changing one input-output multiplier or one
   GARCH model recompiles the entire ~176k LOC crate.
2. **Coarse third-party dependency bleed.** Every consumer pulls in unrelated
   dependencies: `calamine`, `zip`, and `csv` for input-output spreadsheets;
   `clarabel` for QP/LP solvers; and native `rayon` for regression workloads.

### Relationship to sibling plans

- **Prerequisites (Wave 0 and Wave 0→1 sync):**
  - [ECON-2026-12-31-VALIDATION.md](ECON-2026-12-31-VALIDATION.md) Slice 2
    deletes 9,015 LOC of non-econometrics modules (`archive`, `citations`,
    `datasets`, `generators`, `expectations`, and `numerics::matrix_diagnostics`)
    along with `hdf5-pure`, `flate2`, `toml`, and `tempfile`. Execute this split
    *after* that slice so dead modules are never migrated.
  - [CORE-CRATE-SPLIT-2026-12-31.md](CORE-CRATE-SPLIT-2026-12-31.md) Slices 1–5
    split `core` and promote `econ/src/optimize.rs` and `econ/src/scale.rs`
    into `finstack-quant-core-math`. Execute this split *after* Core Slice 5 so
    `econ/core` omits those two files and `econ/*` crates depend directly on
    `finstack-quant-core-base` and `finstack-quant-core-math`.
- **Downstream (Wave 2+):**
  [ECON-2026-12-31-VALIDATION.md](ECON-2026-12-31-VALIDATION.md) Slices 4–8 and
  all new `econ` feature plans (`M3`, `C5`, `G5`, `PM2`/`PM4`, `SHAPLEY`
  `P1`–`P6`, `FINANCIAL-NETWORKS`, `PAIRS-AND-BASKETS`, and
  `AI-CONTROLLABILITY` S4) execute after this split against the new family
  crates.
- **Companion:** [FEATURE-FLAGS-2026-12-31.md](FEATURE-FLAGS-2026-12-31.md)
  defines assembly-boundary Cargo features. Splitting `econ/` delivers
  incremental Rust compilation immediately and allows optional per-family Cargo
  features on `finstack-quant-econ` afterward.

## Target crate map

The partition below contains **1 core crate + 7 usage-based family crates +
1 thin umbrella**. It is formally cycle-free (once the tiny helpers listed in
[Dependency DAG and cross-module seams](#dependency-dag-and-cross-module-seams)
move to `econ/core`) and aligns with the practitioner roles in
[08_econometrics/README.md](../../../finstack-quant-py/examples/notebooks/08_econometrics/README.md).

LOC counts are non-test Rust lines measured before the Slice 2 deletions.

| Package / path | Approx. LOC | Modules | Practitioner use | Workspace and notable third-party deps |
| --- | ---: | --- | --- | --- |
| `finstack-quant-econ-core` (`econ/core`) | ~0.6k | `checks`, `calendar`, plus extracted helpers (`HacKernel`, `long_run_sum`, `exact_period_pairs`, `critical_value`, `negligible_residual`, `require_score_overlap`, `default_level`, `default_replications`) — `optimize` and `scale` live in `finstack-quant-core-math` per Core Split Slice 5 | Shared numerical guards, calendars, and HAC/bootstrap primitives | `finstack-quant-core-base`, `finstack-quant-core-math`, `nalgebra`, `libm`, `serde`, `schemars` |
| `finstack-quant-econ-io` (`econ/io`) | 8,776 | `macro_econ` (20 files) | Supply-chain and sector risk analysts: Leontief IO, multi-regional tables, global value chains, sparse IO, footprints, network equilibrium, Bellman DP, CSV/XLSX/ZIP IO readers | `econ-core`, `calamine`, `zip`, `csv`, `sha2` (**isolates spreadsheet/archive/CSV IO deps**) |
| `finstack-quant-econ-empirical` (`econ/empirical`) | 29,886 | `regression`, `resistant`, `regularization`, `model_search`, `numerics` (`bounded_regression`), `sandwich`, `custom`, `systems`, `causal`, `instruments`, `moments`, `adoption`, `smooth`, `choice`, `panel_choice`, `limited`, `panel`, `static_panel`, `dynamic_panel`, `system_gmm`, `panel_errors`, `panel_var`, `comparisons`, `joint`, `preparation` (25 mods) | Applied/quant researchers and financial analysts: OLS/HAC/wild cluster, panel FE/RE/dynamic panels, IV/LIML/GMM, DiD/RD, discrete choice/count/censored, quantile/Huber/penalized regression, sample preparation | `econ-core`, `clarabel`, native `rayon` |
| `finstack-quant-econ-time-series` (`econ/time-series`) | 32,334 | `series`, `seasonal_arima`, `seasonal`, `fractional`, `filters`, `frequency`, `roots`, `persistence`, `bubbles`, `panel_roots`, `cointegration`, `coint`, `correction`, `equilibrium`, `distributed`, `panel_ardl`, `reduced`, `identification`, `shocks`, `svarma`, `projection`, `projections` (22 mods) | Macro strategists and quant researchers: ARIMA/SARIMA/ARFIMA, X-11/X-13 seasonal adjustment, filters and spectral analysis, unit roots/bubbles/persistence, cointegration/VECM/ARDL, VAR/SVAR/SVARMA, shock identification, local and structural projections | `econ-core`, `econ-empirical` |
| `finstack-quant-econ-forecast` (`econ/forecast`) | 21,145 | `forecast`, `factors`, `vintages`, `evaluation`, `calibration`, `accuracy`, `survival`, `migration`, `hierarchical`, `structural_change`, `stability` (11 mods) | Financial and credit analysts: quarterly borrower ARDL/conditional VAR forecasting, real-time vintage nowcasting and news, forecast/event/recalibration evaluation, credit survival/competing risks/rating migration, issuer partial pooling, structural breaks and NARDL | `econ-core`, `econ-empirical`, `clarabel` |
| `finstack-quant-econ-markets` (`econ/markets`) | 13,882 | `volatility`, `conditional_variance`, `conditional_covariance`, `correlation`, `fit`, `diagnostics`, `risk`, `signals`, `signal_evaluation`, `returns`, `selection`, `baskets`, `diagnostic` (13 mods) | Portfolio managers and risk analysts: GARCH/BEKK/MIDAS/DCC volatility and covariance, distribution/diagnostic tests, VaR/ES backtesting and replay, signal/event/predictive/Fama–MacBeth studies, multiple-testing (`deflated_sharpe`, `reality_check`, `spa_test`), pairs/baskets/vines/OU spreads | `econ-core`, `econ-time-series` |
| `finstack-quant-econ-latent` (`econ/latent`) | 18,956 | `linear_states`, `components`, `posterior`, `bayesian`, `bayesian_var`, `tvp_var`, `mixed_frequency`, `factor_models`, `factor_var`, `generalized_factors`, `markov`, `regimes`, `switching`, `separation` (14 mods) | Macro and quant strategists: linear state-space/Riccati/unobserved components, simulation smoother and stochastic volatility, Bayesian VAR/TVP-VAR/mixed-frequency VAR, static/dynamic/quantile/generalized factors, Markov switching and threshold/smooth-transition regimes, heteroskedasticity shock separation | `econ-core`, `econ-empirical`, `econ-time-series`, `econ-markets` |
| `finstack-quant-econ-structural` (`econ/structural`) | 23,240 | `structural` (95 files) | Policy economists and structural macro researchers: declared DSGE models (`ModelSpec`), steady state, perturbation/collocation/policy solvers, HANK, heterogeneous households/cohorts, sovereign default, particle filter/SMC²/DSGE-VAR, counterfactual policy rules | `econ-core`, `econ-empirical`, `econ-time-series`, `econ-latent`, `clarabel` |
| `finstack-quant-econ` (`econ` umbrella) | ~17.8k | `reporting`, `exhibits`, `tables`, merged `schema`, `lib.rs` flat re-exports | Cross-family reporting (`report`), grouped views (`exhibit`), tabular exports (`tables`), unified `econ` JSON Schema registry, and flat `finstack_quant_econ::*` public API | All 7 family crates + `econ-core` (+ `csv` for `reporting` CSV output) |

## Dependency DAG and cross-module seams

The dependency graph is strictly acyclic across six levels:

```text
Level 0:  econ-core
Level 1:  econ-io                  econ-empirical
Level 2:  (leaf)                   econ-time-series     econ-forecast
Level 3:                           econ-markets
Level 4:                           econ-latent
Level 5:                           econ-structural
Umbrella: finstack-quant-econ (reporting, exhibits, tables, merged schema, re-exports)
```

Five verified code seams resolve all existing cross-group edges:

1. **`econ-empirical` → `econ-time-series` cycle breaker.** Move three small
   helpers from `series/` into `econ/core`:
   - `series::correlogram::long_run_sum` and `HacKernel` (called by
     `regression/covariance.rs`, `projections/structural.rs`, and
     `projections/common.rs`).
   - `series::correlogram::exact_period_pairs` (called by `panel/sample.rs`).
   - `series::metric::critical_value` (called by `adoption/inference.rs`).
2. **`series` → `regression` tiny helpers.** Move three lightweight helpers
   from `regression/` into `econ/core` to keep `series` and `forecast` free of
   unnecessary helper coupling:
   - `regression::linear::negligible_residual` (called by `series/adf.rs`,
     `series/reversion.rs`, and `projections/*`).
   - `regression::bootstrap::{default_level, default_replications}` (called by
     `series/metric.rs`).
   - `regression::require_score_overlap` (called by `survival/hazards.rs` and
     `migration/ordered.rs`).
3. **`structural_change` and `stability` placement in `econ/forecast`.**
   `structural_change` calls `forecast` (`ardl`), and `stability` calls both
   `structural_change` and `factors::DynamicFactorSpec`. Placing both in
   `econ/forecast` eliminates any `time-series → forecast` edge.
4. **`separation` → `garch` seam (`econ/latent` → `econ/markets`).**
   `separation/variance.rs` calls `crate::garch` for the
   `VarianceShiftMethod::Garch` branch alongside `switching` (Markov) and
   `posterior` (Stochastic). This edge is acyclic as-is; decoupling it is
   tracked in [D2](#open-decisions).
5. **`structural` → `expectations::normal_nodes`.** Already scheduled to move
   into `structural/defaults/grid.rs` in
   [ECON-2026-12-31-VALIDATION.md](ECON-2026-12-31-VALIDATION.md) Slice 2.

## Public API, bindings, and schema stability invariants

- **Zero breaking public path changes.** `finstack-quant-econ` re-exports every
  public item at its existing flat `finstack_quant_econ::*` root path. The
  `finstack-quant` umbrella crate, `finstack-quant-py`, `finstack-quant-wasm`,
  `goldens/rust`, notebooks, and
  [`finstack-quant-py/parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml)
  require no API-path churn.
- **Single `"econ"` schema domain.** Each family crate owns its own
  `schema::ARTIFACTS` slice (mirroring `finstack-quant-valuations` and
  [`finstack-quant/src/schema.rs`](../../../finstack-quant/src/schema.rs)).
  `finstack-quant-econ::schema` concatenates them while preserving every `$id`,
  relative path under `finstack-quant/econ/schemas/`, and
  [`docs/CONTRACTS.md`](../../CONTRACTS.md) contract.
- **Single-path rustdoc compliance.** Confirm
  [`scripts/checks/check_single_path.py`](../../../scripts/checks/check_single_path.py)
  and `mise run rust-doc` accept the umbrella crate's whole-module re-exports
  cleanly, following the same pattern as `finstack-quant-valuations`.

## Delivery slices

Extract lowest-coupling, highest-impact crates first so each slice stays small,
mechanical, and green at every step.

### Prerequisite

Complete Slice 2 of
[ECON-2026-12-31-VALIDATION.md](ECON-2026-12-31-VALIDATION.md) (deletes
`archive`, `citations`, `datasets`, `generators`, `expectations`, and
`numerics::matrix_diagnostics`, plus `hdf5-pure`, `flate2`, `toml`, and
`tempfile`) and Slices 1–5 of
[CORE-CRATE-SPLIT-2026-12-31.md](CORE-CRATE-SPLIT-2026-12-31.md) (promotes
`optimize` and `scale` to `finstack-quant-core-math`).

### Slice 1 · Extract `econ/core` and `econ/io`

**Create and edit**

- Create `finstack-quant/econ/core` (`finstack-quant-econ-core`) with `checks`,
  `calendar`, and the extracted helpers listed in
  [Dependency DAG and cross-module seams](#dependency-dag-and-cross-module-seams)
  (using `finstack-quant-core-base` and `finstack-quant-core-math`, with
  `optimize` and `scale` already promoted by Core Split Slice 5).
- Create `finstack-quant/econ/io` (`finstack-quant-econ-io`) by moving
  `econ/src/macro_econ/` and isolating `calamine`, `zip`, `csv`, and `sha2`
  (leaving `csv` on the umbrella only for `reporting`).
- Register both packages in root [`Cargo.toml`](../../../Cargo.toml)
  (`members` and `default-members`) and re-export from
  [`finstack-quant/econ/src/lib.rs`](../../../finstack-quant/econ/src/lib.rs).

**Done when** `mise run rust-lint-crate -- finstack-quant-econ-core`,
`mise run rust-lint-crate -- finstack-quant-econ-io`,
`mise run rust-lint-crate -- finstack-quant-econ`, and `mise run slice-gate`
pass.

### Slice 2 · Extract `econ/empirical` and `econ/forecast`

**Create and edit**

- Create `finstack-quant/econ/empirical` (`finstack-quant-econ-empirical`) with
  the 25 empirical modules, moving native `rayon` alongside `regression`.
- Create `finstack-quant/econ/forecast` (`finstack-quant-econ-forecast`) with the
  11 forecast, credit, and structural-break modules.
- Move the matching unit/integration tests (per [D3](#open-decisions)) and
  per-crate `schema::ARTIFACTS` slices.

**Done when** scoped crate lint/tests and `mise run slice-gate` pass.

### Slice 3 · Extract `econ/time-series` and `econ/markets`

**Create and edit**

- Create `finstack-quant/econ/time-series` (`finstack-quant-econ-time-series`)
  with the 22 time-series, VAR, cointegration, shock, and projection modules.
- Create `finstack-quant/econ/markets` (`finstack-quant-econ-markets`) with the
  13 volatility, risk, signal, selection, and basket modules.
- Move matching tests and per-crate `schema::ARTIFACTS` slices.

**Done when** scoped crate lint/tests and `mise run slice-gate` pass.

### Slice 4 · Extract `econ/latent` and `econ/structural`

**Create and edit**

- Create `finstack-quant/econ/latent` (`finstack-quant-econ-latent`) with the 14
  state-space, Bayesian, factor, regime, and shock-separation modules.
- Create `finstack-quant/econ/structural` (`finstack-quant-econ-structural`) by
  moving `econ/src/structural/` (95 files).
- Verify `finstack-quant-econ` now holds only `reporting`, `exhibits`, `tables`,
  merged `schema`, and `lib.rs` re-exports.

**Done when** scoped crate lint/tests and `mise run all` pass.

### Slice 5 · Workspace metadata, docs, and optional umbrella features

**Edit**

- Update [`ARCHITECTURE.md`](../../../ARCHITECTURE.md) (crate map and dependency
  direction),
  [`.agents/rules/selective-test-running.mdc`](../../../.agents/rules/selective-test-running.mdc)
  (path-to-package mapping),
  [`finstack-quant/econ/README.md`](../../../finstack-quant/econ/README.md), and
  [`scripts/tests/test_build_feature_alignment.py`](../../../scripts/tests/test_build_feature_alignment.py)
  if needed.
- Optionally add per-family Cargo features (`io`, `empirical`, `time-series`,
  `forecast`, `markets`, `latent`, `structural`, `all-families` default) on
  `finstack-quant-econ` following
  [FEATURE-FLAGS-2026-12-31.md](FEATURE-FLAGS-2026-12-31.md).

**Done when** `mise run gen-check` and `mise run all --full` pass cleanly.

## Open decisions

| ID | Decision | Recommendation | Alternative |
| --- | --- | --- | --- |
| D1 | 7 family crates vs 6 | Keep 7 (`io`, `empirical`, `time-series`, `forecast`, `markets`, `latent`, `structural`) for ~14–32k LOC balance matching `valuations/*`. | Merge `latent` into `time-series` (6 crates, leaving one ~51k LOC `time-series` crate). |
| D2 | `econ/latent` → `econ/markets` edge (`separation/variance.rs` → `garch`) | Keep the acyclic edge as-is with zero extra third-party dependencies. | Move `separation` into `econ/markets` or extract a small GARCH kernel to drop the edge. |
| D3 | Test placement | Split `finstack-quant/econ/tests/` alongside each family crate for fast `mise run rust-test-crate -- finstack-quant-econ-<family>` iteration; keep cross-family replay/example tests in the umbrella crate. | Keep all integration tests in `finstack-quant/econ/tests/`. |
| D4 | Checked-in JSON Schema location | Keep `finstack-quant/econ/schemas/` under the umbrella directory (zero `$id` or `CONTRACTS.md` churn) while each sub-crate owns its Rust `schema::ARTIFACTS` slice. | Move JSON Schema files into each sub-crate's `schemas/` directory. |
