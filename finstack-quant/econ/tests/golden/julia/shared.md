# Stage 13 Julia comparisons · 30 December 2026

Run `mise run econ-julia-test --stage 13` from the workspace root. It
runs the API inventory, [coverage reconciliation](coverage_check.jl) and
[shared study](shared_check.jl) in separate processes. The external project
pins Julia 1.13.5, MacroEconometricModels 2.1.0 at
[6df1a431](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9)
and JLD2 0.6.7. All examples use synthetic data. Julia is a reference
runtime and adds no dependency to the Quant libraries.

The standard run passed all three studies. The shared study passed
163 assertions, including 87 numerical comparisons. For the 78 checks
at absolute tolerance 2e−12, the largest error was 5.69e−14 or less.
For nine VAR table, forecast and impulse checks at 2e−10, the largest
error was 1.05e−12 or less. These counts exclude the optional native
exchange, which the runner reports separately. The 30 December run
with the native example passed all 16 additional assertions. Its largest
coefficient or prediction discrepancy was 1.78e−15 or less.

## Reference inputs and interpretation

### 13.1 · Alignment and inversion

The [quarterly preparation example](../../shared/preparation.rs) has
two USD series, (100, 110, 121) and (4, 8, 16), interleaved by date.
The third observation in each series and the forecast inversion to
133.1 and 32 are checked separately for each of seven codes. Both
series have constant growth, so the differenced growth target is zero.
Julia trims leading rows in each unit. Quant retains source-row
identities and records dropped positions.

A second panel uses levels (100, 110, 121, 145.2) and (8, 4, 3, 6),
then holds out (145.2, 217.8) and (9, 18). The fixed targets were
prepared separately with base R. Codes 1–3 are the levels, first and
second differences. Codes 4–6 apply the same operators to natural
logs. Code 7 differences the consecutive gross ratios. Anchors are the
last one or two observed levels, as required. The second panel exercises
changes in growth and recursive forecast inversion. A dated two-column
case confirms the common trailing dates and the shorter transformation's
anchor choice. The gap example shuffles two units, drops a month in one
and repairs a missing cell in the other. Julia represents such missing
observations with NaN. Quant distinguishes masks from invalid numbers.

### 13.2 · Estimation views and reports

[Reporting](../../shared/reporting.rs) uses a constant, predictor
(−2, −1, 0, 1, 2) and response (0, 0, 2, 3, 5). The slope is 1.3,
intercept 2 and residual sum of squares 1.1. Base R `lm`, `confint`,
`logLik`, `AIC` and `BIC` supplied fixed classical targets. The
HC0 diagonal is (0.044, 0.0266). Both interval types use Student
quantiles with three residual degrees of freedom. Julia's default
linear interval is 90%. Supplying 95% matches the explicit Quant fit.
The Julia regression does not implement `nullloglikelihood` or the
`repro` keyword on its report. The study checks those failures, CSV
quoting of embedded commas, quotes, Unicode and a newline, HTML
escaping, and separate task-local HTML and LaTeX rendering. A malformed
prediction inside a scoped report must restore the preceding backend.

The [nine-row VAR example](var_check.jl) has two equations and eight
usable rows. Independently fitting each equation with `lm` gives its
three estimates. Julia's 68% coefficient table uses a covariance scaled
by 5/8 relative to the classical R regression covariance, then Student
quantiles at 0.16 and 0.84 with five degrees of freedom. Both equations
and all six term positions are checked. The default levels observed
here apply to these model families only.

### 13.3–13.4 · Numerical checks and simulations

For a free coordinate, a lower bound of 1, an upper bound of 3 and
an interval (−4, 4), the map at (0.25, 0, 0, 0) has diagonal
derivatives (1, 1, −1, 2) and log absolute determinant log 2.
An AR coefficient of 0.5 gives stationary variance 4 at innovation
variance 3. With unit innovation variance, spectral density at zero
and π is 2/π and 2/(9π). The [vector design](../generators_vector.md)
supplies the correlated VAR's independent moving-average covariance,
impulses, variance shares and historical shock contributions. The
Julia axes are horizon, response and innovation. The historical array
contains shock contributions only.

The seeded controls use fresh Julia `Random.Xoshiro(13)` instances.
The expected paths were prepared outside the test using plain
`Random.randn` draws and base R arithmetic, without calling a Julia
econometric generator. These are specific to Julia's stream and draw
shape. Quant uses its own random streams.

