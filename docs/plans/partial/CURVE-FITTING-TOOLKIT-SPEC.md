# Curve-fitting toolkit: penalized additive spread-curve fits

**Historical proposal.** The [implementation record](../complete/CURVE-FITTING-TOOLKIT-IMPLEMENTATION-PLAN.md)
and [completed solver follow-up](../complete/CURVE-FITTING-TOOLKIT-REMAINDER.md)
track delivered work. This move does not resolve the specification's disposition.

At proposal time, the owner decided on 2026-12-10 that
this is a new crate named `curve_fit` (D1, D2). Decisions D3 to D9
(section 11) still need the owner's agreement, and the items in section 12
need the methodology.

**Written:** 2026-12-10, against `710020b134` plus uncommitted work from
another session in the same tree. The files this spec cites were re-read with
that work applied.

**Revised:** 2026-12-10, after a review of the first draft. The mathematics
was checked by independent numerical experiments on synthetic data. Each
property the design relies on is a test in section 8.

**Re-checked:** 2026-12-12, against `master` at `f2bea7482b`. The statements
about the repo in sections 5.1, 5.7, 6, 7 and 9 were corrected. The fitting
design is unchanged. Two things did change: the `ModelSpec` constructor's
WASM twin in section 7, and decision D7, which now also covers the strict
loaders' return shape.

**Goal:** one Rust framework in which a generic spread-curve model (a smooth
base curve per cohort plus characteristic effects, fitted robustly and
optionally under order constraints) is a declarative `ModelSpec`. Alternative
curve methodologies become configurations of one fit path, and fitting and
serving evaluate the same design code.

**Not goals:** pricing from the curve; choosing hyperparameters (layer 3);
cleaning or filtering the input; converting units; fitting across dates;
matching an existing implementation bit for bit (D8).

## 1. Why

The workspace fits curves in three ways today, and none of them is a
cross-sectional statistical fit:

| Existing | What it does | Why it does not cover this |
| --- | --- | --- |
| `calibration` bootstraps and `ParametricCurveTarget` (`calibration/src/targets/parametric.rs`) | Price instruments until model quotes match market quotes; Nelson-Siegel by Levenberg-Marquardt | Needs instruments and a `MarketContext`; no penalties, robust loss or effects |
| `factor::credit::calibration` | Sequential peel of a credit hierarchy from issuer spread histories | Time-series betas and covariance, not a level curve at one date |
| `core::math::stats::ols`, `analytics::regression`, `features::neutralize` | Unweighted full-rank least squares by scaled SVD | No weights, penalties, robust loss or inequality constraints |

A generic spread curve answers a different question: given a universe of bonds
on one date, each with a spread, a duration and characteristics (rating, notch,
currency, region, sector), what is the benchmark spread for a bond of given
characteristics? The fit is a weighted, penalized, robust regression, and the
useful property is that many methodologies are the same optimization problem
with different ingredients.

The design follows a note supplied by the owner on 2026-12-10 that describes
the building blocks as Python protocols. This spec translates it to a
Rust-first design under this repository's rules. The note's sections 1 to 4
were available; what was not is listed in section 12.

## 2. The problem every block serves

For observations `i = 1..n` with response `y_i` and weight `w_i`:

```text
minimize over theta:

    sum_i w_i * rho(T(y_i) - eta_i; delta)
  + sum_j lambda_j * (theta - c_j)' P_j (theta - c_j)

subject to:   A theta >= b

where:        eta = H theta,     H = [H_1 ... H_M]

squared:      rho(r) = r^2
huber:        rho(r; delta) = r^2                       if |r| <= delta
                              2 delta |r| - delta^2      otherwise
```

| Symbol | Meaning | Owned by |
| --- | --- | --- |
| `T` | Transform of the response (identity or log) | `ResponseSpec` |
| `H_m` | Design columns of term `m` | `Term` |
| `P_j`, `c_j`, `lambda_j` | Penalty matrix, its center and its weight | `Penalty` |
| `A`, `b` | Linear inequality constraints across all coefficients | `ConstraintSpec` |
| `rho`, `delta` | Loss and its threshold, set from the residual scale | `Loss` |
| `lambda` and later decay parameters | Hyperparameters | `Search` |
| Knots | Fixed when a term is prepared | `Knots` |
| `w_i` | Observation weights after the weight scheme | `Weights` |

The loss has no factor of one half. With this scaling the normal equations of
section 5.6 hold with `lambda` exactly as configured; the other convention
changes every effective penalty weight by a factor of two.

The prediction is **linear in `theta`** once the knots and hyperparameters are
fixed. That one assumption is what makes the blocks interchangeable: every
term contributes columns, every penalty a quadratic form, every constraint
rows of `A`, and one solver handles all of them.

## 3. Where it lives

### 3.1 What decides the placement

1. **Dependencies.** The toolkit needs `core` (the table envelope, errors,
   Cholesky, contract loading, schema registry) and `nalgebra`. It needs
   nothing from `cashflows`, `models` or any valuations crate.
2. **It prices nothing.** No `Instrument`, no `MarketContext`, no calendars or
   day counts. Inputs are columns; outputs are coefficients and tabulated
   curves. The only date is the as-of label a published curve carries.
3. **Rebuild cost.** An edit should not rebuild crates that do not use it.
4. **Bindings.** The spec is a wire contract and the fit is exposed to Python
   and WASM, so the crate needs its own schema registry and namespace.

### 3.2 Candidates

| Crate | Does its "Owns" sentence cover this? | What an edit rebuilds | Verdict |
| --- | --- | --- | --- |
| `core` | No. A model framework is domain behavior, not a primitive; [ADR 0002](../../decisions/architecture/0002-crate-boundaries.md) treats moving it there as an architectural change | Every crate | Rejected |
| `calibration` | By name only. It calibrates by pricing instruments and depends on `valuations/core`, `rates`, `credit`, `cashflows`, `models` | `attribution`, `scenarios`, `portfolio`, bindings | Rejected: three valuations crates of dependency the toolkit never uses |
| `models` | No. Holds pricing kernels; every valuations crate depends on it | The whole pricing stack | Rejected, for the reason `factor` was split out of it |
| `analytics` | Partly ("regression"), but its subject is performance and risk statistics over return series | `factor`, `attribution`, `scenarios`, `portfolio`, bindings | Rejected |
| `factor` | Adjacent (credit hierarchy), but a level curve is not a factor model | `attribution`, `scenarios`, `portfolio`, bindings | Rejected; a future consumer, not the owner |
| `features` | No. Its contract is row-aligned column transforms with no domain type | Umbrella and bindings only | Runner-up |
| **New leaf crate** | Yes, by construction | Umbrella and bindings only | **Chosen** |

### 3.3 Decision

Add `finstack-quant/curve_fit`, package `finstack-quant-curve_fit`, depending on
`finstack-quant-core` only. It is re-exported as `finstack_quant::curve_fit`,
bound as `finstack_quant.curve_fit` in Python and as the `curve_fit` namespace
of the WASM facade (facade namespaces are snake_case, as `statements_analytics`
is).

The owner chose the crate name `curve_fit`. Using that one token for the
directory and the package suffix as well is this spec's reading of the
decision. The other multi-word crates hyphenate both (`statements-analytics`),
so `finstack-quant/curve-fit` with package `finstack-quant-curve-fit` is the
alternative if the name was meant for the module and namespaces only.

`features` is the structural template: a bindings-facing leaf on `core` plus
`nalgebra`, with a `schema.rs` registry, a schema-generator binary, one
consolidated integration-test binary and Criterion benches.

The dependency line in `ARCHITECTURE.md` becomes:

```text
core → analytics, arrow-interchange, cashflows, covenants, curve_fit, features, margin
```

**Considered and not chosen: a `fit` module inside `features`.** Same dependencies and the same
rebuild cost, and it avoids the registration sites of section 9. It loses
because the toolkit is a different kind of thing: `features` promises that
"outputs preserve input order and length" and that it has no domain type,
while this is a stateful estimate (fit, then predict or serve later) with its
own persisted contracts and, in layer 2, a quadratic program.

