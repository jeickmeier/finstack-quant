"""Stub declarations mirroring ``finstack-quant-py/src/bindings/covenants/forecast.rs``."""

from __future__ import annotations

from collections.abc import Sequence
from datetime import date
from typing import Any, Literal

import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable
from finstack_quant.covenants._engine import CovenantEngine
from finstack_quant.covenants._report import (
    CovenantOutcome,
    HeadroomOverflow,
    IndeterminateReason,
    ThresholdSource,
)
from finstack_quant.covenants._spec import (
    BoundKind,
    CovenantScope,
    CovenantSpec,
    CovenantValue,
    DateLike,
)
from finstack_quant.reporting.accessors import CovenantForecastPlots

ForecastModeKind = Literal["deterministic", "analytic", "monte_carlo"]
SamplingEndpointFlag = Literal["interior", "zero_hit", "all_hit"]
BreachInclusionReason = Literal["base_case_breach", "probability_alert"]

class CovenantForecastConfig(_FactoryOnly):
    """Explicit forecast mode, scope, and stochastic alert cutoff configuration.

    Construct via :meth:`deterministic`, :meth:`analytic`, :meth:`monte_carlo`,
    or :meth:`from_json`.

    Examples
    --------
    >>> from finstack_quant.covenants import CovenantForecastConfig
    >>> cfg = CovenantForecastConfig.deterministic("maintenance")
    >>> cfg.scope, cfg.mode_kind, cfg.breach_probability_cutoff
    ('maintenance', 'deterministic', None)
    """

    @staticmethod
    def deterministic(scope: CovenantScope) -> CovenantForecastConfig:
        """Create a deterministic forecast configuration.

        Parameters
        ----------
        scope : Literal["maintenance", "incurrence"]
            Testing scope for batch forecasts.

        Returns
        -------
        CovenantForecastConfig
            Deterministic configuration with ``breach_probability_cutoff=None``.

        Raises
        ------
        ValueError
            If ``scope`` is invalid.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantForecastConfig
        >>> CovenantForecastConfig.deterministic("incurrence").mode_kind
        'deterministic'
        """
        ...

    @staticmethod
    def analytic(
        scope: CovenantScope,
        volatility: float,
        reference_date: DateLike,
        breach_probability_cutoff: float,
    ) -> CovenantForecastConfig:
        """Create an analytic lognormal marginal breach-probability configuration.

        Parameters
        ----------
        scope : Literal["maintenance", "incurrence"]
            Testing scope for batch forecasts.
        volatility : float
            Finite non-negative annualized log-volatility (ACT/365.25).
        reference_date : date | str
            Explicit horizon anchor date on or before all projected test dates.
        breach_probability_cutoff : float
            Alert cutoff in ``[0, 1]`` (admits ``p > 0 && p >= cutoff``).

        Returns
        -------
        CovenantForecastConfig
            Validated analytic forecast configuration.

        Raises
        ------
        ValueError
            If ``scope``, ``volatility``, ``reference_date``, or cutoff is invalid.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantForecastConfig
        >>> cfg = CovenantForecastConfig.analytic("maintenance", 0.2, "2024-12-31", 0.05)
        >>> cfg.mode_kind, cfg.breach_probability_cutoff
        ('analytic', 0.05)
        """
        ...

    @staticmethod
    def monte_carlo(
        scope: CovenantScope,
        volatility: float,
        reference_date: DateLike,
        num_paths: int,
        seed: int,
        antithetic: bool,
        breach_probability_cutoff: float,
    ) -> CovenantForecastConfig:
        """Create a path-consistent Brownian Monte Carlo forecast configuration.

        Parameters
        ----------
        scope : Literal["maintenance", "incurrence"]
            Testing scope for batch forecasts.
        volatility : float
            Finite non-negative annualized log-volatility (ACT/365.25).
        reference_date : date | str
            Explicit horizon anchor date on or before all projected test dates.
        num_paths : int
            Path count (``>= 2`` plain, or even ``>= 4`` when ``antithetic=True``).
        seed : int
            Explicit RNG seed in ``0..=2**64 - 1``.
        antithetic : bool
            Use ``(Z, -Z)`` antithetic pairing.
        breach_probability_cutoff : float
            Alert cutoff in ``[0, 1]`` (admits ``p > 0 && p >= cutoff``).

        Returns
        -------
        CovenantForecastConfig
            Validated Monte Carlo forecast configuration.

        Raises
        ------
        TypeError
            If ``seed`` is ``bool`` or not an integer.
        ValueError
            If any parameter violates Monte Carlo constraints.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantForecastConfig
        >>> cfg = CovenantForecastConfig.monte_carlo("maintenance", 0.2, "2024-12-31", 100, 42, True, 0.05)
        >>> cfg.mode_kind, cfg.mode["seed"]
        ('monte_carlo', '42')
        """
        ...

    @staticmethod
    def from_json(json: str) -> CovenantForecastConfig:
        """Deserialize and validate a ``CovenantForecastConfig`` from strict JSON text.

        Parameters
        ----------
        json : str
            JSON string matching ``CovenantForecastConfig``.

        Returns
        -------
        CovenantForecastConfig
            Validated configuration.

        Raises
        ------
        ValueError
            If JSON has duplicate keys, unknown fields, or inconsistent mode fields.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantForecastConfig
        >>> cfg = CovenantForecastConfig.deterministic("maintenance")
        >>> CovenantForecastConfig.from_json(cfg.to_json()) == cfg
        True
        """
        ...

    def to_json(self) -> str:
        """Serialize this validated configuration to canonical JSON text.

        Returns
        -------
        str
            Compact canonical JSON string.

        Raises
        ------
        ValueError
            If validation or serialization fails.
        """
        ...

    @property
    def scope(self) -> CovenantScope:
        """Return the configured testing scope.

        Returns
        -------
        CovenantScope
            ``"maintenance"`` or ``"incurrence"``.

        Raises
        ------
        ValueError
            If the stored scope cannot be serialized.
        """
        ...

    @property
    def mode(self) -> dict[str, Any]:
        """Return the tagged ``ForecastMode`` wire mapping.

        Returns
        -------
        dict[str, Any]
            Tagged mode dictionary.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def mode_kind(self) -> ForecastModeKind:
        """Return the mode discriminant (``"deterministic"``, ``"analytic"``, or ``"monte_carlo"``).

        Returns
        -------
        ForecastModeKind
            Mode tag. Does not raise.
        """
        ...

    @property
    def reference_date(self) -> date | None:
        """Return the explicit stochastic horizon anchor date, or ``None`` if deterministic.

        Returns
        -------
        date | None
            Anchor date.

        Raises
        ------
        ValueError
            If the stored date cannot be converted.
        """
        ...

    @property
    def breach_probability_cutoff(self) -> float | None:
        """Return the stochastic probability-alert cutoff, or ``None`` if deterministic.

        Returns
        -------
        float | None
            Cutoff in ``[0, 1]`` or ``None``. Does not raise.
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and JSON argument used by pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            ``(CovenantForecastConfig.from_json, (canonical_json,))``.
        """
        ...

class CovenantForecast(_FactoryOnly):
    """Single-covenant forecast with effective terms, outcomes, and headroom summaries.

    Constructed by :func:`forecast_covenant` or :meth:`from_json`.

    Examples
    --------
    >>> import pandas as pd
    >>> from finstack_quant.covenants import (
    ...     Covenant,
    ...     CovenantForecastConfig,
    ...     CovenantSpec,
    ...     CovenantType,
    ...     forecast_covenant,
    ... )
    >>> cov = Covenant(CovenantType.max_debt_to_ebitda(4.5), "lev", "maintenance", "3M", True, 30)
    >>> spec = CovenantSpec.with_metric(cov, "lev").with_denominator_metric("ebitda")
    >>> df = pd.DataFrame(
    ...     {"lev": [4.0, 5.0], "ebitda": [100.0, 100.0]}, index=pd.to_datetime(["2026-03-31", "2026-06-30"])
    ... )
    >>> fc = forecast_covenant(spec, df, CovenantForecastConfig.deterministic("maintenance"))
    >>> fc.outcomes
    ['passed', 'breached']
    """

    @property
    def plot(self) -> CovenantForecastPlots:
        """Return the chart helper bound to this forecast.

        Returns
        -------
        CovenantForecastPlots
            Plot accessor. Does not raise.
        """
        ...

    @staticmethod
    def from_json(json: str) -> CovenantForecast:
        """Deserialize and validate a ``CovenantForecast`` from strict JSON text.

        Parameters
        ----------
        json : str
            JSON string matching ``CovenantForecast``.

        Returns
        -------
        CovenantForecast
            Validated forecast.

        Raises
        ------
        ValueError
            If JSON has duplicate keys, unknown fields, or inconsistent series lengths/values.

        Examples
        --------
        >>> import pandas as pd
        >>> from finstack_quant.covenants import (
        ...     Covenant,
        ...     CovenantForecast,
        ...     CovenantForecastConfig,
        ...     CovenantSpec,
        ...     CovenantType,
        ...     forecast_covenant,
        ... )
        >>> cov = Covenant(CovenantType.max_debt_to_ebitda(4.5), "lev", "maintenance", "3M", True, 30)
        >>> spec = CovenantSpec.with_metric(cov, "lev").with_denominator_metric("ebitda")
        >>> df = pd.DataFrame({"lev": [4.0], "ebitda": [100.0]}, index=pd.to_datetime(["2026-03-31"]))
        >>> fc = forecast_covenant(spec, df, CovenantForecastConfig.deterministic("maintenance"))
        >>> CovenantForecast.from_json(fc.to_json()) == fc
        True
        """
        ...

    def to_json(self) -> str:
        """Serialize this validated forecast to canonical JSON text.

        Returns
        -------
        str
            Compact canonical JSON string.

        Raises
        ------
        ValueError
            If validation or serialization fails.
        """
        ...

    @property
    def covenant_id(self) -> str:
        """Return the covenant instance label.

        Returns
        -------
        str
            Covenant label. Does not raise.
        """
        ...

    @property
    def covenant_description(self) -> str:
        """Return the static covenant description.

        Returns
        -------
        str
            Static description text. Does not raise.
        """
        ...

    @property
    def effective_descriptions(self) -> list[str]:
        """Return per-date descriptions aligned with effective thresholds.

        Returns
        -------
        list[str]
            Per-date description list. Does not raise.
        """
        ...

    @property
    def comparator(self) -> BoundKind | None:
        """Return the comparison direction, or ``None`` for qualitative covenants.

        Returns
        -------
        BoundKind | None
            Comparison direction.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def resolved_config(self) -> CovenantForecastConfig:
        """Return the resolved configuration used to produce this forecast.

        Returns
        -------
        CovenantForecastConfig
            Resolved configuration. Does not raise.
        """
        ...

    @property
    def sampling_meta(self) -> dict[str, Any] | None:
        """Return Monte Carlo sampling counts when run in Monte Carlo mode.

        Returns
        -------
        dict[str, Any] | None
            ``executed_paths``, ``independent_samples``, and ``antithetic``, or ``None``.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def test_dates(self) -> list[date]:
        """Return the strictly increasing forecast test dates.

        Returns
        -------
        list[date]
            Forecast dates.

        Raises
        ------
        ValueError
            If any stored date cannot be converted.
        """
        ...

    @property
    def outcomes(self) -> list[CovenantOutcome]:
        """Return the explicit evaluation outcome on each test date.

        Returns
        -------
        list[CovenantOutcome]
            Outcome labels.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def projected_values(self) -> list[CovenantValue | None]:
        """Return projected metric values aligned with :attr:`test_dates`.

        Returns
        -------
        list[Money | Decimal | float | None]
            Projected observations. Does not raise.
        """
        ...

    @property
    def thresholds(self) -> list[CovenantValue | None]:
        """Return effective thresholds aligned with :attr:`test_dates`.

        Returns
        -------
        list[Money | Decimal | float | None]
            Effective thresholds. Does not raise.
        """
        ...

    @property
    def threshold_sources(self) -> list[ThresholdSource | None]:
        """Return threshold sources aligned with :attr:`test_dates`.

        Returns
        -------
        list[ThresholdSource | None]
            Threshold source tags.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def headroom(self) -> list[float | None]:
        """Return relative headroom divided by ``|threshold|``.

        Returns
        -------
        list[float | None]
            Relative headroom series. Does not raise.
        """
        ...

    @property
    def headroom_raw(self) -> list[CovenantValue | None]:
        """Return absolute headroom in native metric units.

        Returns
        -------
        list[Money | Decimal | float | None]
            Absolute headroom series. Does not raise.
        """
        ...

    @property
    def headroom_overflow(self) -> list[HeadroomOverflow | None]:
        """Return headroom overflow flags aligned with :attr:`test_dates`.

        Returns
        -------
        list[HeadroomOverflow | None]
            Overflow flags.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def indeterminate_reasons(self) -> list[IndeterminateReason | None]:
        """Return invalid ratio reasons aligned with :attr:`test_dates`.

        Returns
        -------
        list[IndeterminateReason | None]
            Reason tags.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def missing_metrics(self) -> list[str | None]:
        """Return missing metric IDs aligned with :attr:`test_dates`.

        Returns
        -------
        list[str | None]
            Missing observation keys. Does not raise.
        """
        ...

    @property
    def breach_probability(self) -> list[float | None]:
        """Return modeled marginal breach probabilities aligned with :attr:`test_dates`.

        Returns
        -------
        list[float | None]
            Probabilities in ``[0, 1]``, or ``None`` when undefined/unmodeled. Does not raise.
        """
        ...

    @property
    def breach_probability_stderr(self) -> list[float | None]:
        """Return Monte Carlo standard errors aligned with :attr:`breach_probability`.

        Returns
        -------
        list[float | None]
            Standard errors (``0.0`` for deterministic/analytic points, ``None`` if prob is ``None``). Does not raise.
        """
        ...

    @property
    def sampling_endpoint_flags(self) -> list[SamplingEndpointFlag | None]:
        """Return Monte Carlo endpoint hit flags aligned with :attr:`test_dates`.

        Returns
        -------
        list[SamplingEndpointFlag | None]
            ``"interior"``, ``"zero_hit"``, ``"all_hit"``, or ``None``.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def first_breach_date(self) -> date | None:
        """Return the earliest date with a base-case breach.

        Returns
        -------
        date | None
            First breach date or ``None``.

        Raises
        ------
        ValueError
            If the stored date cannot be converted.
        """
        ...

    @property
    def min_headroom_date(self) -> date | None:
        """Return the earliest date achieving :attr:`min_headroom_value`.

        Returns
        -------
        date | None
            Minimum relative headroom date.

        Raises
        ------
        ValueError
            If the stored date cannot be converted.
        """
        ...

    @property
    def min_headroom_value(self) -> float | None:
        """Return the minimum finite relative headroom across test dates.

        Returns
        -------
        float | None
            Minimum relative headroom. Does not raise.
        """
        ...

    @property
    def min_headroom_raw_date(self) -> date | None:
        """Return the earliest date achieving :attr:`min_headroom_raw_value`.

        Returns
        -------
        date | None
            Minimum absolute headroom date.

        Raises
        ------
        ValueError
            If the stored date cannot be converted.
        """
        ...

    @property
    def min_headroom_raw_value(self) -> CovenantValue | None:
        """Return the minimum comparable absolute headroom value.

        Returns
        -------
        Money | Decimal | float | None
            Minimum raw headroom. Does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export this forecast as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Per-date forecast rows.

        Raises
        ------
        ValueError
            If validation or conversion fails.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export this forecast as a pandas DataFrame.

        Returns
        -------
        pd.DataFrame
            Per-date forecast rows.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If validation or conversion fails.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export this forecast as a ``polars.DataFrame``.

        Returns
        -------
        pl.DataFrame
            Per-date forecast rows.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If validation or conversion fails.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export this forecast as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Per-date forecast rows.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If validation or conversion fails.
        """
        ...

    def __len__(self) -> int: ...
    def __arrow_c_stream__(self, requested_schema: Any | None = None) -> Any: ...
    def __arrow_c_schema__(self) -> Any: ...
    def _repr_html_(self) -> str | None: ...
    def __eq__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and JSON argument used by pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            ``(CovenantForecast.from_json, (canonical_json,))``.
        """
        ...

class FutureBreach(_FactoryOnly):
    """Projected base-case breach or stochastic probability alert.

    Examples
    --------
    >>> import pandas as pd
    >>> from finstack_quant.covenants import (
    ...     Covenant,
    ...     CovenantEngine,
    ...     CovenantForecastConfig,
    ...     CovenantSpec,
    ...     CovenantType,
    ...     forecast_breaches,
    ... )
    >>> cov = Covenant(CovenantType.max_debt_to_ebitda(4.5), "lev", "maintenance", "3M", True, 30)
    >>> eng = CovenantEngine([CovenantSpec.with_metric(cov, "lev").with_denominator_metric("ebitda")])
    >>> df = pd.DataFrame({"lev": [5.0], "ebitda": [100.0]}, index=pd.to_datetime(["2026-03-31"]))
    >>> breach = forecast_breaches(eng, df, CovenantForecastConfig.deterministic("maintenance")).breaches[0]
    >>> breach.inclusion_reasons
    ['base_case_breach']
    """

    @staticmethod
    def from_json(json: str) -> FutureBreach:
        """Deserialize and validate a ``FutureBreach`` from strict JSON text.

        Parameters
        ----------
        json : str
            JSON string matching ``FutureBreach``.

        Returns
        -------
        FutureBreach
            Validated future breach record.

        Raises
        ------
        ValueError
            If JSON has duplicate keys, unknown fields, or inconsistent values.

        Examples
        --------
        >>> import pandas as pd
        >>> from finstack_quant.covenants import (
        ...     Covenant,
        ...     CovenantEngine,
        ...     CovenantForecastConfig,
        ...     CovenantSpec,
        ...     CovenantType,
        ...     FutureBreach,
        ...     forecast_breaches,
        ... )
        >>> cov = Covenant(CovenantType.max_debt_to_ebitda(4.5), "lev", "maintenance", "3M", True, 30)
        >>> eng = CovenantEngine([CovenantSpec.with_metric(cov, "lev").with_denominator_metric("ebitda")])
        >>> df = pd.DataFrame({"lev": [5.0], "ebitda": [100.0]}, index=pd.to_datetime(["2026-03-31"]))
        >>> b = forecast_breaches(eng, df, CovenantForecastConfig.deterministic("maintenance")).breaches[0]
        >>> FutureBreach.from_json(b.to_json()) == b
        True
        """
        ...

    def to_json(self) -> str:
        """Serialize this validated breach alert to canonical JSON text.

        Returns
        -------
        str
            Compact canonical JSON string.

        Raises
        ------
        ValueError
            If validation or serialization fails.
        """
        ...

    @property
    def covenant_id(self) -> str:
        """Return the covenant instance label.

        Returns
        -------
        str
            Covenant label. Does not raise.
        """
        ...

    @property
    def covenant_description(self) -> str:
        """Return the effective-threshold-aligned description on :attr:`breach_date`.

        Returns
        -------
        str
            Covenant description. Does not raise.
        """
        ...

    @property
    def breach_date(self) -> date:
        """Return the test date of the breach or alert.

        Returns
        -------
        date
            Breach date.

        Raises
        ------
        ValueError
            If the stored date cannot be converted.
        """
        ...

    @property
    def outcome(self) -> CovenantOutcome:
        """Return the base-case evaluation outcome on :attr:`breach_date`.

        Returns
        -------
        CovenantOutcome
            Outcome tag.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def projected_value(self) -> CovenantValue | None:
        """Return the projected metric value when numerically assessed.

        Returns
        -------
        Money | Decimal | float | None
            Projected observation. Does not raise.
        """
        ...

    @property
    def threshold(self) -> CovenantValue:
        """Return the effective threshold on :attr:`breach_date`.

        Returns
        -------
        Money | Decimal | float
            Effective threshold. Does not raise.
        """
        ...

    @property
    def threshold_source(self) -> ThresholdSource:
        """Return the source of :attr:`threshold`.

        Returns
        -------
        ThresholdSource
            Source label.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def headroom(self) -> float | None:
        """Return relative headroom when representable.

        Returns
        -------
        float | None
            Relative headroom. Does not raise.
        """
        ...

    @property
    def headroom_raw(self) -> CovenantValue | None:
        """Return absolute headroom when representable.

        Returns
        -------
        Money | Decimal | float | None
            Absolute headroom. Does not raise.
        """
        ...

    @property
    def headroom_overflow(self) -> HeadroomOverflow | None:
        """Return the headroom overflow flag, if any.

        Returns
        -------
        HeadroomOverflow | None
            Overflow tag.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def indeterminate_reason(self) -> IndeterminateReason | None:
        """Return the invalid ratio reason when contractual-breach applied.

        Returns
        -------
        IndeterminateReason | None
            Reason tag.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def breach_probability(self) -> float | None:
        """Return the modeled marginal breach probability when defined.

        Returns
        -------
        float | None
            Probability in ``[0, 1]`` or ``None``. Does not raise.
        """
        ...

    @property
    def breach_probability_stderr(self) -> float | None:
        """Return the standard error aligned with :attr:`breach_probability`.

        Returns
        -------
        float | None
            Standard error or ``None``. Does not raise.
        """
        ...

    @property
    def sampling_endpoint_flag(self) -> SamplingEndpointFlag | None:
        """Return the Monte Carlo endpoint hit flag, if applicable.

        Returns
        -------
        SamplingEndpointFlag | None
            Endpoint flag or ``None``.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def inclusion_reasons(self) -> list[BreachInclusionReason]:
        """Return the reasons this record appears in the breach alert list.

        Returns
        -------
        list[BreachInclusionReason]
            Non-empty list containing ``"base_case_breach"`` and/or ``"probability_alert"``.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and JSON argument used by pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            ``(FutureBreach.from_json, (canonical_json,))``.
        """
        ...

