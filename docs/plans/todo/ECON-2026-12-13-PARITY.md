# Econ parity with Julia v2.1.0: remaining work

**Status:** Open. The [comparison closeout](../complete/ECON-2026-12-13-PARITY-CLOSEOUT.md)
records delivered software and the specific verified comparisons. No
grouped inventory row is certified across all applicable variants and hosts.

Checked 2026-12-27: every milestone below is still open. All 338 inventory
rows are `planned`, and that column is the frozen scope, not progress. No
parity evidence has been added under `econ/tests/golden/` since the closeout.
Recent Econ commits are numerical fixes outside this plan (`cd39be32f4`,
`21979ab035`). For the Python exhibits in 13.7, plots belong on result
classes as `.plot` methods. The
[Pythonic results refactor](../complete/2026-12-27-pythonic-refactors.md)
implemented typed results for those charts under decision D1.

[First release, stages 0–7](../complete/ECON-2026-12-13-IMPLEMENTATION-PLAN.md) ·
[Statistical and numerical audit](../complete/ECON-2026-12-13-NUMERICAL-AUDIT.md) ·
[Coverage inventory](ECON-2026-12-13-COVERAGE.csv)

The comparison target is the [Julia v2.1.0 release](https://github.com/FriedmanJP/MacroEconometricModels.jl/releases/tag/v2.1.0)
at [`6df1a43128650bef96b84d5391a6262bd93b30b9`](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9).
The six original stage plans below retain detailed acceptance cases and
cross-stage dependencies. Compare each requested variant against the current
[Econ public surface](../../../finstack-quant/econ/src/lib.rs) and
[evidence reconciliation](../../../finstack-quant/econ/tests/golden/INVENTORY.md).
Reuse a landed implementation and add missing evidence; implement only
confirmed gaps. Do not treat an unrecorded comparison as a missing API.

## 8 · Empirical methods and causal inference

[Original stage 8 plan](../partial/ECON-2026-12-13-08-EMPIRICAL.md) ·
[Completed stage 8 cases](../complete/ECON-2026-12-13-PARITY-CLOSEOUT.md)

| Milestone | Remaining work or comparison |
| --- | --- |
| 8.1 · Inference and diagnostics | Qualify rank omission, model search and remaining covariance and diagnostics variants. Prioritize few-cluster inference, spatial/space-time covariance, restricted/unrestricted bootstrap and custom covariance. Retain support, tie and reference-distribution controls. |
| 8.2 · IV and systems | Extend or qualify multiple-treatment IV, k-class/LIML/Fuller, Anderson–Rubin confidence-set inversion, SUR and 3SLS. Check rank, disconnected sets, restrictions and convergence. |
| 8.3 · Moments | Extend the matched linear GMM controls to additional weight/pilot choices, nonlinear/iterated/CUE GMM and simulated moments. Qualify moment and callback shapes, simulation variance and rank failures. |
| 8.4 · Static panels | Compare between, first differences, random/correlated effects, additional absorption, panel errors and dependence/diagnostic cases on unbalanced samples. Verify period gaps, overlap and transformed IV. |
| 8.5 · Dynamic panels | Compare supported difference GMM before adding system GMM and other instrument, correction and long-run panel-ARDL variants. Qualify instrument counts, serial tests and weak adjustment. |
| 8.6 · Limited outcomes | Start from delivered pooled logit; qualify alternative binary, ordered, multinomial, panel, censored/selection and count variants, marginal effects and supported attention models. |
| 8.7 · Robust fits | Compare the delivered quantile, penalized and robust fits under matched loss scaling; close remaining solver, inference, regularization-path and M/S/MM variants, including convergence and fold isolation. |
| 8.8 · Smoothing and cutoff | Reconcile cutoff uncertainty under matched conventions; extend remaining bins, kernels, bandwidths, smoothers, density screens and automatic RD selection. Check support at boundaries. |
| 8.9 · Adoption and event projections | Reconcile aggregation and covariance differences, then qualify alternate estimators, controls, sensitivity and simultaneous bands, and LP-DiD's cohort and horizon-specific cases. |

## 9–10 · Series, shocks and latent states

[Original stage 9 plan](../partial/ECON-2026-12-13-09-TIME-SERIES.md) ·
[Original stage 10 plan](../partial/ECON-2026-12-13-10-LATENT.md)

| Milestones | Remaining work or comparison |
| --- | --- |
| 9.1–9.3 · Sample, persistence and long run | Reconcile gaps and lag conventions; qualify spectra and filters, unit-root/break/variance-ratio cases and the cointegration, distributed-lag, nonlinear and mixed-frequency variants. Use independent critical values. |
| 9.4–9.5 · VAR and VECM | Expand the tested VAR and conditional forecasting scope. Qualify Johansen rank/restrictions, VECM and structural VECM cases, stability and matched information sets. |
| 9.6–9.8 · Shocks and projections | Reconcile reference laws and historical reconstruction; qualify non-Cholesky, statistical and non-fundamental identification and the remaining time-series, panel and quantile projection variants. Check shock normalization, horizon axes and support. |
| 9.9 · Forecast evaluation | Extend the dated controls to remaining losses, calibration, comparisons and combinations with matched origins, overlap-aware uncertainty and release timing. |
| 10.1–10.3 · State space and filtering | Expand fixed-prior Kalman cases to remaining state, exact/diffuse and component variants; reconcile ARMA/ARIMA initialization and scale; qualify seasonal, fractional and X-13 workflows independently. |
| 10.4–10.6 · Regimes, volatility and simulation | Compare the delivered switching, variance and covariance models and bound unsupported states. Qualify remaining threshold/smooth transition, volatility, posterior and stochastic volatility variants, including seeded simulation. |
| 10.7–10.9 · Bayesian VAR, factors and news | Compare delivered Bayesian, factor and news methods, then qualify time-varying and mixed-frequency VAR, other factor families and remaining news, availability and uncertainty cases. Check all horizons where a mean or interval is supported. |

## 11–12 · Economic accounts and structural models

[Original stage 11 plan](../partial/ECON-2026-12-13-11-INPUT-OUTPUT.md) ·
[Original stage 12 plan](../partial/ECON-2026-12-13-12-STRUCTURAL.md)

| Milestones | Remaining work or comparison |
| --- | --- |
| 11.1–11.2 · Sector accounts | Reconcile distinct concentration and closure conventions. Qualify remaining Leontief, signed balancing, decomposition and linkages variants, including near-infeasible support and comparisons on each host. |
| 11.3–11.5 · Regional and global accounts | Reconcile multi-region, environmental and value-chain tables with independently pinned data and format adapters. Confirm rights, vintages, units, labels and optional formats. |
| 11.6–11.7 · Equilibrium and networks | Qualify nonlinear equilibrium, production-network aggregation, incidence and misallocation with independent reconstructions and resource guards. |
| 12.1–12.2 · Specification and linear policy | Distinguish supplied linear dynamics from deriving a model's steady state, first-order policy, determinacy and shock recovery. Close the derivation and independent variant comparisons. |
| 12.3–12.5 · Higher orders and global solutions | Qualify higher-order and recursive utility, occasionally binding transitions, and global/stochastic decision and endogenous default variants; deterministic Bellman grid cases do not cover them. |
| 12.6–12.7 · Inference and heterogeneity | Qualify structural estimation, identification, diagnostics, counterfactuals and heterogeneous household, firm and labour-market aggregation with independent targets. |
| 12.8–12.10 · Extensions and policy comparisons | Qualify generations/continuous time, attention and information, and comparable policy rules, perturbations and model banks only against declared model and solver choices. |

## 13 · Shared workflows and final reconciliation

[Original stage 13 plan](../partial/ECON-2026-12-13-13-SHARED.md)

| Milestones | Remaining work or comparison |
| --- | --- |
| 13.1–13.2 · Samples and reporting | Extend the tested transformations and snapshots to remaining dated/sample variants, diagnostics, prediction and reports. Compare persisted and live results, axes, errors and uncertainty independently. |
| 13.3–13.5 · Numerical qualification and sources | Bound numeric backends and optional integrations, qualify reproducible resampling and known-answer simulation, and pin source data, critical values and citations with provenance and rights. |
| 13.6–13.7 · Archives and publication | Go beyond the verified Quant JSON/CSV and static Python exports. Compare study-bundle reproduction, JLD2 and other requested interoperability, and interactive/publication workflows through their supported consumers. |
| 13.8 · Release reconciliation | Expand all grouped rows to callable variants, required options, failures and hosts. Reconcile optional extensions, datasets and workflows, then replay all required studies with installed Rust, Python, Node and browser packages and publish the remaining differences. |

## Sequence and dependencies

1. Keep the three delivered policy studies as regressions, not backlog.
   Confirm which remaining variants fit existing contracts and qualify them
   before extending the API.
2. Start empirical inference and dated lag/covariance evidence together.
   Reuse that work in panel, dynamic and forecast variants. Bring in only the
   stage 13 extensions required by the next end-to-end case.
3. Adopt new sector and structural variants incrementally. Test unproven
   numerical backends in installed browser consumers before committing to
   their use. Re-estimate work by unresolved variant, not old stage totals.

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

**Next empirical work package.** Reuse the delivered leverage/deletion and
regular-series examples. Add fixed-draw clustered wild-bootstrap and gapped
calendar controls that isolate the remaining inference and input conventions.
Publish the tested variants in all three hosts.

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
Keep the frozen scope index intact. Resolve grouped ranges to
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

1. **Independent methods.** Preserve the [first release's sourcing rules](../complete/ECON-2026-12-13-IMPLEMENTATION-PLAN.md#independent-references).
   Implement from published methods under Quant's `MIT OR Apache-2.0`
   target. Upstream is [GPL-3.0-only](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/v2.1.0/README.md#license).
   Use public declarations and manuals for scope, and a separate pinned
   reference environment for observed behaviour. Exclude upstream code,
   tests, prose, plots, assets and packaged data. Review provenance of new
   dependencies, numerical tables and examples.
2. **One implementation.** Keep `finstack-quant-econ` in the existing
   workspace, with Core as its only Quant production dependency. Keep
   algorithms, validation, economic defaults and output ordering in Rust.
   Reuse [audited primitives](../complete/ECON-2026-12-13-NUMERICAL-AUDIT.md#reuse-map).
   Check dependency support before extending them. Avoid introducing
   parallel Python, Julia or JS implementations.
3. **One public change across hosts.** Add typed specifications and results
   through `finstack_quant::econ`, `finstack_quant.econ` and WASM `econ`.
   Follow the [registration checklist](../complete/ECON-2026-12-13-IMPLEMENTATION-PLAN.md#registration-checklist-for-stage-1).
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
   Run the [repository checks](../complete/ECON-2026-12-13-IMPLEMENTATION-PLAN.md#repository-checks-to-run-during-implementation)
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
