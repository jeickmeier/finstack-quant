"""Fit time-series models, solve economic systems and trace sector flows.

>>> from finstack_quant import econ
>>> changes = econ.transform([5, 8, 13], 2)
>>> econ.inverse_transform(changes, 2, [5])
[8.0, 13.0]
"""

from __future__ import annotations

from finstack_quant.core.table import ArrowTable

from collections.abc import Sequence

from finstack_quant.econ._results import CorrelogramFit, PcaFit, KalmanFit, ArimaFit, VarFit, DecompositionFit
from finstack_quant._wire.econ import (
    ArimaSpec,
    BalanceFit,
    BalanceSpec,
    BellmanFit,
    BellmanSpec,
    CorrelogramSpec,
    DecompositionSpec,
    EconomySpec,
    EquilibriumFit,
    IoFit,
    IoSpec,
    KalmanSpec,
    LagSelection,
    PcaSpec,
    VarSpec,
)
from finstack_quant.core.math.stats import MatrixInput, SeriesInput

def pca(x: MatrixInput, spec: PcaSpec) -> PcaFit:
    """Estimate static principal components on a complete training sample.

    Parameters
    ----------
    x : MatrixInput
        At least two finite rows, one column per named variable. Supply only
        training data. Missing values must be resolved before estimation.
    spec : PcaSpec
        Supply unique ordered names and a standardize flag. All fits subtract the
        training means. Standardization also divides by sample standard deviations
        using N minus one. Specify either components from one through the numerical
        rank or threshold in (0, 1] for cumulative explained variance. A threshold
        of one keeps every direction of numerically resolved variation.

    Returns
    -------
    PcaFit
        Training means, two-part centering origins/offsets (``center_origins``,
        ``center_offsets``), scales and numerical rank, loadings by variable and
        component, scores by observation and component, and residuals in the
        original units. Retained singular values, eigenvalues and fractions of
        full sample variance follow descending component order.

    Raises
    ------
    TypeError
        The training matrix has nonnumeric cells or spec is not a dictionary.
    ValueError
        Data are masked, names, data or rank selection are invalid, a standardized
        variable has zero variance or the selection splits a tied group of singular values.
    RuntimeError
        The decomposition fails to converge or a numerical result is out of range.

    Sources
    -------
    - Jolliffe and Cadima (2016). Principal component analysis: a review and recent developments.
      https://doi.org/10.1098/rsta.2015.0202
    - R Core Team. Principal Components Analysis.
      https://stat.ethz.ch/R-manual/R-devel/library/stats/html/prcomp.html

    docs/REFERENCES.md#econ-pca

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {"names": ["a", "b"], "standardize": False, "components": 1}
    >>> fit = econ.pca([[-1, -2], [0, 0], [1, 2]], spec)
    >>> import numpy as np
    >>> np.testing.assert_allclose(fit.eigenvalues[0], 5.0, atol=1e-10, rtol=0)
    """
    ...

def project_pca(
    fit: PcaFit,
    x: MatrixInput,
    names: Sequence[str],
) -> list[list[float]]:
    """Project new observations using the training means, scales and loadings.

    Parameters
    ----------
    fit : PcaFit
        Training fit from pca. Projection reuses its two-part center, scales and loadings.
    x : MatrixInput
        One or more complete finite rows in the original variable order and units.
    names : Sequence[str]
        Variable labels matching the fitted columns in order.

    Returns
    -------
    list[list[float]]
        Scores with one row per supplied observation and one column per retained
        component, in fitted order and on the training scale.

    Raises
    ------
    TypeError
        Expected a PcaFit, a numeric matrix and string labels.
    ValueError
        Observations are masked or the fitted record, data, shape or labels are invalid.
    RuntimeError
        A projected score cannot be represented in finite precision.

    Sources
    -------
    - Jolliffe and Cadima (2016). Principal component analysis: a review and recent developments.
      https://doi.org/10.1098/rsta.2015.0202

    docs/REFERENCES.md#econ-pca

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {"names": ["a", "b"], "standardize": False, "components": 1}
    >>> fit = econ.pca([[-1, -2], [0, 0], [1, 2]], spec)
    >>> scores = econ.project_pca(fit, [[2, 4]], ["a", "b"])
    >>> # The loading points along (1, 2), so the score has positive sign.
    >>> import numpy as np
    >>> np.testing.assert_allclose(scores[0][0], 4.47213595499958, atol=1e-10, rtol=0)
    """
    ...

