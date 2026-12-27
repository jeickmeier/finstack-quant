# Finstack Quant Econ implementation plan

**Status:** Complete — stages 0–7 delivered. The
[release-build evidence](../../../finstack-quant/econ/tests/golden/EVIDENCE.md#release-builds--2026-12-14)
records independent numerical checks and local Rust, Python, Node and
browser qualification. It does not establish
[full Julia parity](../todo/ECON-2026-12-13-PARITY.md) or publication.

13 December 2026 · Original plan against `master` at `871654f790`

[Statistical and numerical audit](ECON-2026-12-13-NUMERICAL-AUDIT.md) ·
[Architecture](../../../ARCHITECTURE.md) · [Invariants](../../../INVARIANTS.md)

## Decision and release objective

**Econ will be a domain crate in Finstack Quant.** This document supersedes
the standalone Finstack Econ plan of 13 December 2026. It retains the
scientific scope and replaces the repository, package, testing and release
design.

Build `finstack-quant-econ` in `finstack-quant/econ/`. Ship through
`finstack_quant::econ`, `finstack_quant.econ` and the `econ` export of
`finstack-quant-wasm`. Use Quant’s version, licences, CI, wheel and npm
package. There is no separate Econ release number.

The first complete release must support three end-to-end analyses in every
host. Estimate a policy effect under staggered adoption, programme take-up
using an instrument with fixed effects, and eligibility at a score cutoff.
Provide the underlying regressions, uncertainty estimates, diagnostics and
sample records. Ship a Rust example, Python notebook and runnable TypeScript
example for each study. Add each public method in all three hosts together.

## Changes driven by the audit

| Evidence | Plan decision |
| --- | --- |
| A1. A reported zero slope can accompany R² of 1 and zero residuals | Fix and test representability in Core before sharing the solve |
| A2. Core discards the decomposition and rejects zero-variation outcomes | Extract one checked numerical primitive. Keep the lightweight Core fit and add an inference model in Econ |
| A3. Features uses finite-observation lags and text ordering | Own calendar indexing, support checks and row alignment in Econ |
| A4 and A6. Existing Student-t functions compare well with R. Joint-test tails are missing | Reuse Core. Qualify F and chi-squared survival functions when required. Remove the proposed new statistics dependency |
| A5. Existing metadata check fails | Resolve release metadata separately before packaging. Do not propagate a stale development version |
| Existing binding infrastructure | Extend the parity ledger, schema generators and host tests. Eliminate the standalone binding crates, CI, contract inventory and independent package pipelines |

## Delivery order and budget

Estimate **20–32 engineer-weeks** for the first complete release. The
earlier integrated estimate was 19–30. Stage 0 adds 1–2 weeks to qualify
the shared solver after reproducing A1. This is a planning allowance for
an experienced engineer with independent statistical review, including
tests, bindings and documentation. Review actuals after stage 2. The
unrelated release repair and later macro roadmap are outside this estimate.

| Stage | Requires | Weeks | Evidence to finish |
| --- | --- | ---: | --- |
| 0 · Qualify Core | Current baseline | 1–2 | Extreme, genuine-zero and ordinary fits pass with coherent published results |
| 1 · First usable fit | 0 | 1–2 | OLS with HC0 and rank errors agree in Rust, Python, Node and a browser |
| 2 · Regression inference | 1 | 2–4 | Weighted and clustered results, individual tests and intervals agree with independent software |
| 3 · Panel regression | 2 | 3–4 | Balanced and unbalanced FE reproduce small explicit-dummy fits |
| 4 · Instruments | 2, then 3 for panel IV | 3–5 | First stage, 2SLS, weak-identification test and covariance verified |
| 5 · Policy adoption | 3 | 4–6 | Cohort and event-time effects, support and joint covariance verified |
| 6 · Score cutoff | 2 | 4–6 | Sharp and fuzzy fits and robust bias-corrected intervals verified |
| 7 · Release qualification | 1–6 | 2–3 | All three studies run against installed Quant artifacts with no reference runtimes |

After stage 2, panels, cross-sectional IV and cutoff work can proceed
concurrently. Panel IV and DiD share the panel index. The first three
changes should be the stage 0 regression fix, the stage 1 cross-host fit
including the shared decomposition, then the stage 2 inference extension.
Keep the shared primitive with its first caller to avoid unused machinery.

## Architecture and contracts

### Ownership

- **Core** owns checked numerical operations, scaling, distributions,
  calendar primitives, table output, ordered execution and common errors.
- **Econ** owns design and sample formation, model assumptions, exclusion
  rules, estimators, covariance choices, test distributions and diagnostics.
  Start with private modules for `linear` and `inference` behind a small
  public root. Introduce `panel`, `iv`, `did` and `rd` as they acquire
  callers. Keep `schema` public for registry integration.
- **Dependencies.** Core is the only production dependency on another
  Quant domain. Use workspace serde, schemars and existing numerical
  dependencies where needed. Keep `nalgebra` types private. Add
  `finstack-quant-test-utils` and Criterion for tests and benchmarks.
  Use the [Features manifest](../../../finstack-quant/features/Cargo.toml) as a template.
- **Existing domains.** Leave constrained Analytics fits, Features
  transforms, credit-factor calibration, curve fitting, statement forecasts
  and valuation regressions with their owners. Compare compatible cases in
  umbrella tests. No new dependency from pricing, models or Core to Econ.
  An actual consumer will justify any future integration.

### Proposed API

The names below are proposals. Check for existing Rust symbols, flat WASM
names, schema titles, filenames and TypeScript globals again at implementation.

| Rust and Python under `econ` | WASM under `econ` | Output |
| --- | --- | --- |
| `linear` | `linear` | `LinearFit` with estimates, sample, covariance and inference |
| `fixed_effects` | `fixedEffects` | `FeFit` with absorbed rank, groups and convergence |
| `iv` and `panel_iv` | `iv` and `panelIv` | `IvFit` with structural estimates and first-stage diagnostics |
| `anderson_rubin` | `andersonRubin` | Test of a specified effect, reference law, degrees of freedom and p-value |
| `did` | `did` | `DidFit` with cohort-time cells, event-time estimates, covariance and support |
| `rd` | `rd` | `RdFit` with cutoff estimates, bias correction and local sample diagnostics |

Use one typed specification per method and borrowed numeric inputs. When a
signature would exceed seven inputs, group them in one parameter object and
mirror the grouping in both bindings. Keep the existing `core.ols` operation
for descriptive results. `econ.linear` performs statistical inference and
returns labelled results. Both call the same checked solve. Do not create
another `ols` export, compatibility alias or duplicate `OlsResult` schema.

### Shared data rules

1. Accept a finite observation-by-predictor matrix with labelled columns,
   explicit intercept choice and one common row order. Validate shape and
   checked dimensions before allocation. Reject duplicates in labels,
   nonfinite values, nulls in required fields and nonpositive analytic
   weights. Require the same rows for y, X, instruments, weights, clusters
   and treatment. No independent column-wise filtering.
2. Use checked integer unit, period and cluster codes with explicit bounds
   in all hosts. A unit-period key must be unique. Preserve gaps and both
   directions of the sorting permutation. Retain original row indices and
   reasons for exclusions such as singletons and cutoff bandwidths.
   For dated inputs added later use [PeriodId](../../../finstack-quant/core/src/dates/periods/period_id.rs#L408-L509)
   with one frequency and explicit calendar.
3. Return coefficient names in input order with the intercept first when
   estimated. Label both covariance axes, standard errors, intervals,
   test law, residual and reference degrees of freedom, sample size, rank,
   confidence level, weighting and corrections. Restore row-level output to
   original order. Represent unavailable statistics with an explicit reason.
   A zero estimate, an unsupported horizon and an undefined test are distinct.
4. Use strict versioned schemas for public wire results. Keep design factors
   and scratch buffers private. Reuse `TableEnvelope` for result tables and
   the existing Arrow bridge for Python. No mandatory pandas, Arrow or
   dataframe dependency in the Rust estimator.
5. Report invalid shapes and unidentifiable designs through Core validation
   errors. Unresolved arithmetic and exhausted algorithms produce computation
   errors. Include the failing stage and relevant counts or indices. Preserve
   central exception mapping in each host. Never return a partial fit after
   a numerical failure.

## Implementation and acceptance cases

### Stage 0 · Repair and characterize Core OLS

Start in [ols.rs](../../../finstack-quant/core/src/math/stats/ols.rs),
[the Python tests](../../../finstack-quant-py/tests/test_core_parity.py#L1545-L1575) and
[the WASM tests](../../../finstack-quant-wasm/tests/facade/core_parity.test.mjs#L1044-L1059).
Add the failing A1 case first. Check original-unit prediction and residual
consistency in scaled coordinates. Preserve representable zeros. Validate
an extreme response with a representable slope and the opposite overflow.
Keep the published Core result shape, validation rules and residual order.
Use the existing six R fits and the OLS benchmark in
[stats_operations.rs](../../../finstack-quant/core/benches/stats_operations.rs#L545)
to check accuracy and overhead.

### Stage 1 · One model across all hosts

Extract a narrowly scoped checked design decomposition in Core, with
private storage and operations actually used by Core and Econ. Rust
cross-crate callers require public visibility for those operations. Document
their numerical contract and ledger scope. Return no backend matrix types.
Keep centring, column scales and original-unit transformations available for
covariance and projection. Use bounded thin SVD and the existing Core
rank policy on the same scaled design. Report its cutoff and rank. Do not
form an observation-sized hat matrix, invert normal equations or run a
second decomposition for standard errors.

First ship `linear` with ordinary least squares and HC0 covariance.
With an intercept, `x = [−2,−1,0,1,2]` and `y = [0,0,2,3,5]`, expect
`[2,1.3]`, RSS `1.1` and covariance
`[[0.044,−0.016],[−0.016,0.0266]]`. Test this case with reordered rows,
strided NumPy views, a flat JS buffer, ordinary row inputs and a duplicate
predictor. Compare axis labels, off-diagonal signs, residual order and errors.

### Stage 2 · Regression inference

- Add analytic WLS using square-root weighted rows. Whiten the intercept
  too, or use equivalent weighted centring. Restore original-unit residuals.
  Multiplying all weights by one positive scalar must leave coefficients
  and covariance unchanged.
- Implement classical and [HC0–HC3](https://www.sciencedirect.com/science/article/pii/0304407685901587)
  covariance. Use the full weighted design for leverage. Flag undefined
  HC2/HC3 when leverage reaches one. Compare against `lm` and
  [sandwich](https://cran.r-project.org/web/packages/sandwich/refman/sandwich.html).
- Add [one-way cluster covariance](https://cameron.econ.ucdavis.edu/research/Cameron_Miller_JHR_2015.pdf).
  Start with unscaled CR0 and an explicit CR1 adjustment
  `G/(G−1) × (N−1)/(N−K)`. G counts clusters, N retained rows and K full
  design rank including absorbed effects. Use G−1 reference degrees of
  freedom for clustered coefficient tests. Reject G below two, expose few
  clusters and detect singular restriction covariance. Pin correction
  settings explicitly in [fixest](https://lrberge.github.io/fixest/articles/standard_errors.html).
- Require a confidence level in the spec. Record the reference law.
  Use Core Student-t for individual classical tests. Qualify any new tail
  functions in Core with their first real caller. Correct the A6 threshold
  wording without altering the branch solely to match prose.

### Stage 3 · Fixed effects and panel indexing

Support pooled OLS via `linear` and unweighted entity or entity-plus-time
FE on balanced and unbalanced panels. Reject a redundant explicit intercept
after absorption. Iteratively prune singletons with row provenance. Apply
[alternating projections](https://doi.org/10.1016/j.csda.2013.03.024) to
all model columns on the same rows. Check group means against a documented
scale-relative tolerance, record iterations and fail on nonconvergence.
For two dimensions, absorbed rank equals the numbers of retained entity and
time levels combined minus connected components of the incidence graph.

Compare coefficients, residuals, rank and covariance to explicit indicators
on small unbalanced and disconnected examples. Test row shuffles, duplicate
keys, calendar gaps, singleton cascades, time-invariant regressors and
absorbed instruments. Offer classical and entity-clustered inference.
Reserve leverage-based FE corrections until full-model leverage is available.

### Stage 4 · Instrumental variables and panel IV

Start with [2SLS](https://mitpress.mit.edu/9780262232586/econometric-analysis-of-cross-section-and-panel-data/)
for one endogenous variable and one or more excluded instruments.
Include all exogenous controls in the instrument space. Apply identical
FE transformations to y, controls, treatment and instruments. Form projected
regressors using the factorization. Use structural residuals in the covariance.
Offer classical and HC1 cross-sectional inference and entity-clustered FE-IV.
Expose partial R², an excluded-instrument test and an
[Anderson–Rubin test](https://www.stata-press.com/journals/sjabstracts/st0033_2.pdf)
of a specified null. Label classical F and robust asymptotic Wald laws
separately. Check against [linearmodels](https://bashtage.github.io/linearmodels/iv/mathematical-formula.html),
[fixest](https://lrberge.github.io/fixest/reference/feols.html) and a
direct reduced-form regression of the null-adjusted outcome.

For four units and three dates use `q = [−1,0,1]`,
`z = [1,1,−1,−1] ⊗ q` and `u = [1,−1,1,−1] ⊗ q`. Set `d = z + u` and
`y = 3d + 2u` plus additive unit and time effects. FE-OLS yields **4**,
FE-IV using z yields **3** and partial R² is **0.5**. A weak, full-rank
first stage gets diagnostics and an Anderson–Rubin test. Loss of projected
treatment rank fails 2SLS. Keep the reduced-form test callable on its own
when the instrument regression remains estimable. The notebook must explain
the exclusion restriction and why a first stage alone cannot prove it.

### Stage 5 · Staggered adoption and event studies

Implement exact two-group, two-period DiD, then
[Callaway–Sant’Anna](https://arxiv.org/abs/1803.09015) on balanced panels
with absorbing adoption, never-treated controls, no covariates or anticipation
and baseline g−1. Reject reversals, absent controls and missing reference
periods. State the parallel-trends assumption. Return cohort-time effects,
pre-period contrasts, event-time aggregates weighted by supported cohort
sizes, the simple treated-cell average, weights and support counts. Use
unit influence functions including estimated aggregation weights for
covariance and pointwise intervals. Mark unsupported horizons unavailable.

Compare [att_gt](https://bcallaway11.github.io/did/reference/att_gt.html)
with universal baseline, never-treated controls, `bstrap=FALSE` and
`cband=FALSE`, then [aggte](https://bcallaway11.github.io/did/reference/aggte.html)
with simple and dynamic weighting separately. In four periods use three
equal cohorts adopting at 2, 3 or never. Add unit and time effects and
post-treatment paths `[2,4,6]` and `[10,12]`. Expect event times 0–2 to
yield **6, 8, 6**, the treated-cell mean **6.8** and the distinct static
two-way FE slope **7.4**. Weight each supported post-adoption cell by the
cohort size and normalize over all such cells for the treated-cell mean.
Doubling the first cohort changes that mean to **46/8 = 5.75**. Show
[why the estimates differ](https://arxiv.org/abs/1804.05785). Use a larger
noisy example to test uncertainty.

### Stage 6 · Sharp and fuzzy discontinuity

Follow [Calonico, Cattaneo and Titiunik](https://rdpackages.github.io/references/Calonico-Cattaneo-Titiunik_2014_ECMA.pdf).
Centre the score on the cutoff. Ties go right. Fit each side by local linear
WLS with a triangular kernel, quadratic pilot and explicit positive
estimation and bias bandwidths. Exclude zero-kernel rows before WLS.
Return conventional and robust bias-corrected estimates and uncertainty,
sample counts and distinct-score support. For fuzzy RD use joint outcome
and treatment uncertainty. Report a weak treatment jump and reject an
undefined ratio. Explain continuity assumptions in the example.

Use scores −4 through 4, four observations per score, cutoff zero and
bandwidth 5. The sharp outcome `1 + 2x + 5·I(x≥0)` jumps by **5**.
Treat one in four below and three in four at or above zero. With outcome
`1 + 2x + 4d` the jumps are **2** and **0.5**, giving **4**. Also test
zero take-up on only one side, no jump, insufficient distinct scores and
unequal bandwidths. Compare noisy continuous-score inference against
[rdrobust](https://cran.r-project.org/web/packages/rdrobust/refman/rdrobust.html)
with `p=1`, `q=2`, the same kernel and bandwidths and HC0 plug-in variance.

## Registration checklist for stage 1

Use the live Features crate as the structural example. Keep all estimator
logic in Rust. Repeat the relevant registration and test steps whenever an
additional method becomes public.

1. **Workspace.** Add `finstack-quant/econ` to `members` and
   `default-members` in [Cargo.toml](../../../Cargo.toml). Inherit package version,
   edition, MSRV, repository, authors, licence and lints. Use consolidated
   `tests/main.rs`, a library, a schema generator and a Criterion benchmark.
   Add direct versioned path dependencies in the umbrella, Python and WASM
   manifests. Re-export `finstack_quant_econ as econ` from
   [the umbrella](../../../finstack-quant/src/lib.rs). Update the crate map and dependency flow.
2. **Schema.** Register the first fit in `econ/src/schema/registry.rs` and
   `econ/src/bin/gen_schemas.rs` as `gen_econ_schemas`. Extend
   [the generation list](../../../scripts/check_schema_generation.py#L43-L58)
   and [domain_registries](../../../finstack-quant/src/schema.rs#L38-L64), including both
   expected domain sets and the slow index test. There are 14 domains at
   this revision. Use a distinct basename such as `linear_fit.schema.json`.
   Add `econ.schema` using the existing registry helpers. Check
   [contract policy](../../CONTRACTS.md) and [serde policy](../../SERDE_STABILITY.md).
3. **Python.** Register `src/bindings/econ/` in
   [bindings/mod.rs](../../../finstack-quant-py/src/bindings/mod.rs), including `__all__`.
   Extend `finstack_quant/{__init__.py,finstack_quant.pyi}` and add
   `econ/__init__.pyi` plus private per-file fragments. Use `pydoc!`,
   `matrix_input::extract_rectangular_matrix`, owned inputs inside
   `py.detach`, and `core_to_py`. Test lists, C and Fortran arrays, slices,
   supported dataframe inputs, exceptions, pickle and table order.
4. **WASM.** Register `src/api/econ/` and `src/api/mod.rs`. Validate host
   types before coercion. Use `to_js_err`, explicit TypeScript parameter and
   result types and Rustdoc JSDoc. Extend `exports/econ.js`, `index.js` and
   `src/prelude.d.ts` as needed. Test the public facade from Node and a
   browser. No native-only numerical backend or new feature switch.
5. **Parity.** Extend [parity_contract.toml](../../../finstack-quant-py/parity_contract.toml) in
   `crates.econ`, the module mapping, `pyi_top_level` and
   `parity.modules."finstack_quant.econ"`. Register `CRATES_BY_DOMAIN` in
   [test_rust_names.py](../../../finstack-quant-py/tests/parity/test_rust_names.py#L61-L78).
   Use generated types for plain values. Every validation or computation
   exposed in Python needs a WASM equivalent. Add shared numeric and failure
   cases plus host-specific transport tests. Verify the schema namespace.
6. **Documentation.** Update Rust arguments, mapped exceptions, stub
   docstrings and runnable host examples with each public item. Update
   `ARCHITECTURE.md`, READMEs, `docs/CONTRACTS.md`, `docs/REFERENCES.md`,
   and the selective-test package map. Keep fixtures under the engine tree.
   Maintain a methodology record with distinct decision, implementation
   and verification states for each estimator, following
   [the repository’s convention](../../decisions/financial/README.md).

## Stage 7 · Verification and release

### Independent references

Implement from published methods under Quant’s `MIT OR Apache-2.0` target.
Use [MacroEconometricModels.jl v2.1.0](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9)
as an external behavioural reference at that commit. Its
[licence](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/v2.1.0/README.md#license)
is GPL-3.0-only. Use independent specifications, original synthetic inputs
and separately authored tests. Exclude upstream code, tests, prose, assets
and bundled data. Review dependency and dataset provenance before release.
Run Julia 1.13, R and Python references in separate pinned environments.

Keep fixtures in `finstack-quant/econ/tests/golden/` with source citations,
generators, hashes, versions, tolerances, sample, order and explicit options.
Use [Quant’s harness](../../../finstack-quant/test-utils/README.md) and keep Julia and R out of
normal CI and shipping artifacts. Compare to a hand case and at least one
independent statistical implementation per method. Document any Julia
difference after reconciling sample, weighting, degrees of freedom,
normalization and estimand. Do not copy a numerical defect to obtain parity.

Require exact labels, ordering, inclusion masks, status and shapes across
hosts. Start well-conditioned cases at
`abs(actual − reference) ≤ 1e−10 + 1e−8 × abs(reference)`. Use dedicated
scaled checks for underflow and relative or log error for small probabilities.
Test ill-conditioned designs against the stated rank policy. For noisy
causal studies specify sample sizes, replication counts, known treatment
effects and allowable Monte Carlo error before inspecting estimates.
Measure bias, empirical dispersion, mean reported uncertainty, coverage
and failure rates. Point estimates on exact examples cannot qualify intervals.

### Repository checks to run during implementation

- During iteration run `mise run rust-lint-crate -- finstack-quant-econ`
  and `mise run rust-test-crate -- finstack-quant-econ`. Test Core in
  stages changing shared primitives. Run the umbrella domain tests including
  the slow index test when registering the crate.
- For schema, binding or facade changes run `mise run gen-write`. For new
  Python wire classes, build with `mise run python-build`, run
  `uv run --no-sync python scripts/prove_python_wire_host_types.py --write`
  and regenerate. Check `mise run gen-check`. Keep generated outputs in
  the same change as their sources.
- Run `mise run python-test-file -- <file>` on the new cases, runtime docs
  and parity suites after building. Run `mise run python-lint`,
  `mise run wasm-test` and `mise run wasm-doc`. Verify fresh release builds
  with the installed wheel and packed npm client, including a browser.
- Benchmark a 100,000-row panel with ten predictors, 5,000 entities and
  20 periods, plus an unbalanced case. Record time, memory, copies and
  incremental package size. Set budgets from stage 2. Bound peak workspace,
  including decompositions and host copies, and reject oversized jobs
  before allocation. Avoid dense unit dummies and N-by-N projections.
- Run `mise run slice-gate` before committing a slice. Run `mise run all`
  at the end of the implementation batch and `mise run all --release`
  for release qualification. Resolve A5 and check Econ packaging explicitly.
  Publish only once every method is qualified in all three languages.

## After the first complete release

1. **Extend empirical methods.** Add multiway clustering, wild bootstrap,
   random effects, first differences, multiple endogenous regressors, weak-IV
   confidence sets, additional DiD controls and estimators, simultaneous
   bands and automatic RD bandwidths. Extend into GMM, discrete, limited,
   penalized and nonparametric models with new reference cases.
2. **Time series and shocks.** Build on gap-aware indexing and shared
   solves for filters, unit roots, VAR/VECM, structural identification,
   forecasts, impulse responses, decompositions and local projections.
   Verify stability, shock ordering, horizon origin and covariance divisors
   explicitly. Compare Diebold–Li only on its supported special case.
3. **Latent states and simulation.** Qualify optimization, Kalman filtering,
   state smoothing and resampling before ARIMA, dynamic factors, nowcasting,
   volatility, switching and Bayesian models. Validate serial and parallel
   reproducibility, forecast information sets and coverage.
4. **Input-output economics.** Require labelled matrices, sparse solves,
   independently reconciled sector accounts and reviewed data rights.
5. **Structural modelling.** Start with a linearized DSGE model and check
   residuals, determinacy and shock paths. Assess automatic differentiation,
   sparse nonlinear solvers, licensing, WASM feasibility and release size
   before global, heterogeneous-agent and continuous-time methods.

Review later scope against upstream workflows at each milestone. Keep
reporting and reusable data exports in the library. Plotting examples
belong to consumers. Reconsider crate splits only after measured build,
dependency or platform constraints warrant them.
