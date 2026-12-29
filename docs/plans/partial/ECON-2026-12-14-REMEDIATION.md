# Consolidation plan for Econ and its bindings

**Historical plan.** See the [engineering closeout](../complete/ECON-BORROWER-ENGINEERING-CLOSEOUT.md)
and [completed remaining work](../complete/ECON-CREDIT-AND-FORECAST-REMAINDER.md).

**Based on** the 14 December 2026 code, quantitative and simplicity reviews of the
working tree based on `d7dd2bd6ed`. That checkout includes uncommitted Econ work.
**Plan date** 14 December 2026. **Status** Proposed. No runtime changes approved by this document.

**User priority** Resolve all 14 quantitative findings (Q), four binding issues (B),
five additional code findings (C) and eight simplicity recommendations (F).
The goal is a borrower forecast that can be reproduced from dated evidence and
evaluated consistently in Rust, Python and WebAssembly. Keep the other estimators
usable independently. The first release blockers are **02 and 03**.

## Slicing principles applied

- There are 28 slices. Start with 01, then tackle 02 and 03 in parallel.
  The numbered order is a safe serial order. The dependency graph below permits
  independent teams to work on input conversion and borrower timing immediately.
- Each slice has one owner for the behavior and includes its tests. Land the
  regression in the same change as the fix. Demonstrate the failure locally
  first. Keep each intermediate tree usable.
- Tier 2 consolidates internals. Tier 3 changes a public interface. Tier 4 affects
  numerical, timing or serialization guarantees. A higher tier includes the lower
  tier obligations. There is no standalone tier 1 deletion. Remove redundant paths
  as their replacements become usable. Do not ship aliases, dual formats or migrations.
- Scope estimates below are rough net hand-written production lines, excluding
  tests, documentation and generated files. Aim for one to five primary owners
  per slice. Propagate every signature and wire change to all consumers atomically.
- **Rollback** for each slice means revert the complete change, including fixtures,
  bindings and generated artifacts, in reverse dependency order. A reverted
  correctness fix reopens its release gate. Retain the reproducer outside the
  rollback for diagnosis. Do not leave the public surfaces on different shapes.

### Delivery and coverage index

