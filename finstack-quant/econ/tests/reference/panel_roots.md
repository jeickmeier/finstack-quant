# Panel unit roots · 2026-12-29

S9.2 D045 and the panel subset of E045, with factor extraction related to
S10.8. Quant 0.11.0 development uses the
[FriedmanJP 2.1.0 scope](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/docs/src/teststat/panel_unit_root.md).
No pinned Julia runtime comparison is claimed.

## Statistic and calibration contracts

Use a complete panel with consecutive integer periods and comparable units
for cross-sectional operations. Each input vector contains one unit in time
order. Test specifications declare an exact lag count, with zero for no
lagged changes. The result gives retained response dates after all lag and
forward transformations. A constant means an individual intercept and a
trend adds a separate linear trend per unit. No data-dependent lag selection
is performed.

The [Stata panel unit-root manual](https://www.stata.com/manuals/xtxtunitroot.pdf#page=22)
and [Breitung and Pesaran](https://www.bundesbank.de/resource/blob/703276/ca6cb8da88329b758fc79a961efd8579/472B63F073F071307366337C94F8C870/2005-11-30-dkp-42-data.pdf#page=19)
describe the underlying regressions. The following comparisons use the
fixed raw statistics. All the panel-level critical values and probabilities
come from simulation, including the centering and scaling of LLC and IPS.
Do not compare the raw statistics directly with asymptotic z thresholds.

| Method | Statistic and assumptions | Reject |
| --- | --- | --- |
| LLC | Partial out lagged changes and deterministic terms in each equation. Divide both residual vectors by that unit's innovation scale. Pool without a constant and use the number of stacked rows as the variance divisor for the basic common-slope t. | Lower |
| IPS | Equal-weight mean of the individual ADF t statistics. | Lower |
| Breitung | Under intercepts remove each unit's initial usable level, prewhiten both series and weight by the inverse innovation variance. Under linear trends use a forward Helmert transform of prewhitened changes and endpoint-detrended filtered levels. | Lower |
| Fisher | Negative twice the sum of log MacKinnon ADF probabilities. An unresolved zero probability raises an error. | Upper |
| Hadri | Mean KPSS ratio using unit-specific Bartlett long-run variances and the requested bandwidth. This is the stationary null. | Upper |
| CIPS | Mean untruncated [Pesaran CADF](https://doi.org/10.1002/jae.951) t. Include lagged cross-sectional mean level, current and lagged mean changes and lagged own changes. | Lower |
| Moon–Perron | Model B t-b with t-a also reported. Remove individual intercepts, estimate the pooled AR pilot, project off its residual loading space and apply the short-run variance bias correction. Use the requested Bartlett bandwidth for long-run variance. | Lower |
| PANIC | Remove the loading space of uncentered differences, recumulate the residuals and use no-constant ADF fits. Center Fisher's statistic at twice the unit count and divide by twice its square root. The null concerns idiosyncratic unit roots. | Upper |

For the last two methods see [Bai and Ng, sections 3–4](https://www.columbia.edu/~sn2294/papers/newpanic.pdf#page=6).
The Moon–Perron model B correction uses the transition count as T,
ψ = −σ²/2, K-a = 3 and K-b = 2. The factors are extracted by Core's bounded
thin SVD of the method-specific innovation block. The requested factor count
must leave residual variation. The loading directions must be individually
identified. PANIC reports separate ADF diagnostics on recumulated scores
with a constant. Their interpretation depends on the chosen factor axes.
There is no automatic rank search or joint common-trend count.

## Independent checks

Run `Rscript --vanilla finstack-quant/econ/tests/reference/panel_roots.R`
from the repository root. The [worksheet](panel_roots.R) uses base R 4.6.1
QR regression, dense orthogonal projectors and a complete forward Helmert
matrix. Its SHA-256 is
`ef309bf71eec928db714e432e142ca298b356e34bcb65c55081bca4c0afcae66`.
The [integration tests](../panel_roots.rs) use the four twelve-date series
printed in the worksheet. The absolute budget of 2e-10 allows for different
factorization paths and special-function rounding. Lag-one cases exercise
the Breitung trend, CIPS augmentation and the Moon–Perron bandwidth.
Gaps, short rows, unsupported deterministic terms, exhausted rank, invalid
simulation sizes and excessive work are rejected.

On 2026-12-29 the installed Python 3.14 wheel and the Node facade ran
all eight methods on the twelve-date panel. The raw statistics agreed
with the fixed controls within the declared budget. In the order of the
table the two hosts produced the same exceedance counts of 8, 11, 13,
17, 0, 15, 20 and 24 with seed 123, 39 draws and one retained factor for
the last two rows. Hadri reached the lower resolution of 0.025.

The Fisher and PANIC controls also use statsmodels 0.15.0 with the same
four series. The independent calculation reconstructs the discarded
singular components directly.

```python
import numpy as np
from statsmodels.tsa.stattools import adfuller

y = np.array([
    [1, 3, 2, 4, 7, 8, 6, 5, 9, 7, 8, 12],
    [5, 6, 2, 4, 3, 1, 8, 7, 5, 9, 10, 7],
    [9, 8, 6, 2, 1, 3, 5, 7, 6, 4, 6, 1],
    [2, 3, 1, 4, 7, 9, 6, 8, 4, 3, 7, 8],
]).T
p = [adfuller(col, regression="c", maxlag=0, autolag=None)[1] for col in y.T]
print("Fisher", -2 * np.log(p).sum())
d = np.diff(y, axis=0)
u, s, v = np.linalg.svd(d, full_matrices=False)
residuals = np.cumsum((u[:, 1:] * s[1:]) @ v[1:, :], axis=0)
p = [adfuller(col, regression="n", maxlag=0, autolag=None)[1] for col in residuals.T]
print("PANIC", (-2 * np.log(p).sum() - 8) / 4)
```

NumPy PCG64 provides an independent simulation replay of the 39 IPS
draws. Use seed 123 with stream zero, then apply the Box–Muller transform
and consume innovations by replication, date and unit. The second smallest
statistic sets the 5% cutoff. Eleven simulated statistics fall at or below
the observed value, giving p = 0.3 after correction.

```python
pcg = np.random.PCG64(0)
pcg.state = {**pcg.state, "state": {"state": 124, "inc": 1}}
pcg.advance(1)
u1, u2 = np.random.Generator(pcg).random((858, 2)).T
radius = np.sqrt(-2 * np.log1p(-u1))
angles = 2 * np.pi * u2
increments = np.stack([radius * np.cos(angles), radius * np.sin(angles)], axis=1).reshape(39, 11, 4)
levels = np.concatenate([np.zeros((39, 1, 4)), increments.cumsum(axis=1)], axis=1)
tbar = np.array([
    np.mean([adfuller(unit, regression="c", maxlag=0, autolag=None)[0] for unit in panel.T]) for panel in levels
])
print(tbar.mean(), tbar.std(ddof=1), np.sort(tbar)[1], np.count_nonzero(tbar <= -1.67634374112425))
```

## Simulation limits and size screen

The empirical p-value is (1 + inclusive exceedances)/(1 + replications).
Use a strict rejection beyond the reported 5% rank cutoff. A floor flag
identifies results beyond the simulated tail. Increase the replication
count to resolve smaller probabilities. Draws use PCG64 stream zero.
Independent Gaussian walks start at zero. Hadri instead simulates independent
Gaussian levels. CIPS and both factor tests estimate the contemporaneous
innovation covariance from centered changes with divisor T−1, then simulate
Gaussian walks with this covariance and repeat the transformations. These
are plug-in reference distributions. The simulation assumes serially
independent innovations and does not estimate a serial error process.

The [offline null inputs](../data/panel_roots.csv) have SHA-256
`735ea7a73299eb2ab60e770cf441376737a9a0003655f6491176135287853350`.
R seed 20261230 supplies 256 rows of three independent eight-date walks
in columns 1–24 and three independent eight-date Gaussian level series
in columns 25–48. The production IPS and Hadri simulations use seeds
9000 through 9255 and 39 replications, giving a 0.025 resolution. The
predeclared acceptance interval for each 5% test is 3–26 rejections,
from the central 99.9% binomial quantiles. This checks size for the two
independent designs. It does not qualify dependent panels or serially
correlated innovations.

An independent statsmodels 0.15.0 replay of all 256 rows gave 13 IPS and
11 Hadri rejections. For each row, initialize the NumPy example above with
state equal to its assigned seed plus one. Consume 468 uniform pairs and
interleave the two Box–Muller components. For IPS, reshape the first 819
normals into 39 panels of seven transitions by three units, accumulate in
time and prepend zeros. For Hadri, reshape all 936 normals into 39 panels
of eight levels by three units. Compare the unit-average ADF t to the
second smallest simulated statistic. Compare the unit-average
`kpss(x, regression="c", nlags=0)[0]` to the second largest. Individual
KPSS interpolation warnings concern univariate p-values and do not affect
these comparisons of raw statistics.
