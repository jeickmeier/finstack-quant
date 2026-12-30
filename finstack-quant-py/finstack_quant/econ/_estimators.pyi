"""Fit regressions and estimate policy effects on aligned observations.

Supply predictors in the order of the specification's slope names. The
estimator adds the intercept when requested. Prediction checks names in
the same order and uses the original predictor units.

>>> from finstack_quant import econ
>>> spec = {"names": ["x"], "intercept": True, "covariance": "hc0", "level": 0.95}
>>> fit = econ.linear([[-2], [-1], [0], [1], [2]], [0, 0, 2, 3, 5], spec)
>>> fit.names
['intercept', 'x']
>>> econ.predict(fit, [[0]], ["x"])["level"]
0.95
"""

from __future__ import annotations

from collections.abc import Sequence

import numpy as np
import numpy.typing as npt

from finstack_quant.econ._results import LinearFit, IvFit, FeFit, DidFit, LogitFit, QuantileFit, RobustFit
from finstack_quant._wire.econ import (
    DidSpec,
    FeSpec,
    GmmFit,
    GmmSpec,
    InstrumentTest,
    IvSpec,
    LinearSpec,
    LogitSpec,
    PanelDependence,
    Prediction,
    QuantilePrediction,
    QuantileSpec,
    RdFit,
    RdSpec,
    RobustSpec,
    WildClusterSpec,
    WildClusterTest,
)
from finstack_quant.core.math.stats import MatrixInput, SeriesInput

def linear(
    x: MatrixInput,
    y: SeriesInput,
    spec: LinearSpec,
) -> LinearFit:
    """Fit a labelled linear regression with pointwise Student-t inference.

    Parameters
    ----------
    x : MatrixInput
        Finite predictor matrix with observations in rows. Supply named columns in
        specification order and omit the constant. Pass [] for an intercept-only model.
        The full design must have independent columns and more rows than coefficients.
    y : SeriesInput
        Finite outcome values, one for each observation in the same row order.
    spec : LinearSpec
        Supply nonblank predictor names unique after trimming, an intercept flag,
        covariance and level in (0, 1). A fitted constant reserves the name "intercept".
        Use "classical" or "hc0" through "hc3" without cluster IDs. Supply clusters for
        "cr0" or "cr1", and both clusters and other_clusters for "cr0_two_way" or
        "cr1_two_way". Use one signed 32-bit code per observation and at least two groups
        on each axis. Optional weights are positive inverse variances. Omit weights for
        ordinary least squares. For serial correlation use covariance
        {"hac": {"bandwidth": 2, "kernel": "bartlett"}} with bandwidth from
        zero through sample size minus one and kernel "bartlett" (Newey–West),
        "parzen", "tukey_hanning" or "quadratic_spectral". Zero gives HC0.
        Positive b sets scale b + 1. Quadratic spectral includes every date pair.
        Only HAC accepts optional strictly increasing signed 32-bit integer periods,
        one per row. Gaps retain their length. Omitting periods assumes
        consecutive observations. HAC uses no finite-sample correction.

    Returns
    -------
    LinearFit
        Result with the intercept first when present, followed by slopes. Names label both
        covariance axes. Residuals and row indices follow input order. For each term with
        zero or numerically unresolved variance, statistics, p_values, lower and upper
        contain None and a warning identifies the term. Estimates, covariance and standard
        errors remain available. Cook's distance is None when unavailable for the whole
        fit, or a list with None at unsupported observations. The fit records rank,
        reference degrees of freedom and warnings. Two-way fits report both cluster counts,
        their intersection count and a reference degree count of the smaller group count
        minus one.

    Raises
    ------
    TypeError
        The specification is not a dictionary or the data have incompatible types.
    ValueError
        An observation is masked, the sample, names, weights or covariance choice are invalid,
        the design loses rank, the requested leverage adjustment is undefined or the two-way
        estimate is indefinite.
    RuntimeError
        The solve fails to converge or a numerical result exceeds finite range.

    Sources
    -------
    - Wooldridge (2010). Econometric Analysis of Cross Section and Panel Data, 2nd ed.
      https://mitpress.mit.edu/9780262232586/econometric-analysis-of-cross-section-and-panel-data/
    - MacKinnon and White (1985). Some Heteroskedasticity-Consistent Covariance Matrix Estimators
      with Improved Finite Sample Properties.
      https://doi.org/10.1016/0304-4076(85)90158-7
    - Cook (1977). Detection of Influential Observation in Linear Regression.
      https://doi.org/10.1080/00401706.1977.10489493

    docs/REFERENCES.md#econ-linear
    docs/REFERENCES.md#econ-two-way
    docs/REFERENCES.md#econ-finance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {"names": ["x"], "intercept": True, "covariance": "hc0", "level": 0.95}
    >>> fit = econ.linear([[-2], [-1], [0], [1], [2]], [0, 0, 2, 3, 5], spec)
    >>> import numpy as np
    >>> np.testing.assert_allclose(fit.covariance[0][1], -0.016, atol=1e-8, rtol=0)
    >>> exact = econ.linear([[-1], [0], [1]], [1, 2, 3], spec)
    >>> exact.lower, exact.upper
    ([None, None], [None, None])
    """
    ...

