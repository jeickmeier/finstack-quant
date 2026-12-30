"""Typed econometric estimates, table projections and charts from results.rs.

>>> from finstack_quant import econ
>>> fit = econ.linear(
...     [[-2], [-1], [0], [1], [2]],
...     [0, 0, 2, 3, 5],
...     {"names": ["x"], "intercept": True, "covariance": "hc0", "level": 0.95},
... )
>>> fit.names
['intercept', 'x']
>>> econ.LinearFit.from_json(fit.to_json()).names == fit.names
True
"""

from __future__ import annotations

from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable
from finstack_quant._wire import econ as _wire
from finstack_quant.reporting.accessors import (
    LinearFitPlots,
    LogitFitPlots,
    RobustFitPlots,
    QuantileFitPlots,
    EvaluateSignalsFitPlots,
    SignalHorizonPlots,
    ForecastEvaluationPlots,
    FeFitPlots,
    IvFitPlots,
    RollingFitPlots,
    CorrelogramFitPlots,
    DidFitPlots,
    GarchFitPlots,
    RegimeFitPlots,
    PcaFitPlots,
    KalmanFitPlots,
    ArimaFitPlots,
    VarFitPlots,
    ForecastSummaryPlots,
    ForecastExplanationPlots,
    DecompositionFitPlots,
    SignalStudyPlots,
    SpreadStudyPlots,
    RiskReplayPlots,
)

