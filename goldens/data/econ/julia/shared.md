# Stage 13 Julia comparisons · 30 December 2026

Run `mise run econ-julia-test --stage 13` from the workspace root. It
runs the API inventory, [coverage reconciliation](coverage_check.jl) and
[shared study](shared_check.jl) in separate processes. The external project
pins Julia 1.13.5, MacroEconometricModels 2.1.0 at
[6df1a431](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9)
and JLD2 0.6.7. All examples use synthetic data. Julia is a reference
runtime and adds no dependency to the Quant libraries.

The standard run passed all three studies. The shared study passed
180 assertions, including 96 numerical comparisons. For the 82 checks
at absolute tolerance 2e−12, the largest error was 5.69e−14 or less.
For five Poisson and grouped quantile checks at 1e−10 the largest error
was 1.69e−11 or less.
For nine VAR table, forecast and impulse checks at 2e−10, the largest
error was 1.05e−12 or less. These counts exclude the optional native
exchange, which the runner reports separately. The 30 December run
with the native example passed 80 additional assertions, including
36 numerical comparisons. The largest absolute error across coefficient,
prediction and host comparisons was at most 2.67e−15 for OLS, 8.33e−13
for logit and 2.05e−12 for VAR. The respective limits were 2e−12,
2e−12 and 2e−10.

## Reference inputs and interpretation

### 13.1 · Alignment and inversion

The [quarterly preparation example](../../../../finstack-quant/econ/tests/shared/preparation.rs) has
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

[Reporting](../../../../finstack-quant/econ/tests/shared/reporting.rs) uses a constant, predictor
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

The [exposure and grouped quantile cases](../../../../finstack-quant/econ/tests/shared/reporting.rs)
share the inputs of the [Python](../../../../finstack-quant-py/tests/test_econ_shared.py)
and [WASM](../../../../finstack-quant-wasm/tests/facade/econ_workflow.mjs)
reports. Counts (0, 1, 2, 5) over four exposures of two give unit
rate, log rate zero, standard error 0.3535533905932738 from information
eight and two expected events per row. The [two-group order statistics](../../../../finstack-quant/econ/tests/reference/2026-12-30-shared.md#quantile-bootstrap-table-reference)
give intercepts (1, 3), slopes (3, 12) and predictions (1, 3) at zero
and (4, 15) at one. Columns in the Julia fit index the two probabilities.
The 1e−10 absolute bound matches the host controls for iterative fits
on these short, well-scaled designs. Both Julia defaults are 90%.
The Julia checks establish that rendering produced a report and panels.
They leave the displayed numbers, style and bootstrap conventions open.

### 13.3–13.4 · Numerical checks and simulations

The diagonal example shared with Python and WASM has entries 4 and 1.
Their reciprocals and positive square roots give the inverse and lower
factor. The [Rust control](../../../../finstack-quant/econ/tests/shared/numerics.rs) uses the symmetric
matrix with first row (4, 2) and second row (2, 2). Its determinant is 4
and the lower factor has rows (2, 0) and (1, 1). The Julia study checks
the inverse, lower factor and zero applied jitter with explicit thresholds.
These cases exercise successful options on regular inputs only.

For a free coordinate, a lower bound of 1, an upper bound of 3 and
an interval (−4, 4), the map at (0.25, 0, 0, 0) has diagonal
derivatives (1, 1, −1, 2) and log absolute determinant log 2.
An AR coefficient of 0.5 gives stationary variance 4 at innovation
variance 3. With unit innovation variance, spectral density at zero
and π is 2/π and 2/(9π). The [vector design](../../../../finstack-quant/econ/tests/reference/generators_vector.md)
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

The [native example](../../../../finstack-quant/econ/examples/regression_exchange.rs) and
[Julia study](shared_check.jl) exchange ordinary least squares with HC0,
unpenalized binary logit and a bivariate VAR(1). Run them together from
the workspace root.

```sh
cargo build -p finstack-quant-econ --example regression_exchange
ECON_QUANT_BRIDGE="$PWD/target/debug/examples/regression_exchange" \
  mise run econ-julia-test --stage 13
```

The example uses TOML for pack and read requests on standard input.
The shape is the corresponding `StudyArchiveSpec`. A pack yields bytes
as decimal integers. A read returns the reconstructed entries and their
coefficients and predictions. Binary modes use raw bytes on standard
input and output.

```sh
target/debug/examples/regression_exchange encode < study.fqs > study.h5
target/debug/examples/regression_exchange decode < study.h5 > restored.fqs
cmp study.fqs restored.fqs
```

**Quant first.** Pack the three studies, read them from FQS1, send the
recovered inputs to Julia, fit each model there and save a compressed
version 2 model bundle. **Julia first.** Save the three fitted models,
recover them through `load_model` and extract observations, coefficient
order and lag order. Check intercept columns, covariance choices and
convergence. Apply the specified held-out predictor rows and horizon in
Quant and pack the resulting study. Each first transfer reconstructs
the fit from source data. Neither host executes a foreign callback.

**Shared file.** In both directions Julia adds the original FQS1 bytes
at `/quant/fqs1` as an unfiltered, contiguous vector of unsigned bytes
beside the version 2 model bundle. JLD2 can still inspect its three
keys and reconstruct its own fitted models. Rust extracts the Quant
archive directly through [StudyContainer](../../../../finstack-quant/econ/src/archive/jld2.rs),
and Julia and Rust must recover exactly the original bytes. Rust also
writes an ordinary HDF5 file containing the same Quant dataset. JLD2
reports a missing Julia file header when reading that file and returns
the original bytes. Only a Julia-created bundle has Julia model metadata.

The checks compare archive name, inputs, term and series order, all
coefficients and all held-out predictions. Both hosts are compared
to the fixed controls and to each other. The regression targets below
come from independent base R `lm` and `predict` calculations.

| First archive | Synthetic source | Expected intercept and slope | Predictor rows | Conditional means |
| --- | --- | --- | --- | --- |
| Quant | Five-row reporting case above | 2, 1.3 | −3, 3 | −1.9, 5.9 |
| Julia | Predictor (0, 1, 2, 3, 4), response (8, 4, 5, 2, 1) | 7.2, −1.6 | 1.5, 5 | 4.8, −0.8 |

For logit, the binary predictor takes each value four times. One of
four responses at zero and three of four at one are positive. The
saturated group logits give intercept −log(3) and slope 2 log(3).
The probabilities at 0, 0.5 and 1 are 0.25, 0.5 and 0.75. Reversing
the outcomes in the Julia-first example reverses signs and event
probabilities. The two independent VAR controls use the hand example
above in growth-rate order, then rate-growth order. Julia stores one
equation per column. Quant uses one per row. The exchange compares
coefficients by equation and two steps of forecasts by date.

**Transport and limits.** The native implementation uses
[hdf5-pure 0.49.0](https://docs.rs/hdf5-pure/0.49.0/hdf5_pure/),
licensed under MIT OR Apache-2.0. Its in-memory API avoids a system
HDF5 library or Julia runtime for transport. Only the Julia host creates
and reads the accompanying Julia models. The outer file limit is 32 MiB
and the embedded Quant archive limit is 16 MiB. The study also checks
that native extraction rejects a Julia-only bundle and a vector of
unsigned 16-bit values even when every value fits in a byte.

This protocol requires the extra dataset to read a Julia
file in Rust. Rust checks only the Quant dataset. It cannot read the
private Julia object layout or verify that other groups describe the
same fit. The paired checks establish agreement for these fixtures.
The transport includes integrity checks but no authentication.
Use trusted local archives for Julia object reconstruction.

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