def wild_cluster(x: MatrixInput, y: SeriesInput, spec: WildClusterSpec) -> WildClusterTest:
    """Test one OLS coefficient by one-way wild cluster bootstrap.

    Parameters
    ----------
    x : MatrixInput
        Finite predictor rows in slope order without the constant. Use [] for an intercept alone.
    y : SeriesInput
        Finite unweighted outcomes aligned to the predictor rows.
    spec : WildClusterSpec
        Supply slope names, intercept flag, signed 32-bit cluster codes (at least two groups),
        exact term name ("intercept" for the constant) and a nonempty, strictly increasing
        grid of nulls in coefficient units. Set level in (0, 1) and restricted to True
        to impose each null or False to use unrestricted residuals. Use weights
        "exact" with empty draws for all sign vectors. For "rademacher" or "webb" supply
        at least two rows of codes in ascending cluster order or leave draws empty
        and set an unsigned 32-bit seed and replications of at least two. Omit seed
        and replications for exact and supplied schedules. Simulations
        draw equiprobable codes with replacement from PCG64 stream zero and reuse
        the schedule across nulls. Rademacher codes are ±1. Webb codes ±1, ±2 and
        ±3 denote signed square roots of 0.5, 1 and 1.5 respectively.

    Returns
    -------
    WildClusterTest
        Estimate, CR1 standard error, signed statistics, inclusive two-sided tail counts
        and fractions without a pseudocount. The "accepted" array marks grid points
        with p above one minus level.
        The discrete set can have gaps. No interpolation is performed. Seed is present
        for simulated schedules and None otherwise.

    Raises
    ------
    TypeError
        Inputs cannot be converted to numeric arrays or the specification is not a dict.
    ValueError
        Invalid design, rank, grouping, schedule, grid, level or resource request, or
        unresolved original standard error.
    RuntimeError
        A numerical calculation fails or a bootstrap statistic is undefined.

    Sources
    -------
    - MacKinnon, Nielsen and Webb (2023). Cluster-Robust Inference: A Guide to Empirical
      Practice.
      https://pure.au.dk/ws/portalfiles/portal/391370322/1-s2.0-S0304407622000781-main.pdf

    docs/REFERENCES.md#econ-linear

    Examples
    --------
    >>> from finstack_quant import econ
    >>> result = econ.wild_cluster(
    ...     [],
    ...     [1, 2, 3],
    ...     {
    ...         "names": [],
    ...         "intercept": True,
    ...         "term": "intercept",
    ...         "clusters": [1, 2, 3],
    ...         "nulls": [0],
    ...         "level": 0.75,
    ...         "restricted": True,
    ...         "weights": "exact",
    ...         "draws": [],
    ...     },
    ... )
    >>> result["p_values"]
    [0.25]
    """
    ...

def logit(
    x: MatrixInput,
    y: SeriesInput,
    spec: LogitSpec,
) -> LogitFit:
    """Fit a binary logistic regression with an optional ridge penalty.

    Parameters
    ----------
    x : MatrixInput
        Finite predictor matrix with observations in rows and columns in specification
        order. Omit the constant. Pass [] for an intercept-only model.
    y : SeriesInput
        One outcome per row, with 1 for an event and 0 otherwise. Both values must occur.
    spec : LogitSpec
        Unique slope names, an intercept flag and an optional nonnegative ridge strength
        (default 0). The penalty adds half the ridge strength times the sum of squared
        slopes in the original predictor units to the summed negative log likelihood.
        The intercept is unpenalized.

    Returns
    -------
    LogitFit
        Use ``fit.to_pandas()`` for the term table and ``fit.plot()`` for estimates.
        Immutable result with labelled log-odds coefficients, intercept first when present,
        event probabilities in training order and log likelihood excluding the penalty.
        Standard errors use inverse Fisher information. They are None when ridge
        penalizes slopes. An intercept-only fit retains them even with positive ridge.

    Raises
    ------
    TypeError
        An argument has an incompatible container or element type.
    ValueError
        The design, labels, binary outcomes or ridge strength are invalid. Without ridge,
        the design must have full rank, more observations than coefficients and no
        complete or quasi-complete separation. Failure to converge without penalized
        slopes also raises ValueError.
    RuntimeError
        The line search fails, a penalized fit fails to converge or arithmetic overflows.

    Sources
    -------
    - Friedman, Hastie and Tibshirani (2010). Regularization Paths for Generalized Linear Models
      via Coordinate Descent.
      https://doi.org/10.18637/jss.v033.i01

    docs/REFERENCES.md#econ-logit

    Examples
    --------
    >>> from finstack_quant import econ
    >>> fit = econ.logit([], [0, 1, 1, 1], {"names": [], "intercept": True})
    >>> import numpy as np
    >>> np.testing.assert_allclose(fit.probabilities[0], 0.75, atol=1e-8, rtol=0)
    """
    ...