| Work | Slice numbers and review IDs | Observable outcome |
| --- | --- | --- |
| Evidence | [01](#slice-01) | Matching builds, reproducible controls and size baselines |
| Identification | [02](#slice-02) Q1 · [03](#slice-03) Q2 | Reject unidentified IV and singular two-step GMM |
| Host inputs and examples | [04](#slice-04) B1 B4 · [05](#slice-05) B2 · [06](#slice-06) B3 | No hidden data, missing keys or unusable PCA sample |
| Inference | [07](#slice-07) Q5 · [08](#slice-08) Q6 F6 | Supported coefficient tests and correctly indexed panel pairs |
| Dynamics | [09](#slice-09) Q7 · [10](#slice-10) Q8 · [11](#slice-11) C3 | Consistent stability, constraint and innovation checks |
| Other estimators | [12](#slice-12) C2 · [13](#slice-13) C5 · [14](#slice-14) C4 | Reliable account changes, residual claims and inference support |
| Borrower estimation | [15](#slice-15) Q4 F1 · [16](#slice-16) Q3 F3 · [17](#slice-17) C1 · [18](#slice-18) Q9 | Correct window, historical cutoffs, fit lineage and driver paths |
| Forecast evaluation | [19](#slice-19) Q12 · [20](#slice-20) Q14 F3 · [21](#slice-21) Q13 F3 | Preserved crossings, coherent dates and supported inference |
| Forecast risk | [22](#slice-22) Q10 · [23](#slice-23) Q11 | Explicit uncertainty policy and stable baseline draws |
| Consolidation | [24](#slice-24) F7 · [25](#slice-25) F2 · [26](#slice-26) F4 · [27](#slice-27) F5 · [28](#slice-28) F8 | One submission record, indexed histories and less repeated work |

The simplicity audit's hazards H1, H2 and H3 are Q4, Q12 and Q7 respectively.
The audit's clusters are covered by 08, 15–16 and 20–21 for data identity,
and 24–27 for forecast reuse. No reviewed finding is deferred out of scope.

### Decisions to settle before their affected behavior ships

Review these proposals individually before adopting their methodology.
Work on the independent tests and confirmed defects can proceed separately.

| Slice | Proposed decision | What would settle it |
| --- | --- | --- |
| [14](#slice-14) | Retain descriptive DiD estimates and raw covariance. Withhold inferential fields affected by a singleton group. | Agree on treatment of aggregates with nonzero share variation, and keep the normalized reference distinct. |
| [21](#slice-21) | Retain the fiscal horizon for reporting. Treat verified common recursion depth separately for testing. Suppress unsupported or mixed cases. | Compare the existing suppression policy with a constant-depth extension using independently checked reference cases. Decide the test policy before changing p-values. |
| [22](#slice-22) | Target uncertainty conditional on the information actually available, with explicit insufficient-support reporting. | Compare conditional and current calendar-slot error samples on held-out masks. Select and document one policy. The size and direction of any error remain unknown. |

**Public changes to review together.** Proposed changes include nullable inference
bounds, fitted panel keys and one-argument `panel_dependence`, forecast timing and
lineage fields, and a single point record per forecast row. These change saved
fits and examples. Apply them at the owning slice, with a matching release of
both bindings. Preserve external forecast evaluation and calendar gaps.

## Verification and binding contract

File names below are relative to [Econ](../../../finstack-quant/econ/) unless
qualified. Source filenames without a directory refer to [Rust source](../../../finstack-quant/econ/src/).
The [integration modules](../../../finstack-quant/econ/tests/main.rs) form one
binary named `econ`. Keep tests beside the owning module and register new ones.
Each **Verify** line invokes the named command groups below plus its stated cases.
Use the [workspace tasks](../../../mise.toml) from the repository root.

**R — Rust.** Run a focused module during development, then lint and test the
crate on the completed batch. Substitute the named filter for `iv`. Include
inline unit tests where the calculation is private.

```sh
mise run rust-test-filter -- finstack-quant-econ iv
mise run rust-lint-crate -- finstack-quant-econ
mise run rust-test-crate -- finstack-quant-econ
```

**G — Generated contract.** After edits to binding sources, signatures, facades,
schemas or generators, regenerate before host verification. Review the generated
diff for names, nullability, required fields and examples. Do not edit outputs
manually. When signatures or data semantics change, update Rust argument docs,
the [method notes](../../decisions/financial/econ/), Python stub examples,
WASM JSDoc, research examples and the [Econ README](../../../finstack-quant/econ/README.md)
in that change.

```sh
mise run gen-write
mise run gen-check
```

**H — Rebuilt hosts.** For each behavior change, exercise the rejection or
success case at each applicable boundary. Group rebuilds for coherent
uncommitted batches. The [comparison script](../../../finstack-quant/econ/tests/golden/host_check.py)
only replays successful JSON calls. Keep negative tests, masks and special
object keys in host-native tests. Require exact agreement on eligibility,
nulls, own key sets, array order, counts and stable error categories. Compare floating
values separately with the applicable [fixture tolerances](../../../finstack-quant/econ/tests/golden/EVIDENCE.md).
Do not compare rounded diagnostic strings as numeric results.

```sh
mise run python-build
mise run python-test-file -- finstack-quant-py/tests/test_econ.py
mise run python-test-file -- finstack-quant-py/tests/parity/test_parity_ledger.py
mise run wasm-test
node finstack-quant-wasm/tests/facade/econ_export.mjs --full | uv run --no-sync python finstack-quant/econ/tests/golden/host_check.py
```

**J — Juniper and downstream examples.** Reuse the [quarterly input](../../../finstack-quant/econ/examples/quarterly_borrower.json)
and [borrower plan](ECON-2026-12-14-QUARTERLY-BORROWER-FORECAST.md).
Exercise the real host examples and umbrella credit fixture. Keep the
accounting and credit business logic outside Econ. After a matching WASM build,
repeat the Node suite with `mise run wasm-test-built` as needed.

```sh
mise run rust-test-integration -- finstack-quant-econ econ
mise run rust-test-integration -- finstack-quant umbrella
mise run python-examples
node --test finstack-quant-wasm/tests/facade/econ.test.mjs finstack-quant-wasm/tests/facade/quarterly_borrower.test.mjs finstack-quant-wasm/tests/facade/vintage_forecast.test.mjs finstack-quant-wasm/tests/facade/credit_review.test.mjs
```

**P — Measurement.** Use [Criterion](../../../finstack-quant/econ/benches/econ.rs)
and [WASM cases](../../../finstack-quant-wasm/benchmarks/econ.mjs). Add missing
workloads before saving the baseline. Replace `s25` with the slice being measured.
Compare the same corrected inputs and build profiles before and after each cleanup.

```sh
mise run rust-bench-crate -- finstack-quant-econ econ --save-baseline s25
mise run rust-bench-crate -- finstack-quant-econ econ --baseline s25
```

### Cross-language owners for every G or H slice

| Surface | Owners and obligations |
| --- | --- |
| Rust | [Exports](../../../finstack-quant/econ/src/lib.rs), [schema sources](../../../finstack-quant/econ/src/schema/), [registered artifacts](../../../finstack-quant/econ/schemas/econ/1/). Keep domain calculations and validation in Rust. Preserve strict unknown-field checks. |
| Python | [Adapters](../../../finstack-quant-py/src/bindings/econ/) and [public stubs](../../../finstack-quant-py/finstack_quant/econ/). Match `estimators.rs`, `models.rs` and `evaluation.rs` to their private stub fragments, keep registration, `__all__`, documented exceptions and doctests aligned. Regenerate [wire types](../../../finstack-quant-py/finstack_quant/_wire/econ.pyi). |
| WASM | [API](../../../finstack-quant-wasm/src/api/econ/), [prelude](../../../finstack-quant-wasm/src/prelude.d.ts), [facade](../../../finstack-quant-wasm/exports/econ.js), [generated declarations](../../../finstack-quant-wasm/index.d.ts) and [wire types](../../../finstack-quant-wasm/types/generated/econ/). Preserve typed parameters, thin conversion, mapped errors and camelCase call names. |
| Parity | [Ledger](../../../finstack-quant-py/parity_contract.toml), [Python tests](../../../finstack-quant-py/tests/test_econ.py), [facade cases](../../../finstack-quant-wasm/tests/facade/econ_cases.mjs), [TypeScript consumers](../../../finstack-quant-wasm/tests/typescript/es2020.ts) and [WASM tests](../../../finstack-quant-wasm/tests/wasm/wasm_econ.rs). Update inventory entries when names change. Check signature-only changes in executable tests. |
| Consumers | Rust [examples](../../../finstack-quant/econ/examples/), Python [scripts](../../../finstack-quant-py/examples/scripts/) and [notebooks](../../../finstack-quant-py/examples/notebooks/), JS [examples](../../../finstack-quant-wasm/examples/) and [browser cases](../../../finstack-quant-wasm/tests/browser/), [credit fixture](../../../finstack-quant/tests/fixtures/credit_review.json) and [umbrella tests](../../../finstack-quant/tests/umbrella/credit_review.rs). Check applied research, quarterly borrower, vintage forecast and credit review callers. |

<a id="slice-01"></a>

## Slice 01 — Establish reproducible evidence

**Addresses findings** All 31, baseline only · **Depends on** none

**Tier** 2 · **Estimated net LOC** +0 · **Verify** R H J P

**Files touched** — tests/golden/{INVENTORY.md,EVIDENCE.md,host_check.py},
tests/forecast/quarterly_borrower.rs, benches/econ.rs, WASM benchmarks/econ.mjs

**Rationale and invariants** — Preserve the original inputs and matching build identities.
Translate the review's small integer designs and Juniper perturbations into portable
fixtures as each fix lands. Record the source revision plus the working diff, seeds, units,
tolerances, reference versions and sampling dates. Use test-only helpers for shared
arrangements. No test should enshrine an invalid result.

**Bindings touched** — Both hosts. Add native rejection tests alongside the successful-call
export. No new public operations.

**Acceptance** — Confirm all 37 operations are exercised. Start from the 99 previously
successful calls and extend the comparison set. Capture one review, full replay, sparse
book, long scenario and multi-quantile workloads. Record matched and failed counts, peak
memory, elapsed time and compact JSON bytes per field. Make the new workloads available
before the relevant performance slices.

<a id="slice-02"></a>

## Slice 02 — Reject unidentified projected treatment

**Addresses findings** Q1 · **Depends on** 01

**Tier** 4 · **Estimated net LOC** +40–100 · **Verify** R H

**Files touched** — [iv.rs](../../../finstack-quant/econ/src/causal/iv.rs), tests/causal/iv.rs,
tests/golden/iv_gmm.py

**Rationale and invariants** — On the common retained sample after any fixed effects,
project treatment and excluded instruments off the controls. Check the independent
instrument span and treatment projection with a backward-error bound that includes the
control projection scale. Do this before normalizing a near-zero direction or fitting stage
two. Preserve a resolved weak first stage and the separate Anderson–Rubin reduced form.

**Bindings touched** — Both hosts must reject the invalid fit. Keep the existing method
signatures and mapped validation errors.

**Acceptance** — For eight rows set `x=(1,1,1,1,−1,−1,−1,−1)`, `y=(1,1,−1,−1)` repeated
twice and `d=(1,−1)` repeated four times. Reject both `z=y` and `z=y+1000x`. Repeat within
two four-row panels with `x=(1,−1,−1,1)` repeated twice. Preserve the existing 10⁻⁵ weak
case, row permutations, rescaled valid instruments and supported null tests.

<a id="slice-03"></a>

## Slice 03 — Reject singular two-step weights

**Addresses findings** Q2 · **Depends on** 01

**Tier** 4 · **Estimated net LOC** +45–110 · **Verify** R H

**Files touched** — [gmm.rs](../../../finstack-quant/econ/src/causal/gmm.rs), tests/causal/gmm.rs,
tests/golden/iv_gmm.py

**Rationale and invariants** — When an intercept is present, solve on a centered response
and restore the original intercept. Test initial residual support on the centered scale.
Check the rank of residual-weighted instruments relative to the original instrument norms
and first-stage error before column equilibration. Reject unresolved weights before the
second solve and Hansen J. Preserve identity weighting in original instrument units.

**Bindings touched** — Both hosts must reject singular two-step inputs with no J result.
Valid weight modes retain their meaning.

**Acceptance** — Append the same first-row indicator to both designs of the existing
overidentified fixture. The weighted column is mathematically zero. Require rejection for
response shifts 0, 1,000 and 10,000. For a valid control, require unchanged slopes,
objective and J under translation with an intercept. Test a dependent combination of
individually nonzero moments, valid two-stage fits and absence of J when exactly
identified.

<a id="slice-04"></a>

## Slice 04 — Guard Python arrays and object-shaped inputs

**Addresses findings** B1, B4 · **Depends on** 01

**Tier** 4 · **Estimated net LOC** +35–100 · **Verify** R G H

**Files touched** — Python src/bindings/econ/{estimators,models,evaluation}.rs,
tests/test_econ.py, corresponding stub fragments. Trace shared dataframe_utils.rs and
json_bridge.rs.

**Rationale and invariants** — Check active NumPy masks before vector extraction,
rectangular conversion, dtype casting or JSON conversion. Reject masked inputs on
complete-data paths. Require named mappings for specs and saved fits before serde can
interpret a sequence as positional fields. Scope the checks to Econ. Keep valid sequences
for numerical data, `did` treatment and explicit Kalman missing values.

**Bindings touched** — Python conversion only. Document `ValueError` for active masks and
the actual mapped shape exception. Keep JS object checks and error categories aligned.

**Acceptance** — Change only the hidden fifth response from 0 to 1,000. Both calls must
reject. Exercise masked vectors, matrices, nested and strided rows, integer masks,
all-false masks, valid lists, Polars and explicit missing observations. Reject positional
specs and fits, strings and extra fields in both hosts. Recheck shared converter users if
their code changes.

<a id="slice-05"></a>

## Slice 05 — Preserve valid result map keys

**Addresses findings** B2 · **Depends on** 01

**Tier** 4 · **Estimated net LOC** +20–80 · **Verify** R G H J

**Files touched** — WASM src/api/econ/evaluation.rs, src/utils/serialize.rs,
tests/facade/econ_cases.mjs and quarterly_borrower.test.mjs

**Rationale and invariants** — Construct own enumerable data properties for arbitrary user
dictionary keys in the affected result converters. Keep the existing plain-object contract
and avoid prototype setters. Limit conversion to the map-bearing results. Preserve current
model-name validation and ordinary serialized types. Preserve valid labels in Rust and
Python.

**Bindings touched** — WASM conversion, shared Python comparison, no change to the declared
record maps.

**Acceptance** — For segment, vintage, grade, issuer intercept and excluded-peer maps, test
`__proto__`, `constructor`, `toString` and Unicode. Check own keys, values, JSON round
trips and unchanged prototypes. Renaming Alder must preserve eleven intercepts. Measure the
large replay payload and check any other shared serializer callers affected.

<a id="slice-06"></a>

## Slice 06 — Make published PCA examples executable

**Addresses findings** B3 · **Depends on** 01

**Tier** 4 · **Estimated net LOC** 0–10 · **Verify** R G H

**Files touched** —
[schema/regression.rs](../../../finstack-quant/econ/src/schema/regression.rs),
schema/registry.rs, tests/series/pca.rs, generated PCA spec and fit examples

**Rationale and invariants** — [Core rounds schema examples](../../../finstack-quant/core/src/schema/registry.rs#L334)
to twelve significant digits. Use a deterministic unstandardized, one-component example
with rows `[−2,0], [2,0], [0,−1], [0,1]`. Its distinct variances give coordinate axes.
Leave shared rounding and PCA orthogonality checks intact.

**Bindings touched** — Regenerate examples. Test the rendered registry payload in Rust and
both hosts.

**Acceptance** — Deserialize the published fit, validate it, project observations and
reconstruct scores on each host. Preserve a separate non-axis-aligned standardized
full-precision fit across JSON round trips and reject malformed axes. Exercise the other
saved-fit examples through their public consumers.

<a id="slice-07"></a>

## Slice 07 — Resolve coefficient inference term by term

**Addresses findings** Q5 · **Depends on** 02

**Tier** 4 · **Estimated net LOC** +70–150 · **Verify** R G H J

**Files touched** — [linear.rs](../../../finstack-quant/econ/src/regression/linear.rs), inference.rs,
reporting.rs, iv.rs, panel_forecast.rs, tests/regression/linear.rs

**Rationale and invariants** — Propagate row residual error bounds through coefficient
influence weights. Check score support by term before robust or cluster inference,
including each required clustering dimension and cancellation in the final variance.
Preserve estimates and raw variance diagnostics. When unresolved, return a term warning and
null statistic, probability and both interval endpoints. Mirror the same support in
first-stage tests and panel reporting.

**Bindings touched** — Change `LinearFit.lower/upper` and corresponding table columns to
paired nullable values. Validate stored fits and nested results, update generated contracts
and examples. Keep conditional-mean prediction semantics separate.

**Acceptance** — Repeat `[[1,1],[1,−1]]` 100 times with responses `[10,−10]`, then
`[[0,1],[0,1]]` 100 times with `[9,11]`. Without an intercept, suppress the first term
under HC1 and paired CR1. Confirm resolved terms, a true small perturbation, classical,
weighted, two-way, nested and instrumented controls. Reject mismatched null bounds.

<a id="slice-08"></a>

## Slice 08 — Bind retained panel dates to residuals

**Addresses findings** Q6, F6 · **Depends on** 07

**Tier** 4 · **Estimated net LOC** −40 to +70 · **Verify** R G H J

**Files touched** — [panel.rs](../../../finstack-quant/econ/src/panel/fixed_effects.rs), dependence.rs,
schema/registry.rs, tests/{dependence,applied_coverage}.rs

**Rationale and invariants** — Store retained entity and period keys on `FeFit` in residual
order and row-level resolution evidence computed while the within response is available.
Keep original row indices and effects in `PanelSummary`. Check both centered series on each
exact overlap before correlation. Remove dependence's reconstruction of the original sample
and any orphaned helper. Validate stored dimensions, uniqueness, scales and counts.

**Bindings touched** — Replace `panel_dependence(fit, panel)` with `panel_dependence(fit)`
and `panelDependence(fit)`. Keep `PanelIndex` for estimation. Remove any obsolete
standalone registry entry only after checking registry consumers. Update applied research,
doctests, WASM prelude and typed calls.

**Acceptance** — For eleven issuers with x = [1,2,3], ten exact y = x and one y = [2,0,4],
both y and 10y must give zero valid pairs and unavailable CD. Test resolved small
variation, gaps, overlap-only degeneracy, singleton cascades, date effects, input
permutations, malformed retained keys and host round trips.

<a id="slice-09"></a>

## Slice 09 — Use one stationarity boundary for related forecasts

**Addresses findings** Q7 · **Depends on** 01

**Tier** 4 · **Estimated net LOC** −10 to +30 · **Verify** R H J

**Files touched** — [var.rs](../../../finstack-quant/econ/src/series/var.rs), arima.rs, ardl.rs,
conditional.rs, tests/series/var.rs

**Rationale and invariants** — Share the conservative `radius < 1 − 64ε` criterion already
used for the univariate models. Retain the raw radius for diagnostics. Apply the same
policy to conditional issuance and avoid unstable host-specific digits in categorical
warnings. Keep structural equilibrium's separate rule.

**Bindings touched** — Both hosts. Compare stability, warning category and forecast
availability exactly.

**Acceptance** — For lag one with intercept, rows
`(1,6),(2,0),(3,17),(3,17),(5,5),(6,22),(7,16)` have an exact unit root. Both hosts must
withhold the conditional forecast for borrower outcomes [2,3,7,11,9,11]. Test [1,2,3,3,5]
and 100 times that series, plus clearly stable, near-boundary and explosive controls.

<a id="slice-10"></a>

## Slice 10 — Preserve noiseless Kalman constraints

**Addresses findings** Q8 · **Depends on** 01

**Tier** 4 · **Estimated net LOC** +60–145 · **Verify** R H

**Files touched** — [state_space.rs](../../../finstack-quant/econ/src/series/state_space.rs),
tests/series/state_space.rs, tests/golden/kalman.R

**Rationale and invariants** — Respect zero-noise directions during covariance updates.
Check innovation rank against the predicted and measurement scales before normalizing tiny
pivots. Preserve positive semidefinite state covariance and rank-deficient smoothing.
Follow the current singular observation density rejection policy. Avoid a blanket variance
floor or invented measurement noise.

**Bindings touched** — Both hosts, no signature change.

**Acceptance** — Constant scalar state, no process or measurement noise and prior variance
1 or 2 must reject [1,2]. Check the documented treatment of identical exact repeats,
partial matrix constraints, skipped observations and genuine tiny positive measurement
noise. Preserve valid likelihoods and smoothed covariance against independent controls.

<a id="slice-11"></a>

## Slice 11 — Reject unresolved ARIMA innovations

**Addresses findings** C3 · **Depends on** 09

**Tier** 4 · **Estimated net LOC** +10–40 · **Verify** R H

**Files touched** — [arima.rs](../../../finstack-quant/econ/src/series/arima.rs), tests/series/arima.rs,
tests/golden/arima.R

**Rationale and invariants** — Check innovations against the transformed response on the
common scoring slice before taking logs. Account for intercept, differencing and maximum
lag burn-in. Apply to AR and mixed models. Preserve the existing rejection of zero-variance
candidates, including during grid selection. Do not silently compress `bic_by_order`.

**Bindings touched** — Both hosts must return the same failure for a deterministic
equation.

**Acceptance** — Start at 100 and apply `y[t] = 100 + 0.5 y[t−1]` for six steps. Reject the
exact fit instead of scoring a variance near 5 × 10⁻²⁹. Check rescaling, genuine small
noise, differencing, mixed models and the selected-order grid.

<a id="slice-12"></a>

## Slice 12 — Reconcile sector baselines before attribution

**Addresses findings** C2 · **Depends on** 01

**Tier** 4 · **Estimated net LOC** +40–95 · **Verify** R H

**Files touched** — [io.rs](../../../finstack-quant/econ/src/macro_econ/input_output.rs), balance.rs,
tests/{io,balance}.rs

**Rationale and invariants** — Verify pre-shock solved versus reported output by sector in
the shared baseline used by extraction and decomposition. Reject unresolved differences at
the reporting scale. For extraction solve `(I − A′)Δx = (A − A′)x + d − d′` directly. Here
primes name the shocked system, and loss is baseline minus shocked output. Remove a
selected self-input once. Keep account and solve residual checks distinct.

**Bindings touched** — Same wire shape. Both hosts must distinguish invalid baselines from
valid small losses.

**Acceptance** — With diagonal transactions (1−10⁻¹⁰, 0), output (1−8×10⁻¹¹, 0.001) and
demand (10⁻¹⁰, 0.001), reject the inconsistent baseline. Repeat with first demand 2×10⁻¹¹
in the second period. On balanced controls, removing B cannot change disconnected A.
Identical technology contributes zero. Test small sectors, inactive sectors, sector
permutations, extraction modes and both decomposition conventions.

<a id="slice-13"></a>

## Slice 13 — Make absolute Bellman tolerance meaningful

**Addresses findings** C5 · **Depends on** 01

**Tier** 4 · **Estimated net LOC** +25–75 · **Verify** R H

**Files touched** — [bellman.rs](../../../finstack-quant/econ/src/macro_econ/bellman.rs),
tests/macro_econ/bellman.rs

**Rationale and invariants** — Account for rounding in both multiplications as well as the
sum in the final Bellman residual. If the requested bound cannot be certified, return a
numerical resolution error. Keep deterministic tie order and stall handling.

**Bindings touched** — Both hosts, no new tuning parameters.

**Acceptance** — For a single self-transition, reward 10⁸, discount 0.99, policy iteration
and tolerance 10⁻¹², compare against an exact binary-rational calculation on the returned
value. Do not report zero for the observed 6.55 × 10⁻⁹ residual. Verify feasible
tolerances, close ties, both methods and maximum-iteration failure.

<a id="slice-14"></a>

## Slice 14 — Distinguish DiD reference values from unsupported uncertainty

**Addresses findings** C4 · **Depends on** 01

**Tier** 4 · **Estimated net LOC** +35–85 · **Verify** R G H J

**Files touched** — [did.rs](../../../finstack-quant/econ/src/causal/did.rs), schema/policy.rs,
tests/causal/did.rs, tests/golden/did_check.R

**Rationale and invariants** — Following the support decision above, use the existing
cohort and control counts. Preserve point estimates, weights and labelled raw covariance.
For a non-reference cell with singleton treatment or control support, withhold standard
error and bounds and give a reason. Propagate the reason to summaries with a nonzero
contribution from that cell. Keep event −1 explicitly deterministic.

**Bindings touched** — Make `DidEstimate` inferential fields nullable with a support
reason. Update policy studies, runtime docs and generated records.

**Acceptance** — One treated unit and one control with outcomes [0,4] and [1,2] give effect
3 without a misleading [3,3] interval. Retain the test's nonzero raw aggregate share
variances even where inference is unsupported. Test adequately replicated cohorts,
normalized periods and unaffected aggregates.

<a id="slice-15"></a>

## Slice 15 — Select the panel training sample once

**Addresses findings** Q4, F1 · **Depends on** 01

**Tier** 4 · **Estimated net LOC** −90 to −25 · **Verify** R H J

**Files touched** — [projection.rs](../../../finstack-quant/econ/src/forecast/projection.rs),
panel_forecast.rs, replay.rs, tests/forecast/quarterly_borrower.rs

**Rationale and invariants** — Borrow the decision snapshot for membership and selected
releases. Remove panel-specific rescans. Require outcomes before the origin and every
required predictor, including local `t−1`, at or after `start`. Reuse eligible raw rows
across pooled and within fits while keeping interactions, singleton removal and intercept
recovery model-specific. Preserve exits, holdouts, exact gaps and last-disclosure
projection rules.

**Bindings touched** — No signature change. Retained sample counts and forecasts can
change. Add a Juniper case on both hosts.

**Acceptance** — For September 30, 2025 with window 16 and start 8086, doubling debt
`r0.45.60` from 8085 must leave pooled, within and dynamic cash interest unchanged. A first
valid lag edit must still matter. Compare selected rows to an explicit hand-built design.
Test inactive, held-out and unseen borrowers.

<a id="slice-16"></a>

## Slice 16 — Enforce fiscal eligibility at every reconstructed slot

**Addresses findings** Q3, F3 · **Depends on** 01

**Tier** 4 · **Estimated net LOC** +15–65 · **Verify** R G H J

**Files touched** — [direct.rs](../../../finstack-quant/econ/src/forecast/direct.rs),
forecast_validation.rs, replay.rs, tests/forecast/quarterly_borrower.rs

**Rationale and invariants** — Extract one checked fiscal predicate for live decisions,
archive rows and simulated historical training dates. Use the actual fiscal ends even if
slot names change. Require cutoff before decision, decision inside its origin for forward
cases and a then-unpublished label. Allow a valid post-close pre-release estimate only at
horizon zero. Preserve the lag from filing to decision. Exclude invalid historical rows
with reasons and original calendar positions for bootstrap groups.

**Bindings touched** — Preserve existing input dates. Surface historical exclusions in fit
evidence and update generated records if needed.

**Acceptance** — At the August 8, 2025 filing review, move Q1 2024 FCF filing `r0.56.00` to
July 9. A July 7 macro revision cannot train a June 30 forward origin. Changing the
revision must not affect that excluded row. Check cutoff equality, on-time and unexpectedly
early filings, increasing calendar ends, legitimate post-close zero and out-of-range dates.

<a id="slice-17"></a>

## Slice 17 — Retain the direct fit's actual release evidence

**Addresses findings** C1 · **Depends on** 16

**Tier** 4 · **Estimated net LOC** +75–150 · **Verify** R G H J

**Files touched** — direct.rs, forecast.rs, replay.rs, forecast_validation.rs,
tests/forecast/quarterly_borrower.rs

**Rationale and invariants** — Return selected release references from historical lookups.
Attach compact direct-fit evidence to `ForecastFit`. Record current feature IDs, retained
origin, historical cutoff and decision, ordered feature IDs, filing anchor when applicable
and training label ID at the fitting cutoff. Preserve original calendar positions. Keep
`DecisionResult.source_ids` explicitly scoped to today's snapshot. Budget retained evidence
before allocation and share stable IDs when repeated.

**Bindings touched** — New typed evidence on direct fits. Support reconstruction using the
supplied release archive without copying it into each result. Update schemas, examples and
both hosts.

**Acceptance** — Hold the latest revision fixed and change the older `q56.0` vintage. The
legitimate P10 change must trace to that ID. Reconstruct features and labels by ID after
archive permutation, refit, compare coefficients and forecasts and fail clearly on a
missing required release. Check excluded rows, multiple horizons and cluster indexing.

<a id="slice-18"></a>

## Slice 18 — Use every published input in the ARIMA benchmark

**Addresses findings** Q9 · **Depends on** 11, 15

**Tier** 4 · **Estimated net LOC** +20–90 · **Verify** R H J

**Files touched** — projection.rs, ardl.rs, replay.rs, tests/forecast/quarterly_borrower.rs

**Rationale and invariants** — Select per-driver series from the snapshot. Build the
independent AR(1) path for each required name from its own consecutive observed history
within the window. Keep actual cells immutable and extend only unknown future cells.
Construct the borrower equation's lagged design and projection from its own required
columns. Confine complete multivariate rows to VAR fitting. A gap or failed unrelated
series cannot disable all equations.

**Bindings touched** — No new option. Compare actual driver values in the saved projection
as well as the resulting compounded levels.

**Acceptance** — For the October 27 decision, delay only rate `q62.2` past cutoff 20387.
Output `q62.0p` and cost remain 0.0239106661 and −0.0060465517. Q4 revenue must match the
no-delay run. Changing visible output to 10% must matter in both runs. Test an internal
gap, a revision and an equation that actually depends on rate.

<a id="slice-19"></a>

## Slice 19 — Carry crossed predictions through evaluation

**Addresses findings** Q12 · **Depends on** 01

**Tier** 4 · **Estimated net LOC** +25–80 · **Verify** R G H J

**Files touched** — [distribution.rs](../../../finstack-quant/econ/src/forecast/simulation.rs),
quantile.rs, replay.rs, evaluation.rs, scoring.rs, forecast_distribution.rs

**Rationale and invariants** — Use the fitted quantile crossing check once, with its
existing scale-aware tolerance. Transfer a validated crossing indicator to `ForecastPoint`
before dropping direct endpoints. Count affected rows once even with two adjacent
inversions. For raw external levels detect inversions once and combine with explicit
evidence without double counting. Preserve the median, the external marginal-score
convention, valid independent intervals and every denominator. Never fabricate suppressed
endpoints.

**Bindings touched** — Add the point evidence to wire, archive and examples. Define absent
evidence for ordinary point-only external submissions. Reject inconsistent markers,
including failed submissions marked crossed.

**Acceptance** — Use only dynamic and quantile on the review archive, no simulations,
scenarios or blends. Before other sampling fixes, 13 of 786 matched cases cross, three for
FCF. Keep a fixed scoring fixture for those cases. After sample corrections compare each
issuer and cohort total to the actual matched crossed rows. Test ties, missing levels,
declared plus raw crossing, two inversions and failed simulation.

<a id="slice-20"></a>

## Slice 20 — Verify external schedules and common cohort dates

**Addresses findings** Q14, F3 · **Depends on** 16

**Tier** 4 · **Estimated net LOC** +60–135 · **Verify** R G H J

**Files touched** — [evaluation.rs](../../../finstack-quant/econ/src/evaluation/forecast.rs),
forecast_distribution.rs, replay.rs, forecast_validation.rs, schema/series.rs

**Rationale and invariants** — Require an `origin_end` day on each schedule, sourced from
the decision or the external calendar. Validate origin and target ordinal-to-day mappings
together per issuer. Apply 16's fiscal rules to external and archived cases, including
monthly studies. Reject an impossible individual schedule. For cohort inference require
compatible mappings across issuers in both directions, group by physical dates and keep
ordinal distances for contiguous blocks. Retain descriptive scores with a reason for
incompatible support.

**Bindings touched** — Breaking schedule shape. Update archive, external evaluation
examples, fixtures, Python helpers, JS cases, typed calls and credit workflow callers
atomically.

**Acceptance** — Reject an h=1 decision 88 days after origin close even when target close
is still two days away. Shift one six-quarter issuer by one quarter. Require seven physical
dates and unsupported block inference under local or aligned labels. Check balanced
controls, calendar holes, conflicting ends, zero horizons and legitimate post-close cases.

<a id="slice-21"></a>

## Slice 21 — Resolve issue-time depth and test eligibility

**Addresses findings** Q13, F3 · **Depends on** 20

**Tier** 4 · **Estimated net LOC** +100–200 · **Verify** R G H J

**Files touched** — [replay.rs](../../../finstack-quant/econ/src/forecast/replay.rs), evaluation.rs,
scoring.rs, forecast_distribution.rs, tests/forecast/forecast_inference.rs

**Rationale and invariants** — Compute the last observable base from releases available at
creation, independently of decision-day `last_reported`. Use original external guidance
issue day, the rule evaluation cutoff for seasonal predictions and the frozen fit cutoff
for model projections. Keep the seasonal source date separately. A blend uses the longest
positive-weight contributor depth or unknown when support is missing. Carry base period and
release evidence sufficient for standalone validation. Include relevant base releases even
if outside requested targets. Avoid copying full histories per point.

**Bindings touched** — Expose base period and source ID on `ForecastPoint` when known, and
the tested depth or suppression reason in the summary. Validate supplied depth in Rust with
checked arithmetic. Reject explicit contradictions such as zero on a forward case and a
base published after issue. Unknown evidence keeps descriptive results with a reason. Share
one eligibility calculation between issuer accuracy, calibration and cohort bootstrap.

**Acceptance** — January 10 management guidance for 8103 has last published base 8098 and
observable distance five, while the September decision sees 8101. Do not infer the
provider's proprietary model order. Check missing depth, earlier issuance than release on
the close day, mixed-depth blends, stale guidance, too-short blocks, one-decision archive
equivalence, gaps and first versus latest releases. Apply the inference decision below
before accepting p-values.

### Inference decision for slice 21

The [reference test](../../../finstack-quant/econ/tests/forecast/forecast_inference.rs#L50)
sets issue time to the day before origin close and release to the day after
the relevant close. It assigns depth equal to fiscal horizon. With such dates
the origin outcome cannot be the last published base. Simply enforcing the
dates while requiring depth equal to fiscal horizon can remove positive-horizon
inference across the whole quarterly workflow.

1. **Correct the metadata first.** Define `h = target − origin` and
   `d = target − latest observable base at issue`. These are different
   distances. Validate `issued ≤ cutoff < decision` independently from the
   outcome release policy. A release visible at scoring cannot move a frozen
   base. A seasonal rule created today can use an older source without being
   backdated to the publication of that input.
2. **Preserve the existing reference.** Move the pure matched-loss calculations
   behind direct tests against [the R reference](../../../finstack-quant/econ/tests/golden/forecast_inference.R).
   Give the end-to-end cases realistic publication histories and an independent
   expected availability decision. Never edit dates merely to restore a p-value.
3. **Evaluate the proposed extension.** Keep [ECON-019](../../decisions/financial/econ/19-forecast-tests.md)
   suppression until the policy is decided. For positive, pre-close or closing
   forecasts with common verified depth, independently test using that depth
   for HAC lag support, sample size, calibration and the consecutive-origin
   adjustment. Compare against fresh independent calculations and simulated
   overlapping errors. The latest published base bounds the available
   information. A stale guidance date alone cannot establish the provider's
   prediction method or error law.
4. **Acceptance.** Explicitly document which comparisons can issue tests.
   Unknown or heterogeneous unsupported depth, post-close forecasts and
   horizon zero remain descriptive for ordinary inference. For cohort blocks
   require verified calendar alignment, balanced support and a block covering
   the largest required span in the comparison. Keep signed losses, counts,
   first/latest actuals and exclusion reasons regardless of test availability.
   Include a valid positive control for each supported method. If ordinary
   tests cannot apply to these borrower schedules, state that limitation
   explicitly in the examples and host docs.

<a id="slice-22"></a>

## Slice 22 — Qualify bridge uncertainty by available information

**Addresses findings** Q10 · **Depends on** 15, 16

**Tier** 4 · **Estimated net LOC** +55–140 · **Verify** R G H J

**Files touched** — [nowcast.rs](../../../finstack-quant/econ/src/forecast/nowcast.rs),
projection.rs, conditional.rs, tests/golden/vintages.R, tests/forecast/quarterly_borrower.rs

**Rationale and invariants** — Run the policy comparison below. For the proposed
conditional estimate, replay only genuinely available features at each historical cutoff.
Mask extra months to the current positions, match lag and eligible equation set, and skip
an unavailable required input. Respect growth's prior-quarter positions. Compute aligned
first-release errors across pending components with observed cells fixed. Report masks,
support periods and exclusions. Keep `min_errors` and explain insufficient support.

**Bindings touched** — Retain available point evidence when covariance is unavailable.
Withhold dependent paths requiring unsupported covariance. Expose the selected conditioning
basis and support without a new tuning switch.

**Acceptance** — Compare full availability, missing current-quarter months only, and all
lag-only history at period 8102. Hand-check a small replay's selected IDs, sample
covariance, positive semidefiniteness and zero observed rows. Exercise staggered releases,
two pending quarters, revisions and inadequate support. Do not set a required variance
multiplier from the original sensitivity experiment.

### Evidence required for slice 22

[ECON-025](../../decisions/financial/econ/25-bridge-nowcasts.md) specifies
matched month positions for fitting. Its covariance step rebuilds each
historical information set. These choices need not estimate the same quantity
when a current feed is unusually late.

Use the synthetic history to verify chronology and mechanics. Freeze the
rule on development dates before comparing out-of-sample errors by mask,
lag, support count and horizon. Compare empirical interval coverage, width,
tail breaches and the fraction of cases withheld. Show the number of independent
dates behind each statistic. No current-month information may enter an
earlier cutoff. Preserve zero variance for observations already released.

If calendar-slot uncertainty is selected, disclose when its historical masks
differ from today's and how many matched. If conditional uncertainty is
selected, never silently switch to the calendar-slot sample to fill a missing
covariance. In either case keep one documented estimator and a reason for
unsupported risk. The review's 10.5× and 187× sensitivity ratios compare
different input histories. They are not calibration targets.

<a id="slice-23"></a>

## Slice 23 — Make the baseline independent of unrelated scenarios

**Addresses findings** Q11 · **Depends on** 09, 22

**Tier** 4 · **Estimated net LOC** +35–95 · **Verify** R G H J

**Files touched** — [conditional.rs](../../../finstack-quant/econ/src/forecast/scenarios.rs),
projection.rs, distribution.rs, forecast_validation.rs, tests/forecast/quarterly_borrower.rs

**Rationale and invariants** — Keep the requested projection axis independent of the
longest restriction. Solve each scenario through its required horizon including distant
restrictions. Marginalize its conditioned mean and covariance to requested coordinates
before sampling. Preserve required unfinished quarters and intermediate recursions, common
random draws, fixed cells, residual-date alignment, stable driver order and failed-draw
counts. Bound working and retained dimensions separately.

**Bindings touched** — Keep restriction diagnostics available beyond the sampling horizon.
Check saved-path consumers and explain any changed array dimensions.

**Acceptance** — With September dynamic FCF +1, seed 20261214 and 199 replications, add
output −0.02 at +12. Baseline retained draws, P10, negative count and point must be
identical within a host. Repeat adding, removing, failing and reordering scenarios. Confirm
a relevant distant restriction can still change earlier conditional moments. Compare both
hosts and the independent conditional path fixture.

<a id="slice-24"></a>

## Slice 24 — Keep one forecast submission per row

**Addresses findings** F7 · **Depends on** 17, 18, 19, 20, 21, 23

**Tier** 4 · **Estimated net LOC** −130 to −35 · **Verify** R G H J P

**Files touched** — [forecast.rs](../../../finstack-quant/econ/src/forecast/engine.rs), replay.rs,
distribution.rs, combination.rs, schema/{registry,series}.rs

**Rationale and invariants** — Nest the scoring `ForecastPoint` once as
`ForecastRow.point`. Move shared identity, issue time, value or reason, depth, scoring
levels and crossing evidence to that point. Retain row-specific projections, peer rankings,
guidance deltas, draw statistics and diagnostic details outside it. Keep externally
supplied intervals distinct from deciles. Derive decile-based interval coverage from the
point when appropriate. Remove `ForecastRun.forecasts` and the parallel internal
accumulation. Continue accepting `ForecastPoint` in external evaluation and archives.

**Bindings touched** — Breaking Rust, Python and JS record change. Select `row.point` for
scoring, with no host calculation or new wrapper. Replace every duplicated field access,
including attribution, notebooks, examples, archive builders, benchmarks, schema fixtures,
browser workers and credit workflows in the same slice.

**Acceptance** — Require one point for every scheduled model including failed attempts,
identical scores, warnings, order, explanations and archive reruns against the corrected
pre-change reference. Compare compact bytes and peak memory with identical settings and
evidence. Original size was 19,708,499 bytes including a 4,512,729-byte scoring array.
Measure actual savings separately from added lineage.

<a id="slice-25"></a>

## Slice 25 — Index comparable forecast histories

**Addresses findings** F2 · **Depends on** 24

**Tier** 2 · **Estimated net LOC** −35 to +60 · **Verify** R H J P

**Files touched** — replay.rs, combination.rs, forecast_validation.rs, benches/econ.rs

**Rationale and invariants** — Replace the scan of every prior schedule per blend with a
chronological index keyed by issuer, target, unit, scenario, slot, post-close status and
horizon. Hold positions into borrowed archived or emitted points. Retain candidates by
period so an incomplete update cannot erase a complete one. Resolve actual releases at the
new cutoff under the selected policy. Preserve explicit excluded decisions and windows.
Recalculate comparison work bounds from candidate buckets and retained output. Keep a
worst-case bound.

**Bindings touched** — No wire change. Exercise both historical and fresh submissions.

**Acceptance** — Compare against a simple test-only exhaustive selector on permuted
histories with exits, revisions, duplicate attempts, incomplete updates and all blend
methods. Confirm single decisions and replay give identical weights. Measure candidate
visits versus 3,704,418 theoretical visits for the original example. Exercise 160 issuers ×
50 dates × six targets with one equal blend. Require that the old quadratic search estimate
alone no longer rejects this sparse case. Check separate deliberately oversized cases still
fail before allocation.

<a id="slice-26"></a>

## Slice 26 — Borrow simulated paths across equations

**Addresses findings** F4 · **Depends on** 23, 24

**Tier** 2 · **Estimated net LOC** −75 to +15 · **Verify** R H J P

**Files touched** — projection.rs, ardl.rs, distribution.rs, replay.rs, benches/econ.rs

**Rationale and invariants** — Delete per-equation map conversion of every draw. Borrow
contiguous driver rows by first quarter and width. Read immutable historical lags directly
and keep only recursive working values. Validate the frozen fit once at the simulation
boundary. Preserve validation for arbitrary caller-supplied fits and check every draw's
shape, shocks, arithmetic and missing values.

**Bindings touched** — No public change. Keep the evidence required for explanation and
failure counts.

**Acceptance** — On 35 decisions × two paths × 199 replications, share 13,930 macro draws
across target/model uses. Eliminate repeated map and whole-history clones. Compare draw
order, quantiles, exact scenario constraints, negative frequencies and failures against the
corrected baseline. Measure both short and long paths, with retained draws on and off.

<a id="slice-27"></a>

## Slice 27 — Reuse reduced-form VAR estimates

**Addresses findings** F5 · **Depends on** 09, 23

**Tier** 2 · **Estimated net LOC** −20 to +40 · **Verify** R H J P

**Files touched** — var.rs, conditional.rs, tests/series/var.rs, benches/econ.rs

**Rationale and invariants** — Expose the existing validated reduced form privately to the
conditional path. Reuse lag selection, innovations, covariance, coefficient ordering and
the shared stability check. Skip Granger tests, forecast reports, historical decomposition
and impulse-response tables that the conditional consumer discards. Keep all public `var`
diagnostics.

**Bindings touched** — No new export or second estimator. Preserve existing stable and
unstable outcomes.

**Acceptance** — Compare coefficients, selected lag, residual alignment, stability,
propagated mean, covariance and restrictions against the full VAR on matched histories.
Preserve existing VAR goldens and invalid-design rejection. Measure a larger multivariate
path and confirm unused reports are absent.

<a id="slice-28"></a>

## Slice 28 — Build one named design per quantile prediction

**Addresses findings** F8 · **Depends on** 19

**Tier** 2 · **Estimated net LOC** −15 to +25 · **Verify** R H P

**Files touched** — regression.rs, quantile.rs, tests/regression/quantile.rs, benches/econ.rs

**Rationale and invariants** — Validate names and input shape once per prediction. Borrow
intercept-free rows, otherwise form the augmented matrix once. Keep vector-specific
coefficient validation, checked workspace sizing, compensated fitted values and crossing
semantics. Reuse the existing prediction primitives.

**Bindings touched** — No signature or schema change. Exercise the other callers of shared
regression helpers.

**Acceptance** — Compare single, three and many quantiles including intercept-only cases,
missing rows, malformed saved coefficients, permuted names and crossed outputs. Confirm one
construction per input and unchanged numerical order. Benchmark wide matrices and rerun
robust and logit prediction controls.

## Slice dependency graph

Arrows show prerequisites. Each slice header gives the full list.
Only changes with overlapping owners or generated output need serialized
integration. Work against one revision when regenerating shared artifacts.

```text
01 → 02 → 07 → 08
01 → 03, 04, 05, 06, 10, 12, 13, 14
01 → 09 → 11 ─┐
01 → 15 ──────┴→ 18
01 → 16 → 17
        └→ 20 → 21
01 → 19 → 28
15 + 16 → 22
09 + 22 → 23 → 27
17 + 18 + 19 + 20 + 21 + 23 → 24 → 25
23 + 24 → 26
All slices → final acceptance
```

**First engineering batch.** Record 01 and isolate the two rank failures.
The host input fixes, fiscal-slot work and independent estimator controls
can proceed in parallel. If the bridge decision is pending, develop the
scenario-invariance tests against supplied moments without treating the bridge
policy as settled. Coordinate all changes to `replay.rs` and the wire registry.

## Final acceptance

### Quarterly borrower regression

Run the [Juniper example](../../../finstack-quant/econ/examples/quarterly_borrower.rs)
through all three public interfaces with the full input and as isolated
decisions plus prior archives. Use the same stable IDs even after input
permutations. Restore original order before interpreting position fields.

| Decision | Required check |
| --- | --- |
| September 30, 2025 | January Q4 FCF guidance is $10m, seasonal is $12m. The latest borrower quarter at review is Q2. Show issue-time evidence separately. Dates before the training window cannot affect lagged forecasts. |
| October 3 | Guidance is now $8m. The original September submission and source IDs remain frozen. A current-quarter estimate has horizon zero. |
| November 4 and December 30 | Revisions, news and refitting reconcile to the new projection. Peer selection, simulation and blended history use only eligible evidence. Replaying an isolated date reproduces frozen weights. |
| January 16, 2026 | Preserve a separate post-close pre-release estimate and suppress ordinary horizon inference. |
| February 10 and March 6 | First and revised FCF are $4m and $3m. September errors are +$6m and +$7m. October errors are +$4m and +$5m. A later actual changes scores and attribution, never the issued forecast. |

Also require common-sample scores for two and three or more models, identical
matched rows and exclusions across hosts, and consistent units, signs, ranks,
explanations, percentile denominators and failure counts. Reconcile planned
attempts to missing, failed, pending, matched and excluded records.
Store explanations for every changed golden value. Retain independent
reference computations and record method, inputs, tolerances, versions and
revision in the evidence inventory. A matching host result alone cannot
qualify a statistical method.

### Measurement and release checks

- Measure F2, F4, F5, F7 and F8 against their immediate corrected predecessors.
  Compare fixed seed, hardware, toolchain, data, retained evidence and output
  equivalence. Report timing uncertainty, peak memory, serialized bytes and
  the relevant visit or construction counts. Add the borrower workload to the
  WASM harness before comparing it. Keep resource guards and test their rejection
  behavior. If a run is noisy, report it as inconclusive.
- Before committing an individual slice, use `mise run slice-gate` after
  regeneration where required. For one uncommitted batch, use scoped checks
  and go directly to the final gate. Run the following once at plan completion,
  after G, H and J have been exercised on matching outputs.

```sh
mise run rust-test-crate -- finstack-quant-econ --slow
mise run rust-doc
mise run python-lint
mise run wasm-doc
mise run wasm-test --doctest
mise run all
```

- Verify public documentation, stub-to-runtime docstrings, typed consumer
  compilation and schema regeneration. Replay the three browser examples
  with the matching package. Record executed versions and any unrun checks.
  Close each review ID only when its positive and negative controls pass and
  its accepted policy is reflected in the relevant methodology note.

## Not in this plan

All 31 review IDs are included. The scope excludes new estimators, Julia
source porting, statement reconstruction, covenant decisions, borrower rating
policy, portfolio optimization and broad changes to shared serialization
or schema precision. The review used synthetic examples. Real borrower
performance is a separate validation exercise.

## What we expect at the end

One canonical Rust implementation with explicit unsupported-result semantics,
one retained key set for each fitted panel and one scoreable point per forecast
row. Keep the 37 computational names and the schema namespace unless an
explicitly reviewed change requires otherwise. The target is fewer duplicate
calculations and records with better evidence, without a target for net code
deletion.

## Next

Start with the evidence baseline and the IV and GMM controls. Review each
open statistical decision before implementing its affected policy. The
existing borrower and credit plans remain unchanged.