def reconstruct_pca(fit: PcaFit, scores: MatrixInput) -> list[list[float]]:
    """Reconstruct observations from retained principal component scores.

    Parameters
    ----------
    fit : PcaFit
        Component record whose loadings, means and scales define the inverse projection.
    scores : MatrixInput
        One or more finite rows with one score per retained component, in the order and
        orientation of the supplied fit.

    Returns
    -------
    list[list[float]]
        One row per score vector, with variables in their original order and units.
        Omitted components contribute zero to the centred reconstruction.

    Raises
    ------
    TypeError
        Expected a PcaFit and a numeric score matrix.
    ValueError
        The fit is invalid, scores are masked or nonfinite, or the score width is incorrect.
    RuntimeError
        A reconstructed value cannot be represented in finite precision.

    Sources
    -------
    - Jolliffe and Cadima (2016). Principal component analysis: a review and recent developments.
      https://doi.org/10.1098/rsta.2015.0202

    docs/REFERENCES.md#econ-pca

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {"names": ["a", "b"], "standardize": True, "threshold": 0.95}
    >>> fit = econ.pca([[1, 2], [2, 4], [3, 6]], spec)
    >>> import numpy as np
    >>> np.testing.assert_allclose(econ.reconstruct_pca(fit, [[0]])[0], [2.0, 4.0], atol=1e-10, rtol=0)
    """
    ...

def var(
    x: MatrixInput,
    spec: VarSpec,
) -> VarFit:
    """Fit a vector autoregression and compute recursive shock responses.

    Parameters
    ----------
    x : MatrixInput
        Finite chronological observations in rows. Align evenly spaced dates first and place
        columns in the declared shock order. Named DataFrame columns must match
        ``spec.names`` in order. The index is positional.
    spec : VarSpec
        Unique names in recursive Cholesky order, positive lags per equation,
        intercept flag for separate equation constants and positive forecast horizon H
        in periods. After trimming the lags, leave at least one residual degree of
        freedom per series. The series order determines the identified shocks.

    Returns
    -------
    VarFit
        Result with flattened row-major arrays. Coefficients use one row per equation with
        the optional intercept first, then slopes grouped by lag. Innovation covariance divides
        by the number of fitted dates. Forecasts and variance shares cover steps 1 through H.
        Impulse responses cover 0 through H in date, response and shock order. Forecast error
        covariances cover steps 1 through H. History separates shock contributions from
        initial and deterministic terms. Granger tests use zero-based cause and response
        indices. Check stable before interpreting long horizons. Use
        ``finstack_quant.reporting.tables.forecast_grid(fit)`` for labelled forecasts.
        The default ``fit.to_pandas()`` shows variance shares.

    Raises
    ------
    TypeError
        The observation matrix has nonnumeric cells or spec is not a dictionary.
    ValueError
        Labels, dimensions, lag order or horizon are invalid, the sample is insufficient, or
        the design or innovation covariance loses rank.
    RuntimeError
        A factorization fails or a model output cannot be represented.

    Sources
    -------
    - Lütkepohl (2005). New Introduction to Multiple Time Series Analysis.
      https://doi.org/10.1007/978-3-540-27752-1

    docs/REFERENCES.md#econ-var

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {"names": ["x"], "lags": 1, "intercept": True, "horizon": 2}
    >>> fit = econ.var([[0], [1], [0], [2], [1], [2], [3]], spec)
    >>> fit.n_obs, len(fit.irf), len(fit.forecasts)
    (6, 3, 2)
    """
    ...

