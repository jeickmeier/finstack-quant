# S8.9 · Staggered adoption and event projections

D031, D032, E084 · 29 December 2026 · Quant 0.11.0 development.
The external comparison target is MacroEconometricModels.jl 2.1.0,
commit 6df1a43128650bef96b84d5391a6262bd93b30b9.

The [Rust tests](../adoption.rs) consume original panels and
[fixed R estimates](../../../../goldens/data/econ/did.json). Run the independent
[reference worksheet](../../../../goldens/data/econ/adoption.R) from the repository root with
`Rscript --vanilla goldens/data/econ/adoption.R`.
It ran with R 4.6.1 and jsonlite. Its SHA-256 is
`165e44c78c885fa6fd96035a3c05c1b8dd8c6c18ac06813d3bfae9b33bd5177c`.
The small, well-conditioned fits use absolute tolerance 2e-12. The
noisy event covariance, perturbed case weights and logit references
allow 5e-9 for numerical differentiation and optimizer error.

## Samples and estimands

Each unit begins untreated on the same consecutive calendar. The target
is an outcome change in original units. The reference is event time −1
unless the caller requests adjacent pre-period changes for group-time
estimation or averages multiple pre-periods for projections. Input row
numbers are zero-based. Full integer keys remain on the original panel.

- The six-unit control has dates 1 through 5. Units 1–2 enter at 2,
  units 3–4 at 4, and 5–6 never enter. Untreated outcomes are the
  calendar period, with a jump of 3 from entry. All supported post
  effects are 3. With only the first four units, dates 2 and 3 can use
  units 3–4 as controls. Date 4 loses support. The schema and host
  examples reduce this to four units in two periods. Their changes
  are 4, 4, 1 and 1, giving an estimate of 3 and zero negative weight.
- [Group-time differences](https://bcallaway11.github.io/did/reference/att_gt.html)
  use never-treated or units still untreated at both endpoints. Optional
  regression adjustment predicts changes for the entrants using the
  controls' fit with earlier-date covariates. On the balanced grid,
  saturated Sun–Abraham cohort-by-event interactions relative to −1
  reduce to each cohort's change less the never-treated change.
  Transition counts determine event weights. The switching method
  reverses the sign for exits and requires stable same-origin peers,
  with switchers remaining in the new state through the target.
- Dynamic TWFE absorbs unit and date means for current covariates and
  all requested event dummies. Omitted event dates join the reference.
  [Imputation](https://github.com/borusyak/did_imputation) fits unit,
  date and optional current covariate effects on untreated rows only.
  A separate untreated placebo regression adds the requested leads.
  Periods after all units enter lack a date counterfactual. The R
  worksheet uses explicit dummy regressions for both approaches.
- In the four-unit timing panel, the two Goodman-Bacon comparisons
  have relative weights 1 and 2. The early cohort's four observations
  after late adoption each carry −1/6, summing to −2/3. Adding a
  never-treated group gives four pair comparisons. The noisy panel's
  weighted contrast is 8.2671933085501 by static dummy regression.
- [LP-DiD](https://www.nber.org/papers/w31184) uses clean, calendar-
  specific projections aggregated by entry counts. This permits slopes
  to vary by origin. The reference average, outcome lags, lagged changes
  and stabilization must all be observable before entry. Balanced
  projections freeze eligibility at the most demanding requested window.
  Reversible onsets admit later exits. One-off onsets exclude another
  pulse through the horizon. First-only filters apply to entrants.
  Previous exposure outside the stabilization window is allowed for
  clean controls under the reversible and one-off rules.
- Entry odds weight controls. Probabilities can be fixed by the caller
  or estimated on each risk set through the binary choice logit. The
  [eight-unit R control](../../../../goldens/data/econ/adoption.R) has two entry strata with probabilities
  3/4 and 1/4. Both choices yield 7/6. Unit-weight derivatives give
  standard errors 1.432913376891644 with fixed probabilities and
  1.104494186921692 when refitting entry probabilities. The lagged
  projection of the change from the two-period baseline on entry, the
  previous outcome and the previous first difference gives 4.393382352941178.

## Joint uncertainty and comparison limits

The independent sampling unit is the entity. The covariance is the sum
of outer products of entity-weight derivatives, without a finite-sample
multiplier. It includes empirical cohort-share changes, first-stage logit
scores when fitted, and untreated-model prediction error for imputation.
Event standard errors are withheld for insufficient replication. The
pretrend statistic uses the full lead covariance and a chi-square reference
when nonsingular. The pooled effect is the equal-weight mean of available
post-event estimates. It differs from the exposure-row average in `did`.

The [recorded did 2.5.1 comparison](../../../../goldens/data/econ/did_check.R) covers never-treated
unadjusted contrasts, including the covariance. The
[Julia comparison](../../../../goldens/data/econ/julia/did_check.jl) isolates the uncertainty from
estimated cohort shares. On this same noisy panel the pooled event
effect is 7.257936507936487 with standard error 0.6945725061919744.
The entity-time simple effect is 7.616279069767426. R and Julia package
runs from the original comparison were not repeated in this environment.

Sensitivity uses the restrictions described in the
[HonestDiD guide](https://cran.r-project.org/web/packages/HonestDiD/refman/HonestDiD.html).
For relative magnitude, simultaneous Bonferroni limits on pre-event
differences and post-event levels give conservative drift bounds.
Smoothness extrapolates the last pre-event slope. At distance d from
the reference, maximum accumulated bias is M d(d+1)/2. Use the full
linear-contrast variance and the folded-normal quantile with Bonferroni
correction across post horizons. With one lead and one post date the
slope correction is unique. For M = 0.1 the scalar fixed-length interval
is [4.896533149148719, 9.396396143780574] by the independent noncentral
chi-square calculation. With several leads this implementation fixes
the last slope. It makes no claim to optimize over pre-period weights
or implement conditional test inversion. The optional direct HonestDiD
check in the worksheet could not run because the package was unavailable.

The [coverage sample](../data/adoption_coverage.txt) contains 512 independent
null panels, each with 96 units over four dates. Thirty-two units enter
on date 2, 32 on date 3 and 32 never enter. Each character is the
actual binary outcome in unit-major order, independently drawn in R
with seed 81229. The null path is zero at −2, 0, 1 and 2. Each trial
uses 199 PCG Rademacher draws, reusing the same entity signs across the
entire path within a draw. The empirical maximum absolute studentized
statistic determines the 95% band. The joint coverage check allows
465–503 complete paths, the central 99.99% binomial envelope under
95% coverage. The input SHA-256 is
`15bf4e6316c3c7d630dd1fb2bc4d75d9c0ab10ad5bbb119358c1ea51bc15441b`.

As a separate check of shared draws, the worksheet enumerates all 256
sign vectors for the eight-unit design. The exact 95% maximum-statistic
quantile over three horizons is 2.293658554627823. Its cumulative mass
runs from 242/256 to 246/256, bracketing 95% by more than five Monte
Carlo standard errors with 65,535 draws.

On 29 December the generated WASM facade in Node 24.14.0 covered 481
of the 512 complete paths. The three-horizon critical value was
2.2936585546278225. Fitted-entry and lagged-projection standard errors
were 1.104494186226169 and 1.3528314214644863 respectively.
The installed development Python 3.14.9 binding also covered 481 paths.
Both hosts produced [5.44707064915331, 12.638787936705278] for the
noisy panel's event +1 smoothness interval with M = 0.1.
