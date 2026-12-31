"""
Dynamic term-structure model bindings: Diebold-Li and yield-curve PCA.

Typed wrappers over the Rust engines:

- :class:`YieldPanel` — dated yield matrix (rows = dates, columns = tenors).
- :class:`DieboldLi` / :class:`FactorTimeSeries` / :class:`YieldForecast` —
  dynamic Nelson-Siegel factor extraction, VAR(1) dynamics and forecasting.
- :class:`YieldPca` / :class:`YieldPcaView` — PCA of yield changes and
  scenario shocks.

Yields are continuously compounded zero rates in decimal form (``0.045`` for
4.5%). Tenors are in years and the Diebold-Li decay ``lambda_`` is per year
(for example ``0.7308``, the years-equivalent of Diebold-Li's ``0.0609`` months
value).

Examples
--------
>>> from finstack_quant.models.rates.dtsm import nelson_siegel_yields
>>> len(nelson_siegel_yields(0.7308, (0.03, -0.01, 0.005), [1.0, 5.0, 10.0]))
3

"""

from __future__ import annotations

import datetime
from typing import Any, Sequence

import numpy as np
import numpy.typing as npt
import pandas as pd
import polars as pl

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable
from finstack_quant.reporting.accessors import YieldForecastPlots, YieldPcaPlots

__all__ = [
    "DieboldLi",
    "FactorTimeSeries",
    "YieldForecast",
    "YieldPanel",
    "YieldPca",
    "YieldPcaView",
    "nelson_siegel_yields",
]

class YieldPanel:
    """Panel of continuously compounded zero yields (rows = dates, columns = tenors).

    Parameters
    ----------
    tenors : Sequence[float]
        Tenor grid in years, strictly ascending and positive (length ``N``).
    yields : Sequence[Sequence[float]]
        ``yields[date_idx][tenor_idx]`` decimal zero rates (``T >= 2`` rows
        of ``N`` finite values).
    dates : Sequence[datetime.date | datetime.datetime | pandas.Timestamp | str] or None, default None
        Optional strictly increasing observation dates (length ``T``). ISO strings are accepted.

    Raises
    ------
    ValueError
        If the tenor grid is not strictly ascending and positive, the yield
        rows are empty/ragged/non-finite or do not match the tenor count,
        fewer than two observations are supplied, or ``dates`` has the wrong
        length or does not increase strictly.

    Examples
    --------
    >>> from finstack_quant.models.rates.dtsm import YieldPanel
    >>> panel = YieldPanel([1.0, 2.0], [[0.01, 0.02], [0.011, 0.021]], ["2025-01-01", "2025-01-02"])
    >>> (panel.num_dates, panel.num_tenors, panel.dates[0].isoformat())
    (2, 2, '2025-01-01')
    """

    def __init__(
        self,
        tenors: Sequence[float],
        yields: Sequence[Sequence[float]],
        dates: Sequence[Any] | None = None,
    ) -> None: ...
    @staticmethod
    def from_dataframe(
        df: pd.DataFrame | pl.DataFrame | Any,
        *,
        date_col: str | None = None,
    ) -> YieldPanel:
        """Build a panel from a DataFrame or Arrow table with tenor columns.

        Numeric column labels are years. All string labels use the same Rust
        parser for decimal years or tenors such as 6M or 2Y. Numeric separators
        such as ``1_0`` are invalid. Values are decimal zero rates.
        A pandas RangeIndex (or undated Polars/Arrow table without ``date_col``
        and without a unique date column) represents an undated panel. Any other
        index or selected date column must contain valid observation dates.

        Parameters
        ----------
        df : pandas.DataFrame | polars.DataFrame | Any
            Wide frame of yields (pandas ``DataFrame``, Polars ``DataFrame``,
            or Arrow table), one column per tenor (plus optional date column).
        date_col : str | None, optional
            Column holding observation dates. Auto-detects a unique Polars/Arrow
            date or datetime column when ``None``; optional for pandas
            ``DataFrame`` inputs to read dates from a column instead of the
            row index.

        Returns
        -------
        YieldPanel
            Validated panel.

        Raises
        ------
        KeyError
            If ``date_col`` is specified but not found in ``df``.
        TypeError
            If ``df`` is not a pandas/Polars DataFrame or Arrow table, or a
            column or date has an incompatible type.
        ValueError
            If a tenor, date, or yield is invalid, ``date_col`` cannot be
            resolved uniquely, or the panel fails validation.

        Examples
        --------
        >>> import pandas as pd
        >>> from finstack_quant.models.rates.dtsm import YieldPanel
        >>> df = pd.DataFrame(
        ...     {1.0: [0.01, 0.011], 2.0: [0.02, 0.021]}, index=pd.to_datetime(["2025-01-01", "2025-01-02"])
        ... )
        >>> YieldPanel.from_dataframe(df).tenors
        [1.0, 2.0]
        """
        ...

    @property
    def tenors(self) -> list[float]:
        """
        Maturities the panel's yields are observed at.

        Returns
        -------
        list[float]
            Tenors as year fractions in ascending order (``0.25`` is three months); one entry per column of :attr:`yields`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def dates(self) -> list[datetime.date] | None:
        """
        Calendar dates labelling the rows of the panel.

        Returns
        -------
        list[datetime.date] | None
            One :class:`datetime.date` per observation row in chronological order, or ``None`` when the panel was built without dates.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def yields(self) -> list[list[float]]:
        """
        Observed zero-rate surface backing the panel.

        Returns
        -------
        list[list[float]]
            ``yields[date_idx][tenor_idx]`` decimal zero rates (``0.045`` is 4.5%), with one row per observation date and one column per tenor.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def num_dates(self) -> int:
        """
        Row count of the yield panel.

        Returns
        -------
        int
            Number of observation dates ``T`` in the panel; the length of :attr:`yields`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def num_tenors(self) -> int:
        """
        Column count of the yield panel.

        Returns
        -------
        int
            Number of tenors ``N`` on the curve grid; the length of :attr:`tenors`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def yield_changes(self) -> list[list[float]]:
        """Return first differences of the yields (``T-1`` rows).

        Returns
        -------
        list[list[float]]
            ``changes[t][tenor] = yields[t+1][tenor] - yields[t][tenor]``.

        Raises
        ------
        RuntimeError
            If an adjacent difference exceeds the numerical range.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import YieldPanel
        >>> YieldPanel([1.0], [[0.01], [0.012]]).yield_changes()
        [[0.002]]
        """
        ...

    def to_numpy(self) -> npt.NDArray[np.float64]:
        """Copy the yield grid into a NumPy array with date rows and tenor columns.

        Returns
        -------
        numpy.ndarray
            A writable float64 array of shape (num_dates, num_tenors), with
            the same decimal zero rates and axis order as the panel. Editing
            the array leaves the panel unchanged.

        Notes
        -----
        This method does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Return the panel as an :class:`~finstack_quant.core.table.ArrowTable` with one column per tenor.

        Returns
        -------
        ArrowTable
            Includes leading ``date`` column (Date32) when dates are present.

        Raises
        ------
        ValueError
            If the result cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Return the panel as a pandas ``DataFrame`` with one column per tenor.

        Column names are formatted tenor strings matching :meth:`to_arrow` and
        :meth:`to_polars`.

        Returns
        -------
        pandas.DataFrame
            ``DatetimeIndex`` when dates are present, ``RangeIndex`` otherwise.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed in the environment.
        ValueError
            If the result cannot be converted to a pandas DataFrame.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import YieldPanel
        >>> YieldPanel([1.0, 2.0], [[0.01, 0.02], [0.011, 0.021]]).to_pandas().shape
        (2, 2)
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Return the panel as a Polars ``DataFrame`` with one column per tenor.

        Returns
        -------
        polars.DataFrame
            Includes leading ``date`` column when dates are present.

        Raises
        ------
        ImportError
            If ``polars`` is not installed in the environment.
        ValueError
            If the result cannot be converted to a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Return the panel as a ``pyarrow.Table`` with one column per tenor.

        Returns
        -------
        pyarrow.Table
            Includes leading ``date`` column (date32) when dates are present.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed in the environment.
        ValueError
            If the result cannot be converted to a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_json(self) -> str:
        """Serialize to the canonical JSON wire format.

        Returns
        -------
        str
            JSON document with ``yields``, ``tenors`` and ``dates``.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import YieldPanel
        >>> panel = YieldPanel([1.0], [[0.01], [0.012]])
        >>> YieldPanel.from_json(panel.to_json()).num_dates
        2
        """
        ...

    @staticmethod
    def from_json(json: str) -> YieldPanel:
        """Deserialize a panel produced by :meth:`to_json`.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        YieldPanel
            The reconstructed panel.

        Raises
        ------
        ValueError
            If the payload is malformed or violates the panel's observation,
            tenor, yield, or date-alignment requirements.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import YieldPanel
        >>> panel = YieldPanel([1.0], [[0.01], [0.012]])
        >>> YieldPanel.from_json(panel.to_json()).tenors
        [1.0]
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Reconstruct this value for ``pickle`` through its canonical JSON form.

        Returns
        -------
        tuple[Any, tuple[str]]
            The bound ``from_json`` reconstruction callable and its JSON payload.

        Raises
        ------
        ValueError
            If serialization fails or the JSON payload cannot reconstruct the
            stored value, including non-finite floats unsupported by its schema.
        """
        ...
    def __repr__(self) -> str: ...

