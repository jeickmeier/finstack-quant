# Generalized and simulated moments (8.3)

The [integration tests](../moments.rs) exercise callback-driven estimators with
fixed inputs. The [linear IV tests](../causal/gmm.rs) separately cover exact
solutions, instrument scaling and rank. The wire examples use the same
three-row location problem and autocorrelations of the series 1, 2, 3.

## Overidentification reference

[CodeSplash Academy's Hansen J example](https://analytics.codesplash.ai/learn/methods/185-hansen-j-test.html)
reports the [R gmm](https://cran.r-project.org/web/packages/gmm/refman/gmm.html)
linear formula fit with `vcov = "MDS"`. It gives J = 0.048452 on one
degree of freedom and upper probability 0.825779. These published results
were checked against an independent base R matrix calculation. The [package replay](moments_check.R)
requires the gmm package, which was unavailable locally.

[The 200 observations](../data/moments.csv) are synthetic. The SHA-256 digest is
`ecfb7bb90755586060dbd19d29b3d59d98051169a75e345f31fe8a511a851754`.
Use R 4.6.1, with its default Mersenne Twister and inversion normals with seed 2026.
Draw four consecutive unit normal vectors of length 200 in the order
z1, z2, u, v. Set x = 0.8 z1 + 0.5 z2 + 0.6 u + v and y = 1 + 0.7 x + u.
The final four columns are y z1, y z2, x z1, x z2 so that a caller need
only provide a matrix-vector product for the model. Base R's `write.table`
with comma separation and no row names or quoting serialized the inputs.

To compare the package's first-stage choice, use the constant and x for
X, the constant and both z columns for Z, and n = 200. The package's linear
formula starts at the IV solution. In the nonlinear API use `optimal` with
that consistent pilot, centered scores and zero Bartlett lags. This fixes
the same matrix for the second solve. The separate `two_step` option in
the nonlinear API starts with identity weighting.

For the independent reference, define D = Z′X/n, b = Z′y/n,
H(W) = (D′WD)⁻¹D′W and c(W) = H(W)b. In base R use `solve` on each
system. The pilot with W = (Z′Z/n)⁻¹ is (1.1490191694445444,
0.6325807095818895). For any coefficient vector, multiply each row of Z
by its corresponding residual. Center each column, then take the cross
product divided by n to form S. With W equal to the inverse of S at the
pilot, the independent solve gives the following results.

| Quantity | Reference |
| --- | ---: |
| Spectral condition number of W | 1.609693072499653 |
| W, constant by z1 | 0.01961183030330176 |
| Constant | 1.1475061072304333 |
| Slope | 0.6358179540873119 |
| Criterion (b − Dc)′W(b − Dc) | 0.0002422590118704607 |
| Sandwich H S(final) H′/n, constant variance | 0.005903665138447346 |
| Sandwich cross term | −0.0002187530199457482 |
| Sandwich slope variance | 0.006970459204981667 |
| J | 0.04845180237409213 |
| R `pchisq` upper probability | 0.825779489324426 |
| Andrews–Lu AIC, BIC, HQIC | −1.951548197625908, −5.249865564173944, −3.3030006748302405 |

The [Andrews–Lu criteria](https://www.sciencedirect.com/science/article/pii/S0304407600000774)
subtract the excess restriction count multiplied by 2, log n or
2.01 log(log n), respectively, from J. The Hannan–Quinn coefficient is
strictly above two. Use identical samples when comparing candidates.

## Analytic controls

* The observed rows 1, 2, 6 imply a mean of 3 and centered sum of squares
  14. For every positive scalar weight, the fitted mean is 3, with
  sandwich variance 14/9. The adjacent product sum is −1, so a one-lag
  Bartlett window gives long-run variance 13/3. The interval (0, 6)
  places this solution at logistic coordinate zero with slope 1.5.
  An exponential mean instead targets log(3), with structural discrepancy
  derivative −3 and delta-method variance 14/81.
* Four equally weighted rows in the Cartesian product {0, 2} × {1, 5}
  give mean (1, 3) and centered covariance diag(1, 4). A shared location
  implies 1.4 under inverse covariance weighting, criterion 0.8,
  coefficient variance 0.2 and J = 3.2. This covariance stays fixed
  as the candidate location changes. Without centering, add the outer
  product of the mean discrepancy. At the identity pilot of 2, the
  resulting inverse has rows (5, 1)/9 and (1, 2)/9. Two-step weighting
  gives 5/3 and variance 2/9. By the rank-one inverse identity the
  continuously updated criterion is Q/(1 + Q) for centered criterion Q.
  Thus its minimum is 4/9 at 1.4. The iterated solution has the same
  fixed point and both have variance 1/5.
* The simulator's first innovation 99 is discarded. Each retained input
  has mean one, so the shift estimate for the same observed sample is 2.
  For independent observed and simulated paths of a common process, their
  mean variances add. At retained lengths 1, 3, 6 the factors 1 + n/L are
  4, 2, 1.5 and the variances are 56/9, 28/9, 7/3. The host example uses
  three zero innovations, no burn-in and the same factor 2.
* R `stats::acf` gives raw lags (14/3, −1/3, −2) and standardized lags
  (1, −1/14, −3/7) for 1, 2, 6. For centered x, assign each product to its
  later date and pad missing leading products with zero. Subtract its lag
  average and subtract x times the sum of both paired series divided by n
  for the estimated-mean correction. The second row at lag one is 2 and
  the third at lag two is −5. The ratio derivative subtracts the lag
  correlation times the lag-zero influence before dividing by variance.
  This yields −4/49 and −33/49 for the first row at lag one and last row
  at lag two. For 1, 2, 3 the first-lag product sum vanishes.

The absolute numerical tolerance 1e−7 allows for central differences,
damped least squares with a first-order stationarity check at 1e−8 and small, well-conditioned
weights (condition number up to four). Counts, rank and callback failure
behavior are checked exactly. Repeated seeded outputs check reproducibility
only. No Monte Carlo coverage claim follows from these examples.