**What stays out of `core`.** The spline basis and the weighted median are
domain-free numerics, like `BrentSolver` and `ols`, and could live in
`core::math`. They start private in the new crate: they have one consumer, and
a `core` edit rebuilds the workspace. Promote one only when a second crate
needs it.

**Future consumers, not part of this spec.** Turning a `PublishedCurve` into
market data for spread pricing belongs in a crate that already depends on the
valuations crates and would depend on `curve_fit`; never the reverse.

## 4. Translating the source design

| Source | Here | Why |
| --- | --- | --- |
| `Protocol` classes (`Term`, `Loss`, `HyperSearch`, ...) | Closed serde-tagged enums, `deny_unknown_fields`, snake_case tags | "A model is data": the spec is a wire contract ([ADR 0012](../../decisions/standards/0012-serialized-contracts.md), [`CONTRACTS.md`](../../CONTRACTS.md)); persisted types are centrally defined ([ADR 0024](../../decisions/architecture/0024-explicit-extension-boundaries.md)); no extension mechanism without a current need ([ADR 0037](../../decisions/standards/0037-simple-modular-implementation-and-reuse.md)) |
| DataFrame input | `core::table::TableEnvelope` | It is the workspace's columnar surface; Rust has no DataFrame type |
| `pd.Series` outputs | `TableEnvelope` views | Same |
| Dataclass defaults (`gap=0.0`, thresholds, iteration caps) | Required fields | Tolerances and budgets are explicit and validated, as the core solvers require (`INVARIANTS.md` §1.13) |
| `SparseMatrix` | Dense design per cohort in layer 1; row-sparse storage arrives with joint fits in layer 2 | The natural cubic knot-value basis is dense (every basis function is non-zero across the whole knot range), and no sparse dependency exists; see section 5.6 for the size envelope |
| Two solvers behind an interface | Two private functions; the spec selects by having constraints or not | No public trait for two implementations |
| Unit `bp` | A caller-declared unit label | The toolkit never converts units; it carries the label to the output |
| `ResponseTransform`, `HyperSearch`, `WeightScheme`, `KnotPolicy` | `ResponseSpec`, `Search`, `Weights`, `Knots` | Short canonical names that read the same in Rust, Python and WASM. `Response` alone would shadow TypeScript's global of that name in the published declarations |
| `Constraint` | `Comparison`, inside the `ConstraintSpec` enum | Wire type names are global across crates, and `Constraint` is already a `portfolio` wire type and host-type key |

### 4.1 Where each source item lands

Every item the source lists, by the layer of section 10 that delivers it.

| Source block | Layer 1 | Layer 2 | Layer 3 | Not built |
| --- | --- | --- | --- | --- |
| `ResponseTransform` | Identity | | Log and its bias correction | |
| `Term` | Natural cubic spline; categorical | `scope` | B-spline; parametric; numeric; interaction; tensor | Random effect; kernel; `in_benchmark`; `design` derivatives |
| `Penalty` | Integrated curvature; ridge | | Coefficient differences; distance to a reference vector | Maturity-varying curvature; `rank` (only REML reads it) |
| `Constraint` | | Values, `ge` and `eq`, hard; ordered ladder | Monotone surface | Slope and curvature (`deriv`); soft (`slack_penalty`) |
| `Loss` | Squared; Huber with a scale-adaptive threshold | | Huber with a fixed threshold; Tukey biweight, staged | Quantile |
| `Solver` | Reweighted least squares | Quadratic program | | Slack variables; warm start; coefficient covariance output |
| `HyperSearch` | Fixed | | Grouped cross-validation | GCV; REML |
| `WeightScheme` | Raw; effective sample size | | | |
| `KnotPolicy` | Fixed; support-based once N1 is supplied | | Quantile-based | |
| `CoefficientIndex` | | The named coefficient layout | | |
| `Adjustment` | | | | The whole stage, isotonic repair included |
| `FittedModel` | Fit and predict | | Slicing a pooled fit into per-cohort curves | |
| `PublishedCurve` | Curve rows, effect rows, serving | | Refined-grid tabulation for bases that are not exact | Rolldown, until N7 defines it |
| `Diagnostics` | Convergence, sample size, degrees of freedom, sign, tabulation error | Order violations; binding rows | | |

## 5. Design

Names and field lists below fix the shape. Exact signatures are settled in the
slice that adds them.

### 5.1 Entry points

```rust
pub fn fit(spec: &ModelSpec, data: &TableEnvelope) -> Result<FittedModel>;

impl FittedModel {
    pub fn predict(&self, data: &TableEnvelope) -> Result<Vec<f64>>;
    pub fn publish(&self, as_of: Date) -> Result<PublishedCurve>;
    pub fn get_diagnostics(&self) -> &Diagnostics;
}

impl PublishedCurve {
    pub fn value(&self, query: &CurveQuery) -> Result<f64>;
    pub fn get_curve_rows(&self) -> Result<TableEnvelope>;
    pub fn get_effect_rows(&self) -> Result<TableEnvelope>;
}
```

- `predict` returns values on the published scale, one per input row.
- `publish` takes the date of the fitted universe. It is a label on the
  artifact; the toolkit does no date arithmetic.
- `CurveQuery` names a cohort, a point `x` and a map from term name to level.
  A categorical term the map omits contributes zero, which is the cohort's
  average mix, so an empty map asks for the base curve.
- `ModelSpec` and `PublishedCurve` each have a strict loader,
  `from_slice_strict(bytes, &LoadLimits)`, returning the value with a
  `ValidationReport` or a `core::contract::ContractError`, as the instrument
  and calibration envelopes' loaders do. `FinancialModelSpec`'s loader
  returns the value alone; D7 settles which shape these two take.
- Every other error is `finstack_quant_core::Error`; the crate defines no
  error type of its own, as `features` does not. Section 5.10 maps each
  failure to its kind.

### 5.2 Data contract

- The input is a `TableEnvelope`. The spec names every column it reads; other
  columns are ignored.
- A numeric column (response, weight, spline `x`) is `Float64` or
  `NullableFloat64`. A categorical or cohort column is `String` or
  `NullableString`. Any other type is rejected for a column the spec reads.
- A nullable column is accepted because `TableEnvelope::from_json_rows` always
  builds one. An actual null in a column the spec reads is a validation error.
- A non-finite number, a non-positive weight or an empty level string is a
  validation error naming the column and the first offending row. Callers
  filter before fitting; the toolkit drops nothing silently.
- The whole table is validated before any cohort is fitted.
- The fit is a deterministic function of the table as given, row order
  included (row order fixes the order of floating-point accumulation and
  breaks ties in the weighted median).

### 5.3 The spec

```rust
pub struct ModelSpec {
    pub schema: ModelSpecSchema, // "finstack_quant.curve_fit_spec/1"
    pub cohort: Cohort,          // tag "mode": independent | pooled
    pub response: ResponseSpec,  // column, transform, unit label
    pub weights: Weights,        // tag "kind": raw | effective_sample_size
    pub terms: Vec<Term>,        // tag "kind": spline | categorical
    pub loss: Loss,              // tag "kind": squared | huber
    pub search: Search,          // tag "kind": fixed
    pub control: SolveControl,   // tolerance, max_iterations, min_pivot
}
```

Layer 2 adds the `joint` cohort mode and a required `constraints` field
(section 5.8); an empty list means none.

The layer-1 configuration, one independent fit per rating. Column names and
numbers are illustrative, not a calibrated model:

