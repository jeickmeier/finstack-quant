"""
Loss-given-default: seniority Beta recovery, workout LGD, downturn
adjustments, EAD.

Collateral types accepted as strings: ``cash``, ``securities``, ``receivables``, ``inventory``, ``equipment``, ``real_estate``, ``intellectual_property``, ``other``.

Examples
--------
>>> from finstack_quant.models.credit import lgd
>>> lgd.EadCalculator(60.0, 40.0, 0.5).ead
80.0

"""

from __future__ import annotations

from typing import Any, Literal

import pandas
import polars as pl

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable

__all__ = [
    "BetaRecovery",
    "CollateralPiece",
    "DownturnLgd",
    "EadCalculator",
    "WorkoutCosts",
    "WorkoutLgd",
    "WorkoutLgdBuilder",
    "WorkoutLgdResult",
    "seniority_calibration_ids",
    "seniority_recovery_stats",
]

class BetaRecovery:
    """
    Beta-distributed recovery rate parameterised by mean and standard deviation.

    Examples
    --------
    >>> from finstack_quant.models.credit import lgd
    >>> recovery = lgd.BetaRecovery(0.4, 0.2)
    >>> assert recovery.mean == 0.4
    >>> assert abs(recovery.mean_lgd - 0.6) < 1e-12

    """

    def __init__(self, mean: float, std_dev: float) -> None:
        """
        Build a Beta recovery distribution from its first two moments.

        Parameters
        ----------
        mean : float
            Mean recovery rate as a decimal in ``(0, 1)``.
        std_dev : float
            Standard deviation; must satisfy ``std_dev**2 < mean * (1 - mean)``.

        Raises
        ------
        ValueError
            If the moments do not imply two finite, strictly positive shape parameters.
        """
        ...

    @property
    def mean(self) -> float:
        """
        Mean recovery rate (decimal).

        Returns
        -------
        float
            Mean recovery rate (decimal).

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def std_dev(self) -> float:
        """
        Standard deviation of the recovery rate.

        Returns
        -------
        float
            Standard deviation of the recovery rate.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def alpha(self) -> float:
        """
        Beta shape parameter alpha.

        Returns
        -------
        float
            Beta shape parameter alpha.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def beta_param(self) -> float:
        """
        Beta shape parameter beta.

        Returns
        -------
        float
            Beta shape parameter beta.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def variance(self) -> float:
        """
        Variance of the recovery rate (``std_dev**2``).

        Returns
        -------
        float
            Variance of the recovery rate (``std_dev**2``).

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def mode(self) -> float | None:
        """
        Mode of the distribution, or ``None`` when a shape parameter is <= 1.

        Returns
        -------
        float | None
            Mode of the distribution, or ``None`` when a shape parameter is <= 1.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def mean_lgd(self) -> float:
        """
        Expected loss given default, ``1 - mean``.

        Returns
        -------
        float
            Expected loss given default, ``1 - mean``.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    def quantile(self, p: float) -> float:
        """
        Recovery rate at probability ``p``.

        Parameters
        ----------
        p : float
            Cumulative probability in ``[0, 1]``. The endpoints return zero and one.

        Returns
        -------
        float
            Recovery rate as a decimal.

        Raises
        ------
        ValueError
            If ``p`` is non-finite or outside ``[0, 1]``.
        RuntimeError
            If an interior quantile cannot satisfy the 1e-8 log-tail residual limit.
        """
        ...

    def sample_seeded(self, n_samples: int, seed: int, stream: int) -> list[float]:
        """
        Draw recovery rates with a deterministic PCG64 RNG.

        Parameters
        ----------
        n_samples : int
            Number of draws.
        seed : int
            Unsigned 64-bit PCG seed.
        stream : int
            Unsigned 64-bit PCG stream. Replay requires both inputs.

        Returns
        -------
        list[float]
            ``n_samples`` recovery rates as decimals.

        Raises
        ------
        RuntimeError
            If the result allocation fails, sampling exhausts the proposal budget,
            or a draw cannot be resolved. No partial vector is returned.
        """
        ...
    @staticmethod
    def from_json(json: str) -> BetaRecovery:
        """
        Deserialize a ``BetaRecovery`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        BetaRecovery
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``BetaRecovery`` JSON.

        Examples
        --------
        >>> from finstack_quant.models.credit import lgd
        >>> value = lgd.BetaRecovery(0.4, 0.2)
        >>> lgd.BetaRecovery.from_json(value.to_json()).to_json() == value.to_json()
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
        """Export the Beta recovery summary as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Single-row table with ``mean``, ``std_dev``, ``alpha``, and ``beta_param``.

        Raises
        ------
        ValueError
            If the value cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pandas.DataFrame:
        """Export the Beta recovery summary as a single-row pandas ``DataFrame``.

        Returns
        -------
        pandas.DataFrame
            Single-row frame with ``mean``, ``std_dev``, ``alpha``, and ``beta_param``.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the value cannot be represented as a pandas DataFrame.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export the Beta recovery summary as a single-row Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            Single-row frame with ``mean``, ``std_dev``, ``alpha``, and ``beta_param``.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the value cannot be represented as a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export the Beta recovery summary as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Single-row table with ``mean``, ``std_dev``, ``alpha``, and ``beta_param``.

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

class CollateralPiece:
    """
    One collateral piece in a workout waterfall.

    Examples
    --------
    >>> from finstack_quant.models.credit import lgd
    >>> lgd.CollateralPiece(1, "real_estate", 80.0, 0.3).liquidation_value
    56.0

    """

    def __init__(
        self,
        id: int,
        collateral_type: Literal[
            "cash",
            "securities",
            "receivables",
            "inventory",
            "equipment",
            "real_estate",
            "intellectual_property",
            "other",
        ],
        book_value: float,
        haircut: float,
    ) -> None:
        """
        Build a collateral piece.

        Parameters
        ----------
        id : int
            Unsigned 32-bit identifier unique within this workout.
        collateral_type : str
            One of ``cash``, ``securities``, ``receivables``, ``inventory``, ``equipment``, ``real_estate``, ``intellectual_property``, ``other``.
        book_value : float
            Pre-haircut book value (non-negative), in the exposure's currency.
        haircut : float
            Liquidation haircut as a decimal in ``[0, 1]``.

        Raises
        ------
        ValueError
            For an unknown type, a negative value, or a haircut outside
            ``[0, 1]``.
        """
        ...

    @property
    def id(self) -> int:
        """
        Identifier of this collateral piece.

        Returns
        -------
        int
            Unsigned identifier unique within the workout.

        Notes
        -----
        This accessor does not raise. It reads the stored value.
        """
        ...

    @property
    def collateral_type(self) -> str:
        """
        Canonical collateral-type label.

        Returns
        -------
        str
            Canonical collateral-type label.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def book_value(self) -> float:
        """
        Pre-haircut book value.

        Returns
        -------
        float
            Pre-haircut book value.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def haircut(self) -> float:
        """
        Liquidation haircut as a decimal in ``[0, 1]``.

        Returns
        -------
        float
            Liquidation haircut as a decimal in ``[0, 1]``.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def liquidation_value(self) -> float:
        """
        ``book_value * (1 - haircut)``.

        Returns
        -------
        float
            ``book_value * (1 - haircut)``.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @staticmethod
    def from_json(json: str) -> CollateralPiece:
        """
        Deserialize a ``CollateralPiece`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        CollateralPiece
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``CollateralPiece`` JSON.

        Examples
        --------
        >>> from finstack_quant.models.credit import lgd
        >>> value = lgd.CollateralPiece(2, "cash", 10.0, 0.0)
        >>> lgd.CollateralPiece.from_json(value.to_json()).to_json() == value.to_json()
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

