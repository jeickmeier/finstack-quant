# ECON-024 · Quarterly borrower regression

**Decision status** — Draft, acceptance pending. [Inventory and evidence scope](README.md).

## Choice and scope

The [distributed lag equation](../../../../finstack-quant/econ/src/forecast/ardl.rs)
lets a named economic driver affect a borrower over several quarters.
This provides a check against [seasonal and external forecasts](23-forecast-replay.md)
while keeping the source of each assumed future value visible. The tradeoff
is that forecasts depend on the driver path as well as the fitted slopes.
See [lagged predictors and future inputs](../../../REFERENCES.md#econ-forecast).

## Fit at a decision

Supply an ordered grid of distinct `(p,q)` in `ArdlSpec`. Each equation has
an intercept, p own lags, and current through lag q values of every selected
driver. Optional seasonal indicators use fiscal Q1 as the reference quarter
(ordinal divisible by four). With indicator vector D and driver vector X,

`y[t] = a + Σᵢ φᵢ y[t−i] + Σⱼ βⱼ′ X[t−j] + δ′ D[t] + e[t]`.

Use the largest p and q in the grid to select one common set of eligible
quarters. An absent quarter breaks its required lags. No lag can reach before
the window. Fit each candidate by [ordinary least squares](01-linear.md).
With n retained rows and k fitted coefficients including the constant, use

`BIC = n × (1 + log(2π) + log(RSS/n)) + (k+1) × log(n)`.

The additional parameter is innovation variance. Full rank and positive,
numerically resolved residual variation are required. Select the first
lowest-BIC fit whose own-lag companion radius is below `1 − 64ε`. Report
unstable candidates and withhold the forecast if none are stable.

## Projection and evidence

The [recursive prediction](../../../../finstack-quant/econ/src/forecast/ardl.rs) uses
contemporaneous economic drivers. A driver outside the common macro list
is an issuer exposure at exactly t−1 in training. Projection holds the
last disclosed exposure fixed until a newer value is available. This
assumption can matter for fast-changing balance sheets.

Start at the last released borrower outcome. Evaluate every subsequent
quarter through the target, feeding the predicted outcomes back as lags.
From Q2 to Q4 takes two steps even at a Q3 decision. A missing driver at
an intervening step prevents the projection. With `growth_of`, compound
`level[t] = level[t−1] × (1 + growth[t])` from the positive observed base.
The `arima` benchmark fits an [AR(1) with intercept](16-arima.md) for
each required macro driver using its own consecutive quarters inside
the estimation window. Each series keeps every visible observation and
extends only beyond its last publication. An internal gap prevents
extrapolating that series. A late rate disclosure therefore leaves
revenue growth based on released output and costs unchanged.
The `dynamic` [joint model](26-conditional-paths.md) fits the VAR on
complete macro rows for cross-driver dependence. Both models estimate
the same borrower equation using only its required observed predictors.

For zero initial conditions, `y[t] = 0.5 y[t−1] + 0.3 x[t] + 0.1 x[t−1]`
and a permanent unit increase in x, substitution gives 0.3, 0.55, 0.675
and 0.7375. This checks recursive indexing with supplied coefficients.
The [R fixture](../../../../finstack-quant/econ/tests/golden/ardl.R) uses
lagged regressions with a calendar gap, seasonal indicators and four
candidate orders. It compares BIC, coefficients and recursion on that design
at 10⁻¹⁰ absolute plus relative tolerance.
