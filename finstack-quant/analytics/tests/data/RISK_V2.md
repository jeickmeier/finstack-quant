# Independent risk references, version 2

The [manifest](risk_v2_manifest.json) records the approved single-rounding
convention, the cases in execution order, input and target SHA-256 digests,
date spans, operations and comparison rules. This is an offline reference
worksheet. It contains neither observed engine results nor claims about passing
builds. It applies to all listed cases on every host. There is no valuation
date, calibration, trading calendar or stochastic model. The dates label
observations and determine alignment only.

## Registration and decoding

- [Risk](risk_v2.json) supplies 129 ordered cases. All require direct Sharpe
  and volatility on each public host and a separate check of the conversion
  in native and wasm32 Rust. The nine `direct` cases use arbitrary positive
  binary64 factors outside the six panel frequencies. They have no panel
  operation. Each of the remaining 120 cases requires all six panel operations
  on ticker X, both fresh and restored. The 978 public result records comprise
  258 direct and 720 panel results per host before repeat checks.
- [Derived](derived_v2.json) supplies six cases with benchmark column 1.
  Evaluate each registered method for X. The factor matrix contains just
  the benchmark column. Apply both total and already-excess conventions
  to these same supplied observations.
- Dates increase by one calendar day starting at the opening date. Every
  ticker is active on every subsequent date. The final date equals the last
  close. A width W first closes at day W. The manifest lists ordered rolling
  spans and derived closes. Width one has a dated unavailable estimate at
  every close. There are no missing observations here.
- Each word consists of 16 lowercase hexadecimal digits in most significant
  byte order. Input values are finite. `[word,count]` repeats a value exactly
  count times. A single annual rate applies at each active close. Every
  rolling window has a separate target in date order. Special outputs use
  `nan`, `inf` or `-inf`. The `error` tag marks a computation failure.
  A failed operation returns no values. The worksheet stores a single error
  tag for a failed rolling call and no excess words when conversion fails.
- The input identity for price, W60 and seed histories is specified below.
  All routes use simple decimal returns. Daily, weekly, monthly, quarterly,
  semiannual and annual mean 252, 52, 12, 4, 2 and 1 observations per year.
  Frequency is an explicit convention independent of the labels.

## Calculation and independent checks

The worksheet was prepared outside the tests with CPython 3.14.9,
libmpdec 4.0.0 and exact integer fractions. No implementation under test
participated in reference generation. All source floats were decoded as
exact binary rationals, including annual decimal cash and frequency.

### Cash

The [enclosure archive](risk_v2_cash.csv) is keyed by annual input and
factor words. For each nontrivial pair, form the exact sum of one and the
annual return at 1,500 decimal digits and verify equality to the exact
rational sum. Enclose its correctly rounded decimal logarithm between the
adjacent decimal numbers. Divide the endpoints by the exact positive
factor with rounding toward minus and plus infinity respectively. Take
the exponential at both ends, move outward one decimal neighbor, then
subtract one with the respective directed rounding. Retry at 96, 192,
384 and 768 decimal digits until both bounds select the same binary64
word under round-to-nearest, ties-to-even. The precision field gives the
last step reached and the bounds retain its digits. All 40 transcendental
rows resolved, including 12 requiring 768 digits. For the 17 identity
and five square rows, bounds are exact fractions. The annual word
preserves the zero sign on the identity route.

A separate algebraic check of all 62 rows used the exact factor p/q.
For a rounding midpoint m, compare `(1 + m)^p` with `(1 + annual)^q`
by integer cross multiplication. Test both adjacent midpoints, admitting
equality only on the even side. This also tests lost growth at −1,
underflow to zero and overflow at the upper midpoint. At factor 0.5 and
annual 2⁻⁵² the exact result 2⁻⁵¹ + 2⁻¹⁰⁴ is a midpoint. In S1–S7
the second-order correction resolves cases where first-order division
lands exactly on a half-subnormal. The archive also covers both neighbors,
sign reversal and annual controls.

Daily cash A (0.2) rounds to `3f47b756d3eda9fb`. Daily cash B (0.02)
rounds to `3f1499bf05ebd23c`. All following calculations take this
**rounded** periodic rate c as their exact input. Each aligned excess
observation separately rounds its arithmetic difference from c. Equality
gives positive zero except for negative zero minus positive zero.

### Risk