class WorkoutCosts:
    """
    Direct and indirect workout cost rates as decimal fractions of EAD.

    Examples
    --------
    >>> from finstack_quant.models.credit import lgd
    >>> lgd.WorkoutCosts(0.05, 0.03).total_rate
    0.08

    """

    def __init__(self, direct_cost_rate: float, indirect_cost_rate: float) -> None:
        """
        Build a cost specification.

        Parameters
        ----------
        direct_cost_rate : float
            Direct (legal, administrative) costs as a decimal fraction of
            EAD (>= 0).
        indirect_cost_rate : float
            Indirect (opportunity) costs as a decimal fraction of EAD (>= 0).

        Raises
        ------
        ValueError
            For negative or non-finite rates.
        """
        ...

    @staticmethod
    def zero() -> WorkoutCosts:
        """
        Zero workout costs.

        Returns
        -------
        WorkoutCosts
            Both rates ``0.0``.

        Notes
        -----
        This constructor does not raise.

        Examples
        --------
        >>> from finstack_quant.models.credit import lgd
        >>> lgd.WorkoutCosts.zero().total_rate
        0.0
        """
        ...

    @property
    def direct_cost_rate(self) -> float:
        """
        Direct cost rate (decimal fraction of EAD).

        Returns
        -------
        float
            Direct cost rate (decimal fraction of EAD).

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def indirect_cost_rate(self) -> float:
        """
        Indirect cost rate (decimal fraction of EAD).

        Returns
        -------
        float
            Indirect cost rate (decimal fraction of EAD).

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def total_rate(self) -> float:
        """
        ``direct_cost_rate + indirect_cost_rate``.

        Returns
        -------
        float
            ``direct_cost_rate + indirect_cost_rate``.

        Raises
        ------
        RuntimeError
            If adding the two rates would overflow.
        """
        ...
    @staticmethod
    def from_json(json: str) -> WorkoutCosts:
        """
        Deserialize a ``WorkoutCosts`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        WorkoutCosts
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``WorkoutCosts`` JSON.

        Examples
        --------
        >>> from finstack_quant.models.credit import lgd
        >>> value = lgd.WorkoutCosts(0.05, 0.03)
        >>> lgd.WorkoutCosts.from_json(value.to_json()).to_json() == value.to_json()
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

class WorkoutLgdResult(_FactoryOnly):
    """
    Net recovery, LGD, and recovery rate from a workout evaluation.

    Examples
    --------
    >>> from finstack_quant.models.credit import lgd
    >>> model = lgd.WorkoutLgd.from_json(
    ...     '{"collateral": [{"id": 1, "collateral_type": "real_estate", "book_value": 80.0, "haircut": 0.3}],'
    ...     ' "costs": {"direct_cost_rate": 0.05, "indirect_cost_rate": 0.03},'
    ...     ' "workout_years": 2.0, "discount_rate": 0.05}'
    ... )
    >>> result = model.evaluate(100.0)
    >>> assert abs(result.lgd - 0.564625850340136) < 1e-12
    >>> assert abs(result.recovery_rate - 0.43537414965986393) < 1e-12

    """

    @property
    def signed_proceeds(self) -> float:
        """
        Present collateral proceeds less resolution costs before flooring.

        Returns
        -------
        float
            Signed amount on the supplied EAD basis.

        Notes
        -----
        This accessor does not raise. It reads the stored value.
        """
        ...

    @property
    def net_recovery(self) -> float:
        """
        Post-cost, post-discount recovery amount (floored at zero), in EAD units.

        Returns
        -------
        float
            Post-cost, post-discount recovery amount (floored at zero), in EAD units.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def lgd(self) -> float:
        """
        Loss given default as a decimal in ``[0, 1]``.

        Returns
        -------
        float
            Loss given default as a decimal in ``[0, 1]``.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def recovery_rate(self) -> float:
        """
        Recovery rate ``1 - lgd`` as a decimal in ``[0, 1]``.

        Returns
        -------
        float
            Recovery rate ``1 - lgd`` as a decimal in ``[0, 1]``.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @staticmethod
    def from_json(json: str) -> WorkoutLgdResult:
        """
        Deserialize a ``WorkoutLgdResult`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        WorkoutLgdResult
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``WorkoutLgdResult`` JSON.

        Examples
        --------
        >>> from finstack_quant.models.credit import lgd
        >>> piece = lgd.CollateralPiece(2, "cash", 50.0, 0.0)
        >>> value = (
        ...     lgd.WorkoutLgd
        ...     .builder()
        ...     .workout_years(2.0)
        ...     .discount_rate(0.05)
        ...     .collateral(piece)
        ...     .costs(lgd.WorkoutCosts.zero())
        ...     .build()
        ...     .evaluate(100.0)
        ... )
        >>> lgd.WorkoutLgdResult.from_json(value.to_json()) == value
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
        """Export workout LGD metrics as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Single-row table with ``signed_proceeds``, ``net_recovery``, ``lgd``, and ``recovery_rate``.

        Raises
        ------
        ValueError
            If the value cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pandas.DataFrame:
        """Export workout LGD metrics as a single-row pandas ``DataFrame``.

        Returns
        -------
        pandas.DataFrame
            Single-row frame with ``signed_proceeds``, ``net_recovery``, ``lgd``, and ``recovery_rate``.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the value cannot be represented as a pandas DataFrame.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export workout LGD metrics as a single-row Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            Single-row frame with ``signed_proceeds``, ``net_recovery``, ``lgd``, and ``recovery_rate``.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the value cannot be represented as a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export workout LGD metrics as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Single-row table with ``signed_proceeds``, ``net_recovery``, ``lgd``, and ``recovery_rate``.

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

class WorkoutLgd(_FactoryOnly):
    """
    Workout (collateral-waterfall) LGD model built via ``WorkoutLgd.builder()``.

    Signed proceeds discount capped collateral less costs at resolution.
    Net recovery floors this amount at zero. Recovery rate is the direct
    quotient of net recovery and EAD, and LGD is its complement.

    Examples
    --------
    >>> from finstack_quant.models.credit import lgd
    >>> model = (
    ...     lgd.WorkoutLgd
    ...     .builder()
    ...     .collateral(lgd.CollateralPiece(2, "cash", 50.0, 0.0))
    ...     .workout_years(0.0)
    ...     .discount_rate(0.0)
    ...     .costs(lgd.WorkoutCosts.zero())
    ...     .build()
    ... )
    >>> model.evaluate(100.0).lgd
    0.5

    """

    @staticmethod
    def builder() -> WorkoutLgdBuilder:
        """
        Start a fluent builder (the only construction entry point).

        Returns
        -------
        WorkoutLgdBuilder
            Empty builder requiring explicit costs, duration and discount rate.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> from finstack_quant.models.credit import lgd
        >>> isinstance(
        ...     lgd.WorkoutLgd.builder().workout_years(2.0).discount_rate(0.05).costs(lgd.WorkoutCosts.zero()).build(),
        ...     lgd.WorkoutLgd,
        ... )
        True
        """
        ...

    def evaluate(self, ead: float) -> WorkoutLgdResult:
        """
        Evaluate net recovery, LGD, and recovery rate at ``ead``.

        Parameters
        ----------
        ead : float
            Exposure at default (> 0), in the collateral's currency.

        Returns
        -------
        WorkoutLgdResult
            Signed proceeds, bounded recovery amount, LGD and recovery rate.

        Raises
        ------
        ValueError
            If ``ead`` is non-finite or non-positive.
        RuntimeError
            If a required discounted amount cannot be represented.
        RuntimeError
            If the workout discount factor cannot be represented.
        """
        ...

    @property
    def collateral(self) -> list[CollateralPiece]:
        """
        Ordered collateral waterfall, highest priority first.

        Returns
        -------
        list[lgd.CollateralPiece]
            Ordered collateral waterfall, highest priority first.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def workout_years(self) -> float:
        """
        Expected workout duration in years.

        Returns
        -------
        float
            Expected workout duration in years.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def discount_rate(self) -> float:
        """
        Annual decimal discount rate over the workout horizon.

        Returns
        -------
        float
            Annual decimal discount rate over the workout horizon.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def costs(self) -> WorkoutCosts:
        """
        Direct and indirect cost rates.

        Returns
        -------
        lgd.WorkoutCosts
            Direct and indirect cost rates.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    def to_arrow(self) -> ArrowTable:
        """Export the collateral waterfall as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Table with ``id``, ``collateral_type``, ``book_value``, and ``haircut``; one row per piece.

        Raises
        ------
        ValueError
            If the value cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pandas.DataFrame:
        """Export the collateral waterfall as a pandas ``DataFrame``.

        Returns
        -------
        pandas.DataFrame
            Frame with ``id``, ``collateral_type``, ``book_value``, and ``haircut``; one row per piece.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the value cannot be represented as a pandas DataFrame.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export the collateral waterfall as a Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            Frame with ``id``, ``collateral_type``, ``book_value``, and ``haircut``; one row per piece.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the value cannot be represented as a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export the collateral waterfall as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Table with ``id``, ``collateral_type``, ``book_value``, and ``haircut``; one row per piece.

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
    def from_json(json: str) -> WorkoutLgd:
        """
        Deserialize a ``WorkoutLgd`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        WorkoutLgd
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``WorkoutLgd`` JSON.

        Examples
        --------
        >>> from finstack_quant.models.credit import lgd
        >>> value = (
        ...     lgd.WorkoutLgd.builder().workout_years(2.0).discount_rate(0.05).costs(lgd.WorkoutCosts.zero()).build()
        ... )
        >>> lgd.WorkoutLgd.from_json(value.to_json()).to_json() == value.to_json()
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

class WorkoutLgdBuilder(_FactoryOnly):
    """
    Fluent builder for :class:`WorkoutLgd`; obtain via ``WorkoutLgd.builder()``.

    Supply ``workout_years``, ``discount_rate`` and ``costs`` before :meth:`build`.

    Examples
    --------
    >>> from finstack_quant.models.credit import lgd
    >>> builder = lgd.WorkoutLgd.builder().workout_years(2.0).discount_rate(0.05)
    >>> builder.costs(lgd.WorkoutCosts.zero()).build().workout_years
    2.0

    """

    def collateral(self, piece: CollateralPiece) -> WorkoutLgdBuilder:
        """
        Append one collateral piece to the waterfall (highest priority first).

        Parameters
        ----------
        piece : CollateralPiece
            Collateral to append.

        Returns
        -------
        WorkoutLgdBuilder
            ``self`` for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by :meth:`build`.
        """
        ...

    def collateral_pieces(self, pieces: list[CollateralPiece]) -> WorkoutLgdBuilder:
        """
        Append several collateral pieces in order.

        Parameters
        ----------
        pieces : list[CollateralPiece]
            Collateral to append, highest priority first.

        Returns
        -------
        WorkoutLgdBuilder
            ``self`` for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by :meth:`build`.
        """
        ...

    def workout_years(self, years: float) -> WorkoutLgdBuilder:
        """
        Set the expected workout duration.

        Parameters
        ----------
        years : float
            Workout duration in years (>= 0).

        Returns
        -------
        WorkoutLgdBuilder
            ``self`` for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by :meth:`build`.
        """
        ...

    def discount_rate(self, rate: float) -> WorkoutLgdBuilder:
        """
        Set the discount rate over the workout horizon.

        Parameters
        ----------
        rate : float
            Annual decimal discount rate (>= 0).

        Returns
        -------
        WorkoutLgdBuilder
            ``self`` for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by :meth:`build`.
        """
        ...

    def costs(self, costs: WorkoutCosts) -> WorkoutLgdBuilder:
        """
        Set the workout cost rates.

        Parameters
        ----------
        costs : WorkoutCosts
            Direct and indirect cost rates.

        Returns
        -------
        WorkoutLgdBuilder
            ``self`` for chaining.

        Raises
        ------
        ValueError
            If the builder was already consumed by :meth:`build`.
        """
        ...

    def build(self) -> WorkoutLgd:
        """
        Validate and build the model; the builder is consumed.

        Returns
        -------
        WorkoutLgd
            Validated workout model.

        Raises
        ------
        ValueError
            If controls are missing, duration or rate is negative or non-finite,
            collateral IDs repeat, or the builder was already consumed.
        """
        ...

class DownturnLgd(_FactoryOnly):
    """
    Downturn LGD adjuster (stressed approximation or scenario floor).

    Examples
    --------
    >>> from finstack_quant.models.credit import lgd
    >>> lgd.DownturnLgd.add_on_and_floor(0.05, 0.25).adjust(0.10)
    0.25

    """

    @staticmethod
    def stressed(asset_correlation: float, lgd_sensitivity: float, stress_quantile: float) -> DownturnLgd:
        """
        Stressed approximation:
        ``LGD_base + lgd_sensitivity * sqrt(rho) * Phi^-1(q) * sqrt(LGD_base * (1 - LGD_base))``.

        Parameters
        ----------
        asset_correlation : float
            Asset correlation ``rho`` in ``[0, 1]``.
        lgd_sensitivity : float
            Finite nonnegative LGD sensitivity to the systematic factor.
        stress_quantile : float
            Downturn quantile in ``[0.5, 1)``, e.g. ``0.999``.

        Returns
        -------
        DownturnLgd
            Adjuster with ``method == "stressed_approximation"``.

        Raises
        ------
        ValueError
            On out-of-range parameters.

        Examples
        --------
        >>> from finstack_quant.models.credit import lgd
        >>> stress = lgd.DownturnLgd.stressed(0.15, 0.4, 0.999)
        >>> assert abs(stress.adjust(0.4) - 0.6345321420766021) < 1e-10
        """
        ...

    @staticmethod
    def add_on_and_floor(add_on: float, floor: float) -> DownturnLgd:
        """
        Scenario LGD is ``min(1, max(LGD_base + add_on, floor))``.

        Parameters
        ----------
        add_on : float
            Flat increment over base LGD in ``[0, 1]``.
        floor : float
            Absolute LGD floor in ``[0, 1]``.

        Returns
        -------
        DownturnLgd
            Adjuster with ``method == "add_on_and_floor"``.

        Raises
        ------
        ValueError
            On out-of-range parameters.

        Examples
        --------
        >>> from finstack_quant.models.credit import lgd
        >>> lgd.DownturnLgd.add_on_and_floor(0.05, 0.25).adjust(0.30)
        0.35
        """
        ...

    def adjust(self, base_lgd: float) -> float:
        """
        Downturn LGD for ``base_lgd``, clamped to ``[0, 1]``.

        Parameters
        ----------
        base_lgd : float
            Through-the-cycle LGD as a decimal in ``[0, 1]``.

        Returns
        -------
        float
            Downturn LGD as a decimal.

        Raises
        ------
        ValueError
            If ``base_lgd`` is non-finite or outside ``[0, 1]``.
        """
        ...

    @property
    def method(self) -> str:
        """
        Canonical method name: ``"stressed_approximation"`` or ``"add_on_and_floor"``.

        Returns
        -------
        str
            Canonical method name: ``"stressed_approximation"`` or ``"add_on_and_floor"``.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @property
    def params(self) -> Any:
        """
        Method parameters as a mapping in canonical JSON form.

        Returns
        -------
        Any
            Method parameters as a mapping in canonical JSON form.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
    @staticmethod
    def from_json(json: str) -> DownturnLgd:
        """
        Deserialize a ``DownturnLgd`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        DownturnLgd
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``DownturnLgd`` JSON.

        Examples
        --------
        >>> from finstack_quant.models.credit import lgd
        >>> value = lgd.DownturnLgd.add_on_and_floor(0.05, 0.25)
        >>> lgd.DownturnLgd.from_json(value.to_json()).to_json() == value.to_json()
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

