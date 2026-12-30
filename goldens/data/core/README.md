# Core reference data

How each file was derived, what it covers and why its tolerance holds.
[fixtures.toml](../../fixtures.toml) records the origin of each file.

## `realized_variance.json` — 4 cases

OHLC realized-variance estimators, checked against
`finstack_quant_core::math::stats::realized_variance_ohlc`:

| Case | Estimator |
|------|-----------|
| `parkinson_two_day` | Parkinson (1980), high-low range |
| `garman_klass_two_day` | Garman-Klass (1980), OHLC |
| `rogers_satchell_two_day` | Rogers-Satchell (1991) |
| `yang_zhang_four_day` | Yang-Zhang (2000), drift-independent |

### OHLC reference procedure

Each expected value carries its own tolerance.
The original fixture used engine-generated targets. On 17 December 2026
the four targets were recomputed independently with decimal logarithms at
60 significant digits (`uv run --no-sync python -m goldens.generators.academic.realized_variance_reference`)
and rounded once to binary64. The first three
estimators average their two supplied OHLC bars. Apply
the fixture's annualization factor in each case. For Yang–Zhang use
previous close 101 followed by the three OHLC bars and sample variances of
the three overnight and three intraday log returns, each with denominator
two, the three-row Rogers–Satchell mean and the weight
`0.34 / (1.34 + 4 / 2)`. The fixed 1e-10 absolute tolerance covers binary64
logarithm and accumulation error on these annualized values.

| Estimator | Independent annualized variance |
| --- | ---: |
| Parkinson | 1.92346332993122812350939565097 |
| Garman–Klass | 2.36343735652753284336262857233 |
| Rogers–Satchell | 2.30094856692133932981809032805 |
| Yang–Zhang | 3.22689332155118798605351531032 |

References: Parkinson (1980) *J. Business* 53(1) 61-65; Garman & Klass (1980)
*J. Business* 53(1) 67-78; Rogers & Satchell (1991) *Ann. Appl. Probab.* 1(4)
504-512; Yang & Zhang (2000) *J. Business* 73(3) 477-491.
