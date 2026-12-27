"""Python declarations for the time-series and economic systems in models.rs."""

from __future__ import annotations

from finstack_quant.core.table import ArrowTable

from collections.abc import Sequence

from finstack_quant._wire.econ import (
    ArimaFit,
    ArimaSpec,
    BalanceFit,
    BalanceSpec,
    BellmanFit,
    BellmanSpec,
    CorrelogramFit,
    CorrelogramSpec,
    DecompositionFit,
    DecompositionSpec,
    EconomySpec,
    EquilibriumFit,
    IoFit,
    IoSpec,
    KalmanFit,
    KalmanSpec,
    LagSelection,
    PcaFit,
    PcaSpec,
    VarFit,
    VarSpec,
)
from finstack_quant.core.math.stats import MatrixInput, SeriesInput

def pca(x: MatrixInput, spec: PcaSpec) -> PcaFit:
    """Estimate static principal components on a complete training sample.

    Parameters
    ----------
    x : MatrixInput
        Finite observations in rows, one column per named variable. Supply only
        training data. Missing values must be resolved before estimation.
    spec : PcaSpec
        Supply unique ordered names and a standardize flag. All fits subtract the
        training means. Standardization also divides by sample standard deviations
        using N minus one. Specify either a positive components count or a cumulative
        explained variance threshold in (0, 1].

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
        An argument has an incompatible container or element type.
    ValueError
        Data are masked, names, data or rank selection are invalid, a standardized
        variable has zero variance or the selection splits a tied group of singular values.
    RuntimeError
        The decomposition fails to converge or a numerical result is out of range.

    Sources
    -------
    docs/REFERENCES.md#econ-pca

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {"names": ["a", "b"], "standardize": False, "components": 1}
    >>> fit = econ.pca([[-1, -2], [0, 0], [1, 2]], spec)
    >>> import numpy as np
    >>> np.testing.assert_allclose(fit["eigenvalues"][0], 5.0, atol=1e-10, rtol=0)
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
        Complete fitted component record returned by pca.
    x : MatrixInput
        Complete finite rows with one column per variable in the original units.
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
        The fit is not a dictionary or a matrix, label or fit field has an incompatible type.
    ValueError
        Observations are masked or the fitted record, data, shape or labels are invalid.
    RuntimeError
        A projected score cannot be represented in finite precision.

    Sources
    -------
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
        Finite scores in rows with one column per retained component, in the order and
        orientation of the supplied fit.

    Returns
    -------
    list[list[float]]
        One row per score vector, with variables in their original order and units.
        Omitted components contribute zero to the centred reconstruction.

    Raises
    ------
    TypeError
        The fit is not a dictionary or the fitted record or score matrix has incompatible types.
    ValueError
        The fit is invalid, scores are masked or nonfinite, or the score width is incorrect.
    RuntimeError
        A reconstructed value cannot be represented in finite precision.

    Sources
    -------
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
        columns in the declared shock order.
    spec : VarSpec
        Unique series names, positive lags, intercept flag and positive horizon H in periods.

    Returns
    -------
    VarFit
        Dictionary of flattened row-major arrays. Coefficients use one row per equation with
        the optional intercept first, then slopes grouped by lag. Innovation covariance divides
        by the number of fitted dates. Forecasts and variance shares cover steps 1 through H.
        Impulse responses cover 0 through H in date, response and shock order. Forecast error
        covariances cover steps 1 through H. History separates shock contributions from
        initial and deterministic terms. Granger tests use zero-based cause and response
        indices. Check stable before interpreting long horizons.

    Raises
    ------
    TypeError
        An argument has an incompatible container or element type.
    ValueError
        Labels, dimensions, lag order or horizon are invalid, the sample is insufficient, or
        the design or innovation covariance loses rank.
    RuntimeError
        A factorization fails or a model output cannot be represented.

    Sources
    -------
    docs/REFERENCES.md#econ-var

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {"names": ["x"], "lags": 1, "intercept": True, "horizon": 2}
    >>> fit = econ.var([[0], [1], [0], [2], [1], [2], [3]], spec)
    >>> fit["n_obs"], len(fit["irf"]), len(fit["forecasts"])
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
        Finite, equally spaced observations in chronological rows.
    spec : VarSpec
        Series names, maximum lag order, intercept flag and positive horizon. Orders run
        from 1 through the supplied lag count. The horizon does not affect selection.

    Returns
    -------
    LagSelection
        Dictionary with common observation count, minimizing orders for Akaike, Hannan-Quinn
        and Schwarz criteria and one set of scores per candidate order.

    Raises
    ------
    TypeError
        An argument has an incompatible container or element type.
    ValueError
        Labels, dimensions or lag bounds are invalid, or a candidate is unidentifiable.
    RuntimeError
        The numerical procedure fails or a result cannot be represented.

    Sources
    -------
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
        AR order p, differencing order d from 0 to 2, MA order q, intercept flag, order
        selection flag and positive forecast horizon. With select_p true, set q to 0 to
        compare orders 0 through p by BIC on the same sample.

    Returns
    -------
    ArimaFit
        Dictionary with the chosen order, optional constant followed by AR and positive-sign
        MA coefficients, innovations, conditional fit diagnostics, forecasts and variances.

    Raises
    ------
    TypeError
        An argument has an incompatible container or element type.
    ValueError
        Orders or horizon are invalid, data are insufficient or a model fails the stability
        or invertibility checks.
    RuntimeError
        The numerical procedure fails or a result cannot be represented.

    Sources
    -------
    docs/REFERENCES.md#econ-arima

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {"p": 0, "d": 1, "q": 0, "intercept": True, "select_p": False, "horizon": 2}
    >>> import numpy as np
    >>> np.testing.assert_allclose(econ.arima([1, 3, 4, 7, 9], spec)["forecasts"], [11.0, 13.0], atol=1e-10, rtol=0)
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
        Finite values in chronological order.
    spec : CorrelogramSpec
        Maximum positive lag, fitted degrees of freedom, bandwidth, kernel (bartlett or
        parzen) and demeaning flag. Supply periods to pair observations by calendar lag
        and other for bivariate diagnostics.

    Returns
    -------
    CorrelogramFit
        Dictionary with ACF and partial ACF from lag zero, pair counts, Ljung-Box statistics
        and long-run covariance. Cross-correlations pair y at t with other at t minus lag
        for signed lags from negative to positive. Calendar gaps suppress the portmanteau
        test. Check unavailable for details.

    Raises
    ------
    TypeError
        An argument has an incompatible container or element type.
    ValueError
        Inputs are misaligned or a lag, bandwidth or reference degrees of freedom is invalid.
    RuntimeError
        The numerical procedure fails or a result cannot be represented.

    Sources
    -------
    docs/REFERENCES.md#econ-correlogram

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {"max_lag": 2, "fit_df": 0, "bandwidth": 1, "kernel": "bartlett", "demean": True}
    >>> fit = econ.correlogram([1, 2, 1, 2, 1, 2], spec)
    >>> fit["pair_counts"]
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
        Flat measurements in chronological blocks with one cell per series. Use None for
        missing observations. Retain entirely missing dates as blocks of None.
    spec : KalmanSpec
        Initial state moments at the first date, transition and observation matrices, offsets,
        process and measurement covariances, and nonnegative forecast horizon. Flatten each
        matrix in row-major order.

    Returns
    -------
    KalmanFit
        Dictionary with chronological state means and covariance blocks before and after
        observation, full-sample smoothed moments, observed-data log likelihood and future
        observation moments. A missing date advances the state without updating it.

    Raises
    ------
    TypeError
        An argument has an incompatible container or element type.
    ValueError
        Measurements are masked instead of using explicit None entries, present data are
        nonfinite, dimensions disagree, an innovation covariance is singular or the model
        covariances are invalid.
    RuntimeError
        Numerical conditioning or smoothing fails.

    Sources
    -------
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
    >>> fit["observed"]
    1
    >>> import numpy as np
    >>> np.testing.assert_allclose(fit["forecast_covariance"][0], 4.25, atol=1e-10, rtol=0)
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
        columns, and final demand in matching units. Optional shocks use sector order or
        labels. Cost and tax changes are decimal wedges per output unit. Omitted shocks are
        zero.

    Returns
    -------
    IoFit
        Dictionary with baseline output in sector order, quantity and price changes, inverses
        and network measures. Household, income, employment and extraction results depend on
        the supplied scenarios and data.

    Raises
    ------
    TypeError
        An argument has an incompatible container or element type.
    ValueError
        The table does not balance, sectors or scenarios disagree, or the system is singular or
        unproductive.
    RuntimeError
        A solve fails or a multiplier cannot be represented.

    Sources
    -------
    docs/REFERENCES.md#econ-io

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {
    ...     "sectors": ["A", "B"],
    ...     "transactions": [[20, 5], [20, 0]],
    ...     "final_demand": [75, 30],
    ...     "demand_shock": [7.8, 0],
    ... }
    >>> import numpy as np
    >>> np.testing.assert_allclose(econ.leontief(spec)["output_change"], [10.0, 2.0], atol=1e-10, rtol=0)
    """
    ...