def quantile(
    x: MatrixInput,
    y: SeriesInput,
    spec: QuantileSpec,
) -> QuantileFit:
    """Estimate conditional quantiles by minimizing asymmetric absolute loss.

    Parameters
    ----------
    x : MatrixInput
        Finite predictor rows, one column per slope in specification order.
        Omit the constant. Pass [] for an intercept-only fit.
    y : SeriesInput
        Finite responses in matching row order and common units. Supply more observations
        than fitted coefficients.
    spec : QuantileSpec
        Supply unique slope names, an intercept flag and at least one quantile.
        Quantiles must increase strictly within (0, 1). For pointwise percentile intervals,
        include a bootstrap record with an unsigned 32-bit seed. Replications default
        to 999 (minimum 2) and level to 0.95 in (0, 1). Omit clusters for independent
        row draws or supply aligned signed 32-bit IDs for at least two clusters to
        draw whole groups. All quantiles share the same draws.

    Returns
    -------
    QuantileFit
        Use ``fit.to_pandas()`` for the term table and ``fit.plot()`` for estimates.
        Coefficients by quantile then term, with any intercept first. Intercept-only
        fits use empirical quantiles and choose the midpoint of an interval of optima.
        Fitted values and residuals have one row per quantile and one column per
        observation in response units. Includes objectives, solver diagnostics and
        the count of adjacent crossings beyond numerical tolerance.
        Uncertainty is None by default. Bootstrap errors and bounds follow flattened
        quantile-major coefficient order and are None if fewer than two draws or fewer
        than 95% of draws succeed.

    Raises
    ------
    TypeError
        An argument has an incompatible container or element type.
    ValueError
        Data, labels, quantiles or bootstrap settings are invalid, the design loses rank
        or the workspace limit is exceeded.
    RuntimeError
        The optimizer cannot resolve a finite solution within numerical tolerances.

    Sources
    -------
    - Koenker and Bassett (1978). Regression Quantiles.
      https://doi.org/10.2307/1913643
    - Portnoy and Koenker (1997). The Gaussian Hare and the Laplacian Tortoise: Computability of
      Squared-Error Versus Absolute-Error Estimators.
      https://doi.org/10.1214/ss/1030037960

    docs/REFERENCES.md#econ-quantile
    docs/REFERENCES.md#econ-bootstrap

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {"names": [], "intercept": True, "quantiles": [0.5]}
    >>> fit = econ.quantile([], [0, 1, 3, 5, 100], spec)
    >>> import numpy as np
    >>> np.testing.assert_allclose(fit.coefficients[0][0], 3.0, atol=1e-8, rtol=0)
    """
    ...

def robust(
    x: MatrixInput,
    y: SeriesInput,
    spec: RobustSpec,
) -> RobustFit:
    """Fit a Huber regression by iteratively reweighting large residuals.

    Parameters
    ----------
    x : MatrixInput
        Finite predictor rows in specification order without a constant. Pass [] for
        an intercept-only fit. Extreme predictor values can still have high leverage.
    y : SeriesInput
        One finite response per predictor row in matching order and common units. Supply
        more observations than fitted coefficients.
    spec : RobustSpec
        Supply unique slope names and an intercept flag. Optional tuning is a positive
        threshold in residual scale units (default 1.345). The tolerance limits each
        fitted value change and the scale change relative to the previous scale.
        It lies in (0, 1) and defaults to 1e-8. Positive max_iterations defaults to 100.
        Optional bootstrap requires an unsigned 32-bit seed. Replications
        default to 999 (minimum 2), level to 0.95 in (0, 1). Omit clusters to resample
        independent rows or supply aligned signed 32-bit IDs for at least two groups to
        resample whole clusters.

    Returns
    -------
    RobustFit
        Use ``fit.to_pandas()`` for the term table and ``fit.plot()`` for estimates.
        Coefficients with the intercept first when present, fitted responses, residuals,
        final row weights and iteration count. Scale is the median absolute residual
        divided by the standard normal 75th percentile, in response units. Uncertainty
        is None by default. Bootstrap errors and pointwise percentile bounds follow
        coefficient order and are None if fewer than two draws or fewer than 95% succeed.

    Raises
    ------
    TypeError
        An argument has an incompatible container or element type.
    ValueError
        The design, labels, convergence controls or bootstrap settings are invalid,
        rank is deficient, or residual scale is zero or unresolved.
    RuntimeError
        Reweighting fails to converge or the result is outside finite range.

    Sources
    -------
    - Huber (1964). Robust Estimation of a Location Parameter.
      https://doi.org/10.1214/aoms/1177703732

    docs/REFERENCES.md#econ-robust
    docs/REFERENCES.md#econ-bootstrap

    Examples
    --------
    >>> from finstack_quant import econ
    >>> fit = econ.robust([], [1, 2, 3, 4, 5], {"names": [], "intercept": True})
    >>> import numpy as np
    >>> np.testing.assert_allclose(fit.coefficients[0], 3.0, atol=1e-8, rtol=0)
    """
    ...

