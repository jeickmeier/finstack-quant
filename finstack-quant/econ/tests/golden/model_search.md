# Linear search and Gaussian regularization · 2026-12-29

Stage 8.1 (D001, E107, E117) and 8.7 (D024, E112) controls for
Quant 0.11.0 development. The original
observations and settings are in `model_search.json` and `penalty_path.json`.
The Rust integration tests use fixed targets. Agreement within 1e−10 absolute
is required for these small well-conditioned designs, consistent with the
coordinate solver's relative score tolerance. Column identities, retained
rows, unavailable influence quantities and fold labels must agree exactly.

## Independent least-squares controls

R 4.6.1 `stats::lm` on the two orthogonal columns gives coefficients
(10, 2, 0.5), residual sum of squares 8 and two-sided p-value
0.3143726376470167 on z. Removing z leaves (10, 2), RSS 10 and p-value
0.004659214943993928 on x. Using `extractAIC` with k equal to log(8)
gives 5.94403149387335 for x and 6.238324625039504 for x plus z. The
BIC searches select x. Eliminating terms at the 0.05 level reaches the
same model. A forced z remains present even if deleting it improves BIC.

Every leverage in the x model is 0.25 and their sum is the rank, two.
The first deleted prediction residual is −2. R `rstudent` gives
−1.4638501094228 and −0.41522739926869956 for the first two rows.
R `dffits` gives −0.8451542547285166 and −0.2397316507426919.
A single varying slope has VIF one. With z replaced by
(−2, −1, 0, 1, 2, 3, 4, 5) and inverse-variance weights
(1, 1, 1, 2, 2, 2, 3, 3), `lm` gives x slope 1.4913176710929517,
row-one externally studentized residual −0.4847599050391227 and
row-seven DFFITS −1.39174664959297. Weighted auxiliary regression gives
VIF 1.279673135852911 for both slopes.

The alias fixture puts twice x ahead of forced x. The strict fit must
reject the rank loss. Pivoted omission retains x, omits its duplicate and
rejects a request forcing both. The constant and required slopes enter
first. Remaining columns pivot by descending residual norm relative to
their original centered, whitened norm, with numerical threshold
8 n times machine epsilon and a final strict scaled-SVD check.

## Independent path controls

The x and z columns already have population deviation one and mean zero
in both folds. Statsmodels 0.15.0 `OLS.fit_regularized` with an explicit
constant and ridge vector (0, 1, 1) gives (10, 1, 0.25). The absolute
pilot slopes exceed the 0.01 floor. Inverse absolute weights are (1, 4).
For the L1 fits, independent Statsmodels penalty vectors (0, 1, 4) and
(0, 0.25, 1) give (10, 1, 0) and (10, 1.75, 0). Each held-out block
differs in intercept by two. The two path validation MSEs are 5.25 and
4.3125. Replacing the validation block with x = (−3, −3, 3, 3) and
y = (7.5, 8.5, 13.5, 14.5) gives ordered validation MSE 9.3125 at 0.25
using the unchanged first-block pilot and training scales.

At the smaller penalty the final training MSE is 1.3125, objective
1.09375 and maximum KKT violation zero. Duplicating x and fitting an
ordinary lasso gives the same optimum with nonunique slope allocations.
Only the objective and KKT residual are checked for that case. The OLS
refit recovers (10, 2) on all eight original rows. Its intervals are
unadjusted for model choice.

The score convention is n log(RSS/n) plus the coefficient penalty,
counting the intercept and active slopes. At 0.25 the AIC, BIC, HQIC
and EBIC with gamma one are 6.175469723869134, 6.334352807228806,
5.103867196214916 and 7.720647168348696. EBIC counts both possible
one-slope supports. For ridge and mixed paths these are support-size
criteria. They do not estimate the smoother's effective degrees of freedom.

The prior ordinary ridge, lasso and elastic-net controls and matched
Gaussian loss convention are in `regularization.R`. A new glmnet comparison
of the adaptive variant remains unverified. The R package was unavailable
locally and the CRAN index could not be reached. No Julia parity claim
follows from the R and Statsmodels comparisons.

Ordinary Statsmodels `fit_regularized` on the same design and penalty vector
(0, 0.25, 0.25) gives slopes (1.6, 0.4) for ridge, (1.6666666666666667,
0.3333333333333333) for the equal mixture and (1.75, 0.25) for lasso.
Each has intercept 10. A separate exclusion control marks row zero held
out and row seven pending, with zero or missing z on the remaining rows.
Base R regression on x at rows one through six gives (10, 1.5).