def select_lags(
    x: MatrixInput,
    spec: VarSpec,
) -> LagSelection:
    """Compare VAR lag orders on a common estimation sample.

    Parameters
    ----------
    x : MatrixInput
        Finite, equally spaced observations in chronological rows, one column per name.
        Named DataFrame columns must match ``spec.names`` in order. The index is positional.
    spec : VarSpec
        Series names, maximum lag order, intercept flag and positive horizon. Orders run
        from 1 through the supplied lag count. Every order drops the first lags rows
        from its response sample. The required horizon does not affect the scores.

    Returns
    -------
    LagSelection
        Dictionary with common observation count, minimizing orders for Akaike, Hannan-Quinn
        and Schwarz criteria and scores by increasing lag order. Exact ties favour
        the smaller order.

    Raises
    ------
    TypeError
        The series matrix has nonnumeric cells or spec is not a dictionary.
    ValueError
        The horizon or maximum lag is zero, labels or dimensions disagree, data
        are masked or nonfinite, or a candidate has insufficient rows, deficient
        design rank or singular innovations.
    RuntimeError
        An innovation factorization or log determinant calculation fails numerically.

    Sources
    -------
    - Pfaff (2008). VAR, SVAR and SVEC Models: Implementation Within R Package vars.
      https://www.jstatsoft.org/article/view/v027i04

    docs/REFERENCES.md#econ-lags

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {"names": ["x"], "lags": 2, "intercept": False, "horizon": 2}
    >>> x = [[1], [0], [-1], [1], [1], [0], [-1], [1]]
    >>> fit = econ.select_lags(x, spec)
    >>> fit["aic"], fit["hq"], fit["bic"]
    (2, 2, 2)
    """
    ...

def arima(
    y: SeriesInput,
    spec: ArimaSpec,
) -> ArimaFit:
    """Fit a conditional ARIMA model and forecast the series in original units.

    Parameters
    ----------
    y : SeriesInput
        Finite, equally spaced levels in chronological order.
    spec : ArimaSpec
        Nonnegative AR and MA orders p and q, differencing order d from 0 to 2
        and positive forecast horizon in periods. Set intercept to True for a
        constant in the differenced equation. Condition on the first p differenced
        rows with earlier shocks set to zero. With select_p=True, set q to zero
        to select the stationary order with lowest BIC from 0 through p on these
        same response dates. Leave more than p + q rows plus any constant
        after differencing and lag conditioning.

    Returns
    -------
    ArimaFit
        Result with the chosen order, optional constant followed by AR and positive-sign
        MA coefficients, innovations starting at zero-based row d + requested p,
        and fit diagnostics. Forecasts are in levels and their variances in squared
        level units, conditional on fixed parameters. With selection, bic_by_order
        also includes unstable candidates.

    Raises
    ------
    TypeError
        The level series has nonnumeric entries or spec is not a dictionary.
    ValueError
        Orders or horizon are invalid, data are insufficient or a model fails the stability
        or invertibility checks.
    RuntimeError
        Conditional estimation fails to converge or the innovation or forecast path overflows.

    Sources
    -------
    - Hyndman and Athanasopoulos (2021). Forecasting: Principles and Practice.
      https://otexts.com/fpp3/arima.html
    - R Core Team. ARIMA Modelling of Time Series.
      https://stat.ethz.ch/R-manual/R-devel/library/stats/html/arima.html

    docs/REFERENCES.md#econ-arima

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {"p": 0, "d": 1, "q": 0, "intercept": True, "select_p": False, "horizon": 2}
    >>> import numpy as np
    >>> np.testing.assert_allclose(econ.arima([1, 3, 4, 7, 9], spec).forecasts, [11.0, 13.0], atol=1e-10, rtol=0)
    """
    ...