class FactorTimeSeries(_FactoryOnly):
    """Time series of Nelson-Siegel factors extracted by :class:`DieboldLi`.

    ``level`` (beta1), ``slope`` (beta2) and ``curvature`` (beta3) are in
    decimal yield units, one value per observation date.

    Examples
    --------
    >>> from finstack_quant.models.rates.dtsm import DieboldLi, YieldPanel
    >>> panel = YieldPanel([1.0, 2.0, 5.0, 10.0], [[0.02, 0.025, 0.03, 0.035], [0.021, 0.026, 0.031, 0.036]])
    >>> fts = DieboldLi(0.7308).extract_factors(panel).factors
    >>> (len(fts.level), fts.num_dates)
    (2, 2)
    """

    @property
    def dates(self) -> list[datetime.date] | None:
        """
        Calendar dates labelling the extracted factor rows.

        Returns
        -------
        list[datetime.date] | None
            One :class:`datetime.date` per factor observation in chronological order, or ``None`` when the source panel carried no dates.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def level(self) -> list[float]:
        """
        Diebold-Li level factor through time.

        Returns
        -------
        list[float]
            ``beta1`` per observation date in decimal yield units; it is the long-run level the curve flattens to.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def slope(self) -> list[float]:
        """
        Diebold-Li slope factor through time.

        Returns
        -------
        list[float]
            ``beta2`` per observation date in decimal yield units; the short-minus-long spread, negative for an upward-sloping curve.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def curvature(self) -> list[float]:
        """
        Diebold-Li curvature factor through time.

        Returns
        -------
        list[float]
            ``beta3`` per observation date in decimal yield units; it governs the medium-tenor hump of the curve.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def factors(self) -> list[list[float]]:
        """
        All three Diebold-Li factors stacked by date.

        Returns
        -------
        list[list[float]]
            ``factors[date_idx] = [level, slope, curvature]`` in decimal yield units, one row per observation date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def residuals(self) -> list[list[float]]:
        """
        Cross-sectional fit errors of the factor extraction.

        Returns
        -------
        list[list[float]]
            ``residuals[date_idx][tenor_idx]`` in decimal yield units: observed minus fitted zero rate for each date and tenor.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def r_squared(self) -> list[float | None]:
        """Measure time-series fit at each tenor.

        Returns
        -------
        list[float | None]
            One score per tenor. Constant observations give ``None``. A negative
            score means the fitted yields have more squared error than the tenor mean.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def r_squared_avg(self) -> float | None:
        """Summarize the time-series fit across all tenors.

        Returns
        -------
        float | None
            Unweighted mean of the tenor scores, or ``None`` if any tenor is constant.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def num_dates(self) -> int:
        """
        Row count of the factor series.

        Returns
        -------
        int
            Number of dates for which factors were extracted; the length of :attr:`factors`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Return the extracted factors as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Columns ``level``, ``slope``, ``curvature`` (with leading ``date`` column when available).

        Raises
        ------
        ValueError
            If the result cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Return the factors as a pandas ``DataFrame`` with ``level``, ``slope``, ``curvature`` columns.

        Returns
        -------
        pandas.DataFrame
            ``DatetimeIndex`` when dates are available, ``RangeIndex`` otherwise.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed in the environment.
        ValueError
            If the result cannot be converted to a pandas DataFrame.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import DieboldLi, YieldPanel
        >>> panel = YieldPanel([1.0, 2.0, 5.0, 10.0], [[0.02, 0.025, 0.03, 0.035], [0.021, 0.026, 0.031, 0.036]])
        >>> fts = DieboldLi(0.7308).extract_factors(panel).factors
        >>> fts.to_pandas().columns.tolist()
        ['level', 'slope', 'curvature']
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Return the factors as a Polars ``DataFrame`` with ``level``, ``slope``, ``curvature`` columns.

        Returns
        -------
        polars.DataFrame
            Frame with leading ``date`` column when available.

        Raises
        ------
        ImportError
            If ``polars`` is not installed in the environment.
        ValueError
            If the result cannot be converted to a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Return the factors as a ``pyarrow.Table`` with ``level``, ``slope``, ``curvature`` columns.

        Returns
        -------
        pyarrow.Table
            Table with leading ``date`` column when available.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed in the environment.
        ValueError
            If the result cannot be converted to a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_json(self) -> str:
        """Serialize to the canonical JSON wire format.

        Returns
        -------
        str
            JSON document with dates, factor and residual matrices and R-squared.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import DieboldLi, FactorTimeSeries, YieldPanel
        >>> panel = YieldPanel([1.0, 2.0, 5.0, 10.0], [[0.02, 0.025, 0.03, 0.035], [0.021, 0.026, 0.031, 0.036]])
        >>> fts = DieboldLi(0.7308).extract_factors(panel).factors
        >>> FactorTimeSeries.from_json(fts.to_json()).num_dates
        2
        """
        ...

    @staticmethod
    def from_json(json: str) -> FactorTimeSeries:
        """Deserialize a factor series produced by :meth:`to_json`.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        FactorTimeSeries
            The reconstructed series.

        Raises
        ------
        ValueError
            If the payload is malformed or has non-finite values or misaligned
            factor, residual, date, or fit-statistic dimensions.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import DieboldLi, FactorTimeSeries, YieldPanel
        >>> panel = YieldPanel([1.0, 2.0, 5.0, 10.0], [[0.02, 0.025, 0.03, 0.035], [0.021, 0.026, 0.031, 0.036]])
        >>> fts = DieboldLi(0.7308).extract_factors(panel).factors
        >>> FactorTimeSeries.from_json(fts.to_json()).r_squared_avg == fts.r_squared_avg
        True
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Reconstruct this value for ``pickle`` through its canonical JSON form.

        Returns
        -------
        tuple[Any, tuple[str]]
            The bound ``from_json`` reconstruction callable and its JSON payload.

        Raises
        ------
        ValueError
            If serialization fails or the JSON payload cannot reconstruct the
            stored value, including non-finite floats unsupported by its schema.
        """
        ...
    def __repr__(self) -> str: ...

class DieboldLi:
    """Diebold-Li (2006) dynamic Nelson-Siegel model.

    Every fitting step returns a new model; instances are immutable.

    Parameters
    ----------
    lambda_ : float
        Finite positive decay in inverse maturity years. The monthly
        0.0609 in Diebold-Li corresponds to 0.7308 per year.

    Raises
    ------
    ValueError
        If ``lambda_`` is supplied but non-finite or not strictly positive.

    Examples
    --------
    >>> from finstack_quant.models.rates.dtsm import DieboldLi, YieldPanel
    >>> panel = YieldPanel(
    ...     [1.0, 2.0, 5.0, 10.0],
    ...     [
    ...         [0.022, 0.025, 0.032, 0.033],
    ...         [0.020, 0.027, 0.030, 0.037],
    ...         [0.023, 0.026, 0.033, 0.035],
    ...         [0.020, 0.025, 0.030, 0.035],
    ...         [0.021, 0.024, 0.031, 0.034],
    ...         [0.019, 0.026, 0.029, 0.036],
    ...     ],
    ... )
    >>> model = DieboldLi(0.7308).fit(panel, "indexed")
    >>> (model.lambda_, model.forecast(2).horizon)
    (0.7308, 2)
    """

    def __init__(self, lambda_: float) -> None: ...
    @property
    def lambda_(self) -> float:
        """
        Diebold-Li exponential decay parameter.

        Returns
        -------
        float
            ``lambda`` in inverse years, applied to tenors measured in years; it fixes where the curvature loading peaks (``0.7308`` peaks near 30 months). Named ``lambda_`` because ``lambda`` is a Python keyword.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def tenors(self) -> list[float]:
        """
        Tenor grid the model was last fitted on.

        Returns
        -------
        list[float]
            Tenors in years, in the order supplied to :meth:`extract_factors`; an empty list before any extraction has run.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def factors(self) -> FactorTimeSeries | None:
        """
        Factor series produced by the most recent extraction.

        Returns
        -------
        FactorTimeSeries | None
            The fitted :class:`FactorTimeSeries`, or ``None`` when :meth:`extract_factors` has not been called yet.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def phi(self) -> list[list[float]] | None:
        """
        Transition matrix of the fitted factor VAR(1).

        Returns
        -------
        list[list[float]] | None
            Row-major 3x3 coefficient matrix mapping this period's factor vector to the next, or ``None`` before :meth:`fit_var` has run.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def intercept(self) -> list[float] | None:
        """One-step affine intercept of the fitted VAR(1).

        Returns
        -------
        list[float] | None
            Decimal yield increments in level, slope and curvature order, or
            ``None`` before fitting. The conditional mean at the next step is
            ``intercept + phi @ last_factors``.

        Notes
        -----
        Reading the stored intercept does not raise.
        """
        ...

    @property
    def long_run_mean(self) -> list[float] | None:
        """Stationary mean of the fitted factor process.

        Returns
        -------
        list[float] | None
            Level, slope and curvature in decimal yields solving
            ``(I - phi) @ long_run_mean = intercept``, or ``None`` before fitting.

        Raises
        ------
        RuntimeError
            If the stationary mean cannot be represented. Forecasts use the
            affine transition independently of this solve.
        """
        ...

    @property
    def q_cov(self) -> list[list[float]] | None:
        """Innovation covariance of the fitted factor VAR(1).

        Returns
        -------
        list[list[float]] | None
            A 3 by 3 matrix of one-step residual cross-products divided by
            ``T - 5`` for T dates, in squared decimal yield units. May be singular.
            Returns ``None`` before fitting.

        Raises
        ------
        RuntimeError
            If the covariance cannot be represented from its triangular root.
        """
        ...

    def loading_matrix(self) -> list[list[float]]:
        """Return the Nelson-Siegel loading matrix (``N x 3``) for the recorded tenors.

        Returns
        -------
        list[list[float]]
            Rows ``[1, slope_loading, curvature_loading]`` per tenor.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import DieboldLi
        >>> DieboldLi(0.7308).loading_matrix()
        []
        """
        ...

    def extract_factors(self, panel: YieldPanel) -> DieboldLi:
        """Extract level/slope/curvature factors from ``panel`` via OLS.

        Parameters
        ----------
        panel : YieldPanel
            Yield panel with at least three tenors.

        Returns
        -------
        DieboldLi
            New model carrying ``factors`` and ``tenors`` with prior VAR state cleared;
            call ``fit_var`` before forecasting the replacement factors.

        Raises
        ------
        ValueError
            If the panel has fewer than three tenors or the loading matrix lacks rank.
        RuntimeError
            If the decomposition fails or coefficients are out of range.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import DieboldLi, YieldPanel
        >>> panel = YieldPanel([1.0, 2.0, 5.0, 10.0], [[0.02, 0.025, 0.03, 0.035], [0.021, 0.026, 0.031, 0.036]])
        >>> DieboldLi(0.7308).extract_factors(panel).factors.num_dates
        2
        """
        ...

    def fit_var(self, cadence: str) -> DieboldLi:
        """Fit VAR(1) dynamics to the extracted factors.

        Parameters
        ----------
        cadence : str
            Use ``indexed`` for equally spaced undated data, ``daily``, ``weekly``,
            ``monthly``, ``quarterly``, ``semi_annual`` or ``annual`` for consecutive
            Gregorian slots, or ``business:<calendar-id>`` for consecutive business dates.

        Returns
        -------
        DieboldLi
            New model carrying ``phi``, ``intercept`` and an innovation root.

        Raises
        ------
        ValueError
            If factors have not been extracted, fewer than six dates are
            available, the lagged design lacks rank four, or the fitted
            transition has spectral radius at least one.
        RuntimeError
            If the decomposition fails or results are out of range.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import DieboldLi, YieldPanel
        >>> panel = YieldPanel(
        ...     [1.0, 2.0, 5.0, 10.0],
        ...     [
        ...         [0.022, 0.025, 0.032, 0.033],
        ...         [0.020, 0.027, 0.030, 0.037],
        ...         [0.023, 0.026, 0.033, 0.035],
        ...         [0.020, 0.025, 0.030, 0.035],
        ...         [0.021, 0.024, 0.031, 0.034],
        ...         [0.019, 0.026, 0.029, 0.036],
        ...     ],
        ... )
        >>> len(DieboldLi(0.7308).extract_factors(panel).fit_var("indexed").intercept)
        3
        """
        ...

    def fit(self, panel: YieldPanel, cadence: str) -> DieboldLi:
        """Run :meth:`extract_factors` then :meth:`fit_var`.

        Parameters
        ----------
        panel : YieldPanel
            Yield panel with at least three tenors and six successive observations.
        cadence : str
            Use ``indexed`` for equally spaced undated data, ``daily``, ``weekly``,
            ``monthly``, ``quarterly``, ``semi_annual`` or ``annual`` for consecutive
            Gregorian slots, or ``business:<calendar-id>`` for consecutive business dates.

        Returns
        -------
        DieboldLi
            Fitted model ready for :meth:`forecast`.

        Raises
        ------
        ValueError
            For too few observations or tenors, rank deficiency or an unstable transition.
        RuntimeError
            If the decomposition fails or results are out of range.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import DieboldLi, YieldPanel
        >>> panel = YieldPanel(
        ...     [1.0, 2.0, 5.0, 10.0],
        ...     [
        ...         [0.022, 0.025, 0.032, 0.033],
        ...         [0.020, 0.027, 0.030, 0.037],
        ...         [0.023, 0.026, 0.033, 0.035],
        ...         [0.020, 0.025, 0.030, 0.035],
        ...         [0.021, 0.024, 0.031, 0.034],
        ...         [0.019, 0.026, 0.029, 0.036],
        ...     ],
        ... )
        >>> DieboldLi(0.7308).fit(panel, "indexed").phi is not None
        True
        """
        ...

    def forecast(self, horizon: int) -> YieldForecast:
        """Forecast the curve ``horizon`` observation periods ahead.

        Parameters
        ----------
        horizon : int
            Forecast horizon from 1 through 4294967295 observation periods.

        Returns
        -------
        YieldForecast
            Point forecast, factor triple and marginal Gaussian 95% prediction
            intervals for fitted yields, conditional on fitted parameters and
            the last observed factors. Only factor innovations contribute.

        Raises
        ------
        ValueError
            If the VAR has not been fitted or the horizon is outside the supported range.
        OverflowError
            If the horizon cannot be converted to an unsigned platform integer.
        RuntimeError
            If the forecast or its prediction intervals cannot be represented.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import DieboldLi, YieldPanel
        >>> panel = YieldPanel(
        ...     [1.0, 2.0, 5.0, 10.0],
        ...     [
        ...         [0.022, 0.025, 0.032, 0.033],
        ...         [0.020, 0.027, 0.030, 0.037],
        ...         [0.023, 0.026, 0.033, 0.035],
        ...         [0.020, 0.025, 0.030, 0.035],
        ...         [0.021, 0.024, 0.031, 0.034],
        ...         [0.019, 0.026, 0.029, 0.036],
        ...     ],
        ... )
        >>> len(DieboldLi(0.7308).fit(panel, "indexed").forecast(3).yields)
        4
        """
        ...

    def to_json(self) -> str:
        """Serialize to the canonical JSON wire format.

        Returns
        -------
        str
            JSON document with ``lambda``, factors, VAR parameters and tenors.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import DieboldLi
        >>> DieboldLi.from_json(DieboldLi(0.5).to_json()).lambda_
        0.5
        """
        ...

    @staticmethod
    def from_json(json: str) -> DieboldLi:
        """Deserialize a model produced by :meth:`to_json`.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        DieboldLi
            The reconstructed model.

        Raises
        ------
        ValueError
            If the payload is malformed, ``lambda`` is invalid, or its factor
            history, tenor grid, or fitted VAR state is inconsistent.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import DieboldLi
        >>> DieboldLi.from_json(DieboldLi(0.7308).to_json()).factors is None
        True
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Reconstruct this value for ``pickle`` through its canonical JSON form.

        Returns
        -------
        tuple[Any, tuple[str]]
            The bound ``from_json`` reconstruction callable and its JSON payload.

        Raises
        ------
        ValueError
            If serialization fails or the JSON payload cannot reconstruct the
            stored value, including non-finite floats unsupported by its schema.
        """
        ...
    def __repr__(self) -> str: ...

class YieldForecast(_FactoryOnly):
    """h-step-ahead Diebold-Li yield-curve forecast with 95% Gaussian bands.

    Examples
    --------
    >>> from finstack_quant.models.rates.dtsm import DieboldLi, YieldPanel
    >>> tenors = [1.0, 2.0, 5.0, 10.0]
    >>> yields = [
    ...     [0.022, 0.025, 0.032, 0.033],
    ...     [0.020, 0.027, 0.030, 0.037],
    ...     [0.023, 0.026, 0.033, 0.035],
    ...     [0.020, 0.025, 0.030, 0.035],
    ...     [0.021, 0.024, 0.031, 0.034],
    ...     [0.019, 0.026, 0.029, 0.036],
    ... ]
    >>> fc = DieboldLi(0.7308).fit(YieldPanel(tenors, yields), "indexed").forecast(2)
    >>> (fc.horizon, len(fc.yields), len(fc.factors))
    (2, 4, 3)
    """

    @property
    def plot(self) -> YieldForecastPlots:
        """
        Charts of this forecast.

        ``forecast.plot()`` draws the forecast yields with their 95% band.
        See :class:`~finstack_quant.reporting.accessors.YieldForecastPlots`.

        Returns
        -------
        YieldForecastPlots
            Chart helper bound to this forecast.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def horizon(self) -> int:
        """
        How far ahead this forecast was projected.

        Returns
        -------
        int
            Horizon as a count of observation periods of the source panel (months for monthly data), not calendar days.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def yields(self) -> list[float]:
        """
        Central projection of the curve at the horizon.

        Returns
        -------
        list[float]
            One decimal zero rate per tenor (``0.045`` is 4.5%), aligned with :attr:`tenors`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def tenors(self) -> list[float]:
        """
        Maturities the forecast curve is quoted on.

        Returns
        -------
        list[float]
            Tenors as year fractions, in the same order as :attr:`yields`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def factors(self) -> tuple[float, float, float]:
        """
        Projected Diebold-Li factor vector at the horizon.

        Returns
        -------
        tuple[float, float, float]
            The three factors ``(level, slope, curvature)`` in decimal yield units, from iterating the fitted VAR(1) forward.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def lower_95(self) -> list[float]:
        """
        Lower edge of the 95% forecast interval.

        Returns
        -------
        list[float]
            One decimal zero rate per tenor at the 2.5th percentile of the forecast distribution.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def upper_95(self) -> list[float]:
        """
        Upper edge of the 95% forecast interval.

        Returns
        -------
        list[float]
            One decimal zero rate per tenor at the 97.5th percentile of the forecast distribution.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Return the forecast as an :class:`~finstack_quant.core.table.ArrowTable` with one row per tenor.

        Returns
        -------
        ArrowTable
            Columns ``tenor``, ``yield``, ``lower_95``, and ``upper_95``.

        Raises
        ------
        ValueError
            If the result cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Return the forecast as a pandas ``DataFrame`` with one row per tenor.

        Returns
        -------
        pandas.DataFrame
            Columns ``tenor``, ``yield``, ``lower_95``, ``upper_95``.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed in the environment.
        ValueError
            If the result cannot be converted to a pandas DataFrame.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import DieboldLi, YieldPanel
        >>> tenors = [1.0, 2.0, 5.0, 10.0]
        >>> yields = [
        ...     [0.022, 0.025, 0.032, 0.033],
        ...     [0.020, 0.027, 0.030, 0.037],
        ...     [0.023, 0.026, 0.033, 0.035],
        ...     [0.020, 0.025, 0.030, 0.035],
        ...     [0.021, 0.024, 0.031, 0.034],
        ...     [0.019, 0.026, 0.029, 0.036],
        ... ]
        >>> DieboldLi(0.7308).fit(YieldPanel(tenors, yields), "indexed").forecast(2).to_pandas().columns.tolist()
        ['tenor', 'yield', 'lower_95', 'upper_95']
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Return the forecast as a Polars ``DataFrame`` with one row per tenor.

        Returns
        -------
        polars.DataFrame
            Columns ``tenor``, ``yield``, ``lower_95``, and ``upper_95``.

        Raises
        ------
        ImportError
            If ``polars`` is not installed in the environment.
        ValueError
            If the result cannot be converted to a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Return the forecast as a ``pyarrow.Table`` with one row per tenor.

        Returns
        -------
        pyarrow.Table
            Columns ``tenor``, ``yield``, ``lower_95``, and ``upper_95``.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed in the environment.
        ValueError
            If the result cannot be converted to a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_json(self) -> str:
        """Serialize to the canonical JSON wire format.

        Returns
        -------
        str
            JSON document with the forecast fields.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import YieldForecast
        >>> YieldForecast.from_json(
        ...     '{"horizon":1,"yields":[0.02],"tenors":[1.0],"factors":[0.02,0.0,0.0],"lower_95":[0.01],"upper_95":[0.03]}'
        ... ).to_json().startswith("{")
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> YieldForecast:
        """Deserialize a forecast produced by :meth:`to_json`.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        YieldForecast
            The reconstructed forecast.

        Raises
        ------
        ValueError
            If the payload is malformed, the horizon is zero, or yields, tenors,
            factors, and confidence bands violate their invariants.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import YieldForecast
        >>> YieldForecast.from_json(
        ...     '{"horizon":1,"yields":[0.02],"tenors":[1.0],"factors":[0.02,0.0,0.0],"lower_95":[0.01],"upper_95":[0.03]}'
        ... ).horizon
        1
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Reconstruct this value for ``pickle`` through its canonical JSON form.

        Returns
        -------
        tuple[Any, tuple[str]]
            The bound ``from_json`` reconstruction callable and its JSON payload.

        Raises
        ------
        ValueError
            If serialization fails or the JSON payload cannot reconstruct the
            stored value, including non-finite floats unsupported by its schema.
        """
        ...
    def __repr__(self) -> str: ...

class YieldPca(_FactoryOnly):
    """PCA decomposition of yield-curve changes (Litterman-Scheinkman).

    Construct with :meth:`fit` (from a :class:`YieldPanel`) or
    :meth:`fit_yield_changes` (from already-differenced rows).
    The largest absolute loading of each component is positive, with the
    first tenor breaking exact ties. A positive shock on one axis raises
    that tenor. A shockable direction has a score norm strictly above
    machine epsilon times the larger matrix dimension times the leading
    score norm. All score norms contribute to the variance denominator.

    Examples
    --------
    >>> from finstack_quant.models.rates.dtsm import YieldPanel, YieldPca
    >>> panel = YieldPanel(
    ...     [1.0, 2.0, 5.0], [[0.01, 0.02, 0.03], [0.012, 0.021, 0.031], [0.011, 0.023, 0.032], [0.013, 0.022, 0.034]]
    ... )
    >>> pca = YieldPca.fit(panel, "indexed")
    >>> (pca.num_components, len(pca.loading(0)))
    (2, 3)
    """

    @classmethod
    def fit(cls, panel: YieldPanel, cadence: str) -> YieldPca:
        """Fit PCA to the first differences of ``panel``.

        Parameters
        ----------
        panel : YieldPanel
            Panel with at least two tenors and three observations.
        cadence : str
            Use ``indexed`` for equally spaced undated data, ``daily``, ``weekly``,
            ``monthly``, ``quarterly``, ``semi_annual`` or ``annual`` for consecutive
            Gregorian slots, or ``business:<calendar-id>`` for consecutive business dates.

        Returns
        -------
        YieldPca
            Fitted decomposition.

        Raises
        ------
        ValueError
            For too few tenors/observations or a degenerate covariance.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import YieldPanel, YieldPca
        >>> panel = YieldPanel([1.0, 2.0], [[0.01, 0.02], [0.012, 0.021], [0.011, 0.023]])
        >>> YieldPca.fit(panel, "indexed").tenors
        [1.0, 2.0]
        """
        ...

    @classmethod
    def fit_yield_changes(
        cls,
        yield_changes: Sequence[Sequence[float]],
        tenors: Sequence[float],
        cadence: str,
        dates: Sequence[datetime.date] | None = None,
    ) -> YieldPca:
        """Fit PCA to already-differenced yields on a declared tenor grid.

        Parameters
        ----------
        yield_changes : Sequence[Sequence[float]]
            ``yield_changes[t][tenor]`` in decimal units.
        tenors : Sequence[float]
            Strictly ascending positive maturities in years aligned with each column of ``yield_changes``.
        cadence : str
            Use ``indexed`` for equally spaced undated data, ``daily``, ``weekly``,
            ``monthly``, ``quarterly``, ``semi_annual`` or ``annual`` for consecutive
            Gregorian slots, or ``business:<calendar-id>`` for consecutive business dates.
        dates : Sequence[datetime.date] or None, default None
            Dated change intervals require one more boundary than change rows. Omit for indexed data.

        Returns
        -------
        YieldPca
            Fitted decomposition carrying the declared tenors.

        Raises
        ------
        ValueError
            For empty/ragged rows, fewer than two rows or tenors, invalid or
            misaligned ``tenors``, or a degenerate covariance matrix.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import YieldPca
        >>> YieldPca.fit_yield_changes([[0.001, 0.002], [0.002, 0.001], [-0.001, 0.0]], [1.0, 5.0], "indexed").tenors
        [1.0, 5.0]
        """
        ...

    @property
    def plot(self) -> YieldPcaPlots:
        """
        Charts of this decomposition.

        ``pca.plot()`` draws the yield change along each leading component.
        See :class:`~finstack_quant.reporting.accessors.YieldPcaPlots`.

        Returns
        -------
        YieldPcaPlots
            Chart helper bound to this decomposition.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def num_components(self) -> int:
        """
        Number of numerically resolved loading axes.

        Returns
        -------
        int
            Only numerically resolved directions are retained. With ``m`` yield-change rows, at most
            ``m - 1`` axes can have positive variance after centering.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def eigenvalues(self) -> list[float]:
        """
        Variance carried by each principal component.

        Returns
        -------
        list[float]
            Eigenvalues of the yield-change covariance in squared decimal yield units, sorted descending.

        Raises
        ------
        RuntimeError
            If requested eigenvalues cannot be represented in binary64.
        """
        ...

    @property
    def loadings(self) -> list[list[float]]:
        """
        How each tenor moves with each component.

        Returns
        -------
        list[list[float]]
            ``loadings[tenor][k]``: the unit-norm eigenvector weight of tenor ``tenor`` on component ``k`` (component 1 is the level shift).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def scores(self) -> list[list[float]]:
        """
        Component time series implied by the sample.

        Returns
        -------
        list[list[float]]
            ``scores[t][k]``: the projection of observation ``t`` onto component ``k``, in decimal yield-change units.

        Raises
        ------
        RuntimeError
            If requested scores cannot be represented in binary64.
        """
        ...

    @property
    def tenors(self) -> list[float]:
        """
        Tenor labels for the loading rows.

        Returns
        -------
        list[float]
            Strictly ascending positive maturities in years aligned with each loading row.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def variance_explained(self) -> list[float]:
        """
        Share of curve variance attributable to each component.

        Returns
        -------
        list[float]
            One decimal fraction per component (``0.9`` is 90%), summing to at most ``1.0``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def cumulative_variance(self) -> list[float]:
        """
        Running total of explained variance across components.

        Returns
        -------
        list[float]
            Non-decreasing decimal fractions, entry ``k`` being the variance explained by the first ``k + 1`` components.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def mean_change(self) -> list[float]:
        """
        Sample mean removed to centre the data before decomposition.

        Returns
        -------
        list[float]
            One mean yield change per tenor in decimal units; add it back to reconstruct levels from scores and loadings.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def mean_origin(self) -> list[float]:
        """
        Shifted centering origins in decimal yield units.

        Returns
        -------
        list[float]
            Anchor value per tenor used with :attr:`mean_offset` to avoid collapsing the true mean.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def mean_offset(self) -> list[float]:
        """
        Centered mean offsets relative to :attr:`mean_origin` in decimal yield units.

        Returns
        -------
        list[float]
            Signed offset per tenor such that the mean equals ``mean_origin + mean_offset``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def loading(self, k: int) -> list[float]:
        """Return the loading vector of component ``k``.

        Parameters
        ----------
        k : int
            Zero-based component index.

        Returns
        -------
        list[float]
            Loading per tenor.

        Raises
        ------
        ValueError
            If ``k`` is out of range.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import YieldPca
        >>> len(
        ...     YieldPca.fit_yield_changes(
        ...         [[0.001, 0.002], [0.002, 0.001], [-0.001, 0.0]], [1.0, 5.0], "indexed"
        ...     ).loading(0)
        ... )
        2
        """
        ...

    def components_for_threshold(self, threshold: float) -> int:
        """Return the number of leading components explaining ``threshold`` of variance.

        Parameters
        ----------
        threshold : float
            Target cumulative variance fraction in ``[0, 1]``.

        Returns
        -------
        int
            Smallest count reaching the fraction before rounding displayed shares.
            Zero selects no components. One includes every positive eigenvalue.

        Raises
        ------
        ValueError
            If the threshold is nonfinite, outside [0, 1] or unreachable
            using the numerically resolved directions.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import YieldPca
        >>> YieldPca.fit_yield_changes(
        ...     [[0.001, 0.002], [0.002, 0.001], [-0.001, 0.0]], [1.0, 5.0], "indexed"
        ... ).components_for_threshold(1.0) >= 1
        True
        """
        ...

    def scenario(self, shocks: Sequence[float]) -> list[float]:
        """Return the yield-change vector for standard-deviation ``shocks``.

        Parameters
        ----------
        shocks : Sequence[float]
            One shock (in standard deviations) per leading component.

        Returns
        -------
        list[float]
            ``sum_k shocks[k] * sqrt(eigenvalue_k) * loading_k`` per tenor.

        Raises
        ------
        ValueError
            For nonfinite shocks, more shocks than components or a nonzero
            shock on a numerically unresolved direction.
        RuntimeError
            If a yield change is outside the representable range.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import YieldPca
        >>> len(
        ...     YieldPca.fit_yield_changes(
        ...         [[0.001, 0.002], [0.002, 0.001], [-0.001, 0.0]], [1.0, 5.0], "indexed"
        ...     ).scenario([2.0])
        ... )
        2
        """
        ...

    def apply_scenario(
        self, tenors: Sequence[float], base_yields: Sequence[float], shocks: Sequence[float]
    ) -> list[float]:
        """Return ``base_yields`` shifted by :meth:`scenario`.

        Parameters
        ----------
        tenors : Sequence[float]
            Maturities in years in exactly the fitted tenor order.
        base_yields : Sequence[float]
            Base curve, one decimal yield per tenor.
        shocks : Sequence[float]
            Shocks in standard deviations per leading component.

        Returns
        -------
        list[float]
            Shifted yields per tenor.

        Raises
        ------
        ValueError
            For mismatched tenors, the wrong base curve length, excess shocks, nonfinite
            inputs or a nonzero shock on a numerically unresolved direction.
        RuntimeError
            If a shifted yield is outside the representable range.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import YieldPca
        >>> pca = YieldPca.fit_yield_changes([[0.001, 0.002], [0.002, 0.001], [-0.001, 0.0]], [1.0, 5.0], "indexed")
        >>> pca.apply_scenario([1.0, 5.0], [0.02, 0.03], [0.0]) == [0.02, 0.03]
        True
        """
        ...

    def reconstruct(self, num_components: int) -> list[list[float]]:
        """Reconstruct yield changes from the leading ``num_components``.

        Parameters
        ----------
        num_components : int
            Number of components to keep (``0..=num_components``). Zero retains only the mean.

        Returns
        -------
        list[list[float]]
            Row-major reconstructed changes with the mean added back.

        Raises
        ------
        ValueError
            If ``num_components`` is negative or too large.
        RuntimeError
            If any reconstructed yield change exceeds binary64 range.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import YieldPca
        >>> len(
        ...     YieldPca.fit_yield_changes(
        ...         [[0.001, 0.002], [0.002, 0.001], [-0.001, 0.0]], [1.0, 5.0], "indexed"
        ...     ).reconstruct(1)
        ... )
        3
        """
        ...

    def truncated(self, n_components: int) -> YieldPcaView:
        """Return the leading ``n_components`` as a :class:`YieldPcaView`.

        Parameters
        ----------
        n_components : int
            Components to keep (``0..=num_components``). Zero retains only the mean.

        Returns
        -------
        YieldPcaView
            Plain nested-list view.

        Raises
        ------
        ValueError
            If ``n_components`` is negative or exceeds ``num_components``.
        RuntimeError
            If the requested scores or absolute variance diagnostics exceed binary64 range.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import YieldPca
        >>> YieldPca.fit_yield_changes(
        ...     [[0.001, 0.002], [0.002, 0.001], [-0.001, 0.0]], [1.0, 5.0], "indexed"
        ... ).truncated(1).num_components
        1
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Return the component loadings as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Leading ``tenor`` column followed by ``PC1, PC2, ...``.

        Raises
        ------
        ValueError
            If the result cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Return the loadings as a pandas ``DataFrame`` indexed by tenor.

        Returns
        -------
        pandas.DataFrame
            Columns ``PC1, PC2, ...``; index is the tenor grid.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed in the environment.
        ValueError
            If the result cannot be converted to a pandas DataFrame.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import YieldPca
        >>> YieldPca.fit_yield_changes(
        ...     [[0.001, 0.002], [0.002, 0.001], [-0.001, 0.0]], [1.0, 5.0], "indexed"
        ... ).to_pandas().columns.tolist()
        ['PC1', 'PC2']
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Return the component loadings as a Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            Leading ``tenor`` column followed by ``PC1, PC2, ...``.

        Raises
        ------
        ImportError
            If ``polars`` is not installed in the environment.
        ValueError
            If the result cannot be converted to a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Return the component loadings as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Leading ``tenor`` column followed by ``PC1, PC2, ...``.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed in the environment.
        ValueError
            If the result cannot be converted to a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_json(self) -> str:
        """Serialize to the canonical JSON wire format.

        Returns
        -------
        str
            JSON with loadings, left vectors, the full scaled spectrum, means and tenor grid.
            Restoration derives scores, eigenvalues and shares from the represented spectrum.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import YieldPca
        >>> pca = YieldPca.fit_yield_changes([[0.001, 0.002], [0.002, 0.001], [-0.001, 0.0]], [1.0, 5.0], "indexed")
        >>> YieldPca.from_json(pca.to_json()).num_components == pca.num_components
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> YieldPca:
        """Deserialize a decomposition produced by :meth:`to_json`.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        YieldPca
            The reconstructed decomposition.

        Raises
        ------
        ValueError
            If the payload is malformed, loadings are not orthonormal, scores
            are not centered and uncorrelated, or total variance is nonpositive.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import YieldPca
        >>> pca = YieldPca.fit_yield_changes([[0.001, 0.002], [0.002, 0.001], [-0.001, 0.0]], [1.0, 5.0], "indexed")
        >>> YieldPca.from_json(pca.to_json()).tenors
        [1.0, 5.0]
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Reconstruct this value for ``pickle`` through its canonical JSON form.

        Returns
        -------
        tuple[Any, tuple[str]]
            The bound ``from_json`` reconstruction callable and its JSON payload.

        Raises
        ------
        ValueError
            If serialization fails or the JSON payload cannot reconstruct the
            stored value, including non-finite floats unsupported by its schema.
        """
        ...
    def __repr__(self) -> str: ...