```json
{
  "schema": "finstack_quant.curve_fit_spec/1",
  "cohort": {
    "mode": "independent",
    "column": "rating",
    "levels": ["AAA", "AA", "A", "BBB", "BB", "B"]
  },
  "response": { "column": "spread", "transform": "identity", "unit": "bp" },
  "weights": { "kind": "effective_sample_size", "column": "weight" },
  "terms": [
    {
      "kind": "spline", "name": "base", "x": "duration",
      "basis": "natural_cubic",
      "knots": { "kind": "fixed", "values": [1, 2, 3, 5, 7, 10, 15, 20] },
      "penalties": [{ "kind": "curvature", "weight": "lambda_s" }]
    },
    {
      "kind": "categorical", "name": "currency", "column": "currency",
      "unseen": "error",
      "penalties": [{ "kind": "ridge", "weight": "lambda_a" }]
    }
  ],
  "loss": { "kind": "huber", "multiple": 1.345, "floor": 2.0, "burn_in": 5 },
  "search": {
    "kind": "fixed",
    "values": {
      "lambda_s": { "per_cohort": { "AAA": 10.0, "AA": 10.0, "A": 5.0,
                                    "BBB": 5.0, "BB": 2.0, "B": 2.0 } },
      "lambda_a": { "scalar": 5.0 }
    }
  },
  "control": { "tolerance": 1e-8, "max_iterations": 100, "min_pivot": 1e-10 }
}
```

Rules that hold for every spec:

- `cohort.levels` declares the cohorts and their order. Results, diagnostics
  and published rows follow it. A cohort value in the data that is not
  declared is an error. `pooled` mode has one cohort and a required `label`
  that names it in every output.
- **Exactly one term carries the level, and in layers 1 and 2 it is the one
  spline.** The spline basis sums to one, so a second spline would be exactly
  collinear with the first, and a spec with no spline has no level. Either is
  a validation error. Layer 3 adds other level-carrying terms and centers any
  further smooth term, as a categorical is centered.
- Term names are unique. A hyperparameter key that a penalty references but
  `search` does not supply, or that `search` supplies and nothing reads, is an
  error (strict, as `features` operation parameters are).
- A `per_cohort` value must cover exactly the declared cohorts.
- Maps in the spec are ordered by key, so equal specs serialize to equal bytes.

### 5.4 Terms

A term is one additive component of `eta`. Internally each variant provides
three operations, and `prepare` is the only one that looks at training data:

| Operation | When | Result |
| --- | --- | --- |
| `prepare(training rows, weights)` | Once per cohort | A frozen `TermState`: knots, supported range, levels, shares |
| `design(state, rows)` | Fitting, prediction, constraint expansion, serving checks | Design rows, one per input row |
| `expand(state, coefficients)` | Publishing | Named published values, e.g. one per level |

`design` gives the same columns for training rows and for new rows. Fitting,
prediction and (in layer 2) constraints all call it, which is what makes
calibration and serving one code path.

**`Term::Spline`, natural cubic basis.** The coefficients are the curve's
values at the knots (the cardinal basis), so a coefficient is directly a
published curve point.

- The basis sums to one, so the spline carries the cohort's level and the
  model has no separate intercept.
- **One extrapolation rule for every caller.** `prepare` records the cohort's
  supported range (N5), and `design` clamps `x` to it before evaluating the
  basis. Training rows lie inside the range, so the clamp never changes a
  fit. Prediction, constraint rows and serving therefore see the same curve:
  the natural spline inside the range, which is linear between a boundary
  knot and a range end beyond it, and flat outside the range. There is no
  `extend` field until a second behavior exists.
- The curvature penalty is the exact integral of the squared second
  derivative, `theta' K theta` with `K = Q R^-1 Q'` in the notation of Green
  and Silverman (1994, chapter 2). Its rank is the knot count minus two, and
  the functions it does not penalize are the constants and the straight
  lines.
- `Knots::Fixed` takes the knots as given: finite, strictly increasing and at
  least three. `Knots::Support` selects from candidates by the cohort's data
  support. Its rule is item N1, and it ships in its own slice once the rule
  is supplied.

**`Term::Categorical`, weighted sum-to-zero coding.** With `s_l` the weighted
share of level `l` among the cohort's training rows, the level effects satisfy
`sum_l s_l * alpha_l = 0`. The constraint is a reparameterization inside the
term (`alpha = Z beta`), so the solver never sees an equality constraint.

- Levels are ordered lexicographically. The dependent level is the one with
  the largest share, ties going to the lexicographically first, so the
  reparameterization never divides by a thin level's share.
- A ridge penalty acts on all level effects, `beta' Z'Z beta`, so the fitted
  effects do not depend on which level is dependent. A ridge on the free
  coefficients alone would not have that property.
- `expand` returns every level's effect. A term with a single level has no
  free coefficient and publishes an effect of zero for it.