def correlogram(
    y: SeriesInput,
    spec: CorrelogramSpec,
) -> CorrelogramFit:
    """Estimate serial dependence and long-run covariance.

    Parameters
    ----------
    y : SeriesInput
        N finite values. Use consecutive chronological rows unless periods identifies dates.
    spec : CorrelogramSpec
        Set max_lag from 1 through N minus one, fit_df from zero through max_lag
        minus one, and bandwidth independently from zero through N minus one.
        Choose bartlett, parzen, tukey_hanning or quadratic_spectral for kernel.
        Zero bandwidth retains only lag zero. Positive b sets scale b + 1, using
        every pair for quadratic_spectral. Set demean to False for known zero
        means. Optional periods gives one unique signed 32-bit date per observation.
        The fit orders rows by date and preserves gaps. Optional other supplies a
        second finite series in the same input row order.

    Returns
    -------
    CorrelogramFit
        Result with ACF and partial ACF from lag zero, pair counts, Ljung-Box statistics
        and long-run covariance. Cross-correlations pair y at t with other at t minus lag
        for signed lags from negative to positive. Calendar gaps suppress the portmanteau
        test. Check unavailable for details. Lag covariances divide by N, so zero
        at a lag with no observed pairs supplies no evidence of independence.

    Raises
    ------
    TypeError
        The primary series has nonnumeric entries or spec is not a dictionary.
    ValueError
        Dates repeat, series are misaligned or lack variation after centering,
        or a lag, bandwidth or reference degrees of freedom is invalid.
    RuntimeError
        The partial correlation recursion, covariance rescaling or Ljung–Box calculation fails.

    Sources
    -------
    - Ljung and Box (1978). On a measure of lack of fit in time series models.
      https://doi.org/10.1093/biomet/65.2.297

    docs/REFERENCES.md#econ-correlogram

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {"max_lag": 2, "fit_df": 0, "bandwidth": 1, "kernel": "bartlett", "demean": True}
    >>> fit = econ.correlogram([1, 2, 1, 2, 1, 2], spec)
    >>> fit.pair_counts
    [6, 5, 4]
    """
    ...

def kalman(
    y: Sequence[float | None],
    spec: KalmanSpec,
) -> KalmanFit:
    """Filter, smooth and forecast a fixed linear Gaussian system.

    Parameters
    ----------
    y : Sequence[float | None]
        One or more flat chronological blocks with one cell per series. Use None for
        missing observations. Retain entirely missing dates as blocks of None.
    spec : KalmanSpec
        The initial_mean at the first observation defines k states and observation_offset
        defines m series. Supply k state offsets, a k by k transition and m by k
        observation loadings. Initial and process covariances are k by k, measurement
        covariance is m by m. Use symmetric positive semidefinite covariances in the
        products of coordinate units. Flatten matrices by row. Set horizon to the
        number of future periods, or zero to omit forecasts.

    Returns
    -------
    KalmanFit
        Result with chronological state means and covariance blocks before and after
        observation, full-sample smoothed moments, observed-data log likelihood and future
        observation moments including measurement noise. A missing date advances
        the state without updating it. A partially observed date updates using only
        the available measurements. Smoothing uses the entire sample.

    Raises
    ------
    TypeError
        A measurement is neither numeric nor None, or spec is not a dictionary.
    ValueError
        Measurements are masked instead of using explicit None entries, present data are
        nonfinite, dimensions disagree, an innovation covariance is singular or the model
        covariances are invalid.
    RuntimeError
        Numerical conditioning or smoothing fails.

    Sources
    -------
    - Kalman (1960). A New Approach to Linear Filtering and Prediction Problems.
      https://doi.org/10.1115/1.3662552
    - Rauch, Tung and Striebel (1965). Maximum likelihood estimates of linear dynamic systems.
      https://doi.org/10.2514/3.3166

    docs/REFERENCES.md#econ-kalman

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {
    ...     "initial_mean": [0],
    ...     "initial_covariance": [1],
    ...     "transition": [1],
    ...     "state_offset": [0],
    ...     "process_covariance": [0.25],
    ...     "observation": [1],
    ...     "observation_offset": [0],
    ...     "measurement_covariance": [3],
    ...     "horizon": 1,
    ... }
    >>> fit = econ.kalman([4, None], spec)
    >>> fit.observed
    1
    >>> import numpy as np
    >>> np.testing.assert_allclose(fit.forecast_covariance[0], 4.25, atol=1e-10, rtol=0)
    """
    ...

