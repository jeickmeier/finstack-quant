# Forecast expectation controls

[Production tests](../shared/expectations.rs) use fixed distributional identities.
For a centered bivariate Gaussian with covariance rows (4, 1) and (1, 1),
the mixed second moment is the off-diagonal entry 1. The fourth moment of
the first coordinate is three times its variance squared, or 48. The second
coordinate is standard normal, so the mean of its exponential is exp(1/2),
or 1.6487212707001282. Integrating the sixth power on the unit interval
gives 1/7 by the power rule. These identities require no fitted inputs.

The [implementation](../../src/expectations.rs) converts physicists' Hermite
nodes to standard normal coordinates, then applies a lower Cholesky factor
in input order. The uniform law uses Legendre weights on the unit interval.
An n-point Gaussian rule integrates polynomials through degree 2n−1 in
each coordinate. The two Gaussian polynomial controls therefore agree at
orders five and seven (25 plus 49 joint evaluations). The uniform control
needs four nodes. Absolute tolerances of 1e−12, 1e−11 and 1e−14 respectively
allow for binary64 node, product and sum rounding at the stated scales.

The exponential control uses a 1e−10 analytical comparison and a 1e−10
refinement request. Refinement requires agreement for every term against
the preceding order, scaled by the larger of one and the absolute current
estimate. This is a stopping diagnostic. It cannot certify the truncation
error. Starting with the highest rule leaves no comparison and must fail.
A singular covariance, malformed loading, unsupported order or rule above
one million joint nodes fails before evaluation. No sparse-grid or general
user callback integration is implied.
