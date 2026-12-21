"""Stub declarations mirroring ``finstack-quant-py/src/bindings/statements_analytics/ecl/cecl.rs``."""

from __future__ import annotations

from typing import Literal
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.statements_analytics._ecl.model import EclScenario, Exposure

class CeclConfig:
    """
    US GAAP CECL (ASC 326) measurement policy.

    Every parameter is keyword-only: Rust reads the keywords as the
    ``CeclConfig`` serde struct, and an omitted keyword takes the Rust
    ``CeclConfig::default()`` value (the embedded CECL policy), so
    ``CeclConfig()`` is the canonical policy that ``compute_cecl`` uses when
    ``config`` is ``None``.

    Under ``methodology="pd_lgd_ead"`` each scenario's cumulative-PD schedule
    drives the reasonable-and-supportable forecast through
    ``forecast_horizon_years``; later buckets revert to
    ``historical_annual_pd``, at once (``"immediate"``) or by blending
    hazards linearly over ``reversion_years``. Under ``methodology="warm"``
    the allowance is ``warm_annual_loss_rate`` times the exposure's EAD-years.

    Raises
    ------
    ValueError
        If a keyword is unknown, a value does not have its wire form, a width,
        horizon, recovery time or rate is non-finite or out of range, linear
        ``reversion_years`` is not positive, ``"warm"`` lacks
        ``warm_annual_loss_rate``, or ``"pd_lgd_ead"`` sets it.
    TypeError
        If a positional argument is passed.

    Parameters
    ----------
    bucket_width_years : float
        Integration bucket width in years (``0.25`` = quarterly, the default).
        Must be finite and at least ``0.0001``.
    forecast_horizon_years : float
        Reasonable-and-supportable forecast period in years (default ``2.0``).
    reversion_method : str | dict[str, dict[str, float]]
        ``"immediate"`` (default) or ``{"linear": {"reversion_years": y}}``
        with ``y > 0``.
    historical_annual_pd : float
        Long-run annual PD as a decimal in ``[0, 1]`` that the forecast reverts
        to (default ``0.02``).
    impaired_dpd_threshold : int
        Days past due at or above which the exposure is credit-impaired
        (default ``90``).
    impaired_qualitative_triggers_enabled : bool
        Whether default-evidence flags also mark the exposure credit-impaired
        (default ``True``).
    impaired_time_to_recovery_years : float
        Years to recovery used to discount a credit-impaired loss
        (default ``1.0``).
    discount_expected_losses : bool
        Whether losses are discounted at the exposure EIR (default ``True``).
    methodology : str
        ``"pd_lgd_ead"`` (default) or ``"warm"``.
    warm_annual_loss_rate : float | None
        Annual loss rate as a decimal in ``[0, 1]``; required with, and only
        valid for, ``"warm"``. Default ``None``.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import CeclConfig
    >>> CeclConfig(methodology="warm", warm_annual_loss_rate=0.01).methodology
    'warm'
    """
    def __init__(
        self,
        *,
        bucket_width_years: float = 0.25,
        forecast_horizon_years: float = 2.0,
        reversion_method: str | dict[str, dict[str, float]] = "immediate",
        historical_annual_pd: float = 0.02,
        impaired_dpd_threshold: int = 90,
        impaired_qualitative_triggers_enabled: bool = True,
        impaired_time_to_recovery_years: float = 1.0,
        discount_expected_losses: bool = True,
        methodology: Literal["pd_lgd_ead", "warm"] = "pd_lgd_ead",
        warm_annual_loss_rate: float | None = None,
    ) -> None: ...
    @property
    def bucket_width_years(self) -> float:
        """
        Integration bucket width in years.

        This property does not raise.

        Returns
        -------
        float
            Integration bucket width in years.
        """
    @property
    def forecast_horizon_years(self) -> float:
        """
        Reasonable-and-supportable forecast period in years.

        This property does not raise.

        Returns
        -------
        float
            Forecast period in years.
        """
    @property
    def reversion_method(self) -> str | dict[str, dict[str, float]]:
        """
        Reversion from the forecast to the historical PD, in wire form.

        Raises
        ------
        ValueError
            If the value cannot be converted to its wire form.

        Returns
        -------
        str | dict[str, dict[str, float]]
            ``"immediate"`` or ``{"linear": {"reversion_years": y}}``.
        """
    @property
    def historical_annual_pd(self) -> float:
        """
        Long-run annual PD the forecast reverts to.

        This property does not raise.

        Returns
        -------
        float
            Decimal annual PD in ``[0, 1]``.
        """
    @property
    def impaired_dpd_threshold(self) -> int:
        """
        Days past due at or above which the exposure is credit-impaired.

        This property does not raise.

        Returns
        -------
        int
            Days-past-due threshold.
        """
    @property
    def impaired_qualitative_triggers_enabled(self) -> bool:
        """
        Whether default-evidence flags mark the exposure credit-impaired.

        This property does not raise.

        Returns
        -------
        bool
            Whether default-evidence flags mark the exposure credit-impaired.
        """
    @property
    def impaired_time_to_recovery_years(self) -> float:
        """
        Years to recovery used to discount a credit-impaired loss.

        This property does not raise.

        Returns
        -------
        float
            Years to recovery.
        """
    @property
    def discount_expected_losses(self) -> bool:
        """
        Whether losses are discounted at the exposure EIR.

        This property does not raise.

        Returns
        -------
        bool
            Whether losses are discounted at the exposure EIR.
        """
    @property
    def methodology(self) -> str:
        """
        CECL methodology label.

        This property does not raise.

        Returns
        -------
        str
            ``"pd_lgd_ead"`` or ``"warm"``.
        """
    @property
    def warm_annual_loss_rate(self) -> float | None:
        """
        Annual loss rate used by the WARM methodology.

        This property does not raise.

        Returns
        -------
        float | None
            Decimal loss rate, or ``None`` under ``"pd_lgd_ead"``.
        """
    def to_json(self) -> str:
        """
        Serialize to canonical JSON.

        Returns
        -------
        str
            Canonical JSON encoding of this value, accepted by
            :meth:`from_json`.

        Raises
        ------
        ValueError
            If the configuration is invalid or cannot be serialized to JSON.
        """
    @staticmethod
    def from_json(json: str) -> CeclConfig:
        """
        Deserialize from canonical JSON (unknown fields are rejected).

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`, in this type's
            canonical wire schema. Omitted fields take the policy defaults.

        Returns
        -------
        CeclConfig
            The validated configuration.

        Raises
        ------
        ValueError
            If ``json`` is malformed or the configuration is invalid.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import CeclConfig
        >>> CeclConfig.from_json('{"forecast_horizon_years": 1.0}').forecast_horizon_years
        1.0
        """

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...