def leontief(
    spec: IoSpec,
) -> IoFit:
    """Compute national input-output multipliers and responses to shocks.

    Parameters
    ----------
    spec : IoSpec
        Supply unique sector labels, nonnegative transactions in supplier rows and purchaser
        columns, and nonnegative final demand in matching monetary units. Omit output and
        value_added to derive both from these flows. Supply demand changes in table units
        using demand_shock in sector order or named_demand_shock keyed by exact
        sector label. Use only one form. A fixed_output_change replaces that
        sector's demand equation and excludes a demand shock for the sector.
        Cost and tax changes are additive decimal wedges per output unit, so
        0.01 adds one percentage point. Omitted shocks are zero. Inactive sectors require
        zero flows and shocks. Supply labor payments in income for income multipliers
        and job counts in employment for employment multipliers. To close the model,
        add household_consumption by sector, covered by income and leaving some
        final demand outside households.

    Returns
    -------
    IoFit
        Baseline accounts, quantity responses and inverses in sector order.
        leontief_price_change and ghosh_price_change report decimal changes from unit
        prices under the cost and allocation models respectively. ghosh_value_change
        reports cost pass-through in table units. In the network dictionary, domar_weights
        divide each sector's sales by aggregate value added. Their sum of squares,
        domar_concentration, can exceed one. downstreamness gives the open output
        multipliers, zero for inactive sectors. Household, income, employment and extraction
        results depend on the supplied scenarios and data.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        The table does not balance, sectors or scenarios disagree, or the system is singular or
        unproductive.
    RuntimeError
        A solve fails or a multiplier cannot be represented.

    Sources
    -------
    - Miller and Blair (2022). Input–Output Analysis: Foundations and Extensions.
      https://doi.org/10.1017/9781108676212

    docs/REFERENCES.md#econ-io

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {
    ...     "sectors": ["A", "B"],
    ...     "transactions": [[20, 5], [20, 0]],
    ...     "final_demand": [75, 30],
    ...     "demand_shock": [7.8, 0],
    ...     "cost_shock": [0.078, 0],
    ... }
    >>> import numpy as np
    >>> fit = econ.leontief(spec)
    >>> np.testing.assert_allclose(fit["output_change"], [10.0, 2.0], atol=1e-10, rtol=0)
    >>> np.testing.assert_allclose(fit["ghosh_price_change"], [0.10, 0.04], atol=1e-10, rtol=0)
    """
    ...

def balance(
    spec: BalanceSpec,
) -> BalanceFit:
    """Balance an input-output table against target margins.

    Parameters
    ----------
    spec : BalanceSpec
        Supply supplier labels in sectors and purchaser labels in columns (defaulting
        to sectors). For a rectangular transactions matrix set row_targets for
        sales and column_targets for purchases. For a square matrix in common
        sector order, alternatively supply accounts with output, final_demand
        and value_added and omit both target vectors. Use one monetary unit. Use ras (default) for
        nonnegative transactions or gras for signed entries. Both preserve structural
        zeros. Relative tolerance must lie in (0, 1) and defaults to 1e-10.
        The positive iteration limit defaults to 1,000 row and column sweeps.

    Returns
    -------
    BalanceFit
        Adjusted transactions and cell changes in input order and table units,
        row and column factors, remaining margin differences and iteration count.
        With fixed accounts, table contains an IoSpec with the balanced transactions
        and supplied margins. With direct row and column targets, table is None.
        Signed flows remain subject to the validation rules of the next analysis.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        Margins are incompatible within a connected block of nonzero flows,
        dimensions disagree, support is insufficient or the method rejects the signs.
    RuntimeError
        Margin sweeps exhaust the iteration budget or a scaling factor or residual overflows.

    Sources
    -------
    - Robinson, Cattaneo and El-Said (2001). Updating and Estimating a Social Accounting Matrix
      Using Cross Entropy Methods.
      https://doi.org/10.1080/09535310120026247
    - Lenzen, Wood and Gallego (2007). Some Comments on the GRAS Method.
      https://doi.org/10.1080/09535310701698613
    - Temurshoev, Miller and Bouwmeester (2013). A Note on the GRAS Method.
      https://doi.org/10.1080/09535314.2012.746645

    docs/REFERENCES.md#econ-balance

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {
    ...     "sectors": ["A", "B"],
    ...     "transactions": [[1, 1], [1, 1]],
    ...     "row_targets": [3, 7],
    ...     "column_targets": [4, 6],
    ... }
    >>> import numpy as np
    >>> np.testing.assert_allclose(econ.balance(spec)["transactions"][0], [1.2, 1.8], atol=1e-10, rtol=0)
    """
    ...