class BatchCovenantForecast(_FactoryOnly):
    """Complete batch forecast separating full coverage from breach alerts.

    Constructed by :func:`forecast_breaches` or :meth:`from_json`.

    Examples
    --------
    >>> import pandas as pd
    >>> from finstack_quant.covenants import (
    ...     Covenant,
    ...     CovenantEngine,
    ...     CovenantForecastConfig,
    ...     CovenantSpec,
    ...     CovenantType,
    ...     forecast_breaches,
    ... )
    >>> cov = Covenant(CovenantType.max_debt_to_ebitda(4.5), "lev", "maintenance", "3M", True, 30)
    >>> eng = CovenantEngine([CovenantSpec.with_metric(cov, "lev").with_denominator_metric("ebitda")])
    >>> df = pd.DataFrame({"lev": [3.5], "ebitda": [100.0]}, index=pd.to_datetime(["2026-03-31"]))
    >>> batch = forecast_breaches(eng, df, CovenantForecastConfig.deterministic("maintenance"))
    >>> len(batch.coverage), len(batch.breaches)
    (1, 0)
    """

    @staticmethod
    def from_json(json: str) -> BatchCovenantForecast:
        """Deserialize and validate a ``BatchCovenantForecast`` from strict JSON text.

        Parameters
        ----------
        json : str
            JSON string matching ``BatchCovenantForecast``.

        Returns
        -------
        BatchCovenantForecast
            Validated batch forecast.

        Raises
        ------
        ValueError
            If JSON has duplicate keys, unknown fields, or inconsistent coverage/breaches.

        Examples
        --------
        >>> import pandas as pd
        >>> from finstack_quant.covenants import (
        ...     BatchCovenantForecast,
        ...     Covenant,
        ...     CovenantEngine,
        ...     CovenantForecastConfig,
        ...     CovenantSpec,
        ...     CovenantType,
        ...     forecast_breaches,
        ... )
        >>> cov = Covenant(CovenantType.max_debt_to_ebitda(4.5), "lev", "maintenance", "3M", True, 30)
        >>> eng = CovenantEngine([CovenantSpec.with_metric(cov, "lev").with_denominator_metric("ebitda")])
        >>> df = pd.DataFrame({"lev": [3.5], "ebitda": [100.0]}, index=pd.to_datetime(["2026-03-31"]))
        >>> batch = forecast_breaches(eng, df, CovenantForecastConfig.deterministic("maintenance"))
        >>> BatchCovenantForecast.from_json(batch.to_json()) == batch
        True
        """
        ...

    def to_json(self) -> str:
        """Serialize this validated batch forecast to canonical JSON text.

        Returns
        -------
        str
            Compact canonical JSON string.

        Raises
        ------
        ValueError
            If validation or serialization fails.
        """
        ...

    def coverage_table(self) -> ArrowTable:
        """Export every ``(test_date, covenant_id)`` coverage entry as an Arrow table.

        Returns
        -------
        ArrowTable
            Per-date, per-covenant coverage rows.

        Raises
        ------
        ValueError
            If validation or table construction fails.
        """
        ...

    @property
    def config(self) -> CovenantForecastConfig:
        """Return the resolved configuration used for this batch forecast.

        Returns
        -------
        CovenantForecastConfig
            Resolved configuration. Does not raise.
        """
        ...

    @property
    def sampling_meta(self) -> dict[str, Any] | None:
        """Return Monte Carlo sampling counts when run in Monte Carlo mode.

        Returns
        -------
        dict[str, Any] | None
            Sampling counts mapping, or ``None``.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def test_dates(self) -> list[date]:
        """Return the strictly increasing projected test dates.

        Returns
        -------
        list[date]
            Forecast dates.

        Raises
        ------
        ValueError
            If any stored date cannot be converted.
        """
        ...

    @property
    def coverage(self) -> list[dict[str, Any]]:
        """Return full coverage records for every selected ``(test_date, covenant_id)``.

        Returns
        -------
        list[dict[str, Any]]
            Serialized ``ForecastCoverageEntry`` records.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def breaches(self) -> list[FutureBreach]:
        """Return sorted base-case breaches and stochastic probability alerts.

        Returns
        -------
        list[FutureBreach]
            Alert entries sorted by ``(breach_date, covenant_id)``. Does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export :attr:`breaches` as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Sorted breach rows.

        Raises
        ------
        ValueError
            If validation or conversion fails.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export :attr:`breaches` as a pandas DataFrame.

        Returns
        -------
        pd.DataFrame
            Sorted breach rows.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If validation or conversion fails.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export :attr:`breaches` as a ``polars.DataFrame``.

        Returns
        -------
        pl.DataFrame
            Sorted breach rows.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If validation or conversion fails.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export :attr:`breaches` as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Sorted breach rows.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If validation or conversion fails.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: Any | None = None) -> Any: ...
    def __arrow_c_schema__(self) -> Any: ...
    def _repr_html_(self) -> str | None: ...
    def __eq__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and JSON argument used by pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            ``(BatchCovenantForecast.from_json, (canonical_json,))``.
        """
        ...