Compute the exact rational mean μ and centered sum of squares Q, weighting
each distinct return by its integer multiplicity. Verify the wide cases
again by summing squared pairwise differences with both multiplicities
and dividing by the observation count n. Set the sample variance to
`Q / (n − 1)`. The annualized volatility is the positive root of the
variance times the exact frequency. Use frequency one for period volatility.
The squared Sharpe target is `frequency × (μ − c)² / variance`, with the
sign of μ − c. This uses the original observations and rounded cash,
before rounding any displayed excesses. The scalar uses the whole history.
Compute rolling windows independently of prior states.

For each root, obtain a candidate using 120 decimal digits. Compare its
adjacent midpoints squared to the exact radicand, resolving ties to even.
An independent check represented input values as integer multiples of
2⁻¹⁰⁷⁴, used `n × sum(x²) − sum(x)²` in those units, and verified the
squared midpoint inequalities without computing a floating-point root.
This check covered every scalar and successful window and the first
unrepresentable output of each failed operation. The W8,193 and W32,769
annualized roots round to `0x1.3c01097c20f21p-52` and
`0x1.0ed4bea73e28dp-52`. The two W63 cash A orders give exactly 16.

Insufficient history gives NaN. Constant returns give positive zero
volatility and signed infinite Sharpe unless excess is zero, which gives
NaN. Exact cancellation on a varying sample gives positive zero Sharpe.
Positive dispersion or nonzero ratios outside the representable range
fail independently. For example, the half-subnormal annual volatility
fails while Sharpe is 0.5. At daily frequency this dispersion is rescued.

| Failed operation | First failing location |
| --- | --- |
| S1_opposite, S2, S2_vary, S5_next, S5_opposite | Cash rounds to zero before the first affected output |
| growth_zero, growth_overflow | Direct cash conversion loses positive growth or exceeds range |
| half_subnormal, overflow_volatility | Scalar and first rolling volatility underflow or overflow respectively |
| rescued_subnormal | Period volatility only, at the lower midpoint |
| delayed_underflow | Second rolling volatility window, closing on day 5 |
| tiny_ratio_-1, tiny_ratio_1, overflow_cash_ratio | Scalar and first rolling Sharpe outside finite nonzero range |

### Derived consumers

Use exact centered cross products on each paired window, including each
rolling slice. Let X be the asset, B the benchmark, μ and ν their means,
and Qx and Qb their centered sums of squares. Let C be the centered cross
product. The slope β is C/Qb and R² is C²/(Qx Qb). Adjusted R² is
`1 − (1 − R²)(n − 1)/(n − 2)`. Jensen alpha is
`252 × (μ − c − β(ν − c))`. The one-factor regressions take the raw
intercept μ − βν, subtract c only in the total-return case, then
annualize by 252. In `large_cash`, subtracting cash observation by
observation would erase the asset's small deviations. The true slope is
one half. In `orthogonal` the centered vectors have disjoint support and
exactly zero slope. R² is undefined for a constant asset. A constant
benchmark window gives unavailable slope and alpha. A second exact check
solved the two normal equations by determinants of the uncentered sums
for every full sample and rolling slice.

Treynor is `252 × (μ − c) / β`. Zero beta with positive reward gives
positive infinity. Absolute M² is `252 × (c + (μ − c) × sqrt(Qb/Qx))`,
undefined for a flat asset. The nonconstant samples have rational
volatility ratios, so a second check of M² used only integer square roots
of the reduced numerator and denominator followed by rational arithmetic.
Treynor, absolute M² and all alphas are annual decimal values.
Beta, both fit statistics, modified Sharpe and Sharpe are dimensionless.

The nonconstant six-observation samples have opposite equal departures
and four zeros around the exact mean. Skewness is zero. With S4 the
sum of fourth central powers, the unbiased excess kurtosis
`(n − 1)((n + 1)(n S4/Qx² − 3) + 6) / ((n − 2)(n − 3))` is 2.5.
The Cornish–Fisher transformation is increasing everywhere. For 87.5%
confidence the lower normal quantile z starts with
−1.15034938037600817829676531083058533654439506738588. This was
obtained by 330 bisections in [−2, −1] at 120 decimal digits, integrating
the normal power series through term 104 with π from Machin's formula.
Both final endpoints gave the same rounded result. The signed tail
quantile is `μ + sqrt(Qx/5) × (z + 2.5(z³ − 3z)/24)`. Divide μ − c by
its absolute value only for a strictly negative tail quantile. Flat or
nonnegative-tail cases give NaN.

