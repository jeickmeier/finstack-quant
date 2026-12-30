# Quant study archive v1

The native FQS format is independent of JLD2. It accepts closed Quant study
operations, never arbitrary objects, paths or callbacks. The public input
and output types are `StudyArchiveSpec` and `StudyArchiveFit`. The fixture
in `tests/shared/archive.rs` was made independently with Python's standard
library. The regression result was not used to create any of its fields.

## Wire format and resource bounds

| Region | Representation |
|---|---|
| 0 through 3 | ASCII FQS1 |
| 4 through 7 | Unsigned little-endian JSON directory byte count |
| 8 through 39 | SHA-256 of the exact directory bytes, raw 32-byte digest |
| Directory | Canonical UTF-8 `StudyManifest` |
| Payload area | Contiguous records, in directory order, offsets relative to this area |

The current version requires an exact Quant version and method revision 1.
JSON has no whitespace outside strings. Fields follow declaration order
including explicit nulls and defaults. Ordered maps use their lexical key
order. Integer fields are decimal. Floating fields are finite binary64,
encoded with the workspace's compact round-trip JSON representation,
including the decimal point for small integral doubles and signed zero.
Each independent record holds an entry (key, input, functions) followed by
the retained Bayesian VAR draws, or an empty draw array for other methods.
Compressed records use one complete zlib stream each. Compression changes
storage fingerprints, not logical payload hashes.

The directory is limited to 1 MiB and each member's settings to 64 KiB.
The archive, sum of uncompressed records, selected serialized results,
verification entries and external sources each have a
16 MiB limit. There are at most 256 keys. Offsets are contiguous and
all lengths are checked against remaining bytes. Inspection verifies the
directory and every stored block without decompressing records. A selected
read also checks exact zlib consumption, expanded byte count, canonical
form, raw digest, typed shapes and recomputed metadata. A fresh production
fit rebuilds private numerical state. The stored bytes and hashes are checked
exactly. Seeded posterior replay checks every saved coefficient, covariance,
spectral radius, innovation and forecast. Native and WASM elementary functions
and matrix operations can differ by rounding. The allowed absolute discrepancy
is 64 binary64 epsilons times the larger of one and the magnitude of the
recomputed entry. This is a small arithmetic budget per entry, independent
of simulation uncertainty. Dimensions, seed and stability classification
must agree exactly. Forecast summaries and coverage use the original stored
draws after verification. A numerically sensitive path outside the budget
fails the read. Fingerprints detect accidental or partial modification.
A party able to replace the complete file can replace those fingerprints too.

The manifest's settings record regression and VAR options in their declared
field order. Data settings give origin, cutoff, vintage, frequency, lag,
lead, peers, selection, missing policy and deletion. Posterior settings give
VAR specification, own-lag means, tightness, decay, scales, draws and
retention. Structural settings give policy and horizon. Generator settings
give design, burn-in and replicate. Report settings give options and local
overrides. The input fingerprint binds every option, including the seed.
External sources are fingerprinted separately. User functions are references
to named external dependencies with pinned versions and source digests.

Native writers validate and replay every member before opening a temporary
file. They synchronize the temporary file in the destination directory
and publish it by atomic replacement. Dropping a pending write before commit
leaves the earlier file in place. Browser clients own the archive byte array.

## Prediction and diagnostic replay

The [exchange driver](archive_exchange.py) packs fifteen members. It checks
all six directed pairs of Rust, Python and Node readers and writers, both
with and without zlib. Run from the repository root after building the
Python extension, the Node package and the Rust `study` example.

```sh
uv run --no-sync python finstack-quant/econ/tests/reference/archive_exchange.py
```

The eight [additional inputs](../data/archive_inputs.json) are synthetic. The
[Rust tests](../shared/archive.rs) share the same requests. Each member
calls the ordinary estimator on the stored training observations. Optional
prediction rows never enter estimation. Omitting them requests only the
fit. Model errors propagate to the caller during pack and selected reads.

| Input key | Directory shape and order | Replayed results |
| --- | --- | --- |
| `logit` | Rows and predictors in design order | Class probabilities, likelihood, coefficient uncertainty when available and new-row probabilities |
| `robust` | Rows and predictors in design order | Huber weights, residual scale, bootstrap outcomes and locations on new rows |
| `quantile` | Rows and predictors in design order | Quantile paths, convergence diagnostics, bootstrap outcomes and crossings on new rows |
| `pca` | Rows and variables in training order | Rank, centering, loadings, explained variance and optional projected scores |
| `arima` | Level count | Selected order, innovations, forecast levels and forecast variances |
| `ardl` | Quarter count and driver count in model order | Candidate diagnostics, selected lag equation and forecasts conditioned on a separately supplied scenario |
| `kalman` | Periods, observations per period and states | Likelihood, filtered and smoothed states, forecasts and covariance blocks |
| `garch` | Return count | Conditional variances, standardized residuals, likelihood and optional forecasts |

Regression widths exclude implicit constants. Settings contain the
estimator specification. A configured bootstrap or volatility forecast
also exposes its seed as a decimal string. Analytical variance forecasts
do not consume random draws. ARDL settings include the scenario end
quarter. Its history and driver rows are part of the data fingerprint.
State and measurement order follow the supplied Kalman matrices. The
measurement fingerprint includes nulls at their original positions.
FQS1 stores neither arbitrary executable code nor foreign fitted objects.

## Independent wire controls

