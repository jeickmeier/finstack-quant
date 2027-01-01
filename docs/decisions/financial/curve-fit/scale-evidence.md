# Observation weights and robust scale

The [independent controls](../../../../goldens/data/curve_fit/robust_scale.md)
qualify Kish rescaling against SciPy smoothing and the Huber scale against statsmodels
and R. The same four inputs exercise the public APIs of all three hosts. The controls
distinguish the accepted lower medians and 1.4826 factor from interpolated medians
and the exact normal quantile, and distinguish a scale frozen at 0, 1 or 5 updates.

The difference between the feature and curve-fit scales follows their respective
contracts. [Curve fitting](../../../../finstack-quant/curve_fit/src/solve/scale.rs)
uses a lower weighted median with row-order accumulation and the R factor 1.4826.
[Core statistics](../../../../finstack-quant/core/src/math/stats/quantile.rs)
already owns `NORMAL_MAD` and the unweighted type-7 median and MAD.
[Time-series features](../../../../finstack-quant/features/src/timeseries.rs)
and [cross-sectional features](../../../../finstack-quant/features/src/cross_sectional.rs)
use the normal quartile for robust scores. The Hampel threshold uses its reciprocal.
[FEATURES-014](../features/14-cross-sectional-standardization.md) fixes the robust scoring
factor at 0.6744897501960817 and [FEATURES-022](../features/22-hampel-filter.md)
fixes the Hampel factor at 1.482602218505602. A shared factor would alter an
accepted numerical contract. The separate definitions
are intentional.

The references use integer observation weights. The [scale tests](../../../../finstack-quant/curve_fit/src/solve/scale.rs)
also preserve a recorded fractional-weight tie whose outcome depends on row order.
Neither the synthetic example nor its convergence settings establish a production default.