- `unseen` is required and says what a level absent from training means at
  prediction: `error`, or `zero` (the cohort's average mix).
- Two categoricals where one is nested in the other (a currency inside a
  region) are identified only through their ridge penalties.

Because every categorical is centered on the cohort's own mix, the base curve
is the curve of a bond with the cohort's average characteristics. Two cohorts
with different mixes therefore have base curves that are not like for like
(section 5.8, D9).

### 5.5 Penalties, weights and hyperparameters

- A term carries a list of penalties, because later terms need more than one
  (a surface has one per direction). Layer 1 has `curvature` and `ridge`.
- `Search::Fixed` supplies each hyperparameter as one scalar or one value per
  cohort. A value is finite and not negative; zero switches the penalty off.
  Production uses fixed values chosen offline.
- `Weights::Raw` uses the column as given, with no rescaling.
  `Weights::EffectiveSampleSize` rescales each cohort's weights to sum to the
  cohort's effective sample size (item N2). Either scheme is applied per
  cohort, in a joint fit too.
- **A penalty weight is not scale-free.** The data term scales with the
  weights, so multiplying every weight by `c` has the effect of dividing every
  `lambda` by `c`. The curvature penalty integrates over `x`, so its `lambda`
  has units of weight times `x` cubed. A `lambda` chosen for
  effective-sample-size weights and `x` in years is wrong for raw notional
  weights or `x` in months.

### 5.6 Solving

With no constraints, the fit is penalized iteratively reweighted least
squares. With squared loss it is the first solve alone.

```text
z      = T(y)
theta  = solve(omega = 1)                      # squared-loss start
sigma  = scale(z - H theta)                    # per cohort

for k = 1 .. control.max_iterations:
    r      = z - H theta
    delta  = max(loss.floor, loss.multiple * sigma)
    omega  = min(1, delta / |r|)
    theta' = solve(omega)
    if k <= loss.burn_in:
        sigma = scale(z - H theta')            # still adapting
    else if change(theta, theta') <= control.tolerance:
        stop: converged
    theta = theta'

solve(omega):
    (H' W Omega H + sum_j lambda_j P_j) theta
        = H' W Omega z + sum_j lambda_j P_j c_j
```

**The scale is frozen after `burn_in` reweighted solves, and the stop test
runs only after the freeze.** Re-estimating the scale at every iteration is
not a descent method and can settle into a cycle between two scales on a
small cohort. With the scale fixed, the rest of the loop minimizes one convex
function with one minimum. `burn_in = 0` takes the scale from the
squared-loss residuals and never updates it. `burn_in` must be below
`max_iterations`. The answer depends on `burn_in`, so it is part of the model,
not a numerical setting.

`scale`, `floor`, the convergence measure `change` and the freeze are this
spec's reading of the source; each is written out under N3 and N4 in section
12 and must be confirmed against the methodology before fixtures are frozen.

Numerics:

- **Dense design per cohort.** A cohort has tens of coefficients, and the
  knot-value basis has no zero entries to exploit. The design and the Gram
  matrix `H' W Omega H` are dense.
- **Scaling.** The system is scaled symmetrically by the diagonal of the
  penalized matrix at `omega = 1`, so that matrix has a unit diagonal. The
  scaling is computed once per cohort and kept for every later solve. It is
  an exact change of variables, and coefficients are reported in original
  units.
- **Factorization.** `core::math::linalg::cholesky_decomposition` and
  `cholesky_solve`. No jitter and no pseudo-inverse are applied
  (`INVARIANTS.md` §1.14).
- **Identifiability is checked, not assumed.** The core routine rejects a
  negative pivot, or a factor diagonal below `1e-10` in its own scaled units,
  which is a pivot below `1e-20`. Rounding routinely leaves an exactly
  singular matrix with a pivot near `1e-16`, so the routine alone returns
  meaningless coefficients for a cohort the data cannot identify. Two checks
  close the gap:
  1. At `prepare`: a cohort with fewer than two distinct `x` values under a
     curvature penalty is not solved. Two distinct values are what the
     penalty's unpenalized straight line needs.
  2. At every solve: if the core routine rejects the scaled matrix, or its
     smallest pivot is below `control.min_pivot`, the cohort is not solved
     further.

  Either gives the cohort outcome `unidentified` with the failing check
  named. The value of `min_pivot` in the example is a proposal; slice 3
  calibrates it on synthetic cohorts on both sides of the threshold.
- **Why normal equations.** The accepted Levenberg-Marquardt contract replaces
  normal equations with pivoted QR (`INVARIANTS.md` §1.13). Here the Gram matrix is
  needed anyway: layer 2's quadratic program is stated in it, and the
  effective degrees of freedom are a function of its factor. A test compares
  the solve with an augmented least-squares SVD reference (section 8).
- **Size envelope.** A cohort has tens of coefficients; a joint fit over all
  cohorts has hundreds. Dense factorization is comfortable there. A term with
  thousands of levels (an issuer effect) is what would break the envelope and
  is the trigger for evaluating a sparse factorization. A Criterion bench in
  slice 3 measures the actual limit
  ([ADR 0040](../../decisions/standards/0040-measured-performance-decisions.md)).

Outputs of a solve: coefficients, final robustness weights, the frozen scale
and threshold, the iteration count, the smallest scaled pivot, the outcome,
and the effective degrees of freedom `trace((H' W~ H + P)^-1 H' W~ H)` with
`W~ = W Omega` at the final reweighting weights. Other weight conventions give
slightly different degrees of freedom under a robust loss; this one is the
definition here.

**Outcomes are not errors.** Following the pattern of the core least-squares
solver (§1.13), an invalid spec or invalid data is an error, while what the
data of one cohort cannot support is a per-cohort outcome recorded in
`Diagnostics`:

| Outcome | Meaning |
| --- | --- |
| `converged` | The stop test passed after the freeze; under squared loss, the single solve succeeded |
| `not_converged` | The iteration budget ran out |
| `unidentified` | An identifiability check failed; the outcome names it |
| `no_data` | A declared cohort has no rows |

`publish` emits converged cohorts and lists every other cohort with its
outcome, so nothing is dropped silently and one thin cohort does not fail the
run. A fit in which no cohort converges still returns. `predict` errors for a
row whose cohort has no converged fit.

### 5.7 Results and serving

**`FittedModel`**: the spec, per-cohort term states, coefficients and
diagnostics. It predicts for any rows. It is an in-memory result with table
views; it becomes a persisted contract only when a consumer needs to store
fits (D7).

**`Diagnostics`**, per cohort: outcome, iteration count, observation count,
sum of weights, effective sample size, effective degrees of freedom, frozen
scale and threshold, smallest scaled pivot, and two numbers measured on a
check grid that subdivides every node interval of the tabulated curve:

- the smallest curve value, which is the source's "sign" diagnostic (a
  negative value flags a curve that goes below zero);
- the tabulation error, the largest difference between the served value and
  `predict`. For the natural cubic basis it is at rounding level, and a test
  bounds it.

Layer 2 adds the constraint diagnostics of section 5.8.

**`PublishedCurve`**: the served object and a persisted contract.

```rust
pub struct PublishedCurve {
    pub schema: PublishedCurveSchema,   // "finstack_quant.curve_fit_published_curve/1"
    pub as_of: Date,                    // date of the fitted universe
    pub spec: ModelSpec,                // the configuration that produced it
    pub cohorts: Vec<PublishedCohort>,  // every declared cohort, declared order
}

pub struct PublishedCohort {
    pub cohort: String,
    pub summary: CohortSummary,         // outcome, counts, degrees of freedom, scale
    pub curve: Option<CohortCurve>,     // None unless the outcome is `converged`
}

pub struct CohortCurve {
    pub x_min: f64,                     // supported range: serving clamps x to it
    pub x_max: f64,
    pub nodes: Vec<CurvePoint>,         // x ascending, value in published units
    pub effects: Vec<Effect>,           // term order, then level order
}
```

It follows the pattern of the nearest persisted calibrated artifact,
`CreditFactorModel`: a typed `schema` marker that deserialization rejects when
wrong, an `as_of` date, the producing configuration, and no map with
unordered iteration, so equal inputs serialize to equal bytes. To that it
adds a strict loader with `LoadLimits`, which `CreditFactorModel` no longer
has. The embedded spec is what makes the artifact servable on its
own: serving reads the response transform, the unit label and each term's
`unseen` policy from it.

The two table views reproduce the source's row layout for stores that keep
rows:

| View | Columns | Content |
| --- | --- | --- |
| `get_curve_rows` | `cohort`, `x`, `value` | Every node of every published cohort |
| `get_effect_rows` | `cohort`, `term`, `level`, `value`, `unit` | Every published categorical effect; `unit` is the response's unit label, or `log_ratio` under the log transform |

A `PublishedCurve` is not rebuilt from the row tables: they do not hold the
supported range, the transform or the `unseen` policies. This departs from
the source, where serving needs only the stored rows. A consumer that serves
from the two tables alone, by natural cubic interpolation of the curve rows
and flat outside them, gets the same values as `value` when every knot lies
inside the supported range, the transform is `identity` and no query names an
unseen level. Outside those cases it needs the published object (D7, N9).

**Nodes.** A cohort's nodes are all of its knots plus the two ends of its
supported range. A range end closer to a knot than `1e-6` of the node span is
not added, because two nearly coincident nodes make the interpolation
ill-conditioned and an exactly coincident pair divides by zero; the knot
stands in for it and the exact end stays in `x_min` or `x_max`. The tolerance
is a proposal (N6).

**Serving** needs only the published object, never the training data:

1. Find the cohort. An unpublished cohort is an error carrying its outcome.
2. Clamp `x` to `[x_min, x_max]`.
3. Evaluate the natural cubic interpolant through the nodes at the clamped
   `x`, on the fitting scale: under the log transform the interpolant runs
   through the logs of the node values.
4. Add the effects of the levels the query names. A level the cohort did not
   see follows the term's `unseen` policy.
5. Apply the inverse transform.

For `identity` this is base plus the sum of effects; for `log` it is base
times `exp` of the sum, the source's two combination rules.