class LinearFit(_FactoryOnly):
    """Coefficients and two-sided Student-t inference, ordered by ``names``.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> record = json.loads(econ.schema.get("linear_fit.schema.json"))["examples"][0]
    >>> result = econ.LinearFit.from_json(json.dumps(record))
    >>> result.names == record["names"]
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this LinearFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON of the full result, including fields outside the table.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> LinearFit:
        """Restore the native LinearFit from JSON.

        Parameters
        ----------
        json : str
            JSON text from this type’s ``to_json``, preserving field names, nesting
            and array order. Pass the result object itself as text, without a
            surrounding schema or examples array.

        Returns
        -------
        LinearFit
            A new immutable result decoded from the supplied fields. Restoration
            checks the serialized structure without repeating the estimation.

        Raises
        ------
        TypeError
            The argument is not a string.
        ValueError
            If the JSON is malformed or does not meet the LinearFit contract.

        Examples
        --------
        >>> from finstack_quant.econ import LinearFit
        >>> try:
        ...     LinearFit.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def cluster_count(self) -> int | None:
        """Number of distinct groups along the first clustering dimension.

        Returns
        -------
        int | None
            Group count for one-way or two-way inference, otherwise None.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def coefficients(self) -> list[float]:
        """Original-unit coefficients, with an estimated intercept first.

        Returns
        -------
        list[float]
            One slope per predictor in outcome units per unit of that predictor. The
            constant, when present, uses outcome units.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def cooks_distance(self) -> list[float | None] | None:
        """Inspect the influence of each observation on the linear fit.

        Returns
        -------
        list[float | None] | None
            None if influence diagnostics were unavailable for the fit. Within a returned list, None
            marks an exact fit, zero scale, leverage close to one or an unrepresentable distance for
            that row.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def covariance(self) -> list[list[float]]:
        """Symmetric sampling covariance in the order of ``names`` on both axes.

        Returns
        -------
        list[list[float]]
            Square matrix in products of coefficient units. Its diagonal contains the
            variances used for standard errors.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def cutoff(self) -> float:
        """Numerical singular-value threshold on the scaled non-absorbed design.

        Returns
        -------
        float
            Tolerance for detecting unresolved directions in the scaled design,
            independent of the reported confidence level.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def design(self) -> _wire.LinearDesign:
        """Model design governing which out-of-sample operations are defined.

        Returns
        -------
        _wire.LinearDesign
            Only "with_intercept" and "through_origin" support econ.predict. "absorbed"
            and "instrumented" require additional design information.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def intersection_count(self) -> int | None:
        """Number of occupied joint cells, for two-way clustering.

        Returns
        -------
        int | None
            Count of distinct pairs of cluster codes, or None for other covariance
            methods.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def level(self) -> float:
        """Coverage probability for the reported intervals.

        Returns
        -------
        float
            A fraction between zero and one, such as 0.95 for 95% pointwise intervals.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def leverage(self) -> list[float] | None:
        """Full diagonal of the whitened projection, available for ordinary linear fits.

        Returns
        -------
        list[float] | None
            One value per retained row, or None when the design does not provide
            ordinary regression leverage.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def lower(self) -> list[float | None]:
        """Lower pointwise bounds in coefficient units, absent for unsupported inference.

        Returns
        -------
        list[float | None]
            One endpoint per name, with None for zero or numerically unresolved
            variance.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def method(self) -> _wire.Covariance:
        """Covariance estimator and small-sample correction used.

        Returns
        -------
        _wire.Covariance
            Covariance rule, including the bandwidth and kernel for HAC inference.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def n_obs(self) -> int:
        """Number of retained observations.

        Returns
        -------
        int
            Length of both rows and residuals after any sample restrictions.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def names(self) -> list[str]:
        """Labels for coefficients, both covariance axes and all coefficient summaries.

        Returns
        -------
        list[str]
            Term order used by the coefficient table. Absorbed effects have no separate
            coefficient entries.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def negligible_residuals(self) -> bool:
        """Whether all residuals are indistinguishable from zero at the fitted response scale.

        Returns
        -------
        bool
            True when the residual scale makes residual-based diagnostics unreliable
            even if some residuals are nonzero.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def other_cluster_count(self) -> int | None:
        """Number of distinct groups along the second dimension, for two-way clustering.

        Returns
        -------
        int | None
            Group count for the second code vector, or None without two-way clustering.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def p_values(self) -> list[float | None]:
        """Two-sided Student-t probabilities, absent for undefined tests.

        Returns
        -------
        list[float | None]
            One probability per term, with None where the corresponding statistic is
            unavailable.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def rank(self) -> int:
        """Full design rank including the constant and any absorbed effects.

        Returns
        -------
        int
            Dimension used to compute residual degrees of freedom. Absorption can make
            this larger than the number of reported terms.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def reference_df(self) -> int:
        """Reference t degrees of freedom. For clustering, the smaller marginal count minus one.

        Returns
        -------
        int
            Degrees of freedom for coefficient tests and intervals. These can differ
            from residual_df under clustering.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def residual_df(self) -> int:
        """Retained sample size less full design rank.

        Returns
        -------
        int
            Number of observations left after accounting for estimated and absorbed
            directions.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def residuals(self) -> list[float]:
        """Unwhitened residuals in the retained response order.

        Returns
        -------
        list[float]
            One value in outcome units per retained row, before any analytic weighting.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def rows(self) -> list[int]:
        """Original zero-based row indices corresponding to the residuals.

        Returns
        -------
        list[int]
            Use these indices to align residuals with the original data after singleton
            removal.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def rss(self) -> float:
        """Raw sum of squared residuals in outcome units squared, before weighting.

        Returns
        -------
        float
            Unweighted sum across retained rows, including when analytic weights were
            used for estimation.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def statistics(self) -> list[float | None]:
        """Signed t statistics for the null of a zero coefficient, when defined.

        Returns
        -------
        list[float | None]
            One value per name, with None for zero or numerically unresolved variance.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def std_errors(self) -> list[float]:
        """Nonnegative square roots of covariance diagonal entries.

        Returns
        -------
        list[float]
            One value in the units of each coefficient. A zero standard error can
            coexist with an unavailable test.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def upper(self) -> list[float | None]:
        """Upper pointwise bounds in coefficient units, absent with the lower bound.

        Returns
        -------
        list[float | None]
            One endpoint per name, at the same coverage and with the same missing
            entries as lower.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def warnings(self) -> list[str]:
        """Inference limitations, such as few clusters or undefined coefficient tests.

        Returns
        -------
        list[str]
            Messages identifying affected terms or sample limitations. An empty list
            indicates no warnings were issued.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def weighted(self) -> bool:
        """Whether analytic weights were supplied.

        Returns
        -------
        bool
            True even when the caller explicitly supplied unit weights for every
            observation.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> LinearFitPlots:
        """Compare slope and intercept estimates with pointwise intervals.

        Returns
        -------
        LinearFitPlots
            Callable chart helper bound to this result. Use residuals or influence on
            the same helper for diagnostic views.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export coefficient estimates and inference by term.

        Returns
        -------
        ArrowTable
            One row per term with estimate, standard error, signed t statistic, two-
            sided probability and pointwise limits. Undefined tests and limits are
            missing.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export coefficient estimates and inference by term.

        Returns
        -------
        pd.DataFrame
            One row per term with estimate, standard error, signed t statistic, two-
            sided probability and pointwise limits. Undefined tests and limits are
            missing.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export coefficient estimates and inference by term.

        Returns
        -------
        pl.DataFrame
            One row per term with estimate, standard error, signed t statistic, two-
            sided probability and pointwise limits. Undefined tests and limits are
            missing.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export coefficient estimates and inference by term.

        Returns
        -------
        pyarrow.Table
            One row per term with estimate, standard error, signed t statistic, two-
            sided probability and pointwise limits. Undefined tests and limits are
            missing.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pyarrow package is unavailable.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class LogitFit(_FactoryOnly):
    """Binary logistic regression coefficients and fitted event probabilities.

    Obtain this immutable result from econ.logit. The coefficient scale is
    log odds. To estimate event probabilities on new rows, pass the result
    to econ.predict_logit with the original slope labels and predictor units.

    Sources
    -------
    Friedman, Hastie and Tibshirani (2010), Regularization Paths for Generalized
    Linear Models via Coordinate Descent. https://doi.org/10.18637/jss.v033.i01
    The fitted ridge objective here uses a summed loss and Fisher scoring.

    Examples
    --------
    >>> from finstack_quant import econ
    >>> result = econ.logit([], [0, 1, 1, 1], {"names": [], "intercept": True})
    >>> result.names
    ['intercept']
    >>> restored = econ.LogitFit.from_json(result.to_json())
    >>> restored.n_obs
    4
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this LogitFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON of the full result, including fields outside the table.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> LogitFit:
        """Restore the native LogitFit from JSON.

        Parameters
        ----------
        json : str
            JSON text from this type’s ``to_json``, preserving field names, nesting
            and array order. Pass the result object itself as text, without a
            surrounding schema or examples array.

        Returns
        -------
        LogitFit
            A new immutable result decoded from the supplied fields. Restoration
            checks the serialized structure without repeating the estimation.

        Raises
        ------
        TypeError
            The argument is not a string.
        ValueError
            If the JSON is malformed or does not meet the LogitFit contract.

        Examples
        --------
        >>> from finstack_quant.econ import LogitFit
        >>> try:
        ...     LogitFit.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def coefficients(self) -> list[float]:
        """Read the fitted log-odds coefficients in names order.

        Returns
        -------
        list[float]
            Each slope gives the change in log odds for a one-unit predictor increase
            holding other predictors fixed. The optional leading constant is the log
            odds at zero predictors.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def intercept(self) -> bool:
        """Check whether the fitted model includes a constant.

        Returns
        -------
        bool
            True when the first term is the unpenalized intercept. Omit this term from
            new predictor rows.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def iterations(self) -> int:
        """Count the updates used to fit the logistic model.

        Returns
        -------
        int
            Number of damped Fisher scoring steps taken during estimation.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def log_likelihood(self) -> float:
        """Inspect the log likelihood at the reported coefficients.

        Returns
        -------
        float
            Sum of Bernoulli log probabilities over the training observations, excluding
            any ridge penalty.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def n_obs(self) -> int:
        """Count the binary outcomes used in estimation.

        Returns
        -------
        int
            Training sample size, equal to the length of probabilities.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def names(self) -> list[str]:
        """Identify the terms in the coefficient vector.

        Returns
        -------
        list[str]
            Original predictor names in input column order, preceded by "intercept" when
            estimated.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def probabilities(self) -> list[float]:
        """Inspect fitted probabilities of outcome one.

        Returns
        -------
        list[float]
            One number in [0, 1] per training observation, in the supplied row order.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def ridge(self) -> float:
        """Read the strength of slope regularization.

        Returns
        -------
        float
            Nonnegative multiplier of half the squared slope norm added to the summed
            negative log likelihood. Zero disables the penalty.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def std_errors(self) -> list[float] | None:
        """Inspect coefficient uncertainty from inverse Fisher information.

        Returns
        -------
        list[float] | None
            One model-based standard error per term in coefficient units, or None for a
            fit with penalized slopes. Intercept-only fits retain standard errors even
            with positive ridge.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> LogitFitPlots:
        """Compare logistic regression coefficients on the log-odds scale.

        Returns
        -------
        LogitFitPlots
            Call fit.plot() to draw all terms against a zero reference. Pass
            ax to use an existing Matplotlib panel. The estimates remain on
            the log-odds scale when changing the axis label.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export logistic regression coefficients on the log-odds scale.

        Returns
        -------
        ArrowTable
            One row per term in names order. The estimate and std_error columns use
            coefficient units. Standard errors are missing when ridge penalizes slopes.

        Raises
        ------
        ValueError
            Term labels, estimates or available standard errors have incompatible
            lengths.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export logistic regression coefficients on the log-odds scale.

        Returns
        -------
        pd.DataFrame
            One row per term in names order. The estimate and std_error columns use
            coefficient units. Standard errors are missing when ridge penalizes slopes.

        Raises
        ------
        ValueError
            Term labels, estimates or available standard errors have incompatible
            lengths.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export logistic regression coefficients on the log-odds scale.

        Returns
        -------
        pl.DataFrame
            One row per term in names order. The estimate and std_error columns use
            coefficient units. Standard errors are missing when ridge penalizes slopes.

        Raises
        ------
        ValueError
            Term labels, estimates or available standard errors have incompatible
            lengths.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export logistic regression coefficients on the log-odds scale.

        Returns
        -------
        pyarrow.Table
            One row per term in names order. The estimate and std_error columns use
            coefficient units. Standard errors are missing when ridge penalizes slopes.

        Raises
        ------
        ValueError
            Term labels, estimates or available standard errors have incompatible
            lengths.
        ImportError
            The optional pyarrow package is unavailable.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class RobustFit(_FactoryOnly):
    """Huber regression estimates, residual scale and final observation weights.

    Obtain this immutable result from econ.robust. Compare weights with
    residuals to identify observations downweighted by the fit. Use
    econ.predict_robust for new rows on the original predictor scale.

    Sources
    -------
    Huber (1964), Robust Estimation of a Location Parameter.
    https://doi.org/10.1214/aoms/1177703732

    Examples
    --------
    >>> from finstack_quant import econ
    >>> result = econ.robust([], [1, 2, 3, 4, 5], {"names": [], "intercept": True})
    >>> result.names
    ['intercept']
    >>> restored = econ.RobustFit.from_json(result.to_json())
    >>> restored.uncertainty is None
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this RobustFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON of the full result, including fields outside the table.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> RobustFit:
        """Restore the native RobustFit from JSON.

        Parameters
        ----------
        json : str
            JSON text from this type’s ``to_json``, preserving field names, nesting
            and array order. Pass the result object itself as text, without a
            surrounding schema or examples array.

        Returns
        -------
        RobustFit
            A new immutable result decoded from the supplied fields. Restoration
            checks the serialized structure without repeating the estimation.

        Raises
        ------
        TypeError
            The argument is not a string.
        ValueError
            If the JSON is malformed or does not meet the RobustFit contract.

        Examples
        --------
        >>> from finstack_quant.econ import RobustFit
        >>> try:
        ...     RobustFit.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def coefficients(self) -> list[float]:
        """Read the Huber regression coefficients in names order.

        Returns
        -------
        list[float]
            Slopes in response units per original predictor unit. An optional constant
            in response units precedes the slopes.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def fitted(self) -> list[float]:
        """Inspect fitted responses on the training sample.

        Returns
        -------
        list[float]
            One estimate in original response units per observation, aligned with
            residuals and weights.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def intercept(self) -> bool:
        """Check whether the regression includes a constant.

        Returns
        -------
        bool
            True when the first coefficient is an intercept. Prediction rows supply only
            the slopes’ predictors.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def iterations(self) -> int:
        """Count the reweighting steps used by the fit.

        Returns
        -------
        int
            Number of weighted least-squares updates after the initial ordinary
            least-squares solve.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def n_obs(self) -> int:
        """Count the observations used in estimation.

        Returns
        -------
        int
            Length of the fitted, residuals and weights vectors, including downweighted
            rows.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def names(self) -> list[str]:
        """Identify the terms in the coefficient vector.

        Returns
        -------
        list[str]
            Original slope labels in predictor order with "intercept" prepended when a
            constant was estimated.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def residuals(self) -> list[float]:
        """Inspect signed training errors on the original scale.

        Returns
        -------
        list[float]
            Observed minus fitted response in input row order. Positive entries indicate
            underprediction.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def scale(self) -> float:
        """Read the residual scale used for Huber weighting.

        Returns
        -------
        float
            Median absolute residual about zero divided by the standard normal 75th
            percentile, in response units.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def uncertainty(self) -> _wire.BootstrapFit | None:
        """Inspect the requested bootstrap and its pointwise inference.

        Returns
        -------
        _wire.BootstrapFit | None
            None without resampling. Draw statuses remain available even when fewer than
            two draws succeed or more than 5% fail. In that case standard errors and
            percentile limits are unavailable. Supported summaries follow names order.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def weights(self) -> list[float]:
        """Inspect the final influence weights for training observations.

        Returns
        -------
        list[float]
            One dimensionless weight in (0, 1] per residual. Values below one downweight
            observations beyond the Huber threshold at the final scale.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> RobustFitPlots:
        """Compare Huber regression coefficients in their original units.

        Returns
        -------
        RobustFitPlots
            Call fit.plot() to draw the fitted coefficients against a zero
            reference. Pass ax to use an existing Matplotlib panel.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export Huber regression coefficients and bootstrap intervals.

        Returns
        -------
        ArrowTable
            One row per term in names order. The estimate, std_error, lower and upper
            columns use coefficient units. Errors and limits are missing without
            supported bootstrap inference.

        Raises
        ------
        ValueError
            Term labels, estimates or available bootstrap summaries have incompatible
            lengths.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export Huber regression coefficients and bootstrap intervals.

        Returns
        -------
        pd.DataFrame
            One row per term in names order. The estimate, std_error, lower and upper
            columns use coefficient units. Errors and limits are missing without
            supported bootstrap inference.

        Raises
        ------
        ValueError
            Term labels, estimates or available bootstrap summaries have incompatible
            lengths.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export Huber regression coefficients and bootstrap intervals.

        Returns
        -------
        pl.DataFrame
            One row per term in names order. The estimate, std_error, lower and upper
            columns use coefficient units. Errors and limits are missing without
            supported bootstrap inference.

        Raises
        ------
        ValueError
            Term labels, estimates or available bootstrap summaries have incompatible
            lengths.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export Huber regression coefficients and bootstrap intervals.

        Returns
        -------
        pyarrow.Table
            One row per term in names order. The estimate, std_error, lower and upper
            columns use coefficient units. Errors and limits are missing without
            supported bootstrap inference.

        Raises
        ------
        ValueError
            Term labels, estimates or available bootstrap summaries have incompatible
            lengths.
        ImportError
            The optional pyarrow package is unavailable.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class QuantileFit(_FactoryOnly):
    """Conditional quantile estimates and solver diagnostics by probability.

    Obtain this immutable result from econ.quantile. Each probability has
    its own regression. Check crossings before using fitted values as ordered
    endpoints. For new observations, econ.predict_quantile reports crossings
    on the prediction sample.

    Sources
    -------
    Koenker and Bassett (1978), Regression Quantiles.
    https://doi.org/10.2307/1913643

    Examples
    --------
    >>> from finstack_quant import econ
    >>> spec = {"names": [], "intercept": True, "quantiles": [0.25, 0.5, 0.75]}
    >>> result = econ.quantile([], [0, 1, 3, 5, 100], spec)
    >>> result.quantiles
    [0.25, 0.5, 0.75]
    >>> restored = econ.QuantileFit.from_json(result.to_json())
    >>> restored.names
    ['intercept']
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this QuantileFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON of the full result, including fields outside the table.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> QuantileFit:
        """Restore the native QuantileFit from JSON.

        Parameters
        ----------
        json : str
            JSON text from this type’s ``to_json``, preserving field names, nesting
            and array order. Pass the result object itself as text, without a
            surrounding schema or examples array.

        Returns
        -------
        QuantileFit
            A new immutable result decoded from the supplied fields. Restoration
            checks the serialized structure without repeating the estimation.

        Raises
        ------
        TypeError
            The argument is not a string.
        ValueError
            If the JSON is malformed or does not meet the QuantileFit contract.

        Examples
        --------
        >>> from finstack_quant.econ import QuantileFit
        >>> try:
        ...     QuantileFit.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def coefficients(self) -> list[list[float]]:
        """Read one coefficient vector per fitted quantile.

        Returns
        -------
        list[list[float]]
            Rows follow quantiles and columns follow names. Slopes use response units
            per original predictor unit and the optional constant uses response units.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def crossings(self) -> int:
        """Count inversions of adjacent fitted quantiles in the training data.

        Returns
        -------
        int
            Total over observations and adjacent probability pairs, excluding numerical
            ties. A single row can contribute several inversions.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def duality_gaps(self) -> list[float]:
        """Compare each fitted loss with its dual bound.

        Returns
        -------
        list[float]
            Absolute gap in response units for each probability in quantiles order.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def feasibility(self) -> list[float]:
        """Inspect the largest normalized constraint violation at each quantile.

        Returns
        -------
        list[float]
            One dimensionless value per probability, accounting for the decomposition of
            residuals into positive and negative parts.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def fitted(self) -> list[list[float]]:
        """Inspect the conditional quantiles at the training predictors.

        Returns
        -------
        list[list[float]]
            Rows follow quantiles and columns follow the n_obs input observations.
            Values use original response units and retain any crossings.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def intercept(self) -> bool:
        """Check whether every quantile regression includes a constant.

        Returns
        -------
        bool
            True when the first column of coefficients holds the quantile-specific
            intercepts.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def iterations(self) -> list[int]:
        """Count interior-point steps for each fitted probability.

        Returns
        -------
        list[int]
            Iteration counts in quantiles order. Exact intercept-only fits use zero
            iterations.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def n_obs(self) -> int:
        """Count the observations shared across all fitted quantiles.

        Returns
        -------
        int
            Number of columns in each of the fitted and residuals matrices.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def names(self) -> list[str]:
        """Identify the shared coefficient columns across quantiles.

        Returns
        -------
        list[str]
            Original slope labels in input order with "intercept" first when fitted.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def objectives(self) -> list[float]:
        """Inspect the asymmetric absolute loss at each fitted quantile.

        Returns
        -------
        list[float]
            Sum across training rows in response units for each probability. Positive
            residuals receive weight equal to the probability and negative residual
            magnitudes receive its complement.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def quantiles(self) -> list[float]:
        """Identify the probabilities indexing the fit.

        Returns
        -------
        list[float]
            Strictly increasing fractions in (0, 1) shared by coefficients, fitted
            responses, residuals and solver diagnostics.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def residuals(self) -> list[list[float]]:
        """Inspect signed errors for every fitted quantile.

        Returns
        -------
        list[list[float]]
            Observed minus fitted response in original units. Rows index probabilities
            and columns index training observations in their original order.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def uncertainty(self) -> _wire.BootstrapFit | None:
        """Inspect joint resampling outcomes and pointwise coefficient intervals.

        Returns
        -------
        _wire.BootstrapFit | None
            None without resampling. Summary vectors list every term at each probability
            before the next probability. Draw statuses remain available when fewer than
            two draws succeed or more than 5% fail and inference is suppressed.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> QuantileFitPlots:
        """Compare coefficient estimates across the fitted quantiles.

        Returns
        -------
        QuantileFitPlots
            Call fit.plot() to draw all terms grouped by probability. Pass a
            label from names as term to isolate one coefficient, or supply ax
            to draw on an existing Matplotlib panel.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export quantile regression coefficients and bootstrap intervals.

        Returns
        -------
        ArrowTable
            One row per quantile and term in increasing probability then names order.
            The estimate, std_error, lower and upper columns use coefficient units.
            Errors and limits are missing without supported bootstrap inference.

        Raises
        ------
        ValueError
            Coefficient or bootstrap dimensions disagree with the quantile and term
            counts, or the table size overflows.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export quantile regression coefficients and bootstrap intervals.

        Returns
        -------
        pd.DataFrame
            One row per quantile and term in increasing probability then names order.
            The estimate, std_error, lower and upper columns use coefficient units.
            Errors and limits are missing without supported bootstrap inference.

        Raises
        ------
        ValueError
            Coefficient or bootstrap dimensions disagree with the quantile and term
            counts, or the table size overflows.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export quantile regression coefficients and bootstrap intervals.

        Returns
        -------
        pl.DataFrame
            One row per quantile and term in increasing probability then names order.
            The estimate, std_error, lower and upper columns use coefficient units.
            Errors and limits are missing without supported bootstrap inference.

        Raises
        ------
        ValueError
            Coefficient or bootstrap dimensions disagree with the quantile and term
            counts, or the table size overflows.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export quantile regression coefficients and bootstrap intervals.

        Returns
        -------
        pyarrow.Table
            One row per quantile and term in increasing probability then names order.
            The estimate, std_error, lower and upper columns use coefficient units.
            Errors and limits are missing without supported bootstrap inference.

        Raises
        ------
        ValueError
            Coefficient or bootstrap dimensions disagree with the quantile and term
            counts, or the table size overflows.
        ImportError
            The optional pyarrow package is unavailable.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class IvFit(_FactoryOnly):
    """Instrumental-variable estimates, covariance and first-stage diagnostics.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> record = json.loads(econ.schema.get("iv_fit.schema.json"))["examples"][0]
    >>> result = econ.IvFit.from_json(json.dumps(record))
    >>> result.fit.names == record["fit"]["names"]
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this IvFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON of the full result, including fields outside the table.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> IvFit:
        """Restore the native IvFit from JSON.

        Parameters
        ----------
        json : str
            JSON text from this type’s ``to_json``, preserving field names, nesting
            and array order. Pass the result object itself as text, without a
            surrounding schema or examples array.

        Returns
        -------
        IvFit
            A new immutable result decoded from the supplied fields. Restoration
            checks the serialized structure without repeating the estimation.

        Raises
        ------
        TypeError
            The argument is not a string.
        ValueError
            If the JSON is malformed or does not meet the IvFit contract.

        Examples
        --------
        >>> from finstack_quant.econ import IvFit
        >>> try:
        ...     IvFit.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def first_stage(self) -> _wire.InstrumentTest:
        """Joint test that the excluded instrument coefficients in the first stage are zero.

        Returns
        -------
        _wire.InstrumentTest
            Instrument relevance test with its reference distribution, degrees of
            freedom and probability when available.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def fit(self) -> LinearFit:
        """Structural estimates in intercept, controls and treatment order, with structural errors.

        Returns
        -------
        LinearFit
            Structural regression result with an instrumented design. Use its residuals
            to inspect structural errors.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def panel(self) -> _wire.PanelSummary | None:
        """Absorption and original-row provenance for panel fits only.

        Returns
        -------
        _wire.PanelSummary | None
            Retained and excluded row indices and absorption diagnostics, or None for a
            cross-sectional regression.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def partial_r_squared(self) -> float:
        """Fraction of treatment variation after controls explained by the excluded instruments.

        Returns
        -------
        float
            Unitless partial fit measure for the first stage, conditional on the
            included controls.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> IvFitPlots:
        """Inspect the instrumented regression and its intervals.

        Returns
        -------
        IvFitPlots
            Callable chart helper bound to this result. The chart uses second-stage
            estimates from fit.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export coefficient estimates and inference by term.

        Returns
        -------
        ArrowTable
            One row per structural coefficient, with standard errors and pointwise
            inference. See first_stage separately for instrument relevance.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export coefficient estimates and inference by term.

        Returns
        -------
        pd.DataFrame
            One row per structural coefficient, with standard errors and pointwise
            inference. See first_stage separately for instrument relevance.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export coefficient estimates and inference by term.

        Returns
        -------
        pl.DataFrame
            One row per structural coefficient, with standard errors and pointwise
            inference. See first_stage separately for instrument relevance.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export coefficient estimates and inference by term.

        Returns
        -------
        pyarrow.Table
            One row per structural coefficient, with standard errors and pointwise
            inference. See first_stage separately for instrument relevance.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pyarrow package is unavailable.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class FeFit(_FactoryOnly):
    """Fixed-effects estimates, covariance and panel support diagnostics.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> record = json.loads(econ.schema.get("fe_fit.schema.json"))["examples"][0]
    >>> result = econ.FeFit.from_json(json.dumps(record))
    >>> result.fit.names == record["fit"]["names"]
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this FeFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON of the full result, including fields outside the table.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> FeFit:
        """Restore the native FeFit from JSON.

        Parameters
        ----------
        json : str
            JSON text from this type’s ``to_json``, preserving field names, nesting
            and array order. Pass the result object itself as text, without a
            surrounding schema or examples array.

        Returns
        -------
        FeFit
            A new immutable result decoded from the supplied fields. Restoration
            checks the serialized structure without repeating the estimation.

        Raises
        ------
        TypeError
            The argument is not a string.
        ValueError
            If the JSON is malformed or does not meet the FeFit contract.

        Examples
        --------
        >>> from finstack_quant.econ import FeFit
        >>> try:
        ...     FeFit.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def entities(self) -> list[int]:
        """Entity codes in retained residual order, excluding pruned singletons.

        Returns
        -------
        list[int]
            One integer identifier per entry of fit.rows. Repeated codes identify
            observations on the same entity.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def fit(self) -> LinearFit:
        """Regression on the transformed retained sample. Rank and residual degrees of freedom include the absorbed design.

        Returns
        -------
        LinearFit
            Slope estimates after absorption. The fitted effects have no separate
            entries in fit.names.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def panel(self) -> _wire.PanelSummary:
        """Retained rows, excluded singletons, effect counts and convergence.

        Returns
        -------
        _wire.PanelSummary
            Absorption diagnostics and source indices linking the fitted sample to the
            original panel.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def periods(self) -> list[int]:
        """Fiscal period codes in retained residual order. Calendar gaps are preserved.

        Returns
        -------
        list[int]
            One integer date per entry of fit.rows, aligned with entities.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def residual_tolerances(self) -> list[float]:
        """Absolute roundoff tolerance for each retained residual, in outcome units.

        Returns
        -------
        list[float]
            Numerical thresholds aligned with fit.residuals for assessing whether each
            residual is distinguishable from zero.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> FeFitPlots:
        """Inspect slopes after absorbing fixed effects.

        Returns
        -------
        FeFitPlots
            Callable chart helper bound to this result. Use residuals for a breakdown
            by entity.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export coefficient estimates and inference by term.

        Returns
        -------
        ArrowTable
            One row per retained slope, with standard errors and pointwise inference.
            Absorbed effects have no rows.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export coefficient estimates and inference by term.

        Returns
        -------
        pd.DataFrame
            One row per retained slope, with standard errors and pointwise inference.
            Absorbed effects have no rows.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export coefficient estimates and inference by term.

        Returns
        -------
        pl.DataFrame
            One row per retained slope, with standard errors and pointwise inference.
            Absorbed effects have no rows.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export coefficient estimates and inference by term.

        Returns
        -------
        pyarrow.Table
            One row per retained slope, with standard errors and pointwise inference.
            Absorbed effects have no rows.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pyarrow package is unavailable.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class RollingFit(_FactoryOnly):
    """Time-indexed coefficient estimates and pointwise intervals by regression window.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> record = json.loads(econ.schema.get("rolling_fit.schema.json"))["examples"][0]
    >>> result = econ.RollingFit.from_json(json.dumps(record))
    >>> result.end_periods == record["end_periods"]
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this RollingFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON of the full result, including fields outside the table.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> RollingFit:
        """Restore the native RollingFit from JSON.

        Parameters
        ----------
        json : str
            JSON text from this type’s ``to_json``, preserving field names, nesting
            and array order. Pass the result object itself as text, without a
            surrounding schema or examples array.

        Returns
        -------
        RollingFit
            A new immutable result decoded from the supplied fields. Restoration
            checks the serialized structure without repeating the estimation.

        Raises
        ------
        TypeError
            The argument is not a string.
        ValueError
            If the JSON is malformed or does not meet the RollingFit contract.

        Examples
        --------
        >>> from finstack_quant.econ import RollingFit
        >>> try:
        ...     RollingFit.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def coefficients(self) -> list[list[float]]:
        """Estimated intercept and slopes in original units, by window.

        Returns
        -------
        list[list[float]]
            Rows follow end_periods and columns follow names. Values use each window’s
            original predictor and outcome scales.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def end_periods(self) -> list[int]:
        """Last observed period of each window, inclusive.

        Returns
        -------
        list[int]
            One period ordinal per completed window, aligned with the rows of
            coefficients.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def level(self) -> float:
        """Pointwise two-sided coverage probability.

        Returns
        -------
        float
            Fraction between zero and one used for both endpoints in every window.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def lower(self) -> list[list[float | None]]:
        """Lower pointwise confidence limits, None for unresolved variance.

        Returns
        -------
        list[list[float | None]]
            Window-by-term matrix with None where a coefficient variance is zero or
            unresolved.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def names(self) -> list[str]:
        """Coefficient labels in matrix column order, intercept first when fitted.

        Returns
        -------
        list[str]
            Labels shared by every window, including the constant when the model uses
            one.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def std_errors(self) -> list[list[float]]:
        """HAC standard errors by window and coefficient.

        Returns
        -------
        list[list[float]]
            Matrix matching coefficients in shape and units, with a separate
            uncertainty estimate for each window.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def upper(self) -> list[list[float | None]]:
        """Upper pointwise confidence limits, None for unresolved variance.

        Returns
        -------
        list[list[float | None]]
            Window-by-term matrix with missing entries at the same positions as lower.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> RollingFitPlots:
        """Track a coefficient across rolling estimation windows.

        Returns
        -------
        RollingFitPlots
            Callable chart helper bound to this result. The chart aligns each estimate
            and its HAC band with the window end.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export coefficient estimates by window end period in original units.

        Returns
        -------
        ArrowTable
            One row per completed window. The inclusive end_period ordinal precedes
            coefficient columns in names order.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export coefficient estimates by window end period in original units.

        Returns
        -------
        pd.DataFrame
            One row per completed window. The inclusive end_period ordinal precedes
            coefficient columns in names order.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export coefficient estimates by window end period in original units.

        Returns
        -------
        pl.DataFrame
            One row per completed window. The inclusive end_period ordinal precedes
            coefficient columns in names order.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export coefficient estimates by window end period in original units.

        Returns
        -------
        pyarrow.Table
            One row per completed window. The inclusive end_period ordinal precedes
            coefficient columns in names order.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pyarrow package is unavailable.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class CorrelogramFit(_FactoryOnly):
    """Pair counts, autocorrelations, serial-dependence test and long-run covariance.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> record = json.loads(econ.schema.get("correlogram_fit.schema.json"))["examples"][0]
    >>> result = econ.CorrelogramFit.from_json(json.dumps(record))
    >>> result.pair_counts == record["pair_counts"]
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this CorrelogramFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON of the full result, including fields outside the table.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> CorrelogramFit:
        """Restore the native CorrelogramFit from JSON.

        Parameters
        ----------
        json : str
            JSON text from this type’s ``to_json``, preserving field names, nesting
            and array order. Pass the result object itself as text, without a
            surrounding schema or examples array.

        Returns
        -------
        CorrelogramFit
            A new immutable result decoded from the supplied fields. Restoration
            checks the serialized structure without repeating the estimation.

        Raises
        ------
        TypeError
            The argument is not a string.
        ValueError
            If the JSON is malformed or does not meet the CorrelogramFit contract.

        Examples
        --------
        >>> from finstack_quant.econ import CorrelogramFit
        >>> try:
        ...     CorrelogramFit.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def acf(self) -> list[float]:
        """Primary autocovariances divided by the lag-zero value.

        Returns
        -------
        list[float]
            Unitless sequence beginning at one. Check pair_counts before interpreting a
            zero at a later lag.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def autocovariance(self) -> list[float]:
        """Primary series lag products divided by N, starting at lag zero.

        Returns
        -------
        list[float]
            Lag sequence in squared series units. Missing calendar pairs contribute
            zero to the sum.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def bandwidth(self) -> int:
        """Kernel bandwidth used to estimate long-run covariance.

        Returns
        -------
        int
            Bandwidth in observation periods. Zero uses only contemporaneous products.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def cross_correlation(self) -> list[float] | None:
        """Correlation of ``y[t]`` with ``other[t − h]`` for h from −max_lag to +max_lag, absent when no second series was supplied.

        Returns
        -------
        list[float] | None
            Sequence centered at lag zero. Positive lags pair the primary value with an
            earlier second value. None for one series.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def demean(self) -> bool:
        """Whether sample means were removed before computing lag products.

        Returns
        -------
        bool
            True when each series was centered using its own sample mean.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def df(self) -> int:
        """Nominal chi-squared degrees of freedom, equal to max_lag minus fit_df.

        Returns
        -------
        int
            Reference degrees of freedom for the Ljung–Box test, even if gaps suppress
            the statistic.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def kernel(self) -> _wire.HacKernel:
        """Weight function used for the long-run covariance.

        Returns
        -------
        _wire.HacKernel
            Kernel name for the HAC estimate. It does not change the raw
            autocovariances.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def ljung_box(self) -> float | None:
        """Ljung–Box statistic for zero autocorrelation through the requested lag. Unavailable for a series with calendar gaps.

        Returns
        -------
        float | None
            Joint test statistic, or None when calendar gaps preclude the test.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def long_run_covariance(self) -> list[list[float]]:
        """Symmetric HAC matrix in series order (primary, then optional second). Uses divisor N, no prewhitening and no small-sample correction.

        Returns
        -------
        list[list[float]]
            One-by-one or two-by-two matrix with entries in products of the original
            series units.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def n_obs(self) -> int:
        """Number N of observed dates, the common divisor of all lag moments.

        Returns
        -------
        int
            Count of observed rows, including the first date even when later calendar
            dates are missing.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def p_value(self) -> float | None:
        """Upper-tail chi-squared probability, absent when the test is unavailable.

        Returns
        -------
        float | None
            Probability under the Ljung–Box null, or None when ljung_box is
            unavailable.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def pacf(self) -> list[float]:
        """Yule–Walker partial correlations, starting with one at lag zero.

        Returns
        -------
        list[float]
            One value per nonnegative lag, using the same calendar moments as acf.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def pair_counts(self) -> list[int]:
        """Exact calendar pairs at lags zero through the requested order.

        Returns
        -------
        list[int]
            Counts indexed by calendar lag. Lag zero counts all rows and an unsupported
            lag has count zero.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def unavailable(self) -> str | None:
        """Reason for an unavailable test, absent for consecutive observations.

        Returns
        -------
        str | None
            Explanation for missing Ljung–Box inference, or None when the test is
            available.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> CorrelogramFitPlots:
        """Inspect serial dependence at positive calendar lags.

        Returns
        -------
        CorrelogramFitPlots
            Callable chart helper bound to this result. The chart includes the
            Ljung–Box test when available.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export pair counts, covariance and correlations by calendar lag including zero.

        Returns
        -------
        ArrowTable
            One row per lag from zero upward with pair count, ACF, PACF and
            autocovariance in squared series units.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export pair counts, covariance and correlations by calendar lag including zero.

        Returns
        -------
        pd.DataFrame
            One row per lag from zero upward with pair count, ACF, PACF and
            autocovariance in squared series units.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export pair counts, covariance and correlations by calendar lag including zero.

        Returns
        -------
        pl.DataFrame
            One row per lag from zero upward with pair count, ACF, PACF and
            autocovariance in squared series units.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export pair counts, covariance and correlations by calendar lag including zero.

        Returns
        -------
        pyarrow.Table
            One row per lag from zero upward with pair count, ACF, PACF and
            autocovariance in squared series units.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pyarrow package is unavailable.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class DidFit(_FactoryOnly):
    """Cohort-time and event-time difference-in-differences estimates with support.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> record = json.loads(econ.schema.get("did_fit.schema.json"))["examples"][0]
    >>> result = econ.DidFit.from_json(json.dumps(record))
    >>> result.observations == record["observations"]
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this DidFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON of the full result, including fields outside the table.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> DidFit:
        """Restore the native DidFit from JSON.

        Parameters
        ----------
        json : str
            JSON text from this type’s ``to_json``, preserving field names, nesting
            and array order. Pass the result object itself as text, without a
            surrounding schema or examples array.

        Returns
        -------
        DidFit
            A new immutable result decoded from the supplied fields. Restoration
            checks the serialized structure without repeating the estimation.

        Raises
        ------
        TypeError
            The argument is not a string.
        ValueError
            If the JSON is malformed or does not meet the DidFit contract.

        Examples
        --------
        >>> from finstack_quant.econ import DidFit
        >>> try:
        ...     DidFit.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def cells(self) -> list[_wire.DidCell]:
        """Cohort-date contrasts ordered by adoption date, then observation date.

        Returns
        -------
        list[_wire.DidCell]
            Individual contrasts against the reference period, including the signed
            distance from adoption.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def controls(self) -> int:
        """Number of never-treated entities used for every comparison.

        Returns
        -------
        int
            Count of comparison entities, shared across the reported cohort and event
            contrasts.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def covariance(self) -> list[list[float]]:
        """Raw influence covariance in squared outcome units, indexed by ``names`` on both axes. Retained for diagnostics even when singleton groups preclude inference.

        Returns
        -------
        list[list[float]]
            Square matrix in cell, event and aggregate order. Check the individual
            estimates for inference availability.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def events(self) -> list[_wire.DidEvent]:
        """Supported signed horizons in ascending order. An absent horizon has no support and cannot be estimated. Calendar gaps are preserved.

        Returns
        -------
        list[_wire.DidEvent]
            Event records with supporting cohorts and unit counts. Unsupported horizons
            are omitted.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def level(self) -> float:
        """Two-sided coverage of each pointwise normal interval.

        Returns
        -------
        float
            Probability between zero and one shared by the cell, event and aggregate
            intervals.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def names(self) -> list[str]:
        """Ordered axis names for all cells, followed by events and the simple effect.

        Returns
        -------
        list[str]
            Row and column labels for covariance, ending with the overall effect.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def observations(self) -> int:
        """Number of input rows. All observations are retained.

        Returns
        -------
        int
            Panel row count across both treated and never-treated units.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def simple(self) -> _wire.DidEstimate:
        """Average effect across all treated observations, weighted by cohort size.

        Returns
        -------
        _wire.DidEstimate
            Overall effect in outcome units with uncertainty fields where supported.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def units(self) -> int:
        """Number of distinct entities, including controls.

        Returns
        -------
        int
            Entity count across the full panel, counting each entity once regardless of
            observation count.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> DidFitPlots:
        """Inspect event-time effects around staggered adoption.

        Returns
        -------
        DidFitPlots
            Callable chart helper bound to this result. The chart places supported
            horizons relative to the adoption date.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export event-time contrasts with nullable uncertainty in outcome units.

        Returns
        -------
        ArrowTable
            One row per supported event time with the estimate, standard error and
            limits in outcome units. Unsupported inference is missing.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export event-time contrasts with nullable uncertainty in outcome units.

        Returns
        -------
        pd.DataFrame
            One row per supported event time with the estimate, standard error and
            limits in outcome units. Unsupported inference is missing.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export event-time contrasts with nullable uncertainty in outcome units.

        Returns
        -------
        pl.DataFrame
            One row per supported event time with the estimate, standard error and
            limits in outcome units. Unsupported inference is missing.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export event-time contrasts with nullable uncertainty in outcome units.

        Returns
        -------
        pyarrow.Table
            One row per supported event time with the estimate, standard error and
            limits in outcome units. Unsupported inference is missing.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pyarrow package is unavailable.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class GarchFit(_FactoryOnly):
    """Fitted conditional return distribution, in original observation units.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> record = json.loads(econ.schema.get("garch_fit.schema.json"))["examples"][0]
    >>> result = econ.GarchFit.from_json(json.dumps(record))
    >>> result.n_obs == record["n_obs"]
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this GarchFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON of the full result, including fields outside the table.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> GarchFit:
        """Restore the native GarchFit from JSON.

        Parameters
        ----------
        json : str
            JSON text from this type’s ``to_json``, preserving field names, nesting
            and array order. Pass the result object itself as text, without a
            surrounding schema or examples array.

        Returns
        -------
        GarchFit
            A new immutable result decoded from the supplied fields. Restoration
            checks the serialized structure without repeating the estimation.

        Raises
        ------
        TypeError
            The argument is not a string.
        ValueError
            If the JSON is malformed or does not meet the GarchFit contract.

        Examples
        --------
        >>> from finstack_quant.econ import GarchFit
        >>> try:
        ...     GarchFit.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def alpha(self) -> float:
        """Coefficient on squared residuals or centered absolute standardized shocks.

        Returns
        -------
        float
            Shock response in the variance recursion for GARCH and GJR, or the log-
            variance recursion for EGARCH.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def beta(self) -> float:
        """Loading on lagged conditional variance or log variance.

        Returns
        -------
        float
            Persistence coefficient on the preceding variance state, on the log scale
            for EGARCH.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def gamma(self) -> float | None:
        """Extra squared-shock loading for negative residuals in GJR-GARCH, signed standardized shock loading for EGARCH, absent for GARCH.

        Returns
        -------
        float | None
            Asymmetry parameter specific to the fitted model, or None for symmetric
            GARCH.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def iterations(self) -> int:
        """Iterations of the best converged deterministic start.

        Returns
        -------
        int
            Count for the selected solution alone. Other starting points are excluded.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def log_likelihood(self) -> float:
        """Sum of log densities in original units, conditional on the initial variance.

        Returns
        -------
        float
            Conditional maximized log likelihood, including the contribution at the
            fixed initial variance.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def mean(self) -> float:
        """One-period expected return, zero for a fixed mean.

        Returns
        -------
        float
            Per-observation location in the same units as the input series.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def n_obs(self) -> int:
        """Number of observations including the initialization row.

        Returns
        -------
        int
            Length of both variance and standardized_residuals.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def names(self) -> list[str]:
        """Names of estimated parameters in standard-error order.

        Returns
        -------
        list[str]
            Labels for free parameters only, aligned with std_errors when available.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def next_variance(self) -> float:
        """One-step conditional variance after the final observation.

        Returns
        -------
        float
            One-step variance forecast in squared observation units, separate from the
            in-sample variance path.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def nu(self) -> float | None:
        """Fitted Student-t degrees of freedom, absent for normal draws.

        Returns
        -------
        float | None
            Tail parameter for Student-t shocks, or None for Gaussian shocks.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def omega(self) -> float:
        """Intercept in variance units for GARCH, in log variance for EGARCH.

        Returns
        -------
        float
            Constant term in the conditional variance recursion, on a logarithmic scale
            only for EGARCH.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def persistence(self) -> float:
        """Alpha plus beta for GARCH, plus gamma/2 in GJR, or beta for EGARCH.

        Returns
        -------
        float
            Dimensionless persistence measure for the selected variance model.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def spec(self) -> _wire.GarchSpec:
        """Model used in the conditional likelihood.

        Returns
        -------
        _wire.GarchSpec
            Fitted model family, shock distribution and mean convention.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def standardized_residuals(self) -> list[float]:
        """Mean-adjusted returns divided by conditional standard deviations.

        Returns
        -------
        list[float]
            Dimensionless shocks in chronological order, including the initialization
            row.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def std_errors(self) -> list[float] | None:
        """Model-based standard errors from observed information, absent near a boundary or if curvature is numerically unresolved.

        Returns
        -------
        list[float] | None
            Uncertainty in the corresponding parameter units, or None for the entire
            vector when unavailable.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def variance(self) -> list[float]:
        """Conditional variances at the observations, including the fixed initialization.

        Returns
        -------
        list[float]
            Chronological variance path in squared observation units, including for
            EGARCH.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> GarchFitPlots:
        """Track conditional variance through time.

        Returns
        -------
        GarchFitPlots
            Callable chart helper bound to this result. The chart can include future
            variance estimates alongside the fitted path.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export in-sample conditional variances and standardized residuals by observation.

        Returns
        -------
        ArrowTable
            Zero-based row index, variance in squared observation units and
            dimensionless standardized residual, including the initial row.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export in-sample conditional variances and standardized residuals by observation.

        Returns
        -------
        pd.DataFrame
            Zero-based row index, variance in squared observation units and
            dimensionless standardized residual, including the initial row.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export in-sample conditional variances and standardized residuals by observation.

        Returns
        -------
        pl.DataFrame
            Zero-based row index, variance in squared observation units and
            dimensionless standardized residual, including the initial row.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export in-sample conditional variances and standardized residuals by observation.

        Returns
        -------
        pyarrow.Table
            Zero-based row index, variance in squared observation units and
            dimensionless standardized residual, including the initial row.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pyarrow package is unavailable.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class RegimeFit(_FactoryOnly):
    """State estimates, transition probabilities and separate filtered and retrospective probabilities.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> record = json.loads(econ.schema.get("regime_fit.schema.json"))["examples"][0]
    >>> result = econ.RegimeFit.from_json(json.dumps(record))
    >>> result.train_rows == record["train_rows"]
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this RegimeFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON of the full result, including fields outside the table.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> RegimeFit:
        """Restore the native RegimeFit from JSON.

        Parameters
        ----------
        json : str
            JSON text from this type’s ``to_json``, preserving field names, nesting
            and array order. Pass the result object itself as text, without a
            surrounding schema or examples array.

        Returns
        -------
        RegimeFit
            A new immutable result decoded from the supplied fields. Restoration
            checks the serialized structure without repeating the estimation.

        Raises
        ------
        TypeError
            The argument is not a string.
        ValueError
            If the JSON is malformed or does not meet the RegimeFit contract.

        Examples
        --------
        >>> from finstack_quant.econ import RegimeFit
        >>> try:
        ...     RegimeFit.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def coefficients(self) -> list[list[float]]:
        """One coefficient vector per state in original units and term order.

        Returns
        -------
        list[list[float]]
            Two rows ordered by the state mean at training-average predictors, with
            columns labelled by terms.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def durations(self) -> list[float]:
        """Expected uninterrupted spell lengths in modeled periods, equal to the reciprocals of the state exit probabilities.

        Returns
        -------
        list[float]
            One expected duration per state under the fitted transition matrix.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def filtered(self) -> list[list[float]]:
        """State probabilities after each outcome. Only dates from the training endpoint onwards avoid using later data to estimate parameters.

        Returns
        -------
        list[list[float]]
            One pair per modeled row, conditional on observations through that row and
            the fitted parameters.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def first(self) -> int:
        """Zero-based first modeled date, equal to the lag order.

        Returns
        -------
        int
            Input row corresponding to the first probability pair in each path.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def iterations(self) -> int:
        """BFGS iterations polishing the chosen deterministic initialization.

        Returns
        -------
        int
            Optimizer step count for the selected fit, excluding the other candidate
            starts.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def log_likelihood(self) -> float:
        """Conditional log likelihood of training outcomes after the initial lag dates.

        Returns
        -------
        float
            Training score conditional on lag history. Holdout measurements do not
            contribute.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def means(self) -> list[float]:
        """State means holding all predictors at their training averages, in outcome units.

        Returns
        -------
        list[float]
            Two fitted levels evaluated at the same training reference point, in state
            order.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def predicted(self) -> list[list[float]]:
        """State probabilities before observing each modeled outcome, starting at first.

        Returns
        -------
        list[list[float]]
            One pair per modeled row, before the measurement update. Parameters use the
            entire training sample.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def smoothed(self) -> list[list[float]]:
        """Retrospective probabilities using all supplied dates, including holdout rows.

        Returns
        -------
        list[list[float]]
            One pair per modeled row. Later observations can change these historical
            probabilities.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def terms(self) -> list[str]:
        """Intercept, supplied variables, then observed outcome lags from newest to oldest.

        Returns
        -------
        list[str]
            Column labels shared by both state equations in coefficients.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def train_rows(self) -> int:
        """Number of initial dates used for fitting, including lag history.

        Returns
        -------
        int
            Input count up to the training cutoff. The next row starts the fixed-
            parameter holdout.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def transition(self) -> list[_wire.TransitionItem]:
        """Transition probabilities from row state to column state.

        Returns
        -------
        list[_wire.TransitionItem]
            Two-by-two matrix. Each row gives the next-state distribution conditional
            on the current state.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def variances(self) -> list[float]:
        """Conditional innovation variances in squared outcome units.

        Returns
        -------
        list[float]
            One variance per state, before mixing over state probabilities.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> RegimeFitPlots:
        """Inspect the probability of a selected Markov state.

        Returns
        -------
        RegimeFitPlots
            Callable chart helper bound to this result. The default view uses filtered
            probabilities. Smoothing also uses later data.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export two-state probabilities by zero-based modeled row.

        Returns
        -------
        ArrowTable
            One row per modeled date starting at first, with predicted, filtered and
            smoothed probabilities for each of the two states.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export two-state probabilities by zero-based modeled row.

        Returns
        -------
        pd.DataFrame
            One row per modeled date starting at first, with predicted, filtered and
            smoothed probabilities for each of the two states.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export two-state probabilities by zero-based modeled row.

        Returns
        -------
        pl.DataFrame
            One row per modeled date starting at first, with predicted, filtered and
            smoothed probabilities for each of the two states.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export two-state probabilities by zero-based modeled row.

        Returns
        -------
        pyarrow.Table
            One row per modeled date starting at first, with predicted, filtered and
            smoothed probabilities for each of the two states.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pyarrow package is unavailable.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class PcaFit(_FactoryOnly):
    """Training means and scales, loadings, scores, residuals and retained variance.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> record = json.loads(econ.schema.get("pca_fit.schema.json"))["examples"][0]
    >>> result = econ.PcaFit.from_json(json.dumps(record))
    >>> result.components == record["components"]
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this PcaFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON of the full result, including fields outside the table.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> PcaFit:
        """Restore the native PcaFit from JSON.

        Parameters
        ----------
        json : str
            JSON text from this type’s ``to_json``, preserving field names, nesting
            and array order. Pass the result object itself as text, without a
            surrounding schema or examples array.

        Returns
        -------
        PcaFit
            A new immutable result decoded from the supplied fields. Restoration
            checks the serialized structure without repeating the estimation.

        Raises
        ------
        TypeError
            The argument is not a string.
        ValueError
            If the JSON is malformed or does not meet the PcaFit contract.

        Examples
        --------
        >>> from finstack_quant.econ import PcaFit
        >>> try:
        ...     PcaFit.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def center_offsets(self) -> list[float]:
        """Training centering offsets relative to ``center_origins`` in original series units.

        Returns
        -------
        list[float]
            One correction per series. Project with both centering parts to preserve
            small differences around large levels.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def center_origins(self) -> list[float]:
        """Training centering origins in original series units.

        Returns
        -------
        list[float]
            One reference level per series, paired with center_offsets for stable
            centering.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def components(self) -> int:
        """Number of retained axes, in decreasing order of variance.

        Returns
        -------
        int
            Number of columns in scores and loadings after truncation.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def eigenvalues(self) -> list[float]:
        """Sample variances of the retained scores, using an n − 1 divisor.

        Returns
        -------
        list[float]
            Variance per retained axis in the squared units of the transformed data.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def explained_variance(self) -> list[float]:
        """Fraction of total transformed variance explained by each retained axis.

        Returns
        -------
        list[float]
            Fractions of total variance, which can sum to less than one after
            truncation.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def loadings(self) -> list[list[float]]:
        """Orthonormal directions indexed by series, then retained component.

        Returns
        -------
        list[list[float]]
            Rows follow names and columns follow component order, beginning with the
            leading axis.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def means(self) -> list[float]:
        """Training arithmetic means in original series units.

        Returns
        -------
        list[float]
            One mean per series before any division by the training scale.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def n_obs(self) -> int:
        """Training observation count.

        Returns
        -------
        int
            Number of training rows in scores and residuals.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def names(self) -> list[str]:
        """Original series labels in input column order.

        Returns
        -------
        list[str]
            Series order shared by the centering vectors, scales and loading rows.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def rank(self) -> int:
        """Numerical rank of the transformed training matrix before truncation.

        Returns
        -------
        int
            Number of numerically supported directions, which may exceed components.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def residuals(self) -> list[list[float]]:
        """Original minus reconstructed training data in original units, row by series.

        Returns
        -------
        list[list[float]]
            Training reconstruction errors, one row per input observation and one
            column per original series.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def scales(self) -> list[float]:
        """Training sample standard deviations, or ones for centring alone.

        Returns
        -------
        list[float]
            Positive divisor per series in names order, equal to one when standardize
            is false.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def scores(self) -> list[list[float]]:
        """Transformed training observations projected onto the axes, row by component.

        Returns
        -------
        list[list[float]]
            One row per training observation. Columns correspond to the retained
            loading directions.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def singular_values(self) -> list[float]:
        """Singular values of the transformed data for the retained axes.

        Returns
        -------
        list[float]
            One singular value per retained component, in descending order.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def standardize(self) -> bool:
        """Whether training series were divided by sample standard deviations.

        Returns
        -------
        bool
            True for analysis on the standardized scale and false for centering alone.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> PcaFitPlots:
        """Inspect the share of variance explained by each component.

        Returns
        -------
        PcaFitPlots
            Callable chart helper bound to this result. Use pca_loadings to inspect the
            corresponding series weights.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export principal component loadings by original series.

        Returns
        -------
        ArrowTable
            One row per series in names order with a column per retained axis, starting
            at pc1.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export principal component loadings by original series.

        Returns
        -------
        pd.DataFrame
            One row per series in names order with a column per retained axis, starting
            at pc1.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export principal component loadings by original series.

        Returns
        -------
        pl.DataFrame
            One row per series in names order with a column per retained axis, starting
            at pc1.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export principal component loadings by original series.

        Returns
        -------
        pyarrow.Table
            One row per series in names order with a column per retained axis, starting
            at pc1.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pyarrow package is unavailable.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class KalmanFit(_FactoryOnly):
    """State estimates and observation forecasts in chronological order.

    The state dimension is k and each measurement has m series. Means use
    the corresponding original units. Each covariance block covers a single
    period with entries in the product of the two coordinates’ units.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> record = json.loads(econ.schema.get("kalman_fit.schema.json"))["examples"][0]
    >>> result = econ.KalmanFit.from_json(json.dumps(record))
    >>> result.observed == record["observed"]
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this KalmanFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON of the full result, including fields outside the table.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> KalmanFit:
        """Restore the native KalmanFit from JSON.

        Parameters
        ----------
        json : str
            JSON text from this type’s ``to_json``, preserving field names, nesting
            and array order. Pass the result object itself as text, without a
            surrounding schema or examples array.

        Returns
        -------
        KalmanFit
            A new immutable result decoded from the supplied fields. Restoration
            checks the serialized structure without repeating the estimation.

        Raises
        ------
        TypeError
            The argument is not a string.
        ValueError
            If the JSON is malformed or does not meet the KalmanFit contract.

        Examples
        --------
        >>> from finstack_quant.econ import KalmanFit
        >>> try:
        ...     KalmanFit.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def filtered_covariance(self) -> list[float]:
        """k × k state covariance per date after the measurement update.

        Returns
        -------
        list[float]
            Flat row-major blocks of states × states in date order, in products of
            state units.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def filtered_mean(self) -> list[float]:
        """k state means per date including measurements at that date.

        Returns
        -------
        list[float]
            Flat date-by-state vector in state units. A fully missing date keeps the
            predicted mean.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def forecast_covariance(self) -> list[float]:
        """m × m observation covariance per horizon, including measurement noise.

        Returns
        -------
        list[float]
            Flat row-major blocks of series × series in products of measurement units.
            Empty for a zero horizon.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def forecast_mean(self) -> list[float]:
        """m observation means per horizon, starting one period past the sample.

        Returns
        -------
        list[float]
            Flat horizon-by-series vector in measurement units. Empty for a zero
            horizon.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def log_likelihood(self) -> float:
        """Gaussian log likelihood of the observed cells, including normalizing constants.

        Returns
        -------
        float
            Sum of observed-data Gaussian log densities. Fully missing dates add no
            density term.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def observed(self) -> int:
        """Total number of observed scalar measurements in the likelihood.

        Returns
        -------
        int
            Number of nonmissing cells, which may be smaller than periods times series.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def periods(self) -> int:
        """In-sample period count, including completely missing dates.

        Returns
        -------
        int
            Length of the state history, including time updates with no measurements.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def predicted_covariance(self) -> list[float]:
        """k × k state covariance per date before the measurement update.

        Returns
        -------
        list[float]
            Flat row-major blocks of states × states in date order before assimilating
            that date’s data.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def predicted_mean(self) -> list[float]:
        """k state means per date given all strictly earlier observations.

        Returns
        -------
        list[float]
            Flat date-by-state vector of one-step predictions in state units, starting
            at the initial mean.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def series(self) -> int:
        """Number m of series per date.

        Returns
        -------
        int
            Number of measurement coordinates per period, including coordinates missing
            on some dates.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def smoothed_covariance(self) -> list[float]:
        """k × k state covariance per date given the entire sample.

        Returns
        -------
        list[float]
            Flat row-major blocks of states × states in date order after conditioning
            on all measurements.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def smoothed_mean(self) -> list[float]:
        """k state means per date given the entire sample.

        Returns
        -------
        list[float]
            Flat date-by-state vector in state units. Later measurements can revise
            earlier estimates.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def states(self) -> int:
        """State dimension k.

        Returns
        -------
        int
            Number of coordinates in each state mean and the side length of each state
            covariance block.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> KalmanFitPlots:
        """Inspect measurement updates for one Kalman state.

        Returns
        -------
        KalmanFitPlots
            Callable chart helper bound to this result. The default view compares
            predicted and filtered estimates.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export predicted, filtered and smoothed means by zero-based period and state.

        Returns
        -------
        ArrowTable
            One row per period and state, both zero-based. Predicted, filtered and
            smoothed means include dates with missing observations.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export predicted, filtered and smoothed means by zero-based period and state.

        Returns
        -------
        pd.DataFrame
            One row per period and state, both zero-based. Predicted, filtered and
            smoothed means include dates with missing observations.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export predicted, filtered and smoothed means by zero-based period and state.

        Returns
        -------
        pl.DataFrame
            One row per period and state, both zero-based. Predicted, filtered and
            smoothed means include dates with missing observations.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export predicted, filtered and smoothed means by zero-based period and state.

        Returns
        -------
        pyarrow.Table
            One row per period and state, both zero-based. Predicted, filtered and
            smoothed means include dates with missing observations.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pyarrow package is unavailable.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class ArimaFit(_FactoryOnly):
    """Conditional estimates, root diagnostics and forecasts in original units.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> record = json.loads(econ.schema.get("arima_fit.schema.json"))["examples"][0]
    >>> result = econ.ArimaFit.from_json(json.dumps(record))
    >>> result.p == record["p"]
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this ArimaFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON of the full result, including fields outside the table.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ArimaFit:
        """Restore the native ArimaFit from JSON.

        Parameters
        ----------
        json : str
            JSON text from this type’s ``to_json``, preserving field names, nesting
            and array order. Pass the result object itself as text, without a
            surrounding schema or examples array.

        Returns
        -------
        ArimaFit
            A new immutable result decoded from the supplied fields. Restoration
            checks the serialized structure without repeating the estimation.

        Raises
        ------
        TypeError
            The argument is not a string.
        ValueError
            If the JSON is malformed or does not meet the ArimaFit contract.

        Examples
        --------
        >>> from finstack_quant.econ import ArimaFit
        >>> try:
        ...     ArimaFit.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def aic(self) -> float:
        """Conditional Gaussian AIC, counting the variance as a fitted parameter.

        Returns
        -------
        float
            Compare smaller values only across models with a shared response sample and
            differencing order.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def ar_radius(self) -> float:
        """Largest inverse root modulus of the stationary AR polynomial, zero for p = 0.

        Returns
        -------
        float
            Unitless stability diagnostic for the fitted AR block. Values nearer one
            imply slower decay.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def bic(self) -> float:
        """Conditional Gaussian BIC on the same sample and parameter count as AIC.

        Returns
        -------
        float
            Compare smaller values across models fitted on the same conditional sample
            at the same differencing order.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def bic_by_order(self) -> list[float]:
        """Unrestricted BIC by candidate AR order, including unstable candidates. Empty when selection is disabled. An unidentified candidate fails the search.

        Returns
        -------
        list[float]
            Candidate scores in increasing order of lag count, all using the same
            conditioning window.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def coefficients(self) -> list[float]:
        """Optional constant in differenced units, followed by dimensionless AR and positive-sign MA coefficients, each block in increasing lag order.

        Returns
        -------
        list[float]
            Ordered equation parameters. Under differencing the constant describes the
            differenced process.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def forecast_variance(self) -> list[float]:
        """Forecast error variances in squared original units, conditional on fixed coefficients and past innovations. Parameter uncertainty is excluded.

        Returns
        -------
        list[float]
            One variance per entry of forecasts, in increasing horizon order.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def forecasts(self) -> list[float]:
        """Conditional means for steps one through horizon in original series units.

        Returns
        -------
        list[float]
            Levels after reversing differencing, or an empty list for a zero horizon.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def innovations(self) -> list[float]:
        """One-step residuals from zero-based input row d + requested p onward.

        Returns
        -------
        list[float]
            Chronological vector of n_obs errors on the differenced scale, conditional
            on zero presample shocks.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def iterations(self) -> int:
        """Attempted damped steps of the retained nonlinear fit, zero for linear fits.

        Returns
        -------
        int
            Step count for the selected fit only, excluding discarded starting points.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def ma_radius(self) -> float:
        """Largest inverse root modulus of the invertible MA polynomial, zero for q = 0.

        Returns
        -------
        float
            Unitless invertibility diagnostic for the MA block, with one marking the
            boundary.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def n_obs(self) -> int:
        """Number of innovations scored, equal to input length minus d and requested p.

        Returns
        -------
        int
            Common sample size for all compared AR orders, including shorter selected
            orders.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def p(self) -> int:
        """Selected AR order. Equal to the requested order for a fixed fit.

        Returns
        -------
        int
            Number of autoregressive terms in coefficients, which may be below the
            requested maximum.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def spec(self) -> _wire.ArimaSpec:
        """Requested orders, deterministic term, selection policy and horizon.

        Returns
        -------
        _wire.ArimaSpec
            Original settings before any order search. Read p on the result for the
            selected order.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def variance(self) -> float:
        """Conditional innovation sum of squares divided by n_obs, in squared units.

        Returns
        -------
        float
            Mean squared innovation using the scored observation count without a
            degrees-of-freedom correction.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> ArimaFitPlots:
        """Inspect the forecast path in original series units.

        Returns
        -------
        ArimaFitPlots
            Draw the conditional mean with one and two forecast error standard
            deviations. Pass history to show observations through the forecast origin.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export forecasts and variances by one-based horizon.

        Returns
        -------
        ArrowTable
            Level forecast and error variance in squared series units for each step
            starting at one. A zero horizon yields an empty table.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export forecasts and variances by one-based horizon.

        Returns
        -------
        pd.DataFrame
            Level forecast and error variance in squared series units for each step
            starting at one. A zero horizon yields an empty table.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export forecasts and variances by one-based horizon.

        Returns
        -------
        pl.DataFrame
            Level forecast and error variance in squared series units for each step
            starting at one. A zero horizon yields an empty table.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export forecasts and variances by one-based horizon.

        Returns
        -------
        pyarrow.Table
            Level forecast and error variance in squared series units for each step
            starting at one. A zero horizon yields an empty table.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pyarrow package is unavailable.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class VarFit(_FactoryOnly):
    """Vector autoregression coefficients, covariance and stability diagnostics.

    Numeric arrays are flat and row-major with the last axis varying fastest.
    Here k counts series, p is the lag order and H is the forecast horizon.
    Response and shock axes follow the series names in the specification.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> record = json.loads(econ.schema.get("var_fit.schema.json"))["examples"][0]
    >>> result = econ.VarFit.from_json(json.dumps(record))
    >>> result.n_obs == record["n_obs"]
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this VarFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON of the full result, including fields outside the table.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> VarFit:
        """Restore the native VarFit from JSON.

        Parameters
        ----------
        json : str
            JSON text from this type’s ``to_json``, preserving field names, nesting
            and array order. Pass the result object itself as text, without a
            surrounding schema or examples array.

        Returns
        -------
        VarFit
            A new immutable result decoded from the supplied fields. Restoration
            checks the serialized structure without repeating the estimation.

        Raises
        ------
        TypeError
            The argument is not a string.
        ValueError
            If the JSON is malformed or does not meet the VarFit contract.

        Examples
        --------
        >>> from finstack_quant.econ import VarFit
        >>> try:
        ...     VarFit.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def coefficients(self) -> list[float]:
        """One row per response. Each row contains the optional intercept first, then k slopes for lag one, k for lag two, and so on through lag p.

        Returns
        -------
        list[float]
            Flat row-major matrix. Within each lag block the fastest index follows the
            input series order.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def covariance(self) -> list[float]:
        """k × k innovation cross-products divided by n_obs, in squared or cross-series units. No residual degrees-of-freedom correction is applied.

        Returns
        -------
        list[float]
            Flat row-major matrix with both axes in series order. The diagonal contains
            the innovation variances.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def deterministic(self) -> list[float]:
        """Contributions of the equation constants, n_obs × k. Zero without intercepts.

        Returns
        -------
        list[float]
            Flat date-by-response vector in original units, including propagated
            intercept effects.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def fevd(self) -> list[float]:
        """Forecast error variance shares, H × k × k in step, response, shock order. Step h uses squared responses from impact through h − 1.

        Returns
        -------
        list[float]
            Flat vector of fractional shares for steps one through H, with shock
            varying fastest.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def fitted(self) -> list[float]:
        """In-sample one-step predictions, n_obs × k, starting at input row p.

        Returns
        -------
        list[float]
            Flat date-by-response vector in the original units, aligned with
            innovations.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def forecast_covariance(self) -> list[float]:
        """Unconditional forecast error covariance, H × k × k starting at step one. Accounts for future innovations with fitted coefficients held fixed.

        Returns
        -------
        list[float]
            Flat stepwise covariance blocks in row-major order. Both coordinates follow
            the series names.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def forecasts(self) -> list[float]:
        """Recursive conditional means in series units, H × k for steps 1 through H.

        Returns
        -------
        list[float]
            Flat vector with one block of k levels per horizon, starting immediately
            after the last observation.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def granger(self) -> list[_wire.GrangerTest]:
        """Exclusion tests for distinct ordered pairs, cause first then response. Empty for a univariate model. Predictive content does not establish causality.

        Returns
        -------
        list[_wire.GrangerTest]
            Tests for the joint exclusion of all lags of the indicated cause from the
            response equation.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def history(self) -> list[float]:
        """Contributions of past and current shocks, n_obs × k × k in date, response, shock order. Sum over shocks and add initial and deterministic terms to recover each observation beginning at row p.

        Returns
        -------
        list[float]
            Flat contributions in response units, with the shock index varying fastest
            within each response.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def initial(self) -> list[float]:
        """Contributions of the first p observations to each response, n_obs × k.

        Returns
        -------
        list[float]
            Flat date-by-response vector in original units, aligned with deterministic.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def innovations(self) -> list[float]:
        """Observed minus fitted in original series units, n_obs × k.

        Returns
        -------
        list[float]
            Flat date-by-response vector of reduced-form errors before Cholesky
            normalization.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def irf(self) -> list[float]:
        """Orthogonalized impulse responses, (H + 1) × k × k in time, response, shock order. Impact is the lower Cholesky factor of the ML covariance.

        Returns
        -------
        list[float]
            Flat vector in response units per standardized shock, starting at impact
            with shock varying fastest.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def n_obs(self) -> int:
        """Estimation sample size after excluding the first p observations.

        Returns
        -------
        int
            Number of rows shared by the fitted values, innovations and historical
            contributions.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def shocks(self) -> list[float]:
        """Standardized shocks in Cholesky order, n_obs × k beginning at row p.

        Returns
        -------
        list[float]
            Flat vector in date-major order. Changing the variable order can change the
            shock identification.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def spec(self) -> _wire.VarSpec:
        """Series order, lag count, deterministic term and forecast horizon.

        Returns
        -------
        _wire.VarSpec
            Original fit settings. The order of names determines the recursive
            identification.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def spectral_radius(self) -> float:
        """Largest absolute eigenvalue of the fitted companion matrix.

        Returns
        -------
        float
            Unitless root diagnostic. Inspect stable before interpreting long-horizon
            responses.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def stable(self) -> bool:
        """True when the estimated spectral radius is below 1 − 64 × machine epsilon.

        Returns
        -------
        bool
            False at or within numerical tolerance of the unit boundary, and for
            explosive fits.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> VarFitPlots:
        """Inspect forecasts for one response series.

        Returns
        -------
        VarFitPlots
            Draw the selected series with one and two forecast error standard deviations.
            Use impulse_response or variance_decomposition to examine shocks.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export forecast error variance shares by horizon, response and shock.

        Returns
        -------
        ArrowTable
            One row per step and response with one fractional share per shock in the
            series order used for identification.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export forecast error variance shares by horizon, response and shock.

        Returns
        -------
        pd.DataFrame
            One row per step and response with one fractional share per shock in the
            series order used for identification.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export forecast error variance shares by horizon, response and shock.

        Returns
        -------
        pl.DataFrame
            One row per step and response with one fractional share per shock in the
            series order used for identification.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export forecast error variance shares by horizon, response and shock.

        Returns
        -------
        pyarrow.Table
            One row per step and response with one fractional share per shock in the
            series order used for identification.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pyarrow package is unavailable.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class ForecastEvaluation(_FactoryOnly):
    """Matched forecasts, exclusions, point and distributional scores and paired accuracy tests.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> record = json.loads(econ.schema.get("forecast_evaluation.schema.json"))["examples"][0]
    >>> result = econ.ForecastEvaluation.from_json(json.dumps(record))
    >>> result.matched == record["matched"]
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this ForecastEvaluation to its native JSON representation.

        Returns
        -------
        str
            Compact JSON of the full result, including fields outside the table.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ForecastEvaluation:
        """Restore the native ForecastEvaluation from JSON.

        Parameters
        ----------
        json : str
            JSON text from this type’s ``to_json``, preserving field names, nesting
            and array order. Pass the result object itself as text, without a
            surrounding schema or examples array.

        Returns
        -------
        ForecastEvaluation
            A new immutable result decoded from the supplied fields. Restoration
            checks the serialized structure without repeating the estimation.

        Raises
        ------
        TypeError
            The argument is not a string.
        ValueError
            If the JSON is malformed or does not meet the ForecastEvaluation contract.

        Examples
        --------
        >>> from finstack_quant.econ import ForecastEvaluation
        >>> try:
        ...     ForecastEvaluation.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def as_of(self) -> int:
        """Inclusive evaluation cutoff supplied by the caller.

        Returns
        -------
        int
            Whole days since 1970-01-01. Only information available through this day
            enters the comparison.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def bootstrap(self) -> _wire.ForecastBootstrap | None:
        """Seed, replications and fiscal block length requested for cohort intervals.

        Returns
        -------
        _wire.ForecastBootstrap | None
            Resampling configuration for joint uncertainty, or None when resampling was
            omitted.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def cohorts(self) -> list[_wire.ForecastCohort]:
        """Comparable issuer groups with paired distribution and point comparisons.

        Returns
        -------
        list[_wire.ForecastCohort]
            Aggregated results for comparable groups with issuers weighted equally.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def counts(self) -> _wire.ForecastCounts:
        """Accounting of all expected individual model attempts.

        Returns
        -------
        _wire.ForecastCounts
            Counts by attempt status. Each scheduled comparison can contribute multiple
            model attempts.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def excluded(self) -> int:
        """Total omitted candidate sets among origins known by the cutoff.

        Returns
        -------
        int
            Number of scheduled comparisons outside the matched sample, including
            superseded decisions.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def loss(self) -> _wire.ForecastLoss:
        """Loss used in every pairwise comparison.

        Returns
        -------
        _wire.ForecastLoss
            Rule used to translate prediction errors into losses before comparing
            models.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def matched(self) -> int:
        """Total scored comparisons across targets and horizons.

        Returns
        -------
        int
            Number of scheduled comparisons with a usable actual and every requested
            prediction.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def models(self) -> list[str]:
        """Model names in the order used for source row vectors and pairwise comparisons.

        Returns
        -------
        list[str]
            Ordered identifiers for interpreting the per-model fields in each
            comparison.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def policy(self) -> _wire.ReleasePolicy:
        """Actual revision rule applied to every comparison.

        Returns
        -------
        _wire.ReleasePolicy
            Release selection rule for outcomes known by as_of.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def rows(self) -> list[_wire.ForecastMatch]:
        """All known candidate sets including superseded decisions and failed attempts.

        Returns
        -------
        list[_wire.ForecastMatch]
            One record per visible schedule ID. Predictions, issue days, failure
            reasons and signed errors follow model order. The selected actual
            value, ID and publication day follow the evaluation's release policy.
            An excluded comparison can still contain individual predictions.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def summaries(self) -> list[ForecastSummary]:
        """Comparisons in issuer, target, horizon, scenario and slot order.

        Returns
        -------
        list[ForecastSummary]
            Group-level results, including groups with no common observations and
            therefore no scores.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_errors_table(self) -> ArrowTable:
        """Export forecast paths, selected releases and errors by schedule ID and model.

        Returns
        -------
        ArrowTable
            One row per visible ``schedule`` and ``model`` in evaluation order.
            ``period`` is the target fiscal ordinal. ``decision``, ``cutoff``,
            ``issued``, ``actual_available`` and ``as_of`` count days since
            1970-01-01. ``prediction`` is null for missing and failed attempts.
            An omitted attempt also lacks an issue day. ``policy`` selects
            the release ID in ``actual`` and its value in ``actual_value``.
            ``error`` is prediction minus actual in target units when both
            exist. Filter to null ``exclusion`` for the scored sample.

        Raises
        ------
        ValueError
            The scheduled comparison rows cannot form a rectangular table.
        """
        ...

    @property
    def plot(self) -> ForecastEvaluationPlots:
        """Inspect signed errors or compare forecasts with the selected actual vintage.

        Returns
        -------
        ForecastEvaluationPlots
            Call the helper for scored errors by fiscal period. Use
            ``plot.paths(summary=0)`` for levels by schedule ID, including
            missing attempts, pending outcomes and superseded decisions. Pass the
            original forecasts to include submitted intervals.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export accuracy metrics per comparison summary and model.

        Returns
        -------
        ArrowTable
            Rows in summary then model order with forecast-minus-actual bias, MAE and
            RMSE in target units and nullable coverage. Groups without matches have no
            rows.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export accuracy metrics per comparison summary and model.

        Returns
        -------
        pd.DataFrame
            Rows in summary then model order with forecast-minus-actual bias, MAE and
            RMSE in target units and nullable coverage. Groups without matches have no
            rows.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export accuracy metrics per comparison summary and model.

        Returns
        -------
        pl.DataFrame
            Rows in summary then model order with forecast-minus-actual bias, MAE and
            RMSE in target units and nullable coverage. Groups without matches have no
            rows.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export accuracy metrics per comparison summary and model.

        Returns
        -------
        pyarrow.Table
            Rows in summary then model order with forecast-minus-actual bias, MAE and
            RMSE in target units and nullable coverage. Groups without matches have no
            rows.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pyarrow package is unavailable.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class ForecastExplanation(_FactoryOnly):
    """Reconciliation of forecast changes and errors against first and revised outcomes.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> record = json.loads(econ.schema.get("forecast_explanation.schema.json"))["examples"][0]
    >>> result = econ.ForecastExplanation.from_json(json.dumps(record))
    >>> result.target == record["target"]
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this ForecastExplanation to its native JSON representation.

        Returns
        -------
        str
            Compact JSON of the full result, including fields outside the table.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ForecastExplanation:
        """Restore the native ForecastExplanation from JSON.

        Parameters
        ----------
        json : str
            JSON text from this type’s ``to_json``, preserving field names, nesting
            and array order. Pass the result object itself as text, without a
            surrounding schema or examples array.

        Returns
        -------
        ForecastExplanation
            A new immutable result decoded from the supplied fields. Restoration
            checks the serialized structure without repeating the estimation.

        Raises
        ------
        TypeError
            The argument is not a string.
        ValueError
            If the JSON is malformed or does not meet the ForecastExplanation contract.

        Examples
        --------
        >>> from finstack_quant.econ import ForecastExplanation
        >>> try:
        ...     ForecastExplanation.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def contributions(self) -> list[_wire.ForecastContribution]:
        """One row per model ordered by model name, including entrants and exits.

        Returns
        -------
        list[_wire.ForecastContribution]
            Individual weighted contributions in target units, including changes in
            model membership.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def decision(self) -> int:
        """Original decision day since 1970-01-01.

        Returns
        -------
        int
            Cutoff in whole days for the original estimate, before the first
            publication.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def error(self) -> _wire.ForecastErrorBreakdown | None:
        """Forecast-minus-actual decomposition, absent without a published actual.

        Returns
        -------
        _wire.ForecastErrorBreakdown | None
            First-release and optional revision effects in target units, or None before
            publication.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def forecast(self) -> float:
        """Original weighted forecast in target units.

        Returns
        -------
        float
            Combined estimate before updating assumptions, models or weights.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def period(self) -> int:
        """Fiscal ordinal of the forecasted outcome.

        Returns
        -------
        int
            Target on the fiscal grid, distinct from the publication day.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def target(self) -> str:
        """Original target identifier including reporting basis and units.

        Returns
        -------
        str
            Series name identifying the measurement convention shared by all
            contributions.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def update(self) -> _wire.ForecastUpdateBreakdown | None:
        """Sequential update attribution, absent without a later decision.

        Returns
        -------
        _wire.ForecastUpdateBreakdown | None
            Change in target units attributed in sequence, or None when no update was
            supplied.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> ForecastExplanationPlots:
        """Trace a forecast revision or explain the miss against a published outcome.

        Returns
        -------
        ForecastExplanationPlots
            Call `plot()` for a pre-publication update or `plot.error_breakdown()`
            for contributions to the original forecast minus the published actual.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export components of forecast updates and realized errors.

        Returns
        -------
        ArrowTable
            One row per component of the update or error breakdown in target units.
            Missing sections are omitted and absent components have missing values.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export components of forecast updates and realized errors.

        Returns
        -------
        pd.DataFrame
            One row per component of the update or error breakdown in target units.
            Missing sections are omitted and absent components have missing values.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export components of forecast updates and realized errors.

        Returns
        -------
        pl.DataFrame
            One row per component of the update or error breakdown in target units.
            Missing sections are omitted and absent components have missing values.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export components of forecast updates and realized errors.

        Returns
        -------
        pyarrow.Table
            One row per component of the update or error breakdown in target units.
            Missing sections are omitted and absent components have missing values.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pyarrow package is unavailable.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class DecompositionFit(_FactoryOnly):
    """Contribution of technology and demand to the change in output.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> record = json.loads(econ.schema.get("decomposition_fit.schema.json"))["examples"][0]
    >>> result = econ.DecompositionFit.from_json(json.dumps(record))
    >>> result.sectors == record["sectors"]
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this DecompositionFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON of the full result, including fields outside the table.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> DecompositionFit:
        """Restore the native DecompositionFit from JSON.

        Parameters
        ----------
        json : str
            JSON text from this type’s ``to_json``, preserving field names, nesting
            and array order. Pass the result object itself as text, without a
            surrounding schema or examples array.

        Returns
        -------
        DecompositionFit
            A new immutable result decoded from the supplied fields. Restoration
            checks the serialized structure without repeating the estimation.

        Raises
        ------
        TypeError
            The argument is not a string.
        ValueError
            If the JSON is malformed or does not meet the DecompositionFit contract.

        Examples
        --------
        >>> from finstack_quant.econ import DecompositionFit
        >>> try:
        ...     DecompositionFit.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def base_output(self) -> list[float]:
        """Earlier gross output in table units.

        Returns
        -------
        list[float]
            One starting level per sector in the base table’s ordering.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def change(self) -> list[float]:
        """Later output less earlier output, or later divided by earlier for ratios.

        Returns
        -------
        list[float]
            Per-sector differences for additive attribution or ratios with one
            indicating no change.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def current_output(self) -> list[float]:
        """Later gross output matched to base labels.

        Returns
        -------
        list[float]
            One ending level per sector, reordered to match base_output.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def destination(self) -> list[float] | None:
        """Category mix effect when split, in table units.

        Returns
        -------
        list[float] | None
            One effect per sector, or None without an explicit destination split.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def factors(self) -> list[_wire.OutputFactor]:
        """Forward switching order, reversed for the second path.

        Returns
        -------
        list[_wire.OutputFactor]
            List of determinants in the first polar path, including the requested
            demand components.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def final_demand(self) -> list[float]:
        """Combined final-demand contribution, including any split effects.

        Returns
        -------
        list[float]
            Per-sector demand effect in output units for additive attribution or as a
            factor for ratios.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def level(self) -> list[float] | None:
        """Aggregate demand effect when split, in table units.

        Returns
        -------
        list[float] | None
            One amount per sector, or None when demand is treated as a single factor.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def method(self) -> _wire.OutputDecomposition:
        """Difference or ratio convention.

        Returns
        -------
        _wire.OutputDecomposition
            The additive convention uses output units and the multiplicative convention
            uses dimensionless ratios.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def mix(self) -> list[float] | None:
        """Product mix effect when split, in table units.

        Returns
        -------
        list[float] | None
            One effect per sector, or None when product shares were not separated.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def residual(self) -> list[float]:
        """Reported change less the sum or product of the two main contributions.

        Returns
        -------
        list[float]
            Unexplained remainder per sector in difference units or on the
            dimensionless ratio scale.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def sectors(self) -> list[str]:
        """Common labels in base-period order.

        Returns
        -------
        list[str]
            Row labels shared by both output levels and all contribution vectors.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def technology(self) -> list[float]:
        """Effect of changing total requirements.

        Returns
        -------
        list[float]
            Per-sector contribution from changing the Leontief inverse, in output units
            or as a factor.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> DecompositionFitPlots:
        """Compare technology and demand contributions across sectors.

        Returns
        -------
        DecompositionFitPlots
            Callable chart helper bound to this result. The chart groups the two
            effects by sector.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export sector levels and contributions under the fitted decomposition.

        Returns
        -------
        ArrowTable
            One row per base sector with both output levels, change, technology, total
            demand effect and residual. Effects are amounts for differences and factors
            for ratios.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export sector levels and contributions under the fitted decomposition.

        Returns
        -------
        pd.DataFrame
            One row per base sector with both output levels, change, technology, total
            demand effect and residual. Effects are amounts for differences and factors
            for ratios.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export sector levels and contributions under the fitted decomposition.

        Returns
        -------
        pl.DataFrame
            One row per base sector with both output levels, change, technology, total
            demand effect and residual. Effects are amounts for differences and factors
            for ratios.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export sector levels and contributions under the fitted decomposition.

        Returns
        -------
        pyarrow.Table
            One row per base sector with both output levels, change, technology, total
            demand effect and residual. Effects are amounts for differences and factors
            for ratios.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pyarrow package is unavailable.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class SignalStudy(_FactoryOnly):
    """Signal predictiveness by entry delay, keeping the investment horizon fixed.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> record = json.loads(econ.schema.get("signal_study.schema.json"))["examples"][0]
    >>> result = econ.SignalStudy.from_json(json.dumps(record))
    >>> result.horizon == record["horizon"]
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this SignalStudy to its native JSON representation.

        Returns
        -------
        str
            Compact JSON of the full result, including fields outside the table.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> SignalStudy:
        """Restore the native SignalStudy from JSON.

        Parameters
        ----------
        json : str
            JSON text from this type’s ``to_json``, preserving field names, nesting
            and array order. Pass the result object itself as text, without a
            surrounding schema or examples array.

        Returns
        -------
        SignalStudy
            A new immutable result decoded from the supplied fields. Restoration
            checks the serialized structure without repeating the estimation.

        Raises
        ------
        TypeError
            The argument is not a string.
        ValueError
            If the JSON is malformed or does not meet the SignalStudy contract.

        Examples
        --------
        >>> from finstack_quant.econ import SignalStudy
        >>> try:
        ...     SignalStudy.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def delays(self) -> list[_wire.SignalDelay]:
        """Signal decay profile, sorted by delay.

        Returns
        -------
        list[_wire.SignalDelay]
            One record per entry delay with date-level observations and aggregate
            estimates.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def horizon(self) -> int:
        """Number of periods held after each delay.

        Returns
        -------
        int
            Holding length shared across delay comparisons, measured in observation
            periods.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def spec(self) -> _wire.SignalSpec:
        """Characteristic, quantile count, confidence and inference settings.

        Returns
        -------
        _wire.SignalSpec
            Original signal and grouping settings with the covariance rule for
            inference across dates.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> SignalStudyPlots:
        """Compare Pearson and rank information coefficients over time.

        Returns
        -------
        SignalStudyPlots
            Callable chart helper bound to this result. Use quantile_returns or
            signal_decay to examine buckets or entry delays.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export signal diagnostics by entry delay.

        Returns
        -------
        ArrowTable
            One row per delay in ascending order with correlations, bucket returns,
            high-minus-low spread and its HAC p-value. Returns are decimals per holding
            period.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export signal diagnostics by entry delay.

        Returns
        -------
        pd.DataFrame
            One row per delay in ascending order with correlations, bucket returns,
            high-minus-low spread and its HAC p-value. Returns are decimals per holding
            period.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export signal diagnostics by entry delay.

        Returns
        -------
        pl.DataFrame
            One row per delay in ascending order with correlations, bucket returns,
            high-minus-low spread and its HAC p-value. Returns are decimals per holding
            period.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export signal diagnostics by entry delay.

        Returns
        -------
        pyarrow.Table
            One row per delay in ascending order with correlations, bucket returns,
            high-minus-low spread and its HAC p-value. Returns are decimals per holding
            period.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pyarrow package is unavailable.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class SpreadStudy(_FactoryOnly):
    """Training hedge, frozen weights and out-of-sample spread diagnostics.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> record = json.loads(econ.schema.get("spread_study.schema.json"))["examples"][0]
    >>> result = econ.SpreadStudy.from_json(json.dumps(record))
    >>> result.weights == record["weights"]
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this SpreadStudy to its native JSON representation.

        Returns
        -------
        str
            Compact JSON of the full result, including fields outside the table.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> SpreadStudy:
        """Restore the native SpreadStudy from JSON.

        Parameters
        ----------
        json : str
            JSON text from this type’s ``to_json``, preserving field names, nesting
            and array order. Pass the result object itself as text, without a
            surrounding schema or examples array.

        Returns
        -------
        SpreadStudy
            A new immutable result decoded from the supplied fields. Restoration
            checks the serialized structure without repeating the estimation.

        Raises
        ------
        TypeError
            The argument is not a string.
        ValueError
            If the JSON is malformed or does not meet the SpreadStudy contract.

        Examples
        --------
        >>> from finstack_quant.econ import SpreadStudy
        >>> try:
        ...     SpreadStudy.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def engle_granger(self) -> _wire.EngleGrangerTest | None:
        """Pairwise training test, present for two securities only.

        Returns
        -------
        _wire.EngleGrangerTest | None
            Estimated pair relation and residual test, or None for a larger basket.
            Fixed study weights leave this training test unchanged.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def holdout(self) -> _wire.ReversionReport:
        """Retrospective diagnostics estimated exclusively on the holdout window.

        Returns
        -------
        _wire.ReversionReport
            Reversion statistics fitted on the later segment. These use the complete
            holdout window.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def holdout_spread(self) -> list[float]:
        """Levels under the original hedge vector, after the last training period.

        Returns
        -------
        list[float]
            Chronological holdout levels in the same spread units as training_spread.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def holdout_z_scores(self) -> list[float]:
        """Holdout levels standardized with the frozen training moments only.

        Returns
        -------
        list[float]
            One dimensionless score per holdout observation, in training standard
            deviations.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def johansen(self) -> _wire.JohansenTest | None:
        """System training tests, present for three or more securities only.

        Returns
        -------
        _wire.JohansenTest | None
            Training system test, or None for a pair. Fixed study weights leave this
            test unchanged.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def spec(self) -> _wire.SpreadStudySpec:
        """Fitted column order, evaluation dates, split and settings.

        Returns
        -------
        _wire.SpreadStudySpec
            Input labels, period order, training boundary and any supplied hedge
            override.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def training_mean(self) -> float:
        """Arithmetic mean of training spread levels.

        Returns
        -------
        float
            Frozen center in spread units used to score each later observation.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def training_spread(self) -> list[float]:
        """In-sample hedge values in spread units, before centering.

        Returns
        -------
        list[float]
            One level per training date under the weights used in both segments.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def training_std(self) -> float:
        """Population standard deviation of training spread levels.

        Returns
        -------
        float
            Frozen scale in spread units using the training count as divisor for
            variance.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def weights(self) -> list[float]:
        """Hedge vector in input column order, fixed for the entire study.

        Returns
        -------
        list[float]
            One exposure per security. Explicit weights override the estimated relation
            for both spread paths.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> SpreadStudyPlots:
        """Compare the training and holdout spread paths.

        Returns
        -------
        SpreadStudyPlots
            Callable chart helper bound to this result. Use spread_zscore for
            deviations in training standard deviations.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export training and holdout spreads with holdout z-scores by period.

        Returns
        -------
        ArrowTable
            One row per input period with the spread level. Only holdout rows have a
            z-score, computed using training moments.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export training and holdout spreads with holdout z-scores by period.

        Returns
        -------
        pd.DataFrame
            One row per input period with the spread level. Only holdout rows have a
            z-score, computed using training moments.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export training and holdout spreads with holdout z-scores by period.

        Returns
        -------
        pl.DataFrame
            One row per input period with the spread level. Only holdout rows have a
            z-score, computed using training moments.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export training and holdout spreads with holdout z-scores by period.

        Returns
        -------
        pyarrow.Table
            One row per input period with the spread level. Only holdout rows have a
            z-score, computed using training moments.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pyarrow package is unavailable.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class RiskReplay(_FactoryOnly):
    """Dated risk forecasts, evaluation sample and coverage diagnostics.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> record = json.loads(econ.schema.get("risk_replay.schema.json"))["examples"][0]
    >>> result = econ.RiskReplay.from_json(json.dumps(record))
    >>> result.failed == record["failed"]
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this RiskReplay to its native JSON representation.

        Returns
        -------
        str
            Compact JSON of the full result, including fields outside the table.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> RiskReplay:
        """Restore the native RiskReplay from JSON.

        Parameters
        ----------
        json : str
            JSON text from this type’s ``to_json``, preserving field names, nesting
            and array order. Pass the result object itself as text, without a
            surrounding schema or examples array.

        Returns
        -------
        RiskReplay
            A new immutable result decoded from the supplied fields. Restoration
            checks the serialized structure without repeating the estimation.

        Raises
        ------
        TypeError
            The argument is not a string.
        ValueError
            If the JSON is malformed or does not meet the RiskReplay contract.

        Examples
        --------
        >>> from finstack_quant.econ import RiskReplay
        >>> try:
        ...     RiskReplay.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def backtest(self) -> _wire.RiskBacktest | None:
        """Backtest on successful forecasts, absent if none succeeded.

        Returns
        -------
        _wire.RiskBacktest | None
            Coverage diagnostics for matched forecasts, or None when all attempts
            failed. Failures interrupt transitions.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def failed(self) -> int:
        """Number of missing or failed forecasts.

        Returns
        -------
        int
            Count of scheduled targets lacking a usable quantile, including omitted
            submissions.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def forecasts(self) -> list[_wire.RiskAttempt]:
        """Chronological target records including failures.

        Returns
        -------
        list[_wire.RiskAttempt]
            One attempt per target after warm-up, with signed outcomes and forecasts in
            decimal return or P&L units.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> RiskReplayPlots:
        """Compare outcomes with lower-tail risk forecasts.

        Returns
        -------
        RiskReplayPlots
            Callable chart helper bound to this result. The chart uses signed value at
            risk and expected shortfall.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export realizations and tail-risk forecasts by period including failed attempts.

        Returns
        -------
        ArrowTable
            One row per scheduled period. Realizations, VaR and ES use signed outcome
            units. A missing forecast leaves the breach indicator missing and records a
            failure reason.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export realizations and tail-risk forecasts by period including failed attempts.

        Returns
        -------
        pd.DataFrame
            One row per scheduled period. Realizations, VaR and ES use signed outcome
            units. A missing forecast leaves the breach indicator missing and records a
            failure reason.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export realizations and tail-risk forecasts by period including failed attempts.

        Returns
        -------
        pl.DataFrame
            One row per scheduled period. Realizations, VaR and ES use signed outcome
            units. A missing forecast leaves the breach indicator missing and records a
            failure reason.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export realizations and tail-risk forecasts by period including failed attempts.

        Returns
        -------
        pyarrow.Table
            One row per scheduled period. Realizations, VaR and ES use signed outcome
            units. A missing forecast leaves the breach indicator missing and records a
            failure reason.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pyarrow package is unavailable.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class ForecastSummary(_FactoryOnly):
    """Accuracy and paired losses for a single series at one horizon.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> record = json.loads(econ.schema.get("forecast_evaluation.schema.json"))["examples"][0]["summaries"][0]
    >>> result = econ.ForecastSummary.from_json(json.dumps(record))
    >>> result.issuer == record["issuer"]
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this ForecastSummary to its native JSON representation.

        Returns
        -------
        str
            Compact JSON of the full result, including fields outside the table.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ForecastSummary:
        """Restore the native ForecastSummary from JSON.

        Parameters
        ----------
        json : str
            JSON text from this type’s ``to_json``, preserving field names, nesting
            and array order. Pass the result object itself as text, without a
            surrounding schema or examples array.

        Returns
        -------
        ForecastSummary
            A new immutable result decoded from the supplied fields. Restoration
            checks the serialized structure without repeating the estimation.

        Raises
        ------
        TypeError
            The argument is not a string.
        ValueError
            If the JSON is malformed or does not meet the ForecastSummary contract.

        Examples
        --------
        >>> from finstack_quant.econ import ForecastSummary
        >>> try:
        ...     ForecastSummary.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def cohort(self) -> str:
        """Comparable group used for equal-issuer aggregation.

        Returns
        -------
        str
            Group identifier linking this issuer to comparable series for pooled
            reporting.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def comparisons(self) -> list[_wire.ForecastComparison]:
        """Every unordered pair in model-list order, empty without matched observations.

        Returns
        -------
        list[_wire.ForecastComparison]
            Paired loss contrasts on the common sample. A negative first-minus-second
            loss favors the first model.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def excluded(self) -> int:
        """Candidate origin-vintage sets excluded from the common sample.

        Returns
        -------
        int
            Number of scheduled comparisons omitted from this group’s scores.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def horizon(self) -> int:
        """Number of calendar periods ahead.

        Returns
        -------
        int
            Target fiscal ordinal minus origin ordinal, which can differ from reporting
            depth.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def inference_unavailable(self) -> str | None:
        """Reason fiscal-grid inference is suppressed, when applicable.

        Returns
        -------
        str | None
            Explanation for missing group-level inference, or None when the common grid
            permits it.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def issuer(self) -> str:
        """Entity for this group of forecast errors.

        Returns
        -------
        str
            Issuer identifier shared by all scheduled comparisons in this summary.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def lag_pairs(self) -> list[int]:
        """Exact pair counts from lag zero through tested depth minus one, empty without eligible tests.

        Returns
        -------
        list[int]
            Counts of observed fiscal pairs by exact lag. Gaps reduce support without
            shortening elapsed time.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def matched(self) -> int:
        """Origins with all named predictions and an available actual.

        Returns
        -------
        int
            Number of comparisons contributing one point forecast per model to the
            scores.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def policy(self) -> _wire.ReleasePolicy:
        """Actual revision rule applied to this group.

        Returns
        -------
        _wire.ReleasePolicy
            Rule selecting which published outcome is used when revisions exist.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def post_close(self) -> bool:
        """Whether the group consists of post-close estimates.

        Returns
        -------
        bool
            True for estimates made after the target period closed.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def scenario(self) -> str:
        """Scenario name, separating conditional paths from baseline forecasts.

        Returns
        -------
        str
            Path label shared by the compared predictions in this group.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def scores(self) -> dict[str, _wire.ForecastScore]:
        """Accuracy and calibration keyed by model name, empty without matched observations.

        Returns
        -------
        dict[str, _wire.ForecastScore]
            Model records with bias, MAE and RMSE in target units. Coverage is a
            fraction where available.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def slot(self) -> str:
        """Recurring update label.

        Returns
        -------
        str
            Decision slot used to distinguish multiple updates for the same target
            realization.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def target(self) -> str:
        """Series identifier. Scores never pool dissimilar targets or units.

        Returns
        -------
        str
            Series name identifying the common forecast quantity within this group.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def tested_depth(self) -> int | None:
        """Verified common reporting depth used for testing, absent when unsupported.

        Returns
        -------
        int | None
            Shared reporting depth in fiscal periods, or None when the required support
            is missing.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def unit(self) -> str:
        """Unit of forecast and actual on this reporting basis.

        Returns
        -------
        str
            Measurement scale for predictions, actuals and signed errors in this group.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> ForecastSummaryPlots:
        """Compare signed bias, MAE and RMSE across models.

        Returns
        -------
        ForecastSummaryPlots
            Callable chart helper bound to this result. Use quantile_calibration to
            inspect predictive quantile coverage.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export accuracy by model in target units with fractional coverage.

        Returns
        -------
        ArrowTable
            One row per scored model in name order with forecast-minus-actual bias, MAE
            and RMSE in target units. Coverage is missing without intervals.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export accuracy by model in target units with fractional coverage.

        Returns
        -------
        pd.DataFrame
            One row per scored model in name order with forecast-minus-actual bias, MAE
            and RMSE in target units. Coverage is missing without intervals.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export accuracy by model in target units with fractional coverage.

        Returns
        -------
        pl.DataFrame
            One row per scored model in name order with forecast-minus-actual bias, MAE
            and RMSE in target units. Coverage is missing without intervals.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export accuracy by model in target units with fractional coverage.

        Returns
        -------
        pyarrow.Table
            One row per scored model in name order with forecast-minus-actual bias, MAE
            and RMSE in target units. Coverage is missing without intervals.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pyarrow package is unavailable.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class SignalHorizon(_FactoryOnly):
    """Signal evidence over one holding period, using all available decisions at that horizon.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> record = json.loads(econ.schema.get("evaluate_signals_fit.schema.json"))["examples"][0]["horizons"][0]
    >>> result = econ.SignalHorizon.from_json(json.dumps(record))
    >>> result.horizon == record["horizon"]
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this SignalHorizon to its native JSON representation.

        Returns
        -------
        str
            Compact JSON text containing the horizon, outcomes, study and premia.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> SignalHorizon:
        """Restore the native SignalHorizon from JSON.

        Parameters
        ----------
        json : str
            JSON text from this type’s ``to_json``, preserving field names, nesting
            and array order. Pass the result object itself as text, without a
            surrounding schema or examples array.

        Returns
        -------
        SignalHorizon
            A new immutable result decoded from the supplied fields. Restoration
            checks the serialized structure without repeating the estimation.

        Raises
        ------
        TypeError
            The argument is not a string.
        ValueError
            If the JSON is malformed or does not meet the SignalHorizon contract.

        Examples
        --------
        >>> from finstack_quant.econ import SignalHorizon
        >>> try:
        ...     SignalHorizon.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def horizon(self) -> int:
        """Number of periods held after entry.

        Returns
        -------
        int
            Holding length in observation periods, excluding the entry delay.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def outcomes(self) -> list[_wire.SignalOutcome]:
        """Outcomes by decision, security and requested delay, including unusable rows.

        Returns
        -------
        list[_wire.SignalOutcome]
            Records with realized returns or reasons for exclusion from the horizon
            sample.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def premia(self) -> _wire.FamaMacBethFit:
        """Intercept and all characteristic slopes on complete excess-return rows.

        Returns
        -------
        _wire.FamaMacBethFit
            Fama–MacBeth results by entry delay, with coefficient inference across
            decision dates.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def study(self) -> SignalStudy:
        """Correlations and quantile returns based on arithmetic excess returns.

        Returns
        -------
        SignalStudy
            Delay-specific evidence computed on the available sample for this holding
            length.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> SignalHorizonPlots:
        """Track one cross-sectional coefficient by decision date.

        Returns
        -------
        SignalHorizonPlots
            Callable chart helper bound to this result. The chart uses the supported
            dates for this holding length.

        Notes
        -----
        This accessor does not raise.
        """
        ...

