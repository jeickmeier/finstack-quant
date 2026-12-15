# ECON-026 · Conditional economic paths

**Decision status** — Draft, acceptance pending. [Inventory and evidence scope](README.md).

## Choice and scope

Use one [quarterly VAR](06-var.md) for the base forecast and each named
scenario. Conditioning the joint path allows a restriction to change
other correlated drivers and quarters. The result is a sensitivity under
specified assumptions. It carries no probability of the scenario occurring.
See [conditional forecasts](../../../REFERENCES.md#econ-forecast).

## Base path

The [path calculation](../../../../finstack-quant/econ/src/forecast/scenarios.rs)
selects the lag order through `max_lags` (default one) by
[common-window BIC](12-lag-selection.md) on consecutive released observations
and refits the [reduced-form VAR](06-var.md) with an intercept on all
available rows. Require a companion spectral radius below `1 − 64 ε`.
Use the same coefficients, aligned innovations and covariance with
divisor n as the full VAR. Skip the Granger tests and decomposition
tables. Hold parameters fixed.

Start with the observed current quarter at zero variance, or supply joint
[bridge moments](25-bridge-nowcasts.md) for every pending quarter through
the decision quarter. Stack the path by ascending quarter, then by driver
in the supplied order. Propagate the companion recursion with independent
innovations starting one quarter **after** the decision quarter. Keep the
full covariance across dates. For example, with AR slope 0.5, initial
variance 4 and innovation variance 1, the next variance is
`0.5² × 4 + 1 = 2` and the covariance with the initial state is `0.5 × 4 = 2`.

## Restrictions

Each restriction selects a driver and fiscal horizon. Its target is an
absolute value or an additive change from the unrestricted mean. For a
decimal annual rate, +200 bp means adding 0.02. Guidance error variances
are in squared driver units. Independent guidance errors give diagonal V.
For path mean m, covariance C, selector R and target r, solve jointly

`S = R C R′ + V`, `K S = C R′`, `m* = m + K(r − R m)`, `C* = C − K R C`.

The numerical update uses the equivalent Joseph covariance form from
the Kalman filter with no additional transition. A restriction at a later
horizon can affect earlier uncertain quarters through cross-covariance.

The returned moments cover the pending quarters through the last requested
forecast quarter. When a scenario includes later guidance, extend only that
scenario's calculation through its final restriction. Condition on all its
guidance jointly, then retain the requested mean coordinates and both matching
covariance axes. The restriction diagnostics retain the later targets and
their conditional values. For a fixed forecast horizon, seed and historical
sample, adding or reordering scenarios leaves the baseline draws unchanged.

Positive variance allows a discrepancy `R m* − r`. Zero variance requires
an exact restriction. Check numerical agreement before fixing the mean
and zeroing the corresponding covariance row and column. Reject duplicate
coordinates, restrictions on known cells, horizons above 40 and invalid
covariances. The [Gaussian update](07-kalman.md) treats the restrictions as
observations with the stated uncertainty. Reusing the indicators already
in the bridge as new independent guidance would double-count information.
The [R fixture](../../../../finstack-quant/econ/tests/golden/conditional.R)
uses stacked structural equations and a dense solve, with absolute tolerance
10⁻¹⁰ plus relative tolerance 10⁻⁸ for path coordinates.
