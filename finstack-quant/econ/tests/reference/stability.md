# Structural stability and multiple-break dating · 2026-12-29

Quant 0.11.0 development, stage 9.2 D044 and D046. Also covers the
break-related subsets of E041, E049 and E117. The Julia 2.1.0 catalogue
at revision `6df1a43128650bef96b84d5391a6262bd93b30b9` defines scope.
No numerical comparison with Julia is asserted.

## Controls and conventions

Run `Rscript --vanilla finstack-quant/econ/tests/reference/stability.R`
from the repository root to reproduce the independent reference. Base R
4.6.1 supplies QR regression, nested ANOVA, likelihood, F probabilities
and critical values. No Rust estimator output enters the reference.
The input is the first-release three-regime sample in the script and
`tests/stability.rs`. The first new row is the break, indexed by its
observed integer period. Candidate dates retain at least four observations
on both sides. The common sample has 18 observations, periods 100–117,
released on days 200–217. There is an intercept, no automatic lag search
and no weighting. Coefficients can all change at each date.

The hypothesis is stability under independent common-variance Gaussian
errors and fixed predictors. Each simulated test has its own upper tail.
The simulation repeats the whole trimmed search per draw. An inclusive
tail with one added to the exceedance and simulation counts gives a
minimum probability of 1/(B + 1). For size alpha, compare to the
floor(alpha times (B + 1))-th largest draw by strict exceedance. A
nonpositive rank leaves the critical value unavailable. Calibration
does not control joint rejection across different types of tests.

- The known split at 106 gives F(1,16) = 17.848184818481837 and upper
  probability 0.0006443397283717333. Its reference is valid only for
  prespecification. The corresponding unknown-date test repeats all 11
  splits in 49 PCG draws with seed 8. The existing independently reproduced
  PCG supremum in `src/structural_change/tests.rs` is below the observed
  statistic in all draws, giving 0.02. Score and likelihood-ratio
  scans on the same sample are monotone in the split F.
- The restricted Gaussian score tests adding interactions of all terms
  with each break dummy. The auxiliary regression of pooled residuals
  on the augmented design gives n times R squared. The likelihood ratio
  is twice the profile log-likelihood gain. For each sequence the three
  functionals are the maximum, average and log mean of the exponential
  of half each statistic. See [Zeileis on F, residual and score
  processes](https://research.wu.ac.at/ws/portalfiles/portal/19841727/document.pdf).
  The R values for F are 17.848184818481837, 4.53613408633609 and
  6.584394319898971. For LM they are 9.491419656786272, 3.117089406126422
  and 2.925193360819375. For LR they are 13.487339725403416,
  3.916263501473567 and 4.569663075031603.
- Following Brown, Durbin and Evans, one-step forecast errors divide
  by the square root of one plus forecast leverage. Production uses
  the equivalent expanding-regression deletion identity. With N recursive
  errors and r the elapsed fraction, divide their cumulative sum by the
  sample standard deviation and square root of N. The maximum absolute
  path relative to 1 + 2r is 1.1304291672080884. The maximum absolute
  difference between cumulative energy share and r is 0.2983389923832245.
  Under the stated Gaussian null, standardized recursive residuals form
  independent normals. The simulations use that law directly for these
  marginal tests. OLS CUSUM retains its asymptotic bridge reference.

## Dating and confidence sets

The shared [Bai–Perron pure-change dynamic program](https://doi.org/10.1002/jae.659)
minimizes total within-segment RSS for each count. BIC counts segment
coefficients, dates and one shared variance. R exhaustively checks every
single break and all 28 admissible pairs. The respective optimal RSS for
zero, one and two changes are 320.5, 151.5 and 4.5. Period 106 is optimal
for one change. The optimal pair is 106 and 112. The unweighted double
maximum is 526.6666666666666. Applying a union bound across all fixed-date
F laws evaluated at that maximum gives 1.6070236353777722e−12. These are
conservative finite-sample bounds, without asymptotic critical tables.

For each proposed true partition C with m changes and k coefficients
per segment, augment its design by the columns of a competing partition
P. Their common pooled design means the augmented model adds at most
mk parameters. Its residual sum of squares cannot exceed RSS(P).
Consequently the relative reduction RSS(C)/RSS(P) − 1 is dominated by
the reduction from the nested augmentation. Under C, the latter has
an exact scaled F law for the additional rank. Using the worst-case
additional rank mk gives numerator degrees mk and denominator degrees
n − (2m + 1)k. A union bound over all other admissible partitions covers
the optimization over P. Inverting that bound gives a simultaneous
confidence set for C at the assumed count.

The minimum RSS conditional on each ordered date is a prefix optimum
plus a suffix optimum. Retain a date when that best compatible partition
is accepted, preserving any gaps. At two changes and size 0.05 the
independently enumerated joint set contains only (106,112). Both profile
vectors are checked in full. If the denominator degrees are unavailable
or the partition count exceeds exact integer representation, the procedure
retains all candidate dates and warns. BIC-selected counts carry a warning
because the guarantee assumes a prespecified count.

## Factor loadings and simulation checks

The separate outcome in `stability.R` uses months 0–17 and cutoff day 520.
The first-stage input is the original monthly and quarterly archive in
`dynamic_factor_spec.schema.json`. The independent stacked Gaussian
conditioning calculation in `factors.R` reproduces its 25-step EM fit.
R refits the external outcome on each side of every possible split.
BIC selects month nine with loadings 2.0434327945161415 and
−2.9241843772142926. Production appends all smoothed factors in model order.
This is retrospective inference on an external regression conditional
on estimated factors. It omits first-stage uncertainty and suppresses
historical alarms. It does not test a change in latent rank or reestimate
a separate factor model on each side.

Compare deterministic controls to 1e−10 absolute for these well-conditioned
samples, 1e−20 absolute on the two sub-1e−11 F bounds, and 1e−8 for the
independent EM solver. Check indices, labels and decisions exactly.
`stability_null.json` stores 128 independent standard Gaussian samples of
length 12, generated offline in R with seed 21703. Set
`WRITE_STABILITY_INPUTS=1` when running the script to regenerate them.
Each test uses 19 simulations, independent PCG seeds 6900–7027 and nominal
size 0.10. The predeclared central 99.9% binomial range is 3–25 rejections
per statistic, covering supremum F, average LM, exponential LR and both
recursive tests. The suite also rejects impossible trimming, unavailable
break dates, a singular initialization, invalid simulation work and
mismatched factor vintages.