def decompose(
    spec: DecompositionSpec,
) -> DecompositionFit:
    """Attribute sector output changes to technology and final demand.

    Parameters
    ----------
    spec : DecompositionSpec
        Supply balanced base and current tables in the same units with the same sector
        labels, in either order. Supply metadata for both or neither, with matching
        region, valuation and account labels and increasing years. Only baseline
        flows enter attribution. The additive method switches technology and
        final_demand by default. To separate spending from product mix, replace
        final_demand in factors with level and mix. For a destination split, include
        destination and supply breakdown with destination labels and a sector-by-use
        matrix for each period summing by row to final sales. The multiplicative
        method requires unsplit demand and positive output throughout both paths.

    Returns
    -------
    DecompositionFit
        Output levels, change and contributions in base sector order, averaging
        forward and reverse factor switches. Additive contributions sum in table
        units. Multiplicative effects multiply to the current-to-base output
        ratio. The residual records change less the sum or product of technology
        and final_demand.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        Tables are inconsistent, sectors disagree or the selected decomposition is undefined.
    RuntimeError
        A requirements solve fails or the switched contributions fail to reconcile.

    Sources
    -------
    - Dietzenbacher and Los (1998). Structural Decomposition Techniques: Sense and Sensitivity.
      https://doi.org/10.1080/09535319800000023

    docs/REFERENCES.md#econ-decompose

    Examples
    --------
    >>> from finstack_quant import econ
    >>> base = {"sectors": ["A"], "transactions": [[10]], "final_demand": [90]}
    >>> current = {"sectors": ["A"], "transactions": [[12]], "final_demand": [108]}
    >>> import numpy as np
    >>> np.testing.assert_allclose(
    ...     econ.decompose({"base": base, "current": current}).change[0], 20.0, atol=1e-10, rtol=0
    ... )
    """
    ...

def equilibrium(
    spec: EconomySpec,
) -> EquilibriumFit:
    """Solve and simulate a stable linear economy with one backward lag.

    Parameters
    ----------
    spec : EconomySpec
        For n distinct variables and k named shocks, put the invertible n by n
        current matrix on the left. On the right supply lagged (n by n), constant
        (n equation units) and loadings (n by k). Flatten matrices by row. Supply
        innovations in chronological blocks of k or [] to skip simulation. Initial
        levels default to the steady state. The positive response horizon includes
        impact and is independent of the innovation path length.

    Returns
    -------
    EquilibriumFit
        Dictionary with steady-state levels, reduced transition and shock impact matrices,
        unit-shock responses in period, variable and shock order, and simulated levels
        excluding the initial state. All arrays use the original level and shock units.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        Labels or matrix shapes conflict, the current system is singular or the transition
        radius is at least 1 minus 1e-10.
    RuntimeError
        A solve fails, an equation residual exceeds tolerance or the path overflows.

    Sources
    -------
    - Sargent and Stachurski. Linear State Space Models.
      https://python.quantecon.org/linear_models.html

    docs/REFERENCES.md#econ-equilibrium

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {
    ...     "variables": ["output"],
    ...     "shocks": ["demand"],
    ...     "current": [1],
    ...     "lagged": [0.8],
    ...     "constant": [2],
    ...     "loadings": [0.3],
    ...     "innovations": [1, 0, 0],
    ...     "horizon": 3,
    ... }
    >>> import numpy as np
    >>> np.testing.assert_allclose(econ.equilibrium(spec)["simulation"], [10.3, 10.24, 10.192], atol=1e-10, rtol=0)
    """
    ...