class EadCalculator:
    """
    Exposure-at-default calculator: ``EAD = drawn + undrawn * CCF``.

    Examples
    --------
    >>> from finstack_quant.models.credit import lgd
    >>> calc = lgd.EadCalculator(60.0, 40.0, 0.75)
    >>> (calc.ead, calc.utilization)
    (90.0, 0.6)

    """

    def __init__(self, drawn: float, undrawn: float, ccf: float) -> None:
        """
        Build a calculator with an explicit credit conversion factor.

        Parameters
        ----------
        drawn : float
            Currently drawn amount (>= 0).
        undrawn : float
            Undrawn commitment (>= 0).
        ccf : float
            Credit conversion factor as a decimal in ``[0, 1]``.

        Raises
        ------
        ValueError
            For negative or non-finite amounts or a CCF outside ``[0, 1]``.
        """
        ...

    @staticmethod
    def term_loan(drawn: float) -> EadCalculator:
        """
        Fully drawn term loan (no undrawn component, CCF ``1.0``).

        Parameters
        ----------
        drawn : float
            Drawn principal (>= 0).

        Returns
        -------
        EadCalculator
            Calculator whose ``ead`` equals ``drawn``.

        Raises
        ------
        ValueError
            If ``drawn`` is negative or non-finite.

        Examples
        --------
        >>> from finstack_quant.models.credit import lgd
        >>> lgd.EadCalculator.term_loan(100.0).ead
        100.0
        """
        ...

    def leq_from_observed_ead(self, observed_ead: float) -> float | None:
        """
        Loan-equivalent exposure implied by an observed EAD.

        Parameters
        ----------
        observed_ead : float
            Finite nonnegative observed exposure on the same currency and measurement basis.

        Returns
        -------
        float | None
            ``(observed_ead - drawn) / undrawn``, or ``None`` when there is
            no undrawn amount. Negative and above-one observations are retained.

        Raises
        ------
        ValueError
            If the observation is invalid or the ratio is unrepresentable.
        """
        ...

    @property
    def ead(self) -> float:
        """
        ``drawn + undrawn * ccf``.

        Returns
        -------
        float
            ``drawn + undrawn * ccf``.

        Raises
        ------
        ValueError
            If the requested monetary amount is unrepresentable.
        """
        ...
    @property
    def utilization(self) -> float | None:
        """
        Read the drawn share of commitment without forming the cash sum.

        Returns
        -------
        float | None
            Decimal fraction, or None when drawn and undrawn balances are both zero.

        Notes
        -----
        Reading this stored value does not raise.
        """
        ...
    @property
    def total_commitment(self) -> float:
        """
        ``drawn + undrawn``.

        Returns
        -------
        float
            ``drawn + undrawn``.

        Raises
        ------
        ValueError
            If the requested monetary amount is unrepresentable.
        """
        ...
    @staticmethod
    def from_json(json: str) -> EadCalculator:
        """
        Deserialize a ``EadCalculator`` from its canonical JSON form.

        Parameters
        ----------
        json : str
            JSON text produced by :meth:`to_json` (strict serde; unknown or
            invalid fields are rejected).

        Returns
        -------
        EadCalculator
            Reconstructed value.

        Raises
        ------
        ValueError
            If the payload is not valid ``EadCalculator`` JSON.

        Examples
        --------
        >>> from finstack_quant.models.credit import lgd
        >>> value = lgd.EadCalculator(60.0, 40.0, 0.75)
        >>> lgd.EadCalculator.from_json(value.to_json()).to_json() == value.to_json()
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

def seniority_calibration_ids() -> list[str]:
    """
    Seniority recovery calibration IDs held by the embedded credit registry.

    Each ID is accepted unchanged as the ``calibration_id`` of
    :func:`seniority_recovery_stats`. Authored order implies no default.

    Returns
    -------
    list[str]
        Exact scenario IDs in authored order.

    Raises
    ------
    ValueError
        If the embedded registry is malformed.

    Examples
    --------
    >>> from finstack_quant.models.credit import lgd
    >>> lgd.seniority_calibration_ids()
    ['illustrative_recovery_a_v1', 'illustrative_recovery_b_v1']

    """
    ...

def seniority_recovery_stats(
    seniority: Literal[
        "1st_lien_secured",
        "2nd_lien_secured",
        "senior_secured",
        "senior_unsecured",
        "subordinated",
        "junior_subordinated",
    ],
    calibration_id: str,
) -> BetaRecovery:
    """
    Historical Beta recovery distribution for a seniority class.

    Parameters
    ----------
    seniority : str
        One of ``1st_lien_secured``, ``2nd_lien_secured``,
        ``senior_secured``, ``senior_unsecured``, ``subordinated``,
        ``junior_subordinated``.
    calibration_id : str
        Exact registry methodology ID, such as ``"illustrative_recovery_a_v1"``
        or ``"illustrative_recovery_b_v1"``. Aliases are rejected.

    Returns
    -------
    BetaRecovery
        Moment-matched Beta distribution for the class.

    Raises
    ------
    ValueError
        If ``seniority`` is unknown, or the selected
        calibration has no entry for the class.
    KeyError
        If ``calibration_id`` is not registered.

    Examples
    --------
    >>> from finstack_quant.models.credit import lgd
    >>> lgd.seniority_recovery_stats("senior_secured", "illustrative_recovery_a_v1").mean
    0.52

    """
    ...
