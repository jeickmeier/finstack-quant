# Credit calibration benchmark controls

These fixed arrays were prepared offline from the decimal observations in
[credit_panel.json](../credit_panel.json), [legacy_credit.json](../../../tests/data/legacy_credit.json),
[credit_t1.json](../credit_t1.json) and
[dominant_credit.json](../../../tests/data/dominant_credit.json).
[SHA256SUMS](SHA256SUMS) records the bytes of the inputs and references.
The benchmark reads these arrays before timing. No production calibration
output entered their calculation.

## Inputs and reference calculation

The ordinary panel starts on 2020-01-28. The legacy panel ends on
2024-03-15. Both grids are monthly. The first path is generic, followed by
issuer paths in increasing identifier order. The issuer count in each
filename selects a prefix of the panel. The ordinary, legacy and short
books have 36, 36 and 24 observations respectively. The small DTS and EWMA
cases use the four dates from the dominant panel.

The reference calculation used Python binary64 conversion of each decimal
spread to basis points, rounding each level before differencing. The
fixed-loading sample books use exact rational means, residuals,
centered products and shrinkage. This matters for non-refining levels.
After a unit-loading peel, the weighted sum of residuals over identical
membership and weights is exactly zero by cancellation. A first offline
calculation using 90-digit decimal division introduced spurious variance
of order 1e-179 on those axes. The rational calculation eliminates the
reference error without changing tolerances. Regressions, EWMA and
square roots use Python Decimal at 90 significant digits, round-half-even,
with binary64 inputs imported exactly. Stored numeric targets were rounded
to binary64 once at publication. Each calendar and request digest was
independently calculated with Python hashlib on compact, sorted JSON
prefixed by the canonical version bytes `finstack-canon/c1\0`. The two
payloads are the frequency and full date grid, and the complete
configuration and original decimal inputs, each as a two-element array.

- Generic and hierarchy loadings use centered least squares with an
  intercept. Fitted hierarchy predictors exclude the issuer before any
  level updates. Application uses the inclusive bucket factor with no
  intercept. Elected and explicitly authorized non-refining loadings are
  one. R² uses the signed reduction in sum of squares relative to the
  centered response. Residual RMS divides by the observation count.
- Historical DTS weights use duration in years times beginning-of-period
  spread in bp. Anchor weights use the as-of spread. All other books use
  equal weights. The repeated rating and region groups have identical
  membership. The distinct books split each rating into two regions and
  each region into two sector buckets. The mixed book elects odd-numbered
  issuers and fits even-numbered issuers.
- Annual sample covariance is twelve times centered cross-products divided
  by the number of changes minus one. The diagonal strategy retains only
  marginal variances. EWMA uses zero-mean squared moves weighted by lambda
  to the observation age, normalized by total weight. The two decay factors
  are 1e-240 and 0.9999999999999999.
- The Ledoit–Wolf identity target uses the mean diagonal of the centered
  population covariance. The shrinkage numerator sums squared Frobenius
  distances from individual centered outer products to that covariance
  and divides by the squared observation count. Divide by squared distance
  from the covariance to the target and cap at one. Annualize the blend
  once. Quarter forecasts use 0.25 years.
- In the sparse book issuer 0000 is alone in its region. Its residual
  volatility is the arithmetic mean of the annual volatilities of 0003
  and 0006. The fourteen remaining IG members carry explicit 10 bp
  annual volatility overrides. They cannot supply the peer estimate.

## Layout and precision

Per-issuer `loading` entries give the decision, signed applied slope, and
optional pair of R² and RMS, generic first. There is no slope shrinkage
in these cases. The `risk` tuple gives the anchor adder in bp, annual
variance in bp², annual volatility in bp and quarter volatility in bp.
The strategy matrices are row-major with generic first and then sorted
factor IDs. The diagnostic companion files use the same issuer order.
Peer counts exclude the subject for fitted levels, include it for
elected levels and are zero for non-refining unit proxies. Intercepts
include generic first. Dated residuals and factor histories align with
the movement end dates. The three work counts are panel passes, member
lookups and exclusion requests. The period file holds next-day levels
and deltas for every issuer and bucket.

The numeric bound is 1e-10 times the larger of one and the target
magnitude in reported units. It permits accumulated rounding across
weighted means, centered regressions, products and cancellation over
500 issuers and 35 changes. Exact real residuals below the resolution
of a rounded predictor, including the smaller peers in the dominant
DTS case, can round to zero. Tiny EWMA controls below 1e-100 use a
strict relative bound of 1e-13 to exclude loss of the final nonzero
move. The original scalar controls retain their separate bounds. Dates,
identities, counts, membership, diagnostic categories, masks and source
digests are exact.

## Timing and isolation

The repeated-bucket benchmark reuses a calibrator. Representative and
scale runs construct it from cloned settings in the timed call. Those
three groups use Criterion SmallInput with untimed input cloning and
batched output destruction after the timer. The JSON request benchmark
times a complete decode, construction, calibration and output drop.
First reads prepare a fresh or checked-restored model outside timing.
Warm reads reuse an initialized model. Four-reader runs include the
start barrier, thread creation and joins. Diagnostic builds collect work
from each reader on its own thread.

Each mixed iteration runs four ordered calibrations. The primary sequence
is legacy 50, dominant DTS, rejection, legacy 50. The held-out sequence
is rejection, sparse, legacy 25, dominant DTS. The rejection has missing
observations for issuer 0047 at index 22 and issuer 0049 at index 1.
Issuer 0047 must fail first. Each result, including the failure, remains
alive through the timed batch. The ordinary, sparse, dominant and failed
requests are also measured individually.