The interpolation in step 3 is the same basis code `Term::Spline` uses for
fitting, with the nodes as knots, and it reproduces the fit exactly. The
fitted curve is a natural cubic spline on the knots and linear beyond them.
The nodes contain every knot, and each outermost node is either a boundary
knot or a point on a linear tail, so the fitted curve meets the natural end
conditions on the node set and is the unique natural cubic interpolant of its
own node values. This holds wherever the range ends fall. Nodes outside the
supported range (fixed knots beyond a cohort's data) are interpolation nodes
only: the clamp means the curve is never served there.

Interpolating on the fitting scale matters for the log transform, where a
natural cubic through the published values is not the fitted curve.
`core::math::interp` is not used: `InterpStyle` has no natural cubic in value
space, and `PiecewiseQuadraticForwardStrategy` is a natural cubic in
log-discount space that requires positive values.

The source says the served curve is "flat outside the tabulated range". That
is the rule above whenever every knot lies inside the supported range. When
fixed knots lie beyond a cohort's data the two differ, and this spec goes
flat at the end of the data, not at the last knot (N5).

The source also has the served object compute rolldown; its definition is
item N7.

### 5.8 Layer 2: joint cohorts and order constraints

**Cohort modes.** `independent` runs one fit per cohort. `joint` puts all
cohorts into one problem with one coefficient vector; a `CoefficientIndex`
names its layout by (cohort, term, coefficient). Each term gains a `scope`:
`per_cohort` gives one coefficient block per cohort, `shared` one block for
all. The one spline of section 5.3 is `per_cohort` or `shared`, never both. A
hyperparameter of a `shared` term takes a scalar; a `per_cohort` value for it
is a validation error. Design rows are stored per cohort block from here on,
which is where row-sparse storage starts to pay.

With every term `per_cohort` and no constraints, a joint fit reproduces the
independent fits: to rounding under squared loss, and to a stated multiple of
`control.tolerance` under a robust loss. The multiple is above one because
the stop test bounds the last step, not the distance to the fixed point, and
a joint fit applies one test to all cohorts. The residual scale is still
estimated per cohort, so one rating's dispersion never sets another's
threshold.

The per-cohort outcomes of section 5.6 are defined for independent fits. What
a joint fit does with a cohort that fails an identifiability check, and
whether a ladder then links its two neighbors directly, is item N12.

**Constraints compare hypothetical bonds, not coefficients.**

```rust
pub enum ConstraintSpec {            // tag "kind": compare | ordered_ladder
    Compare(Comparison),
    OrderedLadder(OrderedLadder),    // expands into plain `Compare` items
}

pub struct Comparison {
    pub name: String,
    pub high: Side,                  // the side that must not be smaller
    pub low: Side,
    pub grid: Grid,
    pub relation: Relation,          // ge | eq
    pub gap: f64,                    // minimum difference, fitting scale
}

pub enum Side {                      // tag "kind": row | constant
    Row(RowTemplate),                // a hypothetical bond
    Constant { value: f64 },         // a fixed number on the fitting scale
}

pub struct RowTemplate {
    pub cohort: String,
    pub effects: Vec<TemplateEffect>, // one per categorical term, none defaulted
}

pub struct Grid {
    pub column: String,              // the spline's x column
    pub points: GridPoints,          // tag "kind": fixed | stepped
    pub pairing: Pairing,            // same | consecutive
}

pub struct OrderedLadder {
    pub name: String,
    pub across: Vec<String>,         // cohorts, tightest first
    pub within: Option<OrderedLevels>, // a categorical term and its levels, tightest first
    pub others: Vec<TemplateEffect>, // how every other categorical term enters
    pub grid: Grid,
    pub gap: f64,
}
```

The framework expands both sides over the grid into synthetic rows, calls the
model's own `design` on them and subtracts. A constant side contributes its
value in place of a design row:

```text
pairing same:          [h(high, x_j)   - h(low, x_j)] theta >= gap
pairing consecutive:   [h(high, x_j+1) - h(low, x_j)] theta >= gap
```

A constraint therefore never needs a term's internals, and because `design`
clamps each side to its own cohort's range, a row always compares the values
that will be served. One mechanism covers the cases the source lists:

| Constraint | High | Low | Grid |
| --- | --- | --- | --- |
| Rating order of base curves | The wider rating | The tighter rating | Stepped, `same` |
| Notch ladder | Tightest notch of the wider rating | Widest notch of the tighter rating | Stepped, `same` |
| Notch order within a rating | The wider notch | The adjacent tighter notch | One fixed point, `same` |
| Monotone curve | One bond | The same bond | Any points, `consecutive` |
| Non-negative curve | The bond | Constant zero | Any points, `same` |
| Pin to a known value | The bond | Constant value | Relation `eq` |

- Constraints are built after terms are prepared, because a grid depends on
  each cohort's supported range.
- **Grids.** `fixed` uses the listed points. `stepped` generates them over
  the `overlap` or the `union` of the two sides' supported ranges: the ends,
  every knot of either side inside, and points every `step`. Including the
  knots matters, since an order can hold on a coarse grid and fail between
  its points. An empty overlap gives no rows and is reported, not raised.
  The source's ladder uses an overlap grid. Only `union` also orders the
  served curves past the end of the shorter cohort's range, where that
  cohort is served flat; which one the production ladder uses is part of D9.
- **Template effects.** Each categorical term enters a template in one of
  three stated ways: `average` (zero, the term's own centering mix), `level`
  (a named level) or `mix` (declared shares summing to one). A declared mix
  is a weighted sum of level effects and so stays linear for `per_cohort`
  terms too. At `average`, two cohorts with different mixes are not compared
  like for like: a pair of ratings that is correctly ordered bond for bond
  can have base curves in the wrong order, and forcing those apart distorts
  both. Which form the production ladder uses is D9.
- `OrderedLadder` expands into plain constraints for a pair of nested ordered
  factors: adjacent levels of the inner factor inside each cohort, and the
  tightest inner level of each cohort against the widest of the cohort before
  it. Both orders are declared in the ladder itself, because `cohort.levels`
  is an output order and a categorical's levels sort lexicographically.
  Nothing in it is specific to ratings.
- Enforcement holds exactly at the grid points and approximately between
  them. `Diagnostics` reports, for every constraint, the largest violation of
  the served curves on a finer grid over the union of the two ranges.
- Constraints are linear on the fitting scale. Under the log transform an
  order on the fitting scale is the same order on the published scale, and
  positivity needs no constraint, as long as the inverse applies no factor
  that differs by cohort (N11).

**The quadratic program.** Nothing in the workspace solves an
inequality-constrained quadratic program. Whichever solver is used sits
behind one private function and meets requirements stated on quantities that
are unique:

- **The unconstrained fit is tried first.** The constraints are evaluated at
  the unconstrained solution. If no row is violated beyond the feasibility
  tolerance, that solution is returned and the solver is not called. A fit
  whose constraints do not bind is therefore the unconstrained fit exactly,
  with any solver.
- **`control.feasibility_tolerance`** is a required field on the fitting
  scale. A row is satisfied when its slack is no less than minus the
  tolerance, and it binds when its slack is within the tolerance of zero.
- **Dependent rows are the normal case.** A grid with more points than the
  spline has coefficients gives linearly dependent rows. When several bind,
  the working set and the multipliers are not unique, while the solution and
  the slacks are. `Diagnostics` reports each row's slack and whether it
  binds, keyed by constraint name and grid point. Multipliers are reported
  and documented as not unique in that case.
- **Equalities** are reduced by pivoted QR before the solve. A dependent row
  that is consistent within the tolerance is dropped; an inconsistent one is
  an error.
- **Infeasible constraints** are an error that names a constraint and a grid
  point by a fixed, documented rule, so the same input always names the same
  row.
- **Robust loss.** The scale and threshold are frozen from the unconstrained
  robust fit of the same spec, and the constrained loop then starts from
  that fit's solution and runs at that threshold (N13). The constrained
  problem is then convex, and when no constraint is violated at the start
  the first step returns the unconstrained robust fit unchanged. The solver
  sits inside the reweighting loop and is re-solved at each step; at this
  size no warm start is needed.
- **Degrees of freedom** are reported by the section 5.6 formula, which
  ignores binding constraints and so overstates the freedom of a constrained
  fit. The count of binding rows is reported beside it (N14).

| Option | For | Against |
| --- | --- | --- |
| In-crate dense dual active set, after Goldfarb and Idnani (1983) | Reuses the Cholesky factor of section 5.6; no dependency; builds for wasm32; one deterministic path | Custom numerics to qualify, and the hard part is the dependent-row case above, where a textbook implementation needs added rules for redundant equalities and degenerate steps; needs a positive-definite Hessian, so it does not cover slacks or quantile loss |
| `clarabel` 0.11 (interior point) | Established; Apache-2.0, which `deny.toml` allows; needs no special handling of dependent rows; accepts a positive semi-definite objective, so slacks and quantile loss fit; returns multipliers and slacks | New dependency tree; the solution is approximate to a solver tolerance, so native and wasm32 agree by tolerance only; a wasm32 build was not tested (its default features pull no BLAS or LAPACK) |
| `quadprog` crate | The first option's algorithm, ready-made | Version 0.0.x; its 0.0.1 release is listed under GPL-2.0, which `deny.toml` does not allow |

D4 is decided in the solver's slice by prototype, not here: run the QP tests
of section 8 against the first two options and build `clarabel` for wasm32.
[ADR 0037](../../decisions/standards/0037-simple-modular-implementation-and-reuse.md)
prefers an established library where it improves reliability, so the library
wins if it builds for wasm32 and meets the parity tolerance; otherwise the
in-crate solver with the rules above. Replacing the solver later does not
touch the spec or the results contract.

### 5.9 Determinism

- Cohorts are fitted serially in declared order. Input errors are found
  before any fit, in table order. `core::parallel::try_map_ordered` keeps
  the same order and error identity under parallelism and is adopted only if
  the slice-3 bench shows a need
  ([ADR 0040](../../decisions/standards/0040-measured-performance-decisions.md)).
- No hash-map iteration order reaches a result: cohorts follow the declared
  order, levels are sorted, maps are ordered by key, coefficient layout is
  fixed by the index.
- Layers 1 and 2 use no random numbers.
- Native and wasm32 may differ in the last bits of an `f64` (the log transform
  and the decompositions). Python and WASM parity tests compare with an
  explicit tolerance; structure, ordering and error identity must match
  exactly (`INVARIANTS.md` §2.1).

### 5.10 Errors and outcomes

The Python column follows `kind_to_py` and `contract_to_py` in
`finstack-quant-py/src/errors.rs`; the stubs' `Raises` sections document
exactly this table. WASM throws the same kinds through
`crate::utils::to_js_err`.

| Condition | Result | Kind | Python |
| --- | --- | --- | --- |
| Spec fails validation: no spline or more than one; duplicate term name; fixed knots not increasing or fewer than three; a hyperparameter that is negative, non-finite, unused or missing; a `per_cohort` value that does not cover the declared cohorts; `burn_in` not below `max_iterations`; a tolerance or `min_pivot` outside its range | Error | `Validation` | `ValueError` |
| A column the spec names is absent, has another type or holds a null | Error naming the column | `Validation`, as `features` reports an unknown input column | `ValueError` |
| A non-finite number, a non-positive weight, an empty level, a cohort value that is not declared | Error naming the column and the first offending row | `Validation` | `ValueError` |
| `predict`: a row's cohort has no converged fit, or a level is unseen under `unseen: error` | Error naming the row | `Validation` | `ValueError` |
| `value`: a cohort or term the curve does not hold, or a level unseen under `unseen: error` | Error naming it | `NotFound` | `KeyError` |
| `value`: the cohort is listed as unpublished | Error carrying its outcome | `Validation` | `ValueError` |
| `value` or `predict`: a non-finite `x` | Error | `Validation` | `ValueError` |
| Layer 2: the constraints are infeasible, or equalities are inconsistent | Error naming the constraint and grid point | `Validation` | `ValueError` |
| Layer 2: the quadratic program fails to finish | Error | `Computation` | `RuntimeError` |
| A cohort has no rows, is unidentified or does not converge | Per-cohort outcome (section 5.6) | Not an error | None |
| Strict loader: wrong or missing marker, malformed input, a limit exceeded | `ContractError` | By variant | The contract exception classes, e.g. `MalformedContractSchemaError`, `ContractLimitExceededError` |

An unseen level is `NotFound` in `value` and `Validation` in `predict` on
purpose: `value` looks an identifier up in the published object, which is
core's definition of `NotFound`, while `predict` rejects a row of input data.

## 6. Reuse or new

| Need | Existing capability | Decision |
| --- | --- | --- |
| Columnar input and output | `core::table::TableEnvelope` | Reuse |
| Table from JSON rows | `TableEnvelope::from_json_rows` | Available to callers; it builds nullable columns, which section 5.2 accepts |
| Errors | `finstack_quant_core::Error` | Reuse; no new error type |
| Strict contract loading | `core::contract::{ContractDescriptor, LoadLimits, ValidationReport, ContractError}` | Reuse. `ContractDescriptor::decode` and `semantic_error` are public, but `decode` is called by one test and `semantic_error` by nothing; the live strict loaders (instrument, calibration, financial model) each parse by hand or use `decode_versioned` |
| Normal-equation solve | `core::math::linalg::{cholesky_decomposition, cholesky_solve}` | Reuse, with the pivot check of section 5.6 on the returned factor |
| Dense matrices | `nalgebra` 0.35, already in `core`, `analytics`, `features`, `models`, `scenarios` | Reuse at the same version |
| Per-cohort parallelism | `core::parallel::try_map_ordered` | Not used until a bench shows the need |
| Schema registry | `core::schema::SchemaArtifact`, `schema_artifact!` | Reuse, as `features/src/schema.rs` does |
| Unweighted OLS | `core::math::stats::ols` | Not a fit path; used as a test oracle |
| Weighted median | `core::math::stats::median` is unweighted | New, private to the crate (item N3) |
| Natural cubic spline | `PiecewiseQuadraticForwardStrategy` (log-discount space, positive values, no basis matrix) | New: cardinal basis and curvature penalty |
| Nelson-Siegel loadings | `core`'s `NelsonSiegelModel`; `models::rates::dtsm::diebold_li` | Layer 3: reuse core's where it exposes loadings; never depend on `models` |
| Equality-constrained least squares | `analytics::regression::constrained_least_squares` (one holdings identity, unweighted) | Not reusable, and `analytics` is not a dependency |
| Nonlinear least squares | `LevenbergMarquardtSolver` | Not needed: the problem is linear in `theta` |
| Inequality-constrained QP | None | New or `clarabel` (section 5.8, D4) |
| Isotonic regression | None found | Not built |

## 7. Bindings

- **Python** `finstack_quant.curve_fit`: `fit(spec, data)`, `FittedModel`,
  `PublishedCurve`. `data` is a pandas or polars DataFrame, and the binding
  builds a `TableEnvelope` from only the columns the spec names.
- That inbound conversion is new. `arrow-interchange` converts one way only,
  envelope to `RecordBatch`, and the Python `ArrowTable` wrapper holds a
  `RecordBatch`, not an envelope. The binding builds on the column helpers in
  `src/bindings/dataframe_utils.rs` (`table_column_names`,
  `table_column_to_pylist`, `extract_numeric_table_column`).
- Wrappers hold `pub(crate) inner` with `from_inner()`. Table outputs use the
  existing table builders.
- **WASM** `curve_fit` namespace: `fit(spec, data)` with `data` as the
  generated `TableEnvelope` type (`types/generated/core/core.ts`).
- Spec and result types are generated from the Rust serde types
  (`mise run gen-write`), and the parity ledger records each Python class in
  its `types` map. The `ModelSpec` constructor validates in Rust, so its WASM
  twin is a checked factory recorded under `constructors`, as
  `core.toleranceConfigNew` is; the ledger's `literal` reason is only for a
  member that rebuilds a plain value.
- Stubs mirror the binding tree one file per file and are the only source of
  Python docstrings; every public name gets parameters, returns, raised
  exceptions (section 5.10) and a runnable doctest, per the documentation
  contract in `AGENTS.md`.
- All logic stays in Rust. The bindings convert types and map errors.

## 8. Testing

| Area | Test |
| --- | --- |
| Spline basis | One at its own knot and zero at the others; sums to one, tails included; linear between a boundary knot and a range end beyond it; flat outside the supported range |
| Curvature penalty | Equals numerical quadrature of the squared second derivative; rank is the knot count minus two; constants and lines are unpenalized |
| Categorical | Weighted effects sum to zero; fitted effects are invariant to which level is dependent; a single-level term publishes zero |
| Solve | With no penalty, unit weights and squared loss, equals `core::math::stats::ols`; the penalized weighted solve equals an augmented least-squares SVD reference built in the test; scaling leaves the solution unchanged |
| Identifiability | A cohort with one distinct `x`, and one with two nearly coincident `x`, both end `unidentified` and never return coefficients; cohorts on each side of `min_pivot` behave as the threshold says |
| Weights | Effective-sample-size weights sum to the Kish value; raw weights are untouched; scaling every weight and every `lambda` by one factor leaves the fit unchanged |
| Robust loss | The scale equals a hand-computed weighted median absolute deviation; the fixed point satisfies the Huber estimating equation at the frozen scale; a set of small synthetic cohorts converges inside the budget, with iteration counts recorded; outliers do not move the curve beyond a stated bound |
| Serving | `PublishedCurve::value` equals `FittedModel::predict` on a grid that runs past the supported range on both sides; range ends beyond, at and inside the knots, and on each side of the node-merge tolerance; the reported tabulation error is at rounding level |
| Contracts | Strict loaders reject a wrong marker, an unknown field and oversize input; serialize then load gives equal bytes; the table views agree with the struct |
| Errors | One test per row of section 5.10, asserting the kind |
| Joint mode | Every term `per_cohort`, no constraints: equals the independent fits, to rounding under squared loss and to the stated multiple of the tolerance under a robust loss |
| QP | KKT residuals at the solution; no violated constraint returns the unconstrained fit exactly; small problems against brute-force enumeration of active sets; a grid denser than the spline gives the same solution and slacks in any row order; redundant consistent equalities are accepted; inconsistent equalities and infeasible inequalities name the row the rule says |
| Constraints | Order holds at every grid point on the served curves, including where one cohort's range ends before the other's; the reported fine-grid violation matches a direct evaluation; an `average` template and a like-for-like template differ when the cohorts' mixes differ |
| Constrained robust fit | With no binding constraint it equals the unconstrained robust fit; with binding constraints the reweighting loop converges inside the budget on synthetic cases |
| Determinism | Reordering rows across cohorts does not change the order of results; equal inputs give equal published bytes |
| Reference evidence | Fixtures from an independent implementation with recorded provenance and versions ([ADR 0014](../../decisions/project/0014-financial-reference-evidence.md), [ADR 0048](../../decisions/project/0048-reference-provenance-and-version-pinning.md)); source in D8 |
| Bindings | Runtime docs equal stubs; parity ledger; Python and WASM agree within tolerance on one fixture |

## 9. Sites a new crate touches

Derived from where `finstack-quant-features` is registered today.

- Root `Cargo.toml`: `members` and `default-members`.
- `finstack-quant/Cargo.toml` (the dependency; no crate has a `json-schema`
  feature any more), `finstack-quant/src/lib.rs` (module table and
  re-export) and `finstack-quant/src/schema.rs` (the merged schema index
  every schema-publishing crate joins, with the two domain lists its tests
  pin).
- `finstack-quant/curve_fit/`: `Cargo.toml`, `README.md`, `src/lib.rs`,
  `src/schema.rs`, a `gen_curve_fit_schemas` binary, `schemas/`,
  `tests/main.rs`, `benches/`.
- `scripts/check_schema_generation.py`: one
  `Generator(Path("finstack-quant/curve_fit"), "gen_curve_fit_schemas")`
  entry. The `GENERATORS` list is hard-coded; nothing discovers a new crate.
- `finstack-quant-py`: `Cargo.toml`; `src/bindings/curve_fit/`; `pub mod`,
  `register` call and name list in `src/bindings/mod.rs`;
  `finstack_quant/curve_fit/*.pyi`; `finstack_quant/__init__.py`;
  `CRATES_BY_DOMAIN` in `tests/parity/test_rust_names.py`; an example
  notebook.
- `finstack-quant-wasm`: `Cargo.toml`; `src/api/curve_fit/`; `src/api/mod.rs`;
  `exports/curve_fit.js`; `index.js`.
- `finstack-quant-py/parity_contract.toml`: `[crates.curve_fit]`, the crate
  name list, `[parity.modules."finstack_quant.curve_fit"]` and member entries.
- Generated by `mise run gen-write`, never by hand: schemas,
  `_wire/curve_fit.pyi`, `types/generated/curve_fit/`, `index.d.ts`, the
  facade surface, and `scripts/generated-artifacts.txt`, the manifest of
  tracked generated files, which `gen-write` rewrites last.
- `.agents/rules/selective-test-running.mdc`: the path to package table.
- `ARCHITECTURE.md` (crate map, dependency direction) and the root `README.md`.
- `docs/CONTRACTS.md`: one matrix row each for the spec and the published
  curve, with marker and strict loader.
- `docs/REFERENCES.md` (section 13).

**Methodology records.**
[ADR 0026](../../decisions/financial/governance/0026-methodology-decisions-and-inventory.md)
requires an inventory and one decision record for each methodology choice.
The crate needs:

- an area directory under `docs/decisions/financial/` with its `README.md`
  inventory, its records from `governance/METHODOLOGY_TEMPLATE.md` and its
  `coverage.json` source ledger;
- the area and crate added to `docs/decisions/financial/README.md` and
  `AUDIT_BOUNDARY.md`;
- `INVARIANTS.md` clauses for the invariants this crate adds (the
  identifiability checks, the clamp, exact tabulation), with their rows in
  `docs/decisions/INVARIANT_MAP.md`.

Records are written in the slice that implements the choice: the spline
basis and curvature penalty, categorical coding, weights, the Huber scale
and threshold, identifiability, tabulation and serving, and in layer 2 the
constraints and the solver. No script was found that enforces the coverage
ledgers; they are kept current with the change.

**Checkers.** `scripts/README.md` lists checkers that scan the tree
(`check_mod_rs_purity.py`, `check_loc.py`, `audit_hardcoded_assumptions.py`,
`cargo_publish_checks.py`, `smoke_python_wheel.py`). A search of `scripts/`,
`mise.toml` and the workflow files for another crate's name found one
per-crate list, `GENERATORS` above; the rest scan the tree. `mise run all`
is still the test.

## 10. Delivery layers

Each layer ends in a product that works end to end.

**Layer 1: one fit per cohort, from table to served curve.**

1. Crate skeleton, registration (section 9), `ModelSpec` with its marker and
   strict loader, schemas.
2. Terms: natural cubic basis with fixed knots, the clamp and the curvature
   penalty; categorical coding.
3. Weights, the penalized solve, the identifiability checks, Huber
   reweighting, diagnostics, `fit` and `predict`; the size and iteration
   benches; the first methodology records.
4. `publish`, `PublishedCurve` with its marker, strict loader and table
   views, and serving.
5. Python and WASM bindings, stubs, parity ledger, crate README, example
   notebook.
6. `Knots::Support`, once item N1 supplies its rule.

Slices 1 to 5 complete the layer with fixed knots. It is done when a
multi-cohort fit runs from `fit` to `PublishedCurve::value` in Rust, Python
and WASM, the layer-1 tests of section 8 pass against confirmed N-items, and
`mise run all` passes. Slice 6 is not part of that gate: it waits for N1, and
until it lands the example in section 5.3 is not the source's configuration,
which uses support-based knots.

**Layer 2: joint fits and order constraints.**

7. `joint` mode, term `scope`, the coefficient index, per-block design
   storage.
8. The quadratic program, chosen by prototype (D4).
9. `Comparison`, `OrderedLadder`, grids, and constraint diagnostics.

Done when a joint fit with a ladder produces served curves whose order holds
at every grid point, with the fine-grid violation reported, and the layer-2
tests pass.

**Layer 3: one slice each, when a configuration needs it.**

- The log transform of the response. Serving already interpolates on the fitting
  scale; the slice adds the transform, rejects a response at or below zero,
  and adds a bias factor to `PublishedCurve` only if N11 confirms one.
- B-spline basis with difference penalties; tabulation on a refined grid
  until the reported tabulation error is below a tolerance, for bases whose
  tabulation is not exact.
- `Term::Tensor` (a pooled rating-by-duration surface, with slicing into
  per-cohort curves and the monotone-surface constraint), `Term::Numeric`
  and `Term::Interaction`.
- `Term::Parametric` (Nelson-Siegel or Svensson loadings for fixed decay).
- `Knots::Quantile`.
- `Search::GroupedCv`, scoring out-of-sample weighted absolute error with
  folds grouped by a key. Fold assignment is deterministic: distinct keys
  sorted, fold by rank modulo the fold count.
- Huber with a fixed threshold. The loop already runs at a fixed threshold
  after the freeze.
- `Loss::TukeyBiweight`, started from a convex fit (staged losses).
- A penalty toward a reference vector (the prior day's fit).

**Not built until a named configuration needs it:** kernel terms; random-effect
terms and the `in_benchmark` flag that exists for them; quantile loss; GCV and
REML; soft constraints; slope and curvature constraints; maturity-varying
curvature; the coefficient covariance as an output (it is the unscaled
inverse of the penalized matrix, not a sampling variance, and would need that
name); the post-fit `Adjustment` stage and isotonic repair; coefficient-level
ordering of B-spline coefficients.

## 11. Decisions for the owner

"Blocks" is the first slice that cannot be finished without the decision.

| | Decision | Recommendation | Blocks |
| --- | --- | --- | --- |
| D1 | Home of the toolkit | **Decided 2026-12-10:** a new leaf crate on `core` only | |
| D2 | Name | **Decided 2026-12-10:** the crate is named `curve_fit`. Spelling the directory and package with an underscore too is this spec's reading (section 3.3) | 1 |
| D3 | Extensibility | Closed serde enums; no public `Term` or `Loss` trait | 1 |
| D4 | QP solver | Decide by prototype in slice 8: `clarabel` if it builds for wasm32 and meets the parity tolerance, otherwise in-crate | 8 |
| D5 | Linear algebra | Dense, no sparse dependency, cohorts fitted serially, envelope measured by a bench | 3 |
| D6 | Thin, unidentified or non-converged cohorts | Per-cohort outcomes listed by `publish`, never a failed run; identifiability is checked explicitly | 3 |
| D7 | Persistence | `ModelSpec` and `PublishedCurve` are root contracts with markers and strict loaders; marker names as in sections 5.3 and 5.7; `PublishedCurve` embeds its spec and takes its `as_of` date at `publish`; the row tables are views, not the contract; `FittedModel` stays in memory. Also whether the loaders return a `ValidationReport` (as the instrument and calibration loaders do) or the value alone (as `FinancialModelSpec`'s does): these two define no warning, so a report would always be empty | 1 |
| D8 | Reference evidence | Which independent implementation the fixtures come from, and whether the existing production implementation is a parity target. Suggestions, not verified here: R `mgcv` (its `cr` basis is a knot-value natural cubic), R `quadprog` for the QP, SciPy's natural `CubicSpline` for serving. The Huber reference must be able to hold the scale fixed | 3 |
| D9 | What an order constraint compares, and where | Each template and grid states it; none is defaulted. The owner chooses for the production ladder: each cohort's own average mix (the source's "effects at zero") or a like-for-like bond (a declared common mix or named levels); and the overlap of the two ranges (the source) or their union | 9 |

## 12. Not specified by the source

Not available when this was written: the source's sections 5 (alternative
models), 6 (the two method families that break linearity in `theta`) and 7
(mapping to existing code); both methodology documents it cites; the existing
implementation.

Each item below is defined in one of those. The proposal is what the spec
assumes until confirmed. "Blocks" is the first slice that cannot be finished
without the item: a slice may start on the proposal, but the proposal fixes
published numbers, so the item is confirmed before that slice's fixtures are
frozen.

| | Item | Proposal here | Blocks |
| --- | --- | --- | --- |
| N1 | `Knots::Support` selection rule: what is counted, over what neighborhood, whether boundary knots must lie inside the data, the minimum knot count | None. Layer 1 ships fixed knots first | 6 |
| N2 | Effective-sample-size normalization | Kish: `n_eff = (sum w)^2 / sum w^2`, weights rescaled to sum to `n_eff` | 3 |
| N3 | Huber scale and threshold | `sigma` is 1.4826 times the weighted median of `abs(r - m)`, with `m` the weighted median of the cohort's residuals. Both use the prior weights, not the robustness weights. The weighted median is the smallest value at which cumulative weight, in ascending order with ties in row order, reaches half the total. `delta = max(floor, multiple * sigma)`, with `floor` on the fitting scale. The scale adapts for `burn_in` reweighted solves and is then frozen (section 5.6) | 3 |
| N4 | Convergence test | Largest absolute coefficient change, no greater than the tolerance times the largest absolute coefficient, in original units, evaluated only after the freeze | 3 |
| N5 | A cohort's supported range, and where the curve goes flat | Smallest and largest `x` among its training rows. Every caller clamps to it, `predict` included. The source states the flat rule for serving only, and relative to the tabulated range (section 5.7) | 2 |
| N6 | Exactness of the tabulated curve | **Resolved by derivation:** exact wherever the range ends fall (section 5.7). Open: the tolerance for merging a range end into a knot, proposed as `1e-6` of the node span | 4 |
| N7 | Rolldown | Not specified; left out of layer 1 | |
| N8 | Unseen level at serving | A required `unseen` field: `error` or `zero` | 2 |
| N9 | Layout of the existing tables, and whether a service reads them alone | The columns in section 5.7. The rows alone reproduce `value` only in the cases section 5.7 lists | 4 |
| N10 | Reference mix for templates in a joint fit | A template may declare a mix for any term, `per_cohort` included. What the reference mix is belongs to D9 | 9 |
| N11 | Bias correction for the log transform | None by default: the published curve is the back-transformed robust fit. If the methodology needs the mean, one factor common to every cohort a constraint links, computed with the final robustness weights. A factor per cohort can reverse a binding order | Layer 3 |
| N12 | A thin or non-converged cohort inside a joint fit | Open. Proposal: drop a cohort that fails the `prepare` checks before the joint solve and list it as unpublished; drop and report the constraints that name it; do not link its neighbors unless the methodology says so | 7 |
| N13 | Scale used by a constrained robust fit | Frozen from the unconstrained robust fit of the same spec (section 5.8) | 9 |
| N14 | Degrees of freedom when constraints bind | The unconstrained formula, reported with the count of binding rows; a restricted definition is not adopted | 9 |

## 13. References

To add to [`docs/REFERENCES.md`](../../REFERENCES.md) in the slice that first
cites each. `#de-boor-splines` already exists.

- Green, P. J., and Silverman, B. W. (1994). *Nonparametric Regression and
  Generalized Linear Models: A Roughness Penalty Approach*. Chapman and Hall.
  Natural cubic splines and the curvature penalty.
- Wood, S. N. (2017). *Generalized Additive Models: An Introduction with R*
  (2nd ed.). CRC Press. Penalized additive models, effective degrees of
  freedom, tensor products.
- Huber, P. J. (1964). "Robust Estimation of a Location Parameter." *Annals of
  Mathematical Statistics*, 35(1), 73-101.
- Goldfarb, D., and Idnani, A. (1983). "A numerically stable dual method for
  solving strictly convex quadratic programs." *Mathematical Programming*, 27,
  1-33.
- Kish, L. (1965). *Survey Sampling*. Wiley. Effective sample size.
- Eilers, P. H. C., and Marx, B. D. (1996). "Flexible Smoothing with B-splines
  and Penalties." *Statistical Science*, 11(2), 89-121. Layer 3.
- Duan, N. (1983). "Smearing Estimate: A Nonparametric Retransformation
  Method." *Journal of the American Statistical Association*, 78(383),
  605-610. Layer 3.
