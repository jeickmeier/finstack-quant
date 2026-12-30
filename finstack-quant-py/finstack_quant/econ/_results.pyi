"""Typed econometric estimates with native table projections and optional charts."""

from __future__ import annotations

from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable
from finstack_quant._wire import econ as _wire
from finstack_quant.reporting.accessors import (
    LinearFitPlots,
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
    >>> isinstance(result, econ.LinearFit)
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this LinearFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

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
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        LinearFit
            The restored typed value.

        Raises
        ------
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
            The stored cluster count from the native result.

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
            The stored coefficients from the native result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def cooks_distance(self) -> list[float | None] | None:
        """Cook's distances for linear fits, absent for a unit leverage or zero residual scale.

        Returns
        -------
        list[float | None] | None
            The stored cooks distance from the native result.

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
            The stored covariance from the native result.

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
            The stored cutoff from the native result.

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
            The stored design from the native result.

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
            The stored intersection count from the native result.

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
            The stored level from the native result.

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
            The stored leverage from the native result.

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
            The stored lower from the native result.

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
            The stored method from the native result.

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
            The stored n obs from the native result.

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
            The stored names from the native result.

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
            The stored negligible residuals from the native result.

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
            The stored other cluster count from the native result.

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
            The stored p values from the native result.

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
            The stored rank from the native result.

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
            The stored reference df from the native result.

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
            The stored residual df from the native result.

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
            The stored residuals from the native result.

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
            The stored rows from the native result.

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
            The stored rss from the native result.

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
            The stored statistics from the native result.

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
            The stored std errors from the native result.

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
            The stored upper from the native result.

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
            The stored warnings from the native result.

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
            The stored weighted from the native result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> LinearFitPlots:
        """Draw coefficients with the bound chart helper.

        Returns
        -------
        LinearFitPlots
            Chart helper bound to this result.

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
            A table of coefficient estimates and inference by term in native order.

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
            A table of coefficient estimates and inference by term in native order.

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
            A table of coefficient estimates and inference by term in native order.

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
            A table of coefficient estimates and inference by term in native order.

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

class IvFit(_FactoryOnly):
    """Instrumental-variable estimates, covariance and first-stage diagnostics.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> record = json.loads(econ.schema.get("iv_fit.schema.json"))["examples"][0]
    >>> result = econ.IvFit.from_json(json.dumps(record))
    >>> isinstance(result, econ.IvFit)
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this IvFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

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
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        IvFit
            The restored typed value.

        Raises
        ------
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
            The stored first stage from the native result.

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
            The stored fit from the native result.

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
            The stored panel from the native result.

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
            The stored partial r squared from the native result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> IvFitPlots:
        """Draw instrumental-variable estimates with pointwise intervals.

        Returns
        -------
        IvFitPlots
            Chart helper bound to this result.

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
            A table of coefficient estimates and inference by term in native order.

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
            A table of coefficient estimates and inference by term in native order.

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
            A table of coefficient estimates and inference by term in native order.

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
            A table of coefficient estimates and inference by term in native order.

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
    >>> isinstance(result, econ.FeFit)
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this FeFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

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
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        FeFit
            The restored typed value.

        Raises
        ------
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
            The stored entities from the native result.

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
            The stored fit from the native result.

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
            The stored panel from the native result.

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
            The stored periods from the native result.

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
            The stored residual tolerances from the native result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> FeFitPlots:
        """Draw fixed-effects estimates or inspect residuals by entity.

        Returns
        -------
        FeFitPlots
            Chart helper bound to this result.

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
            A table of coefficient estimates and inference by term in native order.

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
            A table of coefficient estimates and inference by term in native order.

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
            A table of coefficient estimates and inference by term in native order.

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
            A table of coefficient estimates and inference by term in native order.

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
    >>> isinstance(result, econ.RollingFit)
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this RollingFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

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
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        RollingFit
            The restored typed value.

        Raises
        ------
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
            The stored coefficients from the native result.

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
            The stored end periods from the native result.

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
            The stored level from the native result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def lower(self) -> list[list[float | None]]:
        """Lower pointwise confidence limits, null for unresolved variance.

        Returns
        -------
        list[list[float | None]]
            The stored lower from the native result.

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
            The stored names from the native result.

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
            The stored std errors from the native result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def upper(self) -> list[list[float | None]]:
        """Upper pointwise confidence limits, null for unresolved variance.

        Returns
        -------
        list[list[float | None]]
            The stored upper from the native result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> RollingFitPlots:
        """Draw rolling coefficient with the bound chart helper.

        Returns
        -------
        RollingFitPlots
            Chart helper bound to this result.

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
            A table of coefficient estimates by window end period in original units in native order.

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
            A table of coefficient estimates by window end period in original units in native order.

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
            A table of coefficient estimates by window end period in original units in native order.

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
            A table of coefficient estimates by window end period in original units in native order.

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
    >>> isinstance(result, econ.CorrelogramFit)
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this CorrelogramFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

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
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        CorrelogramFit
            The restored typed value.

        Raises
        ------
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
            The stored acf from the native result.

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
            The stored autocovariance from the native result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def bandwidth(self) -> int:
        """Maximum included lag in the long-run covariance.

        Returns
        -------
        int
            The stored bandwidth from the native result.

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
            The stored cross correlation from the native result.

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
            The stored demean from the native result.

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
            The stored df from the native result.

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
            The stored kernel from the native result.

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
            The stored ljung box from the native result.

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
            The stored long run covariance from the native result.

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
            The stored n obs from the native result.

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
            The stored p value from the native result.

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
            The stored pacf from the native result.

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
            The stored pair counts from the native result.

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
            The stored unavailable from the native result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> CorrelogramFitPlots:
        """Draw correlogram with the bound chart helper.

        Returns
        -------
        CorrelogramFitPlots
            Chart helper bound to this result.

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
            A table of pair counts, covariance and correlations by calendar lag including zero in native order.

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
            A table of pair counts, covariance and correlations by calendar lag including zero in native order.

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
            A table of pair counts, covariance and correlations by calendar lag including zero in native order.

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
            A table of pair counts, covariance and correlations by calendar lag including zero in native order.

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
    >>> isinstance(result, econ.DidFit)
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this DidFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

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
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        DidFit
            The restored typed value.

        Raises
        ------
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
            The stored cells from the native result.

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
            The stored controls from the native result.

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
            The stored covariance from the native result.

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
            The stored events from the native result.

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
            The stored level from the native result.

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
            The stored names from the native result.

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
            The stored observations from the native result.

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
            The stored simple from the native result.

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
            The stored units from the native result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> DidFitPlots:
        """Draw event study with the bound chart helper.

        Returns
        -------
        DidFitPlots
            Chart helper bound to this result.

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
            A table of event-time contrasts with nullable uncertainty in outcome units in native order.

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
            A table of event-time contrasts with nullable uncertainty in outcome units in native order.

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
            A table of event-time contrasts with nullable uncertainty in outcome units in native order.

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
            A table of event-time contrasts with nullable uncertainty in outcome units in native order.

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
    >>> isinstance(result, econ.GarchFit)
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this GarchFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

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
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        GarchFit
            The restored typed value.

        Raises
        ------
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
            The stored alpha from the native result.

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
            The stored beta from the native result.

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
            The stored gamma from the native result.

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
            The stored iterations from the native result.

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
            The stored log likelihood from the native result.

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
            The stored mean from the native result.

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
            The stored n obs from the native result.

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
            The stored names from the native result.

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
            The stored next variance from the native result.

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
            The stored nu from the native result.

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
            The stored omega from the native result.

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
            The stored persistence from the native result.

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
            The stored spec from the native result.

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
            The stored standardized residuals from the native result.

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
            The stored std errors from the native result.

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
            The stored variance from the native result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> GarchFitPlots:
        """Draw conditional variance with the bound chart helper.

        Returns
        -------
        GarchFitPlots
            Chart helper bound to this result.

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
            A table of in-sample conditional variances and standardized residuals by observation in native order.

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
            A table of in-sample conditional variances and standardized residuals by observation in native order.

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
            A table of in-sample conditional variances and standardized residuals by observation in native order.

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
            A table of in-sample conditional variances and standardized residuals by observation in native order.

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
    >>> isinstance(result, econ.RegimeFit)
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this RegimeFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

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
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        RegimeFit
            The restored typed value.

        Raises
        ------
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
            The stored coefficients from the native result.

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
            The stored durations from the native result.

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
            The stored filtered from the native result.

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
            The stored first from the native result.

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
            The stored iterations from the native result.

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
            The stored log likelihood from the native result.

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
            The stored means from the native result.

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
            The stored predicted from the native result.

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
            The stored smoothed from the native result.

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
            The stored terms from the native result.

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
            The stored train rows from the native result.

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
            The stored transition from the native result.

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
            The stored variances from the native result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> RegimeFitPlots:
        """Draw regime probability with the bound chart helper.

        Returns
        -------
        RegimeFitPlots
            Chart helper bound to this result.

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
            A table of two-state probabilities by zero-based modeled row in native order.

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
            A table of two-state probabilities by zero-based modeled row in native order.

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
            A table of two-state probabilities by zero-based modeled row in native order.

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
            A table of two-state probabilities by zero-based modeled row in native order.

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
    >>> isinstance(result, econ.PcaFit)
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this PcaFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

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
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        PcaFit
            The restored typed value.

        Raises
        ------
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
            The stored center offsets from the native result.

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
            The stored center origins from the native result.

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
            The stored components from the native result.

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
            The stored eigenvalues from the native result.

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
            The stored explained variance from the native result.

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
            The stored loadings from the native result.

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
            The stored means from the native result.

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
            The stored n obs from the native result.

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
            The stored names from the native result.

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
            The stored rank from the native result.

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
            The stored residuals from the native result.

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
            The stored scales from the native result.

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
            The stored scores from the native result.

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
            The stored singular values from the native result.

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
            The stored standardize from the native result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> PcaFitPlots:
        """Draw pca scree with the bound chart helper.

        Returns
        -------
        PcaFitPlots
            Chart helper bound to this result.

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
            A table of principal component loadings by original series in native order.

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
            A table of principal component loadings by original series in native order.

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
            A table of principal component loadings by original series in native order.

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
            A table of principal component loadings by original series in native order.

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
    """Conditional moments in chronological order. Means use the original units

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> record = json.loads(econ.schema.get("kalman_fit.schema.json"))["examples"][0]
    >>> result = econ.KalmanFit.from_json(json.dumps(record))
    >>> isinstance(result, econ.KalmanFit)
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this KalmanFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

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
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        KalmanFit
            The restored typed value.

        Raises
        ------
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
            The stored filtered covariance from the native result.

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
            The stored filtered mean from the native result.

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
            The stored forecast covariance from the native result.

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
            The stored forecast mean from the native result.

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
            The stored log likelihood from the native result.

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
            The stored observed from the native result.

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
            The stored periods from the native result.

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
            The stored predicted covariance from the native result.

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
            The stored predicted mean from the native result.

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
            The stored series from the native result.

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
            The stored smoothed covariance from the native result.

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
            The stored smoothed mean from the native result.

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
            The stored states from the native result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> KalmanFitPlots:
        """Draw kalman state with the bound chart helper.

        Returns
        -------
        KalmanFitPlots
            Chart helper bound to this result.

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
            A table of predicted, filtered and smoothed means by zero-based period and state in native order.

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
            A table of predicted, filtered and smoothed means by zero-based period and state in native order.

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
            A table of predicted, filtered and smoothed means by zero-based period and state in native order.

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
            A table of predicted, filtered and smoothed means by zero-based period and state in native order.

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
    >>> isinstance(result, econ.ArimaFit)
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this ArimaFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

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
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        ArimaFit
            The restored typed value.

        Raises
        ------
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
            The stored aic from the native result.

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
            The stored ar radius from the native result.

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
            The stored bic from the native result.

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
            The stored bic by order from the native result.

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
            The stored coefficients from the native result.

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
            The stored forecast variance from the native result.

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
            The stored forecasts from the native result.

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
            The stored innovations from the native result.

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
            The stored iterations from the native result.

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
            The stored ma radius from the native result.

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
            The stored n obs from the native result.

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
            The stored p from the native result.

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
            The stored spec from the native result.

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
            The stored variance from the native result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> ArimaFitPlots:
        """Draw forecast path with the bound chart helper.

        Returns
        -------
        ArimaFitPlots
            Chart helper bound to this result.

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
            A table of forecasts and variances by one-based horizon in native order.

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
            A table of forecasts and variances by one-based horizon in native order.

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
            A table of forecasts and variances by one-based horizon in native order.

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
            A table of forecasts and variances by one-based horizon in native order.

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

    Examples
    --------
    >>> import json
    >>> from finstack_quant import econ
    >>> record = json.loads(econ.schema.get("var_fit.schema.json"))["examples"][0]
    >>> result = econ.VarFit.from_json(json.dumps(record))
    >>> isinstance(result, econ.VarFit)
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this VarFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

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
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        VarFit
            The restored typed value.

        Raises
        ------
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
            The stored coefficients from the native result.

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
            The stored covariance from the native result.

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
            The stored deterministic from the native result.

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
            The stored fevd from the native result.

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
            The stored fitted from the native result.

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
            The stored forecast covariance from the native result.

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
            The stored forecasts from the native result.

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
            The stored granger from the native result.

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
            The stored history from the native result.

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
            The stored initial from the native result.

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
            The stored innovations from the native result.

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
            The stored irf from the native result.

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
            The stored n obs from the native result.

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
            The stored shocks from the native result.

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
            The stored spec from the native result.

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
            The stored spectral radius from the native result.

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
            The stored stable from the native result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> VarFitPlots:
        """Draw forecast path with the bound chart helper.

        Returns
        -------
        VarFitPlots
            Chart helper bound to this result.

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
            A table of forecast error variance shares by horizon, response and shock in native order.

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
            A table of forecast error variance shares by horizon, response and shock in native order.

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
            A table of forecast error variance shares by horizon, response and shock in native order.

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
            A table of forecast error variance shares by horizon, response and shock in native order.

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
    >>> isinstance(result, econ.ForecastEvaluation)
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this ForecastEvaluation to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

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
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        ForecastEvaluation
            The restored typed value.

        Raises
        ------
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
            The stored as of from the native result.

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
            The stored bootstrap from the native result.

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
            The stored cohorts from the native result.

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
            The stored counts from the native result.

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
            The stored excluded from the native result.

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
            The stored loss from the native result.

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
            The stored matched from the native result.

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
            The stored models from the native result.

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
            The stored policy from the native result.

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
            The stored rows from the native result.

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
            The stored summaries from the native result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_errors_table(self) -> ArrowTable:
        """Export scored errors and missing attempts by schedule and model.

        Returns
        -------
        ArrowTable
            Signed prediction errors in target units, with exclusion and failure reasons.

        Raises
        ------
        ValueError
            The scheduled comparison rows cannot form a rectangular table.
        """
        ...

    @property
    def plot(self) -> ForecastEvaluationPlots:
        """Draw scored forecast errors by scheduled period and model.

        Returns
        -------
        ForecastEvaluationPlots
            Chart helper bound to this result.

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
            A table of accuracy metrics per comparison summary and model in native order.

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
            A table of accuracy metrics per comparison summary and model in native order.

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
            A table of accuracy metrics per comparison summary and model in native order.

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
            A table of accuracy metrics per comparison summary and model in native order.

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
    >>> isinstance(result, econ.ForecastExplanation)
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this ForecastExplanation to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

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
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        ForecastExplanation
            The restored typed value.

        Raises
        ------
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
            The stored contributions from the native result.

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
            The stored decision from the native result.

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
            The stored error from the native result.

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
            The stored forecast from the native result.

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
            The stored period from the native result.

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
            The stored target from the native result.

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
            The stored update from the native result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> ForecastExplanationPlots:
        """Draw forecast revision with the bound chart helper.

        Returns
        -------
        ForecastExplanationPlots
            Chart helper bound to this result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export forecast changes by component.

        Returns
        -------
        ArrowTable
            A table of forecast changes by component in native order.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export forecast changes by component.

        Returns
        -------
        pd.DataFrame
            A table of forecast changes by component in native order.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export forecast changes by component.

        Returns
        -------
        pl.DataFrame
            A table of forecast changes by component in native order.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export forecast changes by component.

        Returns
        -------
        pyarrow.Table
            A table of forecast changes by component in native order.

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
    >>> isinstance(result, econ.DecompositionFit)
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this DecompositionFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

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
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        DecompositionFit
            The restored typed value.

        Raises
        ------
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
            The stored base output from the native result.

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
            The stored change from the native result.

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
            The stored current output from the native result.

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
            The stored destination from the native result.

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
            The stored factors from the native result.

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
            The stored final demand from the native result.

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
            The stored level from the native result.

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
            The stored method from the native result.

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
            The stored mix from the native result.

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
            The stored residual from the native result.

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
            The stored sectors from the native result.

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
            The stored technology from the native result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> DecompositionFitPlots:
        """Draw output decomposition with the bound chart helper.

        Returns
        -------
        DecompositionFitPlots
            Chart helper bound to this result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export output levels and contributions by sector in output units.

        Returns
        -------
        ArrowTable
            A table of output levels and contributions by sector in output units in native order.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export output levels and contributions by sector in output units.

        Returns
        -------
        pd.DataFrame
            A table of output levels and contributions by sector in output units in native order.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional pandas package is unavailable.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export output levels and contributions by sector in output units.

        Returns
        -------
        pl.DataFrame
            A table of output levels and contributions by sector in output units in native order.

        Raises
        ------
        ValueError
            The stored fields cannot form a rectangular table.
        ImportError
            The optional polars package is unavailable.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export output levels and contributions by sector in output units.

        Returns
        -------
        pyarrow.Table
            A table of output levels and contributions by sector in output units in native order.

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
    >>> isinstance(result, econ.SignalStudy)
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this SignalStudy to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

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
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        SignalStudy
            The restored typed value.

        Raises
        ------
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
            The stored delays from the native result.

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
            The stored horizon from the native result.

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
            The stored spec from the native result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> SignalStudyPlots:
        """Draw information coefficient with the bound chart helper.

        Returns
        -------
        SignalStudyPlots
            Chart helper bound to this result.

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
            A table of signal diagnostics by entry delay in native order.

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
            A table of signal diagnostics by entry delay in native order.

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
            A table of signal diagnostics by entry delay in native order.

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
            A table of signal diagnostics by entry delay in native order.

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
    >>> isinstance(result, econ.SpreadStudy)
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this SpreadStudy to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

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
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        SpreadStudy
            The restored typed value.

        Raises
        ------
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
            The stored engle granger from the native result.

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
            The stored holdout from the native result.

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
            The stored holdout spread from the native result.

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
            The stored holdout z scores from the native result.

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
            The stored johansen from the native result.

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
            The stored spec from the native result.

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
            The stored training mean from the native result.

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
            The stored training spread from the native result.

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
            The stored training std from the native result.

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
            The stored weights from the native result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> SpreadStudyPlots:
        """Draw spread history with the bound chart helper.

        Returns
        -------
        SpreadStudyPlots
            Chart helper bound to this result.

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
            A table of training and holdout spreads with holdout z-scores by period in native order.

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
            A table of training and holdout spreads with holdout z-scores by period in native order.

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
            A table of training and holdout spreads with holdout z-scores by period in native order.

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
            A table of training and holdout spreads with holdout z-scores by period in native order.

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
    >>> isinstance(result, econ.RiskReplay)
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this RiskReplay to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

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
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        RiskReplay
            The restored typed value.

        Raises
        ------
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
            The stored backtest from the native result.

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
            The stored failed from the native result.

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
            The stored forecasts from the native result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> RiskReplayPlots:
        """Draw var backtest with the bound chart helper.

        Returns
        -------
        RiskReplayPlots
            Chart helper bound to this result.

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
            A table of realizations and tail-risk forecasts by period including failed attempts in native order.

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
            A table of realizations and tail-risk forecasts by period including failed attempts in native order.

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
            A table of realizations and tail-risk forecasts by period including failed attempts in native order.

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
            A table of realizations and tail-risk forecasts by period including failed attempts in native order.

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
    >>> isinstance(result, econ.ForecastSummary)
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this ForecastSummary to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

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
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        ForecastSummary
            The restored typed value.

        Raises
        ------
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
            The stored cohort from the native result.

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
            The stored comparisons from the native result.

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
            The stored excluded from the native result.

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
            The stored horizon from the native result.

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
            The stored inference unavailable from the native result.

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
            The stored issuer from the native result.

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
            The stored lag pairs from the native result.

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
            The stored matched from the native result.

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
            The stored policy from the native result.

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
            The stored post close from the native result.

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
            The stored scenario from the native result.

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
            The stored scores from the native result.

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
            The stored slot from the native result.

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
            The stored target from the native result.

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
            The stored tested depth from the native result.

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
            The stored unit from the native result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> ForecastSummaryPlots:
        """Draw forecast errors with the bound chart helper.

        Returns
        -------
        ForecastSummaryPlots
            Chart helper bound to this result.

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
            A table of accuracy by model in target units with fractional coverage in native order.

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
            A table of accuracy by model in target units with fractional coverage in native order.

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
            A table of accuracy by model in target units with fractional coverage in native order.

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
            A table of accuracy by model in target units with fractional coverage in native order.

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
    >>> isinstance(result, econ.SignalHorizon)
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this SignalHorizon to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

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
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        SignalHorizon
            The restored typed value.

        Raises
        ------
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
            The stored horizon from the native result.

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
            The stored outcomes from the native result.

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
            The stored premia from the native result.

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
            The stored study from the native result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> SignalHorizonPlots:
        """Draw cross-sectional coefficients by decision period.

        Returns
        -------
        SignalHorizonPlots
            Chart helper bound to this result.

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
    >>> isinstance(result, econ.EvaluateSignalsFit)
    True
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this EvaluateSignalsFit to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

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
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        EvaluateSignalsFit
            The restored typed value.

        Raises
        ------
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
            The stored as of from the native result.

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
            The stored benchmark from the native result.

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
            The stored cash from the native result.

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
            The stored exclusions from the native result.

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
            The stored horizons from the native result.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> EvaluateSignalsFitPlots:
        """Draw mean cross-sectional coefficients by holding horizon.

        Returns
        -------
        EvaluateSignalsFitPlots
            Chart helper bound to this result.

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
            A table of signal returns by holding horizon and entry delay in native order.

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
            A table of signal returns by holding horizon and entry delay in native order.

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
            A table of signal returns by holding horizon and entry delay in native order.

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
            A table of signal returns by holding horizon and entry delay in native order.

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