def predict(
    fit: LinearFit,
    x: MatrixInput,
    names: Sequence[str],
) -> Prediction:
    """Estimate conditional means and pointwise confidence intervals at new observations.

    Parameters
    ----------
    fit : LinearFit
        Ordinary or weighted result of linear with resolved residual variation.
        Its covariance, confidence level and reference degrees of freedom determine
        the intervals. Fixed-effects and IV results are unsupported.
    x : MatrixInput
        One or more finite predictor rows in training units without a constant.
        For one intercept-only estimate, pass [] as both x and names.
    names : Sequence[str]
        Slope names in exactly the fitted order. Exclude the intercept.

    Returns
    -------
    Prediction
        Dictionary of means, standard errors and confidence bounds in row order,
        with the original confidence level. Bounds quantify uncertainty in the
        conditional mean and exclude individual outcome noise.

    Raises
    ------
    TypeError
        Expected a LinearFit, a numeric matrix and string labels.
    ValueError
        The model is unsupported, the fit is exact, columns or names disagree,
        or an observation is masked or invalid. A nonzero loading on any term
        with undefined inference invalidates the entire prediction request.
    RuntimeError
        A result exceeds finite range or cancellation obscures a projected variance.

    Sources
    -------
    docs/REFERENCES.md#econ-linear

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {"names": ["x"], "intercept": True, "covariance": "hc0", "level": 0.95}
    >>> fit = econ.linear([[-2], [-1], [0], [1], [2]], [0, 0, 2, 3, 5], spec)
    >>> import numpy as np
    >>> np.testing.assert_allclose(econ.predict(fit, [[0], [2]], ["x"])["mean"], [2.0, 4.6], atol=1e-8, rtol=0)
    """
    ...

def predict_logit(
    fit: LogitFit,
    x: MatrixInput,
    names: Sequence[str],
) -> list[float]:
    """Estimate the probability of outcome 1 for each new observation.

    Parameters
    ----------
    fit : LogitFit
        Fitted coefficient record returned by logit, with or without ridge.
    x : MatrixInput
        Finite predictor rows in the same units as training, without a constant.
        Pass [] as both x and names for one intercept-only prediction.
    names : Sequence[str]
        Slope names in exactly the fitted order. Exclude the intercept.

    Returns
    -------
    list[float]
        Event probabilities on the unit interval in input row order.

    Raises
    ------
    TypeError
        The fitted record, matrix or labels have incompatible types.
    ValueError
        The fit is malformed, the column names or shape disagree with the model, or
        the predictor matrix contains invalid values.
    RuntimeError
        A numerical result cannot be represented.

    Sources
    -------
    docs/REFERENCES.md#econ-logit

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {"names": ["x"], "intercept": True}
    >>> fit = econ.logit([[0]] * 4 + [[1]] * 4, [0, 0, 0, 1, 0, 1, 1, 1], spec)
    >>> import numpy as np
    >>> np.testing.assert_allclose(
    ...     econ.predict_logit(fit, [[0], [0.5], [1]], ["x"]), [0.25, 0.5, 0.75], atol=1e-8, rtol=0
    ... )
    """
    ...

def predict_quantile(
    fit: QuantileFit,
    x: MatrixInput,
    names: Sequence[str],
) -> QuantilePrediction:
    """Predict conditional quantiles and count adjacent quantile crossings.

    Parameters
    ----------
    fit : QuantileFit
        Complete quantile fit, including its original quantile and coefficient order.
    x : MatrixInput
        New finite predictor rows in the original units without a constant.
        Pass [] as both x and names for one intercept-only prediction.
    names : Sequence[str]
        Slope labels in the fitted order, excluding the intercept.

    Returns
    -------
    QuantilePrediction
        Predictions in response units by quantile then observation. Adjacent inversions
        beyond numerical tolerance are counted across all observations. Predictions
        preserve the original order.

    Raises
    ------
    TypeError
        The supplied record, matrix or labels have incompatible types.
    ValueError
        The fit, predictor shape, labels or observations are invalid.
    RuntimeError
        A prediction cannot be represented in finite precision.

    Sources
    -------
    docs/REFERENCES.md#econ-quantile

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {"names": [], "intercept": True, "quantiles": [0.25, 0.75]}
    >>> fit = econ.quantile([], [0, 1, 3, 5, 100], spec)
    >>> import numpy as np
    >>> np.testing.assert_allclose(econ.predict_quantile(fit, [], [])["predictions"], [[1.0], [5.0]], atol=1e-8, rtol=0)
    """
    ...

