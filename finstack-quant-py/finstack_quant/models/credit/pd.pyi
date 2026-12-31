"""
Probability of default: PiT/TtC conversion, central-tendency calibration,
and rating master scales.

This submodule shadows the ``import pandas as pd`` alias; import it as
``from finstack_quant.models.credit import pd as pdm``.

Examples
--------
>>> from finstack_quant.models.credit import pd as pdm
>>> pdm.central_tendency([0.01, 0.02, 0.03])
0.02

"""

from __future__ import annotations

from typing import Any

import pandas
import polars as pl

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable

__all__ = [
    "MasterScale",
    "MasterScaleGrade",
    "MasterScaleResult",
    "central_tendency",
    "pit_to_ttc",
    "ttc_to_pit",
]

class MasterScaleGrade:
    """
    One PD band in a rating master scale.

    Examples
    --------
    >>> from finstack_quant.models.credit import pd as pdm
    >>> pdm.MasterScaleGrade("BBB", 0.005, 0.002).label
    'BBB'

    """

    def __init__(self, label: str, upper_pd: float, central_pd: float) -> None:
        """
        Construct one probability-of-default band on a master scale.

        Parameters
        ----------
        label : str
            Grade label (e.g. ``"BBB"``).
        upper_pd : float
            Inclusive upper PD bound of the band, a decimal in ``(0, 1]``.
        central_pd : float
            Representative probability belonging to the same band, endpoints allowed.

        Raises
        ------
        ValueError
            If a probability is nonfinite. The master scale checks bounds
            and ordering when the grade is added.
        """
        ...

    @property
    def label(self) -> str:
        """
        Grade label (e.g. ``"BBB"``).

        Returns
        -------
        str
            Grade label (e.g. ``"BBB"``).

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def upper_pd(self) -> float:
        """
        Inclusive upper PD bound of the band (decimal).

        Returns
        -------
        float
            Inclusive upper PD bound of the band (decimal).

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def central_pd(self) -> float:
        """
        Representative PD assigned to anything falling in the band (decimal).

        Returns
        -------
        float
            Representative PD assigned to anything falling in the band (decimal).

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @staticmethod
    def from_json(json: str) -> MasterScaleGrade:
        """
        Deserialize a ``MasterScaleGrade`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        MasterScaleGrade
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``MasterScaleGrade`` JSON.

        Examples
        --------
        >>> from finstack_quant.models.credit import pd
        >>> value = pd.MasterScaleGrade("BBB", 0.005, 0.002)
        >>> pd.MasterScaleGrade.from_json(value.to_json()) == value
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact canonical JSON.

        Returns
        -------
        str
            JSON text accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the canonical JSON representation.

        Returns
        -------
        tuple[Any, tuple[str]]
            ``(from_json, (json,))`` so unpickling rebuilds the value.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...
    def __repr__(self) -> str:
        """
        Python-style representation rendered from the canonical fields.

        Returns
        -------
        str
            ``Name(field=value, ...)`` with Python literals.

        Notes
        -----
        This method does not raise.
        """
        ...

class MasterScaleResult(_FactoryOnly):
    """
    Result of mapping a PD onto a master scale.

    Examples
    --------
    >>> from finstack_quant.models.credit import pd as pdm
    >>> metadata = dict(
    ...     id="demo", version="1", source="Example", effective_date="2026-11-11", applicability="Corporate"
    ... )
    >>> grades = [pdm.MasterScaleGrade("BBB", 0.005, 0.002), pdm.MasterScaleGrade("B", 1.0, 0.1)]
    >>> result = pdm.MasterScale(metadata, "annual-ttc", grades).map_pd(0.003, "annual-ttc")
    >>> (result.grade, result.grade_index, result.central_pd)
    ('BBB', 0, 0.002)

    """

    @property
    def scale(self) -> MasterScale:
        """
        Full dated source scale used to assign this grade.

        Returns
        -------
        MasterScale
            Full dated source scale used to assign this grade.

        Notes
        -----
        Reading this field does not raise.
        """
        ...

    @property
    def grade(self) -> str:
        """
        Label of the grade the PD mapped into.

        Returns
        -------
        str
            Label of the grade the PD mapped into.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def central_pd(self) -> float:
        """
        Central PD of the assigned grade (the notched value).

        Returns
        -------
        float
            Central PD of the assigned grade (the notched value).

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def input_pd(self) -> float:
        """
        The PD that was mapped, before notching.

        Returns
        -------
        float
            The PD that was mapped, before notching.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def grade_index(self) -> int:
        """
        Zero-based index of the assigned grade in the scale.

        Returns
        -------
        int
            Zero-based index of the assigned grade in the scale.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @staticmethod
    def from_json(json: str) -> MasterScaleResult:
        """
        Deserialize a ``MasterScaleResult`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        MasterScaleResult
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``MasterScaleResult`` JSON.

        Examples
        --------
        >>> from finstack_quant.models.credit import pd
        >>> metadata = dict(
        ...     id="demo", version="1", source="Example", effective_date="2026-11-11", applicability="Corporate"
        ... )
        >>> grades = [pd.MasterScaleGrade("BBB", 0.005, 0.002), pd.MasterScaleGrade("B", 1.0, 0.1)]
        >>> value = pd.MasterScale(metadata, "annual-ttc", grades).map_pd(0.003, "annual-ttc")
        >>> pd.MasterScaleResult.from_json(value.to_json()) == value
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact canonical JSON.

        Returns
        -------
        str
            JSON text accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the canonical JSON representation.

        Returns
        -------
        tuple[Any, tuple[str]]
            ``(from_json, (json,))`` so unpickling rebuilds the value.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...
    def to_arrow(self) -> ArrowTable:
        """Export the mapped grade result as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Single-row table with ``grade``, ``grade_index``, ``input_pd``, ``central_pd``,
            ``scale_id``, ``scale_version`` and ``probability_basis``.

        Raises
        ------
        ValueError
            If the value cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pandas.DataFrame:
        """Export the mapped grade result as a single-row pandas ``DataFrame``.

        Returns
        -------
        pandas.DataFrame
            Single-row frame with ``grade``, ``grade_index``, ``input_pd``, ``central_pd``,
            ``scale_id``, ``scale_version`` and ``probability_basis``.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the value cannot be represented as a pandas DataFrame.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export the mapped grade result as a single-row Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            Single-row frame with ``grade``, ``grade_index``, ``input_pd``, ``central_pd``,
            ``scale_id``, ``scale_version`` and ``probability_basis``.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the value cannot be represented as a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export the mapped grade result as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Single-row table with ``grade``, ``grade_index``, ``input_pd``, ``central_pd``,
            ``scale_id``, ``scale_version`` and ``probability_basis``.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the value cannot be represented as a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def __repr__(self) -> str:
        """
        Python-style representation rendered from the canonical fields.

        Returns
        -------
        str
            ``Name(field=value, ...)`` with Python literals.

        Notes
        -----
        This method does not raise.
        """
        ...