def balance(
    spec: BalanceSpec,
) -> BalanceFit:
    """Balance an input-output table against target margins.

    Parameters
    ----------
    spec : BalanceSpec
        Supply sector labels, a transaction matrix and target row and column totals or
        account data. Use ras for nonnegative transactions and gras for signed entries.
        An optional tolerance and iteration limit control convergence.

    Returns
    -------
    BalanceFit
        Dictionary with adjusted transactions in input order, row and column factors,
        remaining margin differences and the number of iterations.

    Raises
    ------
    TypeError
        An argument has an incompatible container or element type.
    ValueError
        Margins are incompatible, dimensions disagree, support is insufficient or the
        method does not allow the supplied signs.
    RuntimeError
        The numerical procedure fails or a result cannot be represented.

    Sources
    -------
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
        Base and current input-output specifications with aligned sectors, an optional
        demand breakdown and factor choice. Choose additive for level changes or
        multiplicative for ratios.

    Returns
    -------
    DecompositionFit
        Dictionary of base and current output, sector changes and contributions by factor.
        Inspect residuals to check the reconciliation in sector order.

    Raises
    ------
    TypeError
        An argument has an incompatible container or element type.
    ValueError
        Tables are inconsistent, sectors disagree or the selected decomposition is undefined.
    RuntimeError
        The numerical procedure fails or a result cannot be represented.

    Sources
    -------
    docs/REFERENCES.md#econ-decompose

    Examples
    --------
    >>> from finstack_quant import econ
    >>> base = {"sectors": ["A"], "transactions": [[10]], "final_demand": [90]}
    >>> current = {"sectors": ["A"], "transactions": [[12]], "final_demand": [108]}
    >>> import numpy as np
    >>> np.testing.assert_allclose(
    ...     econ.decompose({"base": base, "current": current})["change"][0], 20.0, atol=1e-10, rtol=0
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
        Unique variable and shock names, current and lagged coefficient matrices, constant
        vector, shock loadings and a chronological innovation path. Use flat row-major arrays.
        The initial levels default to the steady state. A positive horizon counts impact as the
        first response period.

    Returns
    -------
    EquilibriumFit
        Dictionary with steady-state levels, reduced transition and shock impact matrices,
        unit-shock responses in period, variable and shock order, and simulated levels
        excluding the initial state. All arrays use the original level and shock units.

    Raises
    ------
    TypeError
        An argument has an incompatible container or element type.
    ValueError
        Labels or matrix shapes conflict, the current system is singular or the transition
        radius is at least 1 minus 1e-10.
    RuntimeError
        A solve fails, an equation residual exceeds tolerance or the path overflows.

    Sources
    -------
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
        State and action labels, rewards and feasibility in state then action order,
        transition probabilities in state, action, next-state order, discount in [0, 1),
        method, positive tolerance and iteration limit. Flatten arrays by row and set
        infeasible probability rows to zero. Choose value_iteration or policy_iteration.

    Returns
    -------
    BellmanFit
        Dictionary of values and zero-based optimal action indices by state, the policy
        transition matrix, iteration count and Bellman residual.

    Raises
    ------
    TypeError
        An argument has an incompatible container or element type.
    ValueError
        Dimensions disagree, probabilities or control parameters are invalid or a state
        lacks a feasible action.
    RuntimeError
        The numerical procedure fails or a result cannot be represented.

    Sources
    -------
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
        Finite levels in chronological order. Codes 4 through 7 require positive levels.
    code : int
        Choose 1 for levels, 2 or 3 for first or second differences, 4 for logs, 5 or 6 for
        first or second log differences and 7 for changes in fractional growth.

    Returns
    -------
    list[float]
        Transformed values in date order. One or two initial observations are consumed by
        differencing. Level and log transforms retain every date.

    Raises
    ------
    TypeError
        An argument has an incompatible container or element type.
    ValueError
        The code is unknown, the series is too short, an input is outside the domain of the
        transform or a transformed value is nonfinite.
    OverflowError
        The code does not fit in an unsigned byte.

    Sources
    -------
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
        Choose 1 for levels, 2 or 3 for first or second differences, 4 for logs, 5 or 6 for
        first or second log differences and 7 for changes in fractional growth.
    anchors : SeriesInput
        Original levels immediately preceding the path, oldest first. Supply [] for codes 1 and
        4, one level for 2 and 5, and two levels for 3, 6 and 7.

    Returns
    -------
    list[float]
        One reconstructed level for each transformed observation, excluding the initial
        anchors.

    Raises
    ------
    TypeError
        An argument has an incompatible container or element type.
    ValueError
        The code is unknown or the supplied path or anchors do not satisfy its domain and
        length requirements, or a reconstructed value is nonfinite.
    OverflowError
        The code does not fit in an unsigned byte.

    Sources
    -------
    docs/REFERENCES.md#econ-transforms

    Examples
    --------
    >>> from finstack_quant import econ
    >>> econ.inverse_transform([3, 5], 2, [5])
    [8.0, 13.0]
    """
    ...