| Design | Normal draws in order | Independent response |
| --- | --- | --- |
| OLS | Two consecutive length-six draws of predictor and disturbance | 1 + 0.5 times the predictor plus the disturbance |
| AR(1) | Nine draws, first position reserved for lag initialization | Start at zero, run R's recursive filter with coefficient 0.5 on positions 2–9 and discard two periods |
| VAR(1) | Sixteen draws reshaped to eight rows and two columns in column order | Start at zero, filter columns separately with coefficients 0.5 and −0.25, discard two rows |

The checks cover fixed examples. They do not establish Monte Carlo
coverage, stream equivalence, or general solver qualification.

### 13.5 · References

The citation check requires the Newey–West (1987) identifier
[10.2307/1913610](https://doi.org/10.2307/1913610) and verifies that
an unknown method raises an error. No upstream empirical datasets,
critical-value tables or bibliography records are bundled here.

### 13.6 · Julia persistence

The [Julia archive API](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/docs/src/infrastructure/model_serialization.md)
uses model schema version 2 inside JLD2. The study writes temporary
archives, keeps integrity verification enabled and reloads through the
public reader.

- A compressed VAR file and an uncompressed rewrite of its two groups
  through JLD2 both reproduce forecasts (10.1666667, 20.3333333) and
  (9.8888889, 19.9722222). These are the two recursions of the hand
  example. The public `serial_fields` and `serial_construct` hooks work
  on `VARModel`. Passing the concrete `VARModel{Float64}` to the
  constructor hook raises `MethodError` in this release.
- A named bundle holds the regression, VAR, dated data and twelve
  posterior draws at seed 13. The study inspects keys, loads a single
  regression, rejects a missing key and verifies the surviving bundle
  after an unsupported function replacement. The posterior replay checks
  deterministic reproduction. It supplies no independent inference
  benchmark. A separate structural archive restores a linear price
  equation with persistence 0.5 and shock scale 0.25. Its first three
  responses are 0.25, 0.125 and 0.0625.
- Changing the VAR lag in the payload without updating its digest or
  declaring version 999 raises `SerializationError`. Retaining just
  32 bytes raises `EOFError`. These checks use locally generated files.
  They establish neither safe loading of arbitrary foreign files nor
  preservation after process interruption during a write.
- Separate manifest captures distinguish a changed seed from a
  changed observation. The study verifies the TOML seed and the data
  fingerprint in the JSON export. Plain OLS does not attach a manifest
  in this release.

#### Optional exchange with Quant

Build the [native example](../../../examples/regression_exchange.rs)
and opt in with the executable's path.

```sh
cargo build -p finstack-quant-econ --example regression_exchange
ECON_QUANT_BRIDGE="$PWD/target/debug/examples/regression_exchange" \
  mise run econ-julia-test --stage 13
```

The example accepts a JSON request, packs and reads a compressed Quant
study and returns the recovered source label, observations, prediction
rows, coefficients and conditional means as TOML. Julia saves and reloads
a compressed JLD2 regression with the same source label in the note.
Each receiving host estimates from the recovered original data with an
intercept and HC0 covariance. No executable model or callback crosses
the boundary.

| First archive | Synthetic source | Expected intercept and slope | Predictor rows | Conditional means |
| --- | --- | --- | --- | --- |
| Quant | `quant-five`, the five-row reporting case above | 2, 1.3 | −3, 3 | −1.9, 5.9 |
| Julia | `julia-five`, predictor (0, 1, 2, 3, 4), response (8, 4, 5, 2, 1) | 7.2, −1.6 | 1.5, 5 | 4.8, −0.8 |

The second case is an original regression with independent base R
`lm` and `predict` targets. This optional exercise checks host-assisted
data exchange and prediction after refitting. Direct reading or writing
of JLD2 bytes by Quant, preservation of arbitrary fitted state and
native format compatibility remain unverified.

### 13.7–13.8 · Publication and inventory

For the VAR, base R Cholesky factorization of the ML covariance
`[[31,4],[4,23]]/48` and multiplication by the fitted lag matrix
`[[-2,-1],[3,-2]]/6` give all eight point responses. The negative
growth response to the rate shock is −0.1140679596 after one period.
The table retains missing bands when uncertainty is disabled.
The Julia renderer checks a selected response and a shared-axis
four-panel scene, an invalid selector, standalone HTML without CDN
references, SVG script exclusion and PNG/PDF signatures. These are
format checks. They do not certify visual layout or browser rendering.
The separate coverage run checks the pinned API inventory. Passing
individual examples is insufficient to infer full workflow parity.