def predict_robust(
    fit: RobustFit,
    x: MatrixInput,
    names: Sequence[str],
) -> list[float]:
    """Compute point predictions from a fitted Huber regression.

    Parameters
    ----------
    fit : RobustFit
        Fitted Huber model returned by robust or restored by RobustFit.from_json.
    x : MatrixInput
        Finite new predictor rows in the training units, excluding the intercept.
        Pass [] as both x and names for one intercept-only prediction.
    names : Sequence[str]
        Slope labels matching the training columns in order, without the constant.

    Returns
    -------
    list[float]
        One predicted value in response units per supplied row, in input order.

    Raises
    ------
    TypeError
        The supplied record, matrix or labels have incompatible types.
    ValueError
        The model, column names, matrix shape or predictor values are invalid.
    RuntimeError
        A prediction cannot be represented in finite precision.

    Sources
    -------
    docs/REFERENCES.md#econ-robust

    Examples
    --------
    >>> from finstack_quant import econ
    >>> fit = econ.robust([], [1, 2, 3, 4, 5], {"names": [], "intercept": True})
    >>> import numpy as np
    >>> np.testing.assert_allclose(econ.predict_robust(fit, [], [])[0], 3.0, atol=1e-8, rtol=0)
    """
    ...

def fixed_effects(
    x: MatrixInput,
    y: SeriesInput,
    spec: FeSpec,
) -> FeFit:
    """Estimate within-unit slopes on a balanced or unbalanced panel.

    Parameters
    ----------
    x : MatrixInput
        At least one finite predictor column in named order, one row per entity-period
        observation. Omit the intercept and regressors spanned by the absorbed effects.
    y : SeriesInput
        Finite outcome values, one for each observation in the same row order.
    spec : FeSpec
        Unique predictor names excluding "intercept" and a panel with signed 32-bit
        entity and period codes for each row. Each pair must occur once at most.
        Set time_effects to absorb period effects as well as entity effects. Supply level
        in (0, 1). Use covariance "classical" for independent errors, "cr0" or "cr1" for
        entity clustering, or "cr0_two_way" or "cr1_two_way" for entity and period
        clustering. Clustering uses retained rows and is independent of time_effects.

    Returns
    -------
    FeFit
        Result with the within regression in .fit and a .panel record with
        retained and recursively pruned singleton row indices, absorbed rank and convergence
        diagnostics. The "entities", "periods" and "residual_tolerances" arrays match
        retained residual order. Tolerances are in the units of y.

    Raises
    ------
    TypeError
        An argument has an incompatible container or element type.
    ValueError
        Keys repeat, rows disagree, the transformed predictors lose rank, or the requested
        covariance or level is invalid. Singleton pruning must leave positive residual
        degrees of freedom. An indefinite two-way covariance also fails.
    RuntimeError
        Absorption fails to converge or a result cannot be represented.

    Sources
    -------
    - Gaure (2013). OLS with multiple high dimensional category variables.
      https://doi.org/10.1016/j.csda.2013.03.024

    docs/REFERENCES.md#econ-panel
    docs/REFERENCES.md#econ-two-way

    Examples
    --------
    >>> from finstack_quant import econ
    >>> panel = {"entities": [1, 1, 1, 2, 2, 2], "periods": [1, 2, 3] * 2, "time_effects": False}
    >>> spec = {"names": ["x"], "panel": panel, "covariance": "classical", "level": 0.95}
    >>> fit = econ.fixed_effects([[0], [1], [2]] * 2, [1, 2, 5, 3, 6, 7], spec)
    >>> import numpy as np
    >>> np.testing.assert_allclose(fit.fit.coefficients[0], 2.0, atol=1e-8, rtol=0)
    """
    ...

