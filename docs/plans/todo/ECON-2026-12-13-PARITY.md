# Finstack Quant Econ roadmap to Julia v2.1.0 parity

13 December 2026 · Proposed stages 8–13 · Quant baseline `0b903f8022`

[First release, stages 0–7](ECON-2026-12-13-IMPLEMENTATION-PLAN.md) ·
[Statistical and numerical audit](ECON-2026-12-13-NUMERICAL-AUDIT.md) ·
[Coverage inventory](ECON-2026-12-13-COVERAGE.csv)

**Keep the first release focused on regression, panels and causal
inference.** Then extend the same Econ crate through 52 milestones. The
first increment adds regression diagnostics and robust inference. Build
the time index and long-run variance calculation alongside it so subsequent
panel, time-series and causal methods share the same conventions.

The comparison target is the [Julia v2.1.0 release](https://github.com/FriedmanJP/MacroEconometricModels.jl/releases/tag/v2.1.0)
at [`6df1a43128650bef96b84d5391a6262bd93b30b9`](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9).
All entries are planned. No implementation or numerical equivalence is
asserted by these documents.

## Delivery map

Stage numbers group related methods. Each row yields usable increments
through Rust, Python and WebAssembly. Start shared work in stage 13 when
its first consumer needs it. Only final reconciliation waits for all five
domains.

| Plan | Milestones | Study that demonstrates completion | Engineer-weeks |
| --- | ---: | --- | ---: |
| [8 · Empirical methods](ECON-2026-12-13-08-EMPIRICAL.md) | 9 | Extend all three policy studies with sensitivity, alternative estimators, diagnostics and uncertainty. Cover systems, GMM, limited outcomes and nonparametric fits | 40–70 |
| [9 · Time series and shocks](ECON-2026-12-13-09-TIME-SERIES.md) | 9 | Test for persistence, fit VAR and VECM, identify a shock, reconstruct history and compare local projections and forecasts | 50–85 |
| [10 · Latent states and simulation](ECON-2026-12-13-10-LATENT.md) | 9 | Recreate an as-of nowcast and explain its revisions using filtered states, seasonal models, volatility and Bayesian forecasts | 55–95 |
| [11 · Input-output economics](ECON-2026-12-13-11-INPUT-OUTPUT.md) | 7 | Reconcile national and multi-region accounts, then trace a shock through trade, emissions and production networks | 25–45 |
| [12 · Structural macroeconomics](ECON-2026-12-13-12-STRUCTURAL.md) | 10 | Specify, solve and estimate an economy, then compare policy rules across heterogeneous-agent and benchmark models | 100–180 |
| [13 · Shared capabilities and verification](ECON-2026-12-13-13-SHARED.md) | 8 | Replicate the studies from saved inputs, inspect diagnostics, publish tables and figures through consumers, and audit every gap | 35–65 |
| **After the initial release** | **52** | **All six plans** | **305–540** |

These are initial capacity estimates for planning. With the existing
20–32 engineer-weeks, the cumulative range is **325–572 engineer-weeks**.
It includes implementation, statistical review, references, examples and
three public surfaces. Count reusable infrastructure once in 13 and each
model's integration in its domain. The range assumes usable numerical
dependencies and access to appropriate reference implementations. It
excludes unbounded work to rebuild unavailable third-party backends,
acquire redistribution rights or follow Julia releases beyond the pin.

These are judgement calls about labour, with no delivery date implied.
The allowances average roughly 4–8 weeks per empirical milestone, 6–11
for time-series and latent-state work and 10–18 for structural work.
Stage 12 carries the largest uncertainty because of solver portability,
heterogeneous-agent models and policy validation.
Re-estimate after the first working regression
extension, VAR, state model, sector table and linear equilibrium. Measure
actual costs by method variant and host, including independently reviewed
fixtures. Split estimates for any unproven backend or format at that point.

## Sequence and dependencies

1. **Finish 0–7.** Preserve the three release studies covering staggered
   adoption, instrumental variables with fixed effects and sharp/fuzzy
   discontinuity. Use them as regression tests for every later release.
   Recheck Core qualification and packaging against the live branch.
2. **Extend the first studies.** Start 8.1 and the dated sample, lag and
   long-run covariance parts of 9.1 together. Deliver 8.2 and linear 8.3,
   then 8.4. Begin the independent branches of 8.6–8.9. Add 13.1–13.6
   only as required by these concrete workflows.
3. **Build the forecast path.** Use the lag and covariance routines in 9.1
   for 9.4 and the first 9.9 comparison while 9.2 and 9.3 proceed. Complete
   the remaining filters when ADF and ARIMA are ready. Build 9.5 and 9.6
   from the fitted VAR. Start 10.1 with fixed parameters independently after
   stage 7. Use the first qualified likelihood optimizer in both 8.6 and 10.2.
4. **Start independent economic models.** Stage 11.1 can proceed after 7.
   Bring up 12.1 and a small linear 12.2 early enough to test ordered
   generalized Schur decomposition in the browser. Keep these experiments
   attached to working sector and equilibrium examples.
5. **Connect the models.** Build the variants below as each input becomes
   available. Finish with application studies and 13.8. A delayed variant
   stays open while verified methods can ship in Quant releases.

| Deliverable | Inputs that must be available |
| --- | --- |
| HAC and panel covariance, dynamic panel and pooled mean group | 9.1 long-run variance for 8.1 and 8.4, 8.3 moments for 8.5, 9.3 distributed lags for 8.5 |
| Structural VECM and panel tests | 9.5 reduced-rank fit before 9.6 shock restrictions are applied to it. Fisher–Johansen in 9.3 uses 9.5. Factor-dependent tests use 10.8 |
| Event-study projections and quantile systems | 8.9 owns treatment and cohort definitions. 9.8 supplies the shared horizon calculation. 8.2, 8.3, 8.6 and 8.7 supply IV, moments, propensity and quantile fits |
| Statistical shock identification | Start 9.7 with 9.4 innovations. Complete volatility and regime variants with 10.4–10.6. Use 10.7 for Bayesian sets in 9.6 |
| Seasonal adjustment, factors and nowcasting | Lags and spectra from 9.1 plus 10.1 → 10.2 → 10.3. Start static 10.8 independently. 9.4 and 10.6 → 10.7. Combine 10.7 and 10.8 with release dates in 10.9 |
| Network equilibrium | 11.1–11.3 supply accounts to 11.4–11.6. Reuse 13.3 nonlinear work for 11.6 and close 11.7 with independent inputs |
| Structural estimation and counterfactuals | 12.2 and 10.1 unlock 12.6. Add sampling from 10.6, DSGE-VAR using 10.7, and response targets from 9.6 or 9.8 separately. 12.7 supplies heterogeneous responses to 12.10 |
| Attention and information | 8.6 owns discrete choice and its inference. 12.9 owns dynamic and equilibrium problems using 10.1 and 12.2 |
| Reproducible studies | 13.4 simulations and 13.5 sources accompany each method. 13.6 archives and 13.7 exhibits expand with each result type |

**First work package after stage 7.** Fit an existing linear example with
an influential observation. Expose leverage and deletion diagnostics, check
against explicit leave-one-out refits, then compare a clustered wild
bootstrap on fixed draws. In parallel, use a series with a missing period
to check lag construction and long-run variance by direct sums. Publish
both examples in the three hosts. Reuse the covariance calculation for
the first moment estimator before adding new covariance options.

## What the inventory measures

The [CSV](ECON-2026-12-13-COVERAGE.csv) is a frozen scope index with
338 rows. Filter by `lead` to select a milestone and by `also` to find
related work. The prefix in `S12.10` keeps spreadsheets from merging
milestones 12.10 and 12.1. Each source link is pinned. The units below
overlap and must never be summed as a count of features.

| Rows | Baseline units | How to audit |
| --- | ---: | --- |
| D001–D193 | 193 [manual pages](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9/docs/src) | 171 technical chapters, 12 API pages, five introductory guides and five reference or navigation pages |
| E001–E124 | 1,577 [exported names](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/exports.jl) | Count each declaration once across disjoint line ranges, including comma continuations, types, constants and macros |
| P001 | 3 [additional public names](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/exports.jl#L1015) | Seasonal adjustment and the two serialization hooks |
| X001–X005 | 5 [optional extensions](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9/ext) | Three solver integrations in 13.3 and two data readers in 11.5 |
| A001–A013 and M001–M002 | 13 [example datasets and two reference resources](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9/data) | Check each dataset vintage and permission, all critical-value sources and citation metadata |

**Turn a row into tests before implementation.** Create a dated evidence
record beside the milestone's fixtures in `finstack-quant/econ/tests/golden/`.
Keep the frozen plan and scope index intact. Resolve grouped ranges to
individual public operations, including dispatch by model, documented
choices, argument forms, omitted defaults and invalid combinations. Check
the rendered reference and live public Julia bindings for additional cases.
Link one case to multiple source rows where appropriate.

For example, forecast a VAR at horizon two unconditionally, with one hard
condition and with an infeasible condition. Add separate cases for ARIMA,
state-space and Bayesian forecasts including their uncertainty conventions.
A successful VAR forecast covers only the tested VAR cases.

Each evidence record needs the following information.

- **Identity** — inventory IDs, method, variant, reference revision,
  model, effective options, milestone and Quant version.
- **Expected behaviour** — estimand, axes, units, information set, sample,
  normalization, outputs, warnings, error and independently sourced method.
- **Proof** — fixture and generator hashes, hand check, separate statistical
  comparison, Julia observation, tolerance rationale and test references for
  Rust, installed Python, Node and browser. Record algorithm and draw policy
  for stochastic methods.
- **Disposition** — planned, implemented, verified, blocked or documented
  difference per case and host. Record the missing condition and next test
  for any open case. A grouped row is complete only when every applicable
  case has evidence. Report verified and unresolved cases by family.

## Rules for each increment

1. **Independent methods.** Preserve the [first release's sourcing rules](ECON-2026-12-13-IMPLEMENTATION-PLAN.md#independent-references).
   Implement from published methods under Quant's `MIT OR Apache-2.0`
   target. Upstream is [GPL-3.0-only](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/v2.1.0/README.md#license).
   Use public declarations and manuals for scope, and a separate pinned
   reference environment for observed behaviour. Exclude upstream code,
   tests, prose, plots, assets and packaged data. Review provenance of new
   dependencies, numerical tables and examples.
2. **One implementation.** Keep `finstack-quant-econ` in the existing
   workspace, with Core as its only Quant production dependency. Keep
   algorithms, validation, economic defaults and output ordering in Rust.
   Reuse [audited primitives](ECON-2026-12-13-NUMERICAL-AUDIT.md#reuse-map).
   Check dependency support before extending them. Avoid introducing
   parallel Python, Julia or JS implementations.
3. **One public change across hosts.** Add typed specifications and results
   through `finstack_quant::econ`, `finstack_quant.econ` and WASM `econ`.
   Follow the [registration checklist](ECON-2026-12-13-IMPLEMENTATION-PLAN.md#registration-checklist-for-stage-1).
   Extend `.pyi` fragments, runtime docs, explicit exports, JS facade,
   generated declarations, schemas and the [host parity ledger](../../../finstack-quant-py/parity_contract.toml)
   together. Provide runnable examples. That ledger verifies binding
   coverage. The CSV and statistical evidence track Julia capabilities.
4. **Check the result.** Test exact labels, masks, orders, shapes, failures
   and decisions on well-separated cases. Apply stage 7 tolerances to
   well-conditioned estimates. Use backward error for solves, invariant
   subspaces for unidentified rotations, set and coverage checks for partial
   identification and predeclared Monte Carlo bounds for simulation.
   Reconcile documented and actual Julia behaviour against theory. Explain
   discrepancies and keep unresolved comparisons open.
5. **Measure portability.** Benchmark native and browser execution, peak
   scratch and retained storage, host copies, wall time and artifact size.
   Include an oversized failure test and a realistic workload per family.
   Record dimensions and hardware with the first working case, then assign
   budgets before scaling. Test serial and parallel deterministic paths.
   Run the [repository checks](ECON-2026-12-13-IMPLEMENTATION-PLAN.md#repository-checks-to-run-during-implementation)
   for each affected surface and requalify installed releases.

## When to claim parity

**Scientific parity** requires evidence for every targeted estimator,
variant, diagnostic and supported post-estimation workflow, including
defaults or an explicit way to reproduce them, on each host. Treat one
missing required model, operation or host as an open scientific gap.

**Workflow parity** additionally requires reproducible study bundles,
reports, examples, data access, publication output and the optional
integration workflows. Check dataset rights and vintages, JLD2 exchange,
solver-specific behaviour, X-13 results and external plotting consumers
individually. A matching coefficient cannot discharge those obligations.

**Language and ecosystem differences** need an explicit disposition.
For example, Rust builders can express the same equations as Julia macros.
Prove the mapping with the same model and compare results. Record Julia
syntax, package identities and licence notices separately. Avoid aliases,
Julia runtime dependencies and embedded UI. Publish exact unsupported
options or formats alongside any narrower parity claim.

Stage 13.8 compares the final evidence with the pinned scope, checks the
three installed surfaces and publishes the remaining differences. Diff
a newer Julia release in a separate dated inventory, preserving the version
against which each result was established.