def var_fevd_table(fit: VarFit) -> ArrowTable:
    """Tabulate a VAR variance decomposition: one row per horizon and response.

    Parameters
    ----------
    fit : VarFit
        Result of :func:`var`.

    Returns
    -------
    ArrowTable
        Columns ``horizon`` (forecast steps ahead, from one), ``response`` (series
        whose forecast error is decomposed) and one column per shock, in
        ``spec["names"]`` order, holding that orthogonalized shock's share of
        the error variance (decimal; each row sums to one). Rows run by
        horizon, then response in series order.

    Raises
    ------
    TypeError
        If ``fit`` is not a dictionary or contains an unserializable value.
    ValueError
        If ``fit`` does not match the ``VarFit`` schema, the shares are not whole
        horizons of the series, or a series is named ``horizon`` or ``response``.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> fit = json.loads(econ.schema.get("var_fit.schema.json"))["examples"][0]
    >>> table = econ.var_fevd_table(fit).to_pandas()
    >>> list(table.columns) == ["horizon", "response", *fit["spec"]["names"]]
    True
    >>> len(table) == fit["spec"]["horizon"] * len(fit["spec"]["names"])
    True
    """
    ...

def pca_table(fit: PcaFit) -> ArrowTable:
    """Tabulate principal component loadings: one row per original series.

    Parameters
    ----------
    fit : PcaFit
        Result of :func:`pca`.

    Returns
    -------
    ArrowTable
        Columns ``name`` (series label, input order) and ``pc1`` through ``pcK``,
        one per retained component in decreasing variance order, holding the
        orthonormal direction weight of that series.

    Raises
    ------
    TypeError
        If ``fit`` is not a dictionary or contains an unserializable value.
    ValueError
        If ``fit`` does not match the ``PcaFit`` schema or a loading row does not
        hold one value per retained component.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> fit = json.loads(econ.schema.get("pca_fit.schema.json"))["examples"][0]
    >>> table = econ.pca_table(fit).to_pandas()
    >>> list(table.columns) == ["name", *(f"pc{c + 1}" for c in range(fit["components"]))]
    True
    >>> table["name"].tolist() == fit["names"]
    True
    """
    ...

def equilibrium_table(fit: EquilibriumFit) -> ArrowTable:
    """Tabulate a simulated equilibrium path: one row per period.

    Parameters
    ----------
    fit : EquilibriumFit
        Result of :func:`equilibrium`.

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
        Result of :func:`balance`.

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