def bellman(
    spec: BellmanSpec,
) -> BellmanFit:
    """Solve a discounted control problem with finite states and actions.

    Parameters
    ----------
    spec : BellmanSpec
        Supply unique state and action labels, finite one-period rewards and a feasible
        mask in state then action order. Each state needs an available action.
        Flatten transitions by state, action and next state. Feasible probability
        rows must sum to one within 1e-12 and remain contractive after discounting.
        Infeasible rows must be zero. Set the per-period discount in [0, 1),
        positive residual tolerance in reward units and positive max_iterations.
        Choose value_iteration, policy_iteration or anderson. The last accelerates value
        iteration using up to five recent update differences and accepts
        extrapolation only if the residual improves.

    Returns
    -------
    BellmanFit
        Dictionary of values and zero-based optimal action indices by state, the
        row-major policy transition matrix, selected method, iteration count and maximum
        absolute Bellman residual. Exact ties favour the first feasible maximizing action.

    Raises
    ------
    TypeError
        The specification is not a dictionary or contains unserializable values.
    ValueError
        Dimensions disagree, probabilities or control parameters are invalid or a state
        lacks a feasible action.
    RuntimeError
        Policy evaluation fails, rewards overflow or iteration stops above tolerance.

    Sources
    -------
    - QuantEcon. Discrete Dynamic Programming.
      https://quanteconpy.readthedocs.io/en/stable/markov/ddp.html
    - Walker and Ni (2011). Anderson Acceleration for Fixed-Point Iterations.
      https://doi.org/10.1137/10078356X

    docs/REFERENCES.md#econ-bellman

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {
    ...     "states": ["empty", "stocked"],
    ...     "actions": ["hold", "sell"],
    ...     "rewards": [0, 0, 0, 2],
    ...     "feasible": [True, False, True, True],
    ...     "transitions": [0, 1, 0, 0, 0, 1, 1, 0],
    ...     "discount": 0.5,
    ...     "method": "policy_iteration",
    ...     "tolerance": 1e-10,
    ...     "max_iterations": 100,
    ... }
    >>> econ.bellman(spec)["policy"]
    [0, 1]
    """
    ...

def transform(
    values: SeriesInput,
    code: int,
) -> list[float]:
    """Transform a series for stationarity analysis.

    Parameters
    ----------
    values : SeriesInput
        Finite levels in chronological order, strictly positive for codes 4 through 7.
        Supply at least one level for codes 1 and 4, two for 2 and 5, or three for 3, 6 and 7.
    code : int
        Choose 1 for levels, 2 or 3 for first or second differences, 4 for natural logs,
        5 or 6 for first or second log differences and 7 for changes in decimal growth.
        Code 7 consumes two leading observations and returns
        (x[t] / x[t-1] - 1) - (x[t-1] / x[t-2] - 1) without multiplying by 100.

    Returns
    -------
    list[float]
        Transformed values in date order. One or two initial observations are consumed by
        differencing. Level and log transforms retain every date.

    Raises
    ------
    TypeError
        The levels are not numeric or code is Boolean or nonintegral.
    ValueError
        The code is unknown, the series is too short, an input is outside the domain of the
        transform or a transformed value is nonfinite.
    OverflowError
        The code does not fit in an unsigned byte.

    Sources
    -------
    - McCracken and Ng (2016). FRED-MD: A Monthly Database for Macroeconomic Research.
      https://doi.org/10.1080/07350015.2015.1086655

    docs/REFERENCES.md#econ-transforms

    Examples
    --------
    >>> from finstack_quant import econ
    >>> econ.transform([5, 8, 13], 2)
    [3.0, 5.0]
    """
    ...