def forecast_covenant(
    spec: CovenantSpec,
    metrics: Any,
    config: CovenantForecastConfig,
    *,
    date_col: str | None = None,
    is_actual_col: str | None = None,
) -> CovenantForecast:
    """Forecast one covenant over the projected dates of a dated metric frame.

    Parameters
    ----------
    spec : CovenantSpec
        Validated covenant specification.
    metrics : pandas.DataFrame | polars.DataFrame | ArrowTable | pyarrow.Table
        Dated observations (sorted ascending; duplicates rejected).
    config : CovenantForecastConfig
        Explicit forecast mode, scope, and stochastic cutoff configuration.
    date_col : str | None, default None
        Optional explicit date column name.
    is_actual_col : str | None, default None
        Optional explicit boolean actual/projected flag column name.

    Returns
    -------
    CovenantForecast
        Per-date forecast with outcomes, thresholds, headroom, and probabilities.

    Raises
    ------
    KeyError
        If ``date_col`` or ``is_actual_col`` is absent.
    TypeError
        If ``metrics`` or cell values have invalid types.
    ValueError
        If no projected dates exist, dates repeat, or config/terms/values are invalid.

    Examples
    --------
    >>> import pandas as pd
    >>> from finstack_quant.covenants import (
    ...     Covenant,
    ...     CovenantForecastConfig,
    ...     CovenantSpec,
    ...     CovenantType,
    ...     forecast_covenant,
    ... )
    >>> cov = Covenant(CovenantType.max_debt_to_ebitda(4.5), "lev", "maintenance", "3M", True, 30)
    >>> spec = CovenantSpec.with_metric(cov, "lev").with_denominator_metric("ebitda")
    >>> df = pd.DataFrame(
    ...     {"lev": [4.0, 5.0], "ebitda": [100.0, 100.0]}, index=pd.to_datetime(["2026-03-31", "2026-06-30"])
    ... )
    >>> forecast_covenant(spec, df, CovenantForecastConfig.deterministic("maintenance")).outcomes
    ['passed', 'breached']
    """
    ...