class EvaluateSignalsFit(_FactoryOnly):
    """Correlations, bucket returns and slopes by horizon. Terminal proceeds earn cash after exit. Arithmetic excess returns can fall below -1.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> record = json.loads(econ.schema.get("evaluate_signals_fit.schema.json"))["examples"][0]
    >>> result = econ.EvaluateSignalsFit.from_json(json.dumps(record))
    >>> result.benchmark == record["benchmark"]
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this EvaluateSignalsFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON of the full result, including fields outside the table.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> EvaluateSignalsFit:
        """Restore the native EvaluateSignalsFit from JSON.

        Parameters
        ----------
        json : str
            JSON text from this type’s ``to_json``, preserving field names, nesting
            and array order. Pass the result object itself as text, without a
            surrounding schema or examples array.

        Returns
        -------
        EvaluateSignalsFit
            A new immutable result decoded from the supplied fields. Restoration
            checks the serialized structure without repeating the estimation.

        Raises
        ------
        TypeError
            The argument is not a string.
        ValueError
            If the JSON is malformed or does not meet the EvaluateSignalsFit contract.

        Examples
        --------
        >>> from finstack_quant.econ import EvaluateSignalsFit
        >>> try:
        ...     EvaluateSignalsFit.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def as_of(self) -> int:
        """Scoring period used to select returns and exits.

        Returns
        -------
        int
            Inclusive observation cutoff for this historical evaluation.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def benchmark(self) -> str:
        """Benchmark series used throughout.

        Returns
        -------
        str
            Identifier of the comparison return series used to calculate excess
            returns.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def cash(self) -> str:
        """Cash series used after terminal proceeds are received.

        Returns
        -------
        str
            Identifier of the reinvestment series for proceeds before the scheduled
            horizon ends.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def exclusions(self) -> list[_wire.SignalExclusion]:
        """Unselected signal releases, common to every horizon.

        Returns
        -------
        list[_wire.SignalExclusion]
            Release records with reasons for omission before constructing horizon-
            specific outcomes.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def horizons(self) -> list[SignalHorizon]:
        """Horizon-specific samples and estimates in requested order.

        Returns
        -------
        list[SignalHorizon]
            One result per requested holding length. Different horizons can have
            different usable outcomes.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> EvaluateSignalsFitPlots:
        """Compare average cross-sectional coefficients across horizons.

        Returns
        -------
        EvaluateSignalsFitPlots
            Callable chart helper bound to this result. The chart includes pointwise
            intervals when available.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export signal returns by holding horizon and entry delay.

        Returns
        -------
        ArrowTable
            One row per requested horizon and ascending entry delay. Correlations and
            decimal excess returns are date averages. Unavailable estimates are
            missing.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export signal returns by holding horizon and entry delay.

        Returns
        -------
        pd.DataFrame
            One row per requested horizon and ascending entry delay. Correlations and
            decimal excess returns are date averages. Unavailable estimates are
            missing.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export signal returns by holding horizon and entry delay.

        Returns
        -------
        pl.DataFrame
            One row per requested horizon and ascending entry delay. Correlations and
            decimal excess returns are date averages. Unavailable estimates are
            missing.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export signal returns by holding horizon and entry delay.

        Returns
        -------
        pyarrow.Table
            One row per requested horizon and ascending entry delay. Correlations and
            decimal excess returns are date averages. Unavailable estimates are
            missing.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pyarrow package is unavailable.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