def panel_dependence(fit: FeFit) -> PanelDependence:
    """Measure cross-sectional dependence among fixed-effect residuals.

    Parameters
    ----------
    fit : FeFit
        Complete fixed_effects result, including retained entity and period keys
        and the absolute residual tolerances in outcome units. The diagnostic
        excludes pairs whose variation on shared dates is indistinguishable
        from roundoff.

    Returns
    -------
    PanelDependence
        Pairwise residual correlations on shared dates, overlap and exclusion counts,
        signed and absolute means and the two-sided Pesaran CD test. Undefined pairs
        carry a reason. The CD statistic and p-value are None with absorbed time effects,
        too few entities or incomplete pair support.

    Raises
    ------
    TypeError
        The fit is not an FeFit from fixed_effects.
    ValueError
        The fitted record, row positions or panel keys are inconsistent or invalid.
    RuntimeError
        A numerical result cannot be represented.

    Sources
    -------
    - Pesaran (2004). General Diagnostic Tests for Cross Section Dependence in Panels.
      https://docs.iza.org/dp1240.pdf

    docs/REFERENCES.md#econ-panel-dependence

    Examples
    --------
    >>> from finstack_quant import econ
    >>> panel = {"entities": [10] * 3 + [20] * 3, "periods": [1, 2, 3] * 2, "time_effects": False}
    >>> spec = {"names": ["x"], "panel": panel, "covariance": "classical", "level": 0.95}
    >>> fit = econ.fixed_effects([[1], [-2], [1]] * 2, [0, -2, 2] * 2, spec)
    >>> import numpy as np
    >>> np.testing.assert_allclose(econ.panel_dependence(fit)["cd"], 1.7320508075688772, atol=1e-8, rtol=0)
    """
    ...

def gmm(
    x: MatrixInput,
    y: SeriesInput,
    instruments: MatrixInput,
    spec: GmmSpec,
) -> GmmFit:
    """Fit a linear generalized method of moments regression.

    Parameters
    ----------
    x : MatrixInput
        Finite regressors in observation rows, one column per entry of spec["names"].
        Include exogenous controls. Omit the constant from both matrices.
    y : SeriesInput
        One finite structural outcome per observation, aligned with both matrices.
    instruments : MatrixInput
        One finite row per outcome with all included exogenous regressors and
        excluded instruments in spec["instruments"] order. Including any constant,
        require at least as many instruments as coefficients and fewer than rows.
    spec : GmmSpec
        Regressor and instrument names, unique within each matrix. The intercept
        flag adds a leading constant to both matrices. Set weighting to "identity"
        for unit weights in original instrument units, "two_stage" for two-stage
        least squares or "two_step" for a second fit weighted by the inverse of
        the moment covariance estimated at the two-stage solution.

    Returns
    -------
    GmmFit
        Coefficients and both HC0 covariance axes follow the returned names. Residuals
        follow input rows. Only an overidentified "two_step" fit reports Hansen J
        (sample size times objective) and its p-value. Otherwise both are None and
        "unavailable" gives the reason.

    Raises
    ------
    TypeError
        An argument has an incompatible container or element type.
    ValueError
        The sample, label counts or instrument order conditions are invalid or a required
        matrix is rank deficient.
    RuntimeError
        The numerical procedure fails or a result cannot be represented.

    Sources
    -------
    - Hansen (1982). Large Sample Properties of Generalized Method of Moments Estimators.
      https://larspeterhansen.org/wp-content/uploads/2016/11/Hansen-econometrica-GMM.pdf

    docs/REFERENCES.md#econ-gmm

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {"names": ["d"], "instruments": ["z"], "intercept": True, "weighting": "two_step"}
    >>> fit = econ.gmm([[0], [0], [2], [2]], [1, 3, 7, 9], [[-1], [-1], [1], [1]], spec)
    >>> import numpy as np
    >>> np.testing.assert_allclose(fit["coefficients"], [2.0, 3.0], atol=1e-8, rtol=0)
    """
    ...