class CeclResult(_FactoryOnly):
    """
    Lifetime CECL allowance for one exposure.

    Returned by :func:`compute_cecl`; not constructed directly.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import CeclConfig, Exposure, compute_cecl
    >>> exp = Exposure(id="loan", currency="USD", ead=100.0, lgd=0.4, eir=0.0, remaining_maturity_years=2.0)
    >>> result = compute_cecl(exp, [], CeclConfig(methodology="warm", warm_annual_loss_rate=0.01))
    >>> result.methodology
    'warm'
    """
    @property
    def exposure_id(self) -> str:
        """
        Identifier of the measured exposure.

        This property does not raise.

        Returns
        -------
        str
            Identifier of the measured exposure.
        """
    @property
    def ecl(self) -> float:
        """
        Probability-weighted lifetime allowance.

        This property does not raise.

        Returns
        -------
        float
            Allowance in the exposure's currency units.
        """
    @property
    def horizon(self) -> float:
        """
        Measurement horizon in years.

        This property does not raise.

        Returns
        -------
        float
            Remaining maturity, or the time to recovery for a credit-impaired
            exposure.
        """
    @property
    def methodology(self) -> str:
        """
        CECL methodology used.

        This property does not raise.

        Returns
        -------
        str
            ``"pd_lgd_ead"`` or ``"warm"``.
        """
    def to_json(self) -> str:
        """
        Serialize to canonical JSON.

        Returns
        -------
        str
            Canonical JSON encoding of this value, accepted by
            :meth:`from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
    @staticmethod
    def from_json(json: str) -> CeclResult:
        """
        Deserialize from canonical JSON.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        CeclResult
            The decoded result.

        Raises
        ------
        ValueError
            If ``json`` is malformed.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import CeclResult
        >>> CeclResult.from_json("{")
        Traceback (most recent call last):
        ValueError: ...
        """

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...

def compute_cecl(
    exposure: Exposure,
    scenarios: list[EclScenario],
    config: CeclConfig | None = None,
) -> CeclResult:
    """Compute US GAAP CECL (ASC 326) lifetime expected credit loss.

    Each positive-weight scenario supplies the cumulative-PD schedule for the
    forecast period; beyond ``config.forecast_horizon_years`` conditional PDs
    revert to ``config.historical_annual_pd``. The allowance is the
    probability-weighted sum over buckets of unconditional PD times LGD times
    EAD (``ead`` or ``ead_schedule`` plus ``undrawn * ccf``), discounted at
    the exposure ``eir`` when ``config.discount_expected_losses``. A credit-impaired
    exposure (days past due or default-evidence flags) is measured as
    ``EAD - (1 - LGD) * EAD * DF(time_to_recovery)``. The WARM methodology
    reads no scenario.

    Parameters
    ----------
    exposure : Exposure
        The credit exposure to measure; its ``remaining_maturity_years`` is
        the lifetime horizon and its ratings are not read.
    scenarios : list[EclScenario]
        Unique named scenarios with exact weights summing to one. Every
        positive-weight scenario needs a schedule starting at ``(0, 0)`` that
        covers ``min(remaining_maturity_years, forecast_horizon_years)``; a
        scenario ``lgd_override`` replaces the exposure LGD. May be empty
        under ``methodology="warm"``.
    config : CeclConfig | None
        CECL policy; ``None`` uses ``CeclConfig()``.

    Returns
    -------
    CeclResult
        Lifetime allowance, horizon and methodology.

    Raises
    ------
    ValueError
        If ``scenarios`` is empty or its weights do not sum to one under
        ``"pd_lgd_ead"``, a positive-weight scenario has no schedule or a
        schedule that is invalid or too short, or an exposure input is out
        of range.
    TypeError
        If ``config`` is not a ``CeclConfig`` or a scenario is not an
        ``EclScenario``.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import EclScenario, Exposure, compute_cecl
    >>> exp = Exposure(id="loan", currency="USD", ead=100.0, lgd=0.4, eir=0.0, remaining_maturity_years=2.0)
    >>> base = EclScenario(id="base", weight="1", pd_schedule=[(0.0, 0.0), (2.0, 0.2)])
    >>> abs(compute_cecl(exp, [base]).ecl - 8.0) < 1e-12
    True
    """