class YieldPcaView(_FactoryOnly):
    """Leading components of a :class:`YieldPca` fit in plain nested-list form.

    ``explained_variance_ratio`` is the per-component variance share (the
    ``variance_explained`` accessor on :class:`YieldPca`); ``cumulative_variance``
    accumulates it.

    Examples
    --------
    >>> from finstack_quant.models.rates.dtsm import YieldPca
    >>> changes = [[0.001, 0.002, 0.003], [0.002, 0.001, 0.002], [-0.001, 0.0, 0.001]]
    >>> view = YieldPca.fit_yield_changes(changes, [1.0, 2.0, 5.0], "indexed").truncated(2)
    >>> (view.num_components, len(view.explained_variance_ratio), view.tenors)
    (2, 2, [1.0, 2.0, 5.0])
    """

    @property
    def loadings(self) -> list[list[float]]:
        """
        How each tenor moves with each retained component.

        Returns
        -------
        list[list[float]]
            ``loadings[tenor][k]``: unit-norm eigenvector weight of tenor ``tenor`` on component ``k``, restricted to the components in this view.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def scores(self) -> list[list[float]]:
        """
        Component time series over the sample, for the retained components.

        Returns
        -------
        list[list[float]]
            ``scores[t][k]``: projection of observation ``t`` onto component ``k``, in decimal yield-change units.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def eigenvalues(self) -> list[float]:
        """
        Variance carried by each retained component.

        Returns
        -------
        list[float]
            Eigenvalues in squared decimal yield units, sorted descending, truncated to the components in this view.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def total_variance(self) -> float:
        """Return the variance used to normalize this prefix.

        Returns
        -------
        float
            Sum of all component variances in squared decimal yield units,
            including components omitted from the view.

        Notes
        -----
        Reading the stored variance does not raise.
        """
        ...

    @property
    def explained_variance_ratio(self) -> list[float]:
        """
        Share of curve variance attributable to each retained component.

        Returns
        -------
        list[float]
            One decimal fraction per retained component, measured against the total variance of the full decomposition.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def cumulative_variance(self) -> list[float]:
        """
        Running total of explained variance across retained components.

        Returns
        -------
        list[float]
            Non-decreasing decimal fractions; the last entry is the share of variance this view captures.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def mean_change(self) -> list[float]:
        """
        Sample mean removed to centre the data before decomposition.

        Returns
        -------
        list[float]
            One mean yield change per tenor in decimal units.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def mean_origin(self) -> list[float]:
        """
        Shifted centering origins in decimal yield units.

        Returns
        -------
        list[float]
            Anchor value per tenor paired with :attr:`mean_offset`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def mean_offset(self) -> list[float]:
        """
        Centered mean offsets relative to :attr:`mean_origin` in decimal yield units.

        Returns
        -------
        list[float]
            Signed offset per tenor paired with :attr:`mean_origin`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def tenors(self) -> list[float]:
        """
        Tenor labels for the loading rows of this view.

        Returns
        -------
        list[float]
            Tenors in years, aligned with the rows of :attr:`loadings`.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def num_components(self) -> int:
        """
        How many components this view exposes.

        Returns
        -------
        int
            Component count retained by the view; at most the number produced by the underlying fit.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Return the view's component loadings as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Leading ``tenor`` column followed by ``PC1, PC2, ...``.

        Raises
        ------
        ValueError
            If the result cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Return the loadings as a pandas ``DataFrame`` indexed by tenor.

        Returns
        -------
        pandas.DataFrame
            Columns ``PC1, PC2, ...``; index is the tenor grid.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed in the environment.
        ValueError
            If the result cannot be converted to a pandas DataFrame.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import YieldPca
        >>> view = YieldPca.fit_yield_changes(
        ...     [[0.001, 0.002], [0.002, 0.001], [-0.001, 0.0]], [1.0, 5.0], "indexed"
        ... ).truncated(1)
        >>> view.to_pandas().shape
        (2, 1)
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Return the view's component loadings as a Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            Leading ``tenor`` column followed by ``PC1, PC2, ...``.

        Raises
        ------
        ImportError
            If ``polars`` is not installed in the environment.
        ValueError
            If the result cannot be converted to a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Return the view's component loadings as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Leading ``tenor`` column followed by ``PC1, PC2, ...``.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed in the environment.
        ValueError
            If the result cannot be converted to a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_scores_table(self) -> ArrowTable:
        """Return the component scores as an :class:`~finstack_quant.core.table.ArrowTable` (one row per observation).

        Returns
        -------
        ArrowTable
            Columns ``PC1, PC2, ...`` preceded by interval-end ``date`` for dated changes.

        Raises
        ------
        ValueError
            If the result cannot be represented as an Arrow table.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import YieldPca
        >>> view = YieldPca.fit_yield_changes(
        ...     [[0.001, 0.002], [0.002, 0.001], [-0.001, 0.0]], [1.0, 5.0], "indexed"
        ... ).truncated(1)
        >>> view.to_scores_table().to_pandas().shape
        (3, 1)
        """
        ...

    def to_json(self) -> str:
        """Serialize to the canonical JSON wire format.

        Returns
        -------
        str
            JSON document with the view fields.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import YieldPca, YieldPcaView
        >>> view = YieldPca.fit_yield_changes(
        ...     [[0.001, 0.002], [0.002, 0.001], [-0.001, 0.0]], [1.0, 5.0], "indexed"
        ... ).truncated(1)
        >>> YieldPcaView.from_json(view.to_json()) == view
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> YieldPcaView:
        """Deserialize a view produced by :meth:`to_json`.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        YieldPcaView
            The reconstructed view.

        Raises
        ------
        ValueError
            If the payload is malformed or its loadings, scores, eigenvalues,
            means, or variance vectors are invalid or misaligned.

        Examples
        --------
        >>> from finstack_quant.models.rates.dtsm import YieldPca, YieldPcaView
        >>> view = YieldPca.fit_yield_changes(
        ...     [[0.001, 0.002], [0.002, 0.001], [-0.001, 0.0]], [1.0, 5.0], "indexed"
        ... ).truncated(1)
        >>> YieldPcaView.from_json(view.to_json()).num_components
        1
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Reconstruct this value for ``pickle`` through its canonical JSON form.

        Returns
        -------
        tuple[Any, tuple[str]]
            The bound ``from_json`` reconstruction callable and its JSON payload.

        Raises
        ------
        ValueError
            If serialization fails or the JSON payload cannot reconstruct the
            stored value, including non-finite floats unsupported by its schema.
        """
        ...
    def __repr__(self) -> str: ...

def nelson_siegel_yields(
    lambda_: float,
    factors: tuple[float, float, float],
    tenors: Sequence[float],
) -> list[float]:
    """
    Evaluate the static Nelson-Siegel (1987) curve for one factor triple.

    This is the Diebold-Li cross-sectional equation for a single date::

        y(tau) = beta1 + beta2 * s(tau) + beta3 * (s(tau) - exp(-lambda * tau))
        s(tau) = (1 - exp(-lambda * tau)) / (lambda * tau)

    Use it to reconstruct a fitted or forecast curve from the factors returned
    by :class:`DieboldLi`.

    Parameters
    ----------
    lambda_ : float
        Exponential decay parameter for tenors **in years**; must be finite and
        strictly positive. ``0.7308`` is the years-equivalent of Diebold-Li's
        canonical ``0.0609`` months value and places the curvature peak at
        about 2.45 years. Named ``lambda_`` because ``lambda`` is a Python
        keyword.
    factors : tuple[float, float, float]
        The triple ``(beta1, beta2, beta3)`` = ``(level, slope, curvature)`` in
        decimal yield units (``0.045`` for 4.5%). All three must be finite.
    tenors : Sequence[float]
        Maturities in years, each finite and non-negative. Order is preserved in
        the output; no sorting or de-duplication is applied.

    Returns
    -------
    list[float]
        Fitted yields in decimal units, one per input tenor and in the same
        order as ``tenors``.

    Raises
    ------
    ValueError
        If ``lambda_`` is non-positive or non-finite, a factor is
        non-finite, or a tenor is negative or non-finite.

    Sources
    -------
    See ``docs/REFERENCES.md#diebold-li-2006``.

    Examples
    --------
    >>> from finstack_quant.models.rates.dtsm import nelson_siegel_yields
    >>> len(nelson_siegel_yields(0.7308, (0.03, -0.01, 0.005), [1.0, 5.0, 10.0]))
    3

    """
    ...
