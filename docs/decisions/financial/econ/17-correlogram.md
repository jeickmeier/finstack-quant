# ECON-017 · Exact-period lag statistics and long-run covariance

**Decision status** — Draft, acceptance pending.

**Implementation status** — Observed in [`correlogram`](../../../../finstack-quant/econ/src/series/correlogram.rs).

**Validation status** — Evidence located in [correlogram tests](../../../../finstack-quant/econ/tests/series/correlogram.rs).
See the [scope and audit date](README.md) and [open comparisons](FOLLOW_UPS.md#series-transformations).

## Scope and proposed rationale

Summarize one series or an aligned finite pair with [lag moments](../../../REFERENCES.md#econ-correlogram).
Optional integer periods are unique and sorted together with observations.
Otherwise rows are consecutive. Requiring an exact date difference keeps
a missing period from turning a two-step separation into a one-step lag.
This also means long-lag estimates can have few contributing pairs.

## Selection and computation

1. Subtract each full-sample mean if requested. Otherwise assume a known
   zero mean. For lag h sum outer products of values at t and t−h over
   exact pairs and divide by the full number N of observed dates. Return
   pair counts. A lag with no pairs has zero contribution.
2. Normalize the primary autocovariance sequence by lag-zero energy and
   use Durbin–Levinson recursion for partial correlations. Both start at
   one. Signed cross-correlations follow `y(t)` against `other(t−h)`
   for h from −m to m, where m is the requested maximum lag.
3. Only on consecutive dates compute the Ljung–Box statistic
   `N(N+2) Σ ρ(h)²/(N−h)` over lags one through m. Use a chi-square
   upper tail with `m − fit_df` degrees of freedom. Gaps leave the
   statistic and probability absent with a reason.
4. For HAC bandwidth b, start with the lag-zero moment and add each
   positive-lag matrix and its transpose weighted at `u = h/(b+1)`.
   Bartlett uses `1−u`. Parzen uses `1−6u²(1−u)` through one half and
   `2(1−u)³` above it. No prewhitening or small-sample factor applies.

## Limits

The user supplies b independently of m. Require `0 ≤ b < N` and
`0 ≤ fit_df < m < N`. Zero lag-zero energy, a singular recursion or an
excessive workload prevents a result. The HAC matrix describes the
supplied series. Its diagonal is in squared series units.

## Evidence

The consecutive example records R 4.6.1 correlations and a Ljung–Box
comparison plus direct kernel matrices, using `1e-13 × max(1, |expected|)`.
Separate examples check exact date pairs after shuffling and use relative
error for a tail probability below `1e-30`.