Starting from the request below, Python `json.dumps` with compact separators,
insertion order and UTF-8 gives the exact regression payload. The fixture
uses Python floats for each scalar training and prediction measurement.

```python
import hashlib
import json
import struct


def compact(value):
    return json.dumps(value, separators=(",", ":")).encode()


spec = dict(
    names=["x"],
    intercept=True,
    covariance="hc0",
    level=0.95,
    weights=None,
    periods=None,
    clusters=None,
    other_clusters=None,
)
x = [-2.0, -1.0, 0.0, 1.0, 2.0]
y = [0.0, 0.0, 2.0, 3.0, 5.0]
predict = [3.0]
request = dict(regression=dict(spec=spec, x=x, y=y, predict=predict))
entry = dict(key="ols", input=request, functions=[])
raw = compact(dict(entry=entry, draws=[]))
```

For the uncompressed example the three independent SHA-256 controls are

| Content | Lowercase hexadecimal |
|---|---|
| Compact array of x, y and predict | `18951aca5dbc2b738ac9ae0c35c5fdbd4b1e0147a6ab627353fd3feb9b6e1499` |
| Request | `f1f40645e20d8d54dab29396571fee9151d0c911a4955d300c865a0d862e1a00` |
| Raw record | `55615455b475f14d6a67464b9ef78811ca1fdbaa876fe9e27e67edcb055b2ba2` |

The record is 284 bytes. The fixture's manifest is 811 bytes for release
0.11.0. The envelope follows from the recorded manifest literal.

```python
def envelope(index, payload):
    digest = hashlib.sha256(index).digest()
    return b"FQS1" + struct.pack("<I", len(index)) + digest + index + payload
```

Negative fixtures change the directory or payload independently. Further
fixtures carry a correct new directory hash but declare a false sample
shape, a 16,777,217-byte expansion, an unknown type, an incorrect data
digest or an incorrect specification digest. Python `zlib.compress` at
level 9 on 65,537 ASCII A bytes produced the expansion test stream. Its
valid stored digest permits inspection but its declared raw length of
284 is insufficient for replay. No encoder runs inside the reference tests.

## Numerical controls

- With columns 1 and x, the normal equations have diagonal entries 5 and
  10 and right side (10,13). The slope is 1.3, residual sum of squares is
  1.1 and the fitted mean at x = 3 is 5.9. See [reporting](reporting.md)
  for the independent Gaussian log likelihood −3.309373334448933.
- For consecutive observations (1,1,0,0,1), a no-intercept one-lag
  regression has cross-product 1 and lag sum of squares 2. The coefficient
  is 0.5, second forecast 0.25 and ML variance 0.375. A zero prior mean,
  unit prior precision and unit inverse-Wishart scale give posterior mean
  coefficient 1/3 and mean variance (1+2−1/3)/5 = 8/15.
- The policy x(t) = 0.8 x(t−1) + 0.3 e(t) with a single unit innovation
  produces 0.3, 0.24 and 0.192. The dated sample 100, 110, 121 has constant
  growth and zero growth difference. The fixed generator's two responses
  are 2 and 1 from an intercept of 1, slope 0.5 and errors 0 and 1.

Absolute tolerances of 1e−10 for small linear systems and 1e−9 for the
report likelihood cover floating-point factorization and logarithm rounding.
Bytes, names, masks, seeds, key order and discrete comparisons are exact.

### Additional numerical controls

The inputs for logit, Huber, PCA and ARDL were also checked independently
in R 4.6.1 with `stats` and MASS 7.3-65.

- A saturated logit has one positive observation in four at x = 0 and
  three in four at x = 1. The two probabilities are 0.25 and 0.75.
  `glm` with binomial family gave both within 6e−13.
- Symmetric clusters shift each of four observations together. The
  Huber location equation has intercept 1 and slope 2. `MASS::rlm`
  predicted 5 and −1 at 2 and −1 to within 1e−14. Each sampled cluster
  contains the complete design, so all 20 resamples retain rank.
- For the binary quantile regression, each group's second and fourth
  order statistics identify the quartiles. The lines are −1 + 5x and
  1 + 7x. At x = −2 their predictions are −11 and −13, a crossing.
  The three regression cases allow absolute error of 1e−9.
- The centered PCA cross-product is diagonal with entries 8 and 2.
  Component one explains 0.8 and scores (3,−1) at 3, also obtained
  with `prcomp`. First differences of the ARIMA levels are 2, 1, 3, 2.
  The mean is 2 and ML variance 0.5. Two periods ahead the forecast
  is 13 with variance 1.
- In the ARDL case `lm` on eleven quarters with a constant, one lag and
  current orders gives 3.7221801294559436 at lag 5 and orders 4.
  The [NumPy control](../../../../finstack-quant-wasm/tests/facade/econ_cases.mjs)
  gives 3.7221801294559453. The prediction tolerance is 1e−10.
- With unit prior and measurement variance, the first reading of 2
  gives state mean 1 and variance 0.5. A missing date and one forecast
  step add two units of process variance and a further unit of measurement
  variance gives 3.5. The state, PCA and ARIMA controls allow 1e−12.
- The GJR variance example uses the sign-constrained SciPy SLSQP
  [reference calculation](../../../../goldens/data/econ/volatility.py) and the same limits as the
  [estimator tests](../volatility.rs). The Gaussian log likelihood is
  89.5011802648649 within 1e−9 and the next variance is
  5.069066681934672e−5 within 1e−10.