def inverse_transform(
    values: SeriesInput,
    code: int,
    anchors: SeriesInput,
) -> list[float]:
    """Recover a path in original units from transformed observations.

    Parameters
    ----------
    values : SeriesInput
        Finite transformed observations or forecasts in chronological order.
    code : int
        Choose 1 for levels, 2 or 3 for first or second differences, 4 for natural logs,
        5 or 6 for first or second log differences and 7 for changes in decimal growth.
        For code 7 supply (x[t] / x[t-1] - 1) - (x[t-1] / x[t-2] - 1) without
        multiplying by 100. Two positive anchors establish the preceding growth rate.
    anchors : SeriesInput
        Original levels immediately preceding the path, oldest first. Supply [] for codes 1 and
        4, one level for 2 and 5, and two levels for 3, 6 and 7. Anchors must be
        positive for codes 5 through 7.

    Returns
    -------
    list[float]
        One reconstructed level for each transformed observation, excluding the initial
        anchors.

    Raises
    ------
    TypeError
        Values or anchors are not numeric or code is Boolean or nonintegral.
    ValueError
        The code is unknown or the supplied path or anchors do not satisfy its domain and
        length requirements, or a reconstructed value is nonfinite.
    OverflowError
        The code does not fit in an unsigned byte.

    Sources
    -------
    - McCracken and Ng (2016). FRED-MD: A Monthly Database for Macroeconomic Research.
      https://doi.org/10.1080/07350015.2015.1086655

    docs/REFERENCES.md#econ-transforms

    Examples
    --------
    >>> from finstack_quant import econ
    >>> econ.inverse_transform([3, 5], 2, [5])
    [8.0, 13.0]
    """
    ...

def equilibrium_table(fit: EquilibriumFit) -> ArrowTable:
    """Tabulate a simulated equilibrium path: one row per period.

    Parameters
    ----------
    fit : EquilibriumFit
        Complete result of :func:`equilibrium`. The simulation must contain one
        level per variable per simulated period, in chronological row order.

    Returns
    -------
    ArrowTable
        Columns ``period`` (zero on impact) and one column per variable, in
        ``variables`` order, holding its simulated level in the declared units.
        No rows when no innovations were supplied.

    Raises
    ------
    TypeError
        If ``fit`` is not a dictionary or contains an unserializable value.
    ValueError
        If ``fit`` does not match the ``EquilibriumFit`` schema, the simulation is
        not whole periods of the variables, or a variable is named ``period``.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> fit = json.loads(econ.schema.get("equilibrium_fit.schema.json"))["examples"][0]
    >>> table = econ.equilibrium_table(fit).to_pandas()
    >>> list(table.columns) == ["period", *fit["variables"]]
    True
    >>> len(table) == fit["periods"]
    True
    """
    ...

def balance_table(fit: BalanceFit) -> ArrowTable:
    """Tabulate a balanced flow matrix: one row per supplier.

    Parameters
    ----------
    fit : BalanceFit
        Complete result of :func:`balance`, with one row of transactions, one
        sales target and one residual per supplier.

    Returns
    -------
    ArrowTable
        Columns ``sector`` (supplier label), one column per purchaser in
        ``columns`` order holding the balanced flow, then ``row_target``
        (required sales total) and ``row_residual`` (achieved less targeted
        sales), all in table units.

    Raises
    ------
    TypeError
        If ``fit`` is not a dictionary or contains an unserializable value.
    ValueError
        If ``fit`` does not match the ``BalanceFit`` schema, a row does not hold one
        flow per purchaser, or a purchaser repeats a key column.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> fit = json.loads(econ.schema.get("balance_fit.schema.json"))["examples"][0]
    >>> table = econ.balance_table(fit).to_pandas()
    >>> list(table.columns) == ["sector", *fit["columns"], "row_target", "row_residual"]
    True
    >>> table["sector"].tolist() == fit["sectors"]
    True
    """
    ...