def iv(
    controls: MatrixInput,
    y: SeriesInput,
    treatment: SeriesInput,
    instruments: MatrixInput,
    spec: IvSpec,
) -> IvFit:
    """Estimate a cross-sectional or panel two-stage least-squares treatment coefficient.

    Parameters
    ----------
    controls : MatrixInput
        Finite exogenous controls in spec["controls"] order, one row per outcome.
        Exclude the intercept. Use [] when there are no controls.
    y : SeriesInput
        Finite outcome values, one for each observation in the same row order.
    treatment : SeriesInput
        One finite endogenous treatment measurement per outcome.
    instruments : MatrixInput
        At least one finite excluded instrument in spec["instruments"] order,
        one row per outcome. Controls and any constant enter automatically.
    spec : IvSpec
        Use distinct names across controls, instruments and treatment. Specify the
        intercept flag, covariance and interval level in (0, 1). For cross sections
        omit panel and choose "classical" or "hc1" covariance. For panel IV set
        intercept to False, choose entity-clustered "cr0" or "cr1" covariance and
        supply panel with signed 32-bit entities and periods plus time_effects.

    Returns
    -------
    IvFit
        Result containing structural estimates in .fit with treatment last, optional
        panel absorption provenance, a partial R² and the excluded-instrument test. A singular
        test covariance yields a reason and None for its statistic and probability.

    Raises
    ------
    TypeError
        An argument has an incompatible container or element type.
    ValueError
        Dimensions or labels disagree, the first stage fails to identify treatment, panel
        effects collapse identification, or the model options are invalid.
    RuntimeError
        The numerical solve, fixed-effects absorption or covariance computation fails.

    Sources
    -------
    - Basmann (1957). A Generalized Classical Method of Linear Estimation of Coefficients in a
      Structural Equation.
      https://www.jstor.org/stable/i332608
    - linearmodels. linear IV covariance formulas.
      https://bashtage.github.io/linearmodels/iv/mathematical-formula.html

    docs/REFERENCES.md#econ-iv

    Examples
    --------
    >>> from finstack_quant import econ
    >>> d = [0, 2, 0, 2, 2, 4, 2, 4]
    >>> y = [-1, 7, 1, 5, 5, 13, 7, 11]
    >>> z = [[0]] * 4 + [[1]] * 4
    >>> spec = {
    ...     "controls": [],
    ...     "instruments": ["z"],
    ...     "treatment": "d",
    ...     "intercept": True,
    ...     "covariance": "classical",
    ...     "level": 0.95,
    ... }
    >>> import numpy as np
    >>> np.testing.assert_allclose(econ.iv([], y, d, z, spec).fit.coefficients[-1], 3.0, atol=1e-8, rtol=0)
    """
    ...

def anderson_rubin(
    controls: MatrixInput,
    y: SeriesInput,
    treatment: SeriesInput,
    instruments: MatrixInput,
    spec: IvSpec,
    null: float,
) -> InstrumentTest:
    """Test a treatment effect in the instrument regression of the adjusted outcome.

    Parameters
    ----------
    controls : MatrixInput
        Finite exogenous controls in spec["controls"] order, one row per outcome.
        Exclude the intercept. Use [] when there are no controls.
    y : SeriesInput
        Finite outcome values, one for each observation in the same row order.
    treatment : SeriesInput
        One finite endogenous treatment measurement per outcome.
    instruments : MatrixInput
        At least one finite excluded instrument in spec["instruments"] order,
        one row per outcome. Controls and any constant enter automatically.
    spec : IvSpec
        Use distinct names across controls, instruments and treatment. Specify the
        intercept flag, covariance and interval level in (0, 1). For cross sections
        choose "classical" or "hc1". For panel IV disable the intercept, choose
        "cr0" or "cr1" for entity clustering and supply panel with signed 32-bit
        entities and periods per row and a time_effects flag.
    null : float
        Candidate finite treatment effect in outcome units per treatment unit.

    Returns
    -------
    InstrumentTest
        Dictionary with the null, F or chi-square law, degrees of freedom and upper-tail
        probability. The test remains available without a strong first stage. A singular
        restriction covariance gives None for the statistic and p-value plus a reason.

    Raises
    ------
    TypeError
        An argument has an incompatible container or element type.
    ValueError
        The null, sample, design or covariance specification is invalid, or the reduced form is
        rank deficient.
    RuntimeError
        The null adjustment, absorption or numerical inference fails.

    Sources
    -------
    - Anderson and Rubin (1949). Estimation of the Parameters of a Single Equation in a Complete
      System of Stochastic Equations.
      https://www.jstor.org/stable/2236803

    docs/REFERENCES.md#econ-iv

    Examples
    --------
    >>> from finstack_quant import econ
    >>> d = [0, 2, 0, 2, 2, 4, 2, 4]
    >>> y = [-1, 7, 1, 5, 5, 13, 7, 11]
    >>> z = [[0]] * 4 + [[1]] * 4
    >>> spec = {
    ...     "controls": [],
    ...     "instruments": ["z"],
    ...     "treatment": "d",
    ...     "intercept": True,
    ...     "covariance": "classical",
    ...     "level": 0.95,
    ... }
    >>> import numpy as np
    >>> np.testing.assert_allclose(econ.anderson_rubin([], y, d, z, spec, 3.0)["p_value"], 1.0, atol=1e-8, rtol=0)
    """
    ...

