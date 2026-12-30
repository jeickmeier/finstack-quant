# Report presentation controls

The presentation tests use the linear and two-equation VAR samples in
[the independent report controls](reporting.md). They exercise the ordinary
fit and report entry points. The linear model has five retained rows, rank
two and three residual and Student reference degrees of freedom. At a 90%
level the published three-place values are 2.353 for the critical quantile,
0.939 for R squared and 5.900 with bounds 4.881 and 6.919 for the conditional
mean at x = 3. The CSV checks use the full reference values with the original
absolute tolerance of 1e-9, including when the display uses zero places.

The binary logit control has three events in four observations. Its prediction
of 0.7500 has no joint covariance for computing probability bounds. Standard
error and both bounds must remain empty in CSV and show as NA in text. An
enabled log must preserve a single copy of the warning in each display.

The VAR has two forecast periods and a default level of 0.68. Its coefficient
intervals describe sampling uncertainty and its forecasts include innovations.
With simultaneous coverage enabled, both captions must identify Bonferroni
and name their respective interval types.

Checks on escaping, header order, metadata and malformed saved documents
are exact formatting and validation contracts. A response name containing
markup, punctuation and line breaks must survive CSV parsing unchanged.
Long tables mark the forecast step as an index, equation and term labels
as dimensions, numeric results as measures and interval metadata as attributes.