def forecast_breaches(
    engine: CovenantEngine,
    metrics: Any,
    config: CovenantForecastConfig,
    *,
    date_col: str | None = None,
    is_actual_col: str | None = None,
) -> BatchCovenantForecast:
    """Forecast every covenant in ``config.scope`` over projected dates.

    Parameters
    ----------
    engine : CovenantEngine
        Valid covenant engine.
    metrics : pandas.DataFrame | polars.DataFrame | ArrowTable | pyarrow.Table
        Dated observations (sorted ascending; duplicates rejected).
    config : CovenantForecastConfig
        Explicit forecast mode, scope, and stochastic cutoff configuration.
    date_col : str | None, default None
        Optional explicit date column name.
    is_actual_col : str | None, default None
        Optional explicit boolean actual/projected flag column name.

    Returns
    -------
    BatchCovenantForecast
        Full coverage alongside sorted base-case breaches and stochastic alerts.

    Raises
    ------
    KeyError
        If ``date_col`` or ``is_actual_col`` is absent.
    TypeError
        If ``metrics`` or cell values have invalid types.
    ValueError
        If no projected dates exist, dates repeat, or engine/config/values are invalid.

    Examples
    --------
    >>> import pandas as pd
    >>> from finstack_quant.covenants import (
    ...     Covenant,
    ...     CovenantEngine,
    ...     CovenantForecastConfig,
    ...     CovenantSpec,
    ...     CovenantType,
    ...     forecast_breaches,
    ... )
    >>> cov = Covenant(CovenantType.max_debt_to_ebitda(4.5), "lev", "maintenance", "3M", True, 30)
    >>> eng = CovenantEngine([CovenantSpec.with_metric(cov, "lev").with_denominator_metric("ebitda")])
    >>> df = pd.DataFrame(
    ...     {"lev": [4.0, 5.0], "ebitda": [100.0, 100.0]}, index=pd.to_datetime(["2026-03-31", "2026-06-30"])
    ... )
    >>> len(forecast_breaches(eng, df, CovenantForecastConfig.deterministic("maintenance")).breaches)
    1
    """
    ...