class MasterScale:
    """
    Ordered PD bands mapping a continuous PD onto discrete rating grades.

    Bands must be strictly increasing in ``upper_pd`` and each grade's
    ``central_pd`` must fall inside its own band; PDs are decimals in
    ``[0, 1]``.

    Examples
    --------
    >>> from finstack_quant.models.credit import pd as pdm
    >>> metadata = dict(
    ...     id="demo", version="1", source="Example", effective_date="2026-11-11", applicability="Corporate"
    ... )
    >>> grades = [pdm.MasterScaleGrade("BBB", 0.005, 0.002), pdm.MasterScaleGrade("B", 1.0, 0.1)]
    >>> scale = pdm.MasterScale(metadata, "annual-ttc", grades)
    >>> (scale.n_grades, scale.map_pd(0.003, "annual-ttc").grade)
    (2, 'BBB')

    """

    def __init__(self, snapshot: dict[str, str], probability_basis: str, grades: list[MasterScaleGrade]) -> None:
        """
        Build a master scale from ordered grades.

        Parameters
        ----------
        snapshot : dict[str, str]
            Source identity with id, version, source, ISO effective_date and applicability.
        probability_basis : str
            Nonblank qualification key for horizon, event, population, measure and conditioning.
        grades : list[MasterScaleGrade]
            Unique, trimmed labels with ascending inclusive bounds ending at 1.

        Raises
        ------
        ValueError
            If the list is empty, a PD lies outside its valid range, or
            the bands are not strictly ascending.
        """
        ...

    @property
    def snapshot_id(self) -> str:
        """
        Normalized identifier of the selected dated scale.

        Returns
        -------
        str
            Normalized identifier of the selected dated scale.

        Notes
        -----
        Reading this field does not raise.
        """
        ...

    @property
    def probability_basis(self) -> str:
        """
        Qualification key for horizon, event, population, measure and conditioning.

        Returns
        -------
        str
            Qualification key for horizon, event, population, measure and conditioning.

        Notes
        -----
        Reading this field does not raise.
        """
        ...

    def map_pd(self, pd: float, basis: str) -> MasterScaleResult:
        """
        Map a PD onto its rating grade.

        The first band whose inclusive ``upper_pd`` covers ``pd`` wins.

        Parameters
        ----------
        pd : float
            Probability of default as a decimal in ``[0, 1]``.
        basis : str
            Exact qualification key for the supplied probabilities, matching the scale.

        Returns
        -------
        MasterScaleResult
            Assigned grade, its index, the input and central PD.

        Raises
        ------
        ValueError
            If the basis differs from this scale.
            If ``pd`` is non-finite or outside ``[0, 1]`` (a percent /
            decimal mix-up such as ``5.0`` is rejected, not clamped).
        """
        ...

    def map_pds(self, pds: list[float], basis: str) -> ArrowTable:
        """
        Map several PDs and return one grading :class:`~finstack_quant.core.table.ArrowTable`.

        Parameters
        ----------
        pds : list[float]
            Probabilities of default as decimals in ``[0, 1]``.
        basis : str
            Exact qualification key for the supplied probabilities, matching the scale.

        Returns
        -------
        ArrowTable
            Table with ``grade``, ``grade_index``, ``input_pd``, and
            ``central_pd`` plus scale ID, version and basis. One row per input in input order.

        Raises
        ------
        ValueError
            If the basis differs from this scale.
            If any PD is non-finite or outside ``[0, 1]``.
        """
        ...

    @property
    def n_grades(self) -> int:
        """
        Number of grades in the scale.

        Returns
        -------
        int
            Number of grades in the scale.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def grades(self) -> list[MasterScaleGrade]:
        """
        The scale's grades, in ascending PD order.

        Returns
        -------
        list[pd.MasterScaleGrade]
            The scale's grades, in ascending PD order.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    def to_arrow(self) -> ArrowTable:
        """Export the master scale grades as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Table with ``label``, ``upper_pd``, and ``central_pd``; one row per grade in ascending PD order.

        Raises
        ------
        ValueError
            If the value cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pandas.DataFrame:
        """Export the master scale grades as a pandas ``DataFrame``.

        Returns
        -------
        pandas.DataFrame
            Frame with ``label``, ``upper_pd``, and ``central_pd``; one row per grade in ascending PD order.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the value cannot be represented as a pandas DataFrame.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export the master scale grades as a Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            Frame with ``label``, ``upper_pd``, and ``central_pd``; one row per grade in ascending PD order.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the value cannot be represented as a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export the master scale grades as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Table with ``label``, ``upper_pd``, and ``central_pd``; one row per grade in ascending PD order.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the value cannot be represented as a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    @staticmethod
    def from_json(json: str) -> MasterScale:
        """
        Deserialize a ``MasterScale`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        MasterScale
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``MasterScale`` JSON.

        Examples
        --------
        >>> from finstack_quant.models.credit import pd
        >>> metadata = dict(
        ...     id="demo", version="1", source="Example", effective_date="2026-11-11", applicability="Corporate"
        ... )
        >>> grades = [pd.MasterScaleGrade("BBB", 0.005, 0.002), pd.MasterScaleGrade("B", 1.0, 0.1)]
        >>> value = pd.MasterScale(metadata, "annual-ttc", grades)
        >>> pd.MasterScale.from_json(value.to_json()).to_json() == value.to_json()
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact canonical JSON.

        Returns
        -------
        str
            JSON text accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the canonical JSON representation.

        Returns
        -------
        tuple[Any, tuple[str]]
            ``(from_json, (json,))`` so unpickling rebuilds the value.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...
    def __len__(self) -> int:
        """
        Number of grades in the scale.

        Returns
        -------
        int
            Same as :attr:`n_grades`.

        Notes
        -----
        This method does not raise.
        """
        ...
    def __repr__(self) -> str:
        """
        Python-style representation rendered from the canonical fields.

        Returns
        -------
        str
            ``Name(field=value, ...)`` with Python literals.

        Notes
        -----
        This method does not raise.
        """
        ...

def pit_to_ttc(pd_pit: float, asset_correlation: float, cycle_index: float) -> float:
    """
    Convert a Point-in-Time PD to a Through-the-Cycle PD.

    Merton-Vasicek single-factor model (Basel II IRB):
    ``PD_TtC = Phi(Phi^-1(PD_PiT) * sqrt(1 - rho) + sqrt(rho) * z)``.

    Parameters
    ----------
    pd_pit : float
        Point-in-Time PD as a decimal in ``[0, 1]``.
    asset_correlation : float
        Asset correlation ``rho`` in ``[0, 1)``.
    cycle_index : float
        Finite systematic factor. Zero gives the median conditional probability.

    Returns
    -------
    float
        Through-the-Cycle PD as a decimal.

    Raises
    ------
    ValueError
        If ``pd_pit`` or the correlation is outside its domain or an input is nonfinite.
    RuntimeError
        If the conditional transform loses an interior probability to an endpoint.

    Examples
    --------
    >>> from finstack_quant.models.credit import pd as pdm
    >>> assert abs(pdm.pit_to_ttc(0.03, 0.12, -1.0) - 0.01739686174365239) < 1e-10
    """
    ...

def ttc_to_pit(pd_ttc: float, asset_correlation: float, cycle_index: float) -> float:
    """
    Convert a Through-the-Cycle PD to a Point-in-Time PD.

    Merton-Vasicek single-factor model (Basel II IRB):
    ``PD_PiT = Phi((Phi^-1(PD_TtC) - sqrt(rho) * z) / sqrt(1 - rho))``.

    Parameters
    ----------
    pd_ttc : float
        Through-the-Cycle PD as a decimal in ``[0, 1]``.
    asset_correlation : float
        Asset correlation ``rho`` in ``[0, 1)``.
    cycle_index : float
        Finite systematic factor. Zero gives the median conditional probability.

    Returns
    -------
    float
        Point-in-Time PD as a decimal.

    Raises
    ------
    ValueError
        If ``pd_ttc`` or the correlation is outside its domain or an input is nonfinite.
    RuntimeError
        If the conditional transform loses an interior probability to an endpoint.

    Examples
    --------
    >>> from finstack_quant.models.credit import pd as pdm
    >>> assert abs(pdm.ttc_to_pit(0.02, 0.12, -1.0) - 0.03437727745634185) < 1e-10
    """
    ...

def central_tendency(annual_default_rates: list[float]) -> float:
    """
    Long-run average PD from annual default rates (arithmetic mean).

    This is the standard regulatory TtC approach (Basel IRB, EBA
    GL/2017/16); zero-default years are valid observations.

    Parameters
    ----------
    annual_default_rates : list[float]
        Observed annual default rates as decimals in ``[0, 1]``; at least
        one.

    Returns
    -------
    float
        Arithmetic mean in ``[0, 1]``.

    Raises
    ------
    ValueError
        If the list is empty or any rate is non-finite or outside
        ``[0, 1]``.
    RuntimeError
        If a strict interior mean rounds to an endpoint.

    Examples
    --------
    >>> from finstack_quant.models.credit import pd as pdm
    >>> pdm.central_tendency([0.01, 0.02, 0.03])
    0.02
    """
    ...
