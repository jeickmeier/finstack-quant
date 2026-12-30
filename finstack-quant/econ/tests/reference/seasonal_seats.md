# SEATS with autoregressive and moving-average factors

Stage 10.3 D087 and E099, alongside the adjustment and calendar controls
in [seasonal.md](seasonal.md). Run
`Rscript --vanilla finstack-quant/econ/tests/reference/seasonal_seats.R`
from the workspace root. Base R 4.6.1 generated the independent controls
on 2026-12-29. The script SHA256 is
`10bc3f560bc8cdd224fd1be700ff4c7adaa8765145d89bf2f89af65404846fbc`.
The Rust integration suite stores the resulting numbers as literals.

## Model conventions

AR coefficients use the regression sign and MA coefficients the positive
shock sign. Calendar, intervention and transformation effects use the
shared seasonal-adjustment pipeline. The selected SARIMA parameters are
held fixed during extraction. The conditioning sample for fitting can
differ from the extraction interval. SEATS uses the entire preadjusted
series with exact stationary covariances after differencing and diffuse
initial levels for the integrated factors. A constant in the stationary
equation is converted to the unconditional mean of differenced data.
For a seasonal difference the trend's own differences receive that mean
divided by the number of observations per year.

Root assignment follows the frequency and persistence rules in
[Novás et al., section 2](https://ilsm.dosm.gov.my/uploads/files/perkongsian_ilmiah/jurnal-statistik/2022/mac/Fixing-the-model-for-the-seasonal-component.pdf#page=3).
The fixed allocation used here has these conventions.

* Split each seasonal difference into its zero-frequency root, added
  to the trend, and the other seasonal harmonics. All ordinary
  differences belong to trend.
* Ordinary positive inverse roots at or above 0.5 go to trend.
  Negative real inverse roots of magnitude at least 0.8, or 0.9
  without another seasonal factor, go to seasonality. A complex
  pair requires magnitude above 0.8 and an angle within two degrees
  of a nonzero seasonal harmonic. Remaining roots are transitory.
* For a positive inverse root in seasonal-lag coordinates, split the
  corresponding cluster into trend and seasonal factors if the model
  has a seasonal difference or the root exceeds 0.2. Other clusters
  are transitory. No automatic seasonality override is applied.
* Report transitory fluctuations and irregular noise together in
  `irregular`. When the moving-average degree exceeds the denominator
  degree, keep the entire symmetric polynomial remainder there.

The implementation equates coefficients at every lag of the symmetric
power polynomials. It finds candidate minima of the trend and seasonal
pseudo-spectra on 4,096 angular intervals with local refinement and
transfers the constant parts to the irregular. It verifies the resulting
spectral identity coefficient by coefficient. Stationary autocovariances
come from backward substitution followed by the Yule–Walker equations.
The conditional weights solve a finite Toeplitz covariance system.
After integrating the trend and estimating its diffuse initial levels,
the implied seasonal signal must reproduce the distinct projection of
its seasonal differences. A model with no seasonal pole, materially
negative irregular spectrum or unresolved projection returns a
diagnostic without substituted estimates.

## Independent controls and limits

The R control specifies the factor allocations explicitly and solves
the spectral equations by QR against 257 complex-frequency evaluations.
It integrates stationary spectra at 32,768 midpoint frequencies and
solves all dated trend, seasonal and recombination equations together.
This independently checks propagation of stationary initial uncertainty,
which would be lost by treating every AR root as diffuse.

The quarterly fixtures use 24 observations beginning in 2018 Q1.
The monthly fixture uses 48 observations beginning in January 2018.
Checks include positive persistent and transitory roots, a negative
seasonal root, a conjugate harmonic pair, both signs of a seasonal
AR coefficient, multiplicative AR cross-lags, a longer MA numerator,
a stationary seasonal process with intercept, and seasonal drift.
For the quarterly AR coefficient 0.65 with MA coefficients −0.5 and
−0.6 the first trend is 14.245668553884153 and the final adjusted level
is 24.58544569753317. The alternate MA pair −0.4 and 0.8 implies a
negative irregular variance of −0.2308348644407893 at unit aggregate
innovation variance, so the model cannot be decomposed.

Component comparisons use an absolute tolerance of 2e−8 for accumulated
spectral, dense-system and diffuse integration differences. Every
original level must recombine within 2e−11. These are matched fixed
model controls. Automatic X-13 model approximation, parameter changes
to force admissibility and a separate transitory output are outside
this comparison. No direct Census executable or Julia result is
asserted here.