def breaches_table(breaches: Sequence[FutureBreach]) -> ArrowTable:
    """Export a sequence of :class:`FutureBreach` records as an Arrow table.

    Parameters
    ----------
    breaches : Sequence[FutureBreach]
        Breach alerts in caller order.

    Returns
    -------
    ArrowTable
        Arrow table matching ``BatchCovenantForecast.to_arrow()``.

    Raises
    ------
    ValueError
        If any breach fails validation or table construction fails.

    Examples
    --------
    >>> import pandas as pd
    >>> from finstack_quant.covenants import (
    ...     Covenant,
    ...     CovenantEngine,
    ...     CovenantForecastConfig,
    ...     CovenantSpec,
    ...     CovenantType,
    ...     breaches_table,
    ...     forecast_breaches,
    ... )
    >>> cov = Covenant(CovenantType.max_debt_to_ebitda(4.5), "lev", "maintenance", "3M", True, 30)
    >>> eng = CovenantEngine([CovenantSpec.with_metric(cov, "lev").with_denominator_metric("ebitda")])
    >>> df = pd.DataFrame({"lev": [5.0], "ebitda": [100.0]}, index=pd.to_datetime(["2026-03-31"]))
    >>> batch = forecast_breaches(eng, df, CovenantForecastConfig.deterministic("maintenance"))
    >>> breaches_table(batch.breaches).to_pandas()["outcome"].tolist()
    ['breached']
    """
    ...