## Historical controls and approved reference changes

### Seed 17 and transition worksheets

`seed17_1.hex` and `seed17_2.hex` hold the 40,000 daily returns of seed 17 as
binary64 words, one per line in 16 lowercase hex digits. The four
`daily_w63_*.csv` files, read in numeric order, hold the 39,938 daily Sharpe and
annualized volatility pairs of window 63. Daily labels start at 2020-03-04, and
shorter histories use the same prefix. Python Decimal at 90 significant digits
evaluated each window on its own from the exact inputs: arithmetic mean, sample
deviation with divisor W−1 from a second pass, the geometric daily equivalent
of the binary64 annual cash rate 0.02 and √252 annualization.

`eviction.csv` holds 68 requests, with inputs, annual cash, opening date and
both dated outputs in pipe-delimited arrays. Each row uses consecutive days and
252 observations per year. The W4 and W63 paired cases start on 2023-12-31 with
the return 1.1 on 2024-01-01. Other rows cover one-ULP spreads, a squared scale
ratio below the binary64 range, cancellation, signs and constant risk. Python
Decimal at 800 significant digits gave the values.

### Differences

The [original price and W60 files](../../../../finstack-quant-py/benchmarks/data)
and [seed files](seed17_1.hex) and [transition file](eviction.csv) retain their
identities and assertions. [Price returns](price_returns.csv) give ASSET
and BENCH consecutive price differences divided by the preceding price,
each computed as a rational and rounded once. Their 9,999 big-endian
words per column hash to the two original price-return digests. The
price grid starts on 2000-01-01. [W60 inputs](w60_inputs.csv) give the
252 original bench and benchmark words. They freeze the 17-point cycle
of integers −8 through 8 times binary64 0.001 and the second column
times binary64 0.95, each product rounded separately. The opening is
2024-12-31. Both CSVs have no header.

The [price and W60 differences](risk_v2_changes.csv) and
[seed and eviction differences](risk_v2_seed_changes.csv) retain every
changed position as a headerless record with case ID, zero-based output
index, historical Sharpe word and single-rounded Sharpe word. Each file
stores only differences. Unlisted positions retain the original reference.
Seed prefixes use the same indices. All 50,080 historical pairs reproduced
using the unrounded intermediate growth at 120 decimal digits. Recomputing
with the approved cash word and checking every result against exact
integer midpoint inequalities gave the following changes. All decreases
are in dimensionless Sharpe units. No sign, class or volatility changed.

| Case | Outputs | Decreases | Most negative difference |
| --- | ---: | ---: | ---: |
| price_10000 | 9,937 | 1,040 | −2.842170943040401e−14 |
| w60_252 | 193 | 46 | −2.220446049250313e−16 |
| seed17 | 39,938 | 4,173 | −8.881784197001252e−16 |
| w4_cash | 6 | 5 | −1.3322676295501878e−15 |
| w63_cash | 6 | 5 | −3.552713678800501e−15 |

The 2,500 and 10,000 seed prefixes contain 264 and 1,076 decreases.
Seed cancellation checkpoints 561, 6,737 and 17,466 change. Other seed
checkpoints remain identical. The periodic, reset and remaining 66
transition controls use zero cash. In the [benchmark check](../../src/benchmark/tests.rs)
the previous period literal ends in `d23b` and the single-rounded word
in `d23c`. Both give the same independent rounded annual alpha
`3fb4bc315cfac964` and sample Sharpe `40320a14816f1aec`. The original
decimal Sharpe target lies one representable step below that value.

## Comparison rules

Cash, aligned excess, transport and exact projection controls require
word equality. NaNs use the declared class, with missingness checked
separately. Signed zeros, infinities and subnormal targets require exact
words. Normal estimates require the same sign and class. The strict
relative limit is 4e−15 below magnitude 1e−12 or above 1e16. In the
remaining range the strict absolute limits are 3e−14 below 0.01 and
1e−12 otherwise. The manifest records the binary64 cutoff words.
These protect tiny and very large projections from scale-insensitive
absolute limits and preserve the historical near-zero cancellation budget.
Retain any tighter historical requirement alongside these limits.
Derived finite values use absolute error below 1e−12 in their own units
to accommodate floating regression and quantile evaluation, including
near-zero coefficients. This budget does not apply to the risk projections.
The [reference policy](../../../../docs/decisions/project/0014-financial-reference-evidence.md)
requires independent evidence and authorization for changes.