def did(
    y: SeriesInput,
    treated: Sequence[bool] | npt.NDArray[np.bool_],
    spec: DidSpec,
) -> DidFit:
    """Compare changes after staggered adoption to changes for never-treated units.

    Parameters
    ----------
    y : SeriesInput
        Finite outcome values, one for each observation in the same row order.
    treated : Sequence[bool] | npt.NDArray[np.bool_]
        Boolean treatment status per outcome. Exposure begins at the first True for an entity
        and must persist.
    spec : DidSpec
        Signed 32-bit entity and calendar period codes aligned with y, with each entity
        observed once on each common date. Include the calendar period immediately
        before each adoption, at least one adopting entity and at least one never-treated
        entity. Supply pointwise confidence level in (0, 1).

    Returns
    -------
    DidFit
        Result with cohort-period effects relative to the last pre-treatment period,
        event-time averages, the treated-cell average under "simple" and joint covariance
        indexed by "names". Only supported horizons appear. With one control or a
        single-entity contributing cohort, "std_error", "lower" and "upper" are None
        and "unavailable" gives the reason. The normalized reference at event time
        -1 retains known zero bounds. Raw influence covariance remains available for
        diagnostics. Causal interpretation requires parallel trends and no anticipation.

    Raises
    ------
    TypeError
        An argument has an incompatible container or element type.
    ValueError
        An outcome or treatment flag is masked, the panel is unbalanced, a key repeats,
        no control or treated cohort exists, exposure reverses, or a baseline is missing.
    RuntimeError
        A contrast or its uncertainty cannot be represented.

    Sources
    -------
    - Callaway and Sant’Anna (2021). Difference-in-Differences with Multiple Time Periods.
      https://doi.org/10.1016/j.jeconom.2020.12.001

    docs/REFERENCES.md#econ-did

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {"entities": [0, 0, 1, 1], "periods": [1, 2, 1, 2], "level": 0.95}
    >>> fit = econ.did([0, 4, 1, 2], [False, True, False, False], spec)
    >>> fit.simple["estimate"]
    3.0
    >>> fit.simple["std_error"] is None and bool(fit.simple["unavailable"])
    True
    """
    ...

def rd(
    score: SeriesInput,
    y: SeriesInput,
    treatment: SeriesInput | None,
    spec: RdSpec,
) -> RdFit:
    """Estimate a sharp or fuzzy local-linear discontinuity at a known threshold.

    Parameters
    ----------
    score : SeriesInput
        Finite running variable. Observations at the cutoff belong to the right side.
    y : SeriesInput
        Finite outcome values, one for each observation in the same row order.
    treatment : SeriesInput | None
        Pass None for sharp assignment or one finite observed treatment receipt per
        score for a fuzzy design. The fuzzy effect is in outcome units per treatment unit.
    spec : RdSpec
        Cutoff and positive estimation and pilot half-widths (bandwidth and bias_bandwidth) in
        score units. Set level in (0, 1). On each side of the cutoff, the local linear
        fit needs at least three rows with two distinct scores and the quadratic pilot
        needs at least four rows with three distinct scores. The triangular kernel
        excludes observations exactly one half-width from the cutoff.

    Returns
    -------
    RdFit
        Dictionary with right-minus-left outcome jump, optional treatment jump, conventional
        and bias-corrected estimates, HC0 uncertainty, support counts and original row indices.
        For fuzzy designs the ratio uses both jumps and weak_treatment flags a treatment
        interval containing zero.

    Raises
    ------
    TypeError
        An argument has an incompatible container or element type.
    ValueError
        Samples disagree, bandwidths or support are insufficient, or a treatment jump is
        numerically unidentified.
    RuntimeError
        The local regression or the bias correction cannot be represented.

    Sources
    -------
    - Calonico, Cattaneo and Titiunik (2014). Robust Nonparametric Confidence Intervals for
      Regression-Discontinuity Designs.
      https://rdpackages.github.io/references/Calonico-Cattaneo-Titiunik_2014_ECMA.pdf

    docs/REFERENCES.md#econ-rd

    Examples
    --------
    >>> from finstack_quant import econ
    >>> score = [x for x in range(-4, 5) for _ in range(4)]
    >>> y = [
    ...     -7,
    ...     -7,
    ...     -7,
    ...     -7,
    ...     -5,
    ...     -5,
    ...     -5,
    ...     -5,
    ...     -3,
    ...     -3,
    ...     -3,
    ...     -3,
    ...     -1,
    ...     -1,
    ...     -1,
    ...     -1,
    ...     6,
    ...     6,
    ...     6,
    ...     6,
    ...     8,
    ...     8,
    ...     8,
    ...     8,
    ...     10,
    ...     10,
    ...     10,
    ...     10,
    ...     12,
    ...     12,
    ...     12,
    ...     12,
    ...     14,
    ...     14,
    ...     14,
    ...     14,
    ... ]
    >>> spec = {"cutoff": 0, "bandwidth": 5, "bias_bandwidth": 5, "level": 0.95}
    >>> import numpy as np
    >>> np.testing.assert_allclose(econ.rd(score, y, None, spec)["bias_corrected"], 5.0, atol=1e-8, rtol=0)
    """
    ...
