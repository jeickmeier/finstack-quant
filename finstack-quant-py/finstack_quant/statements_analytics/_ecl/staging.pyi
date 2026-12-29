"""Stub declarations mirroring ``finstack-quant-py/src/bindings/statements_analytics/ecl/staging.rs``."""

from __future__ import annotations

from collections.abc import Sequence
from decimal import Decimal
from datetime import date
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable
from typing import Any, Literal, ClassVar, NotRequired, TypedDict
import pandas as pd
import polars as pl
from finstack_quant.statements_analytics._ecl.model import Exposure, compute_ecl

class Stage(_FactoryOnly):
    """IFRS 9 impairment stage.

    ``Stage.STAGE_1`` measures a 12-month ECL; ``Stage.STAGE_2`` and
    ``Stage.STAGE_3`` measure lifetime ECL (Stage 3 is credit-impaired).
    ``str(stage)`` returns the serde name (``"stage1"``, ``"stage2"``, ``"stage3"``)
    accepted wherever a stage string is taken.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import Stage
    >>> str(Stage.from_name("stage2"))
    'stage2'
    >>> Stage.STAGE_2 == Stage.from_name("stage2")
    True
    """

    STAGE_1: ClassVar[Stage]
    """Performing: 12-month ECL."""
    STAGE_2: ClassVar[Stage]
    """Significant increase in credit risk: lifetime ECL."""
    STAGE_3: ClassVar[Stage]
    """Credit-impaired: lifetime ECL with PD = 1."""

    @classmethod
    def from_name(cls, name: str) -> Stage:
        """
        Parse the serde name (``"stage1"``, ``"stage2"`` or ``"stage3"``).

        Parameters
        ----------
        name : str
            Serde stage name; one of ``"stage1"``, ``"stage2"`` or
            ``"stage3"``, matching the wire representation exactly.

        Returns
        -------
        Stage
            The impairment stage the name denotes.

        Raises
        ------
        ValueError
            If ``name`` is not one of the three serde names.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import Stage
        >>> str(Stage.from_name("stage2"))
        'stage2'
        """
        ...

    def __str__(self) -> str:
        """Serde name used in JSON and accepted by ``compute_ecl(stage=...)``."""
        ...

    def __repr__(self) -> str:
        """Return a debug representation such as ``"Stage.STAGE_1"``."""
        ...

    def __reduce__(self) -> tuple[object, tuple[type[Stage], str]]:
        """Return the reconstruction callable and class-member lookup for pickle.

        Returns
        -------
        tuple[object, tuple[type[Stage], str]]
            The ``getattr`` callable, the ``Stage`` class, and this member's name.
        """
        ...

class QualitativeFlags:
    """
    Qualitative SICR and default-evidence flags for staging (IFRS 9 B5.5.17 / B5.5.37).

    Every parameter is keyword-only: Rust reads the keywords as the
    ``QualitativeFlags`` serde struct, in which every flag defaults to
    ``False`` and every list to ``[]``.

    Raises
    ------
    ValueError
        If a keyword is unknown or a value does not have its wire form.
    TypeError
        If a positional argument is passed.

    Parameters
    ----------
    watchlist : bool
        Exposure is on an internal watchlist (SICR indicator). Default ``False``.
    forbearance : bool
        Forbearance measures were granted (SICR indicator). Default ``False``.
    adverse_conditions : bool
        Adverse business, financial or economic conditions (SICR indicator).
        Default ``False``.
    custom : list[str]
        Additional caller-defined SICR flags; any non-empty entry counts as an
        active flag. Default ``[]``.
    bankruptcy : bool
        Objective evidence of default: bankruptcy or similar proceedings.
        Default ``False``.
    distressed_modification : bool
        Objective evidence of default: distressed restructuring. Default ``False``.
    cross_default : bool
        Objective evidence of default: cross-default triggered. Default ``False``.
    other_default_evidence : list[str]
        Additional caller-defined default-evidence flags. Default ``[]``.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import QualitativeFlags
    >>> QualitativeFlags(watchlist=True).active_flags
    ['watchlist']
    """
    def __init__(
        self,
        *,
        watchlist: bool = False,
        forbearance: bool = False,
        adverse_conditions: bool = False,
        custom: list[str] = ...,
        bankruptcy: bool = False,
        distressed_modification: bool = False,
        cross_default: bool = False,
        other_default_evidence: list[str] = ...,
    ) -> None: ...
    @property
    def watchlist(self) -> bool:
        """
        Internal watchlist flag (SICR indicator).

        This property does not raise.

        Returns
        -------
        bool
            Internal watchlist flag (SICR indicator).
        """
    @property
    def forbearance(self) -> bool:
        """
        Forbearance flag (SICR indicator).

        This property does not raise.

        Returns
        -------
        bool
            Forbearance flag (SICR indicator).
        """
    @property
    def adverse_conditions(self) -> bool:
        """
        Adverse-conditions flag (SICR indicator).

        This property does not raise.

        Returns
        -------
        bool
            Adverse-conditions flag (SICR indicator).
        """
    @property
    def custom(self) -> list[str]:
        """
        Caller-defined SICR flags.

        This property does not raise.

        Returns
        -------
        list[str]
            Caller-defined SICR flags.
        """
    @property
    def bankruptcy(self) -> bool:
        """
        Bankruptcy flag (objective evidence of default).

        This property does not raise.

        Returns
        -------
        bool
            Bankruptcy flag (objective evidence of default).
        """
    @property
    def distressed_modification(self) -> bool:
        """
        Distressed-modification flag (objective evidence of default).

        This property does not raise.

        Returns
        -------
        bool
            Distressed-modification flag (objective evidence of default).
        """
    @property
    def cross_default(self) -> bool:
        """
        Cross-default flag (objective evidence of default).

        This property does not raise.

        Returns
        -------
        bool
            Cross-default flag (objective evidence of default).
        """
    @property
    def other_default_evidence(self) -> list[str]:
        """
        Caller-defined default-evidence flags.

        This property does not raise.

        Returns
        -------
        list[str]
            Caller-defined default-evidence flags.
        """
    @property
    def active_flags(self) -> list[str]:
        """
        Names of the active SICR flags, in waterfall order.

        This property does not raise.

        Returns
        -------
        list[str]
            Names of the active SICR flags, in waterfall order.
        """
    @property
    def active_default_evidence(self) -> list[str]:
        """
        Names of the active default-evidence flags, in waterfall order.

        This property does not raise.

        Returns
        -------
        list[str]
            Names of the active default-evidence flags, in waterfall order.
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
    def from_json(json: str) -> QualitativeFlags:
        """
        Deserialize from canonical JSON.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`, in this type's
            canonical wire schema.

        Returns
        -------
        QualitativeFlags
            The value decoded from the supplied JSON document.

        Raises
        ------
        ValueError
            If ``json`` is not a valid ``QualitativeFlags`` document.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import QualitativeFlags
        >>> QualitativeFlags.from_json("{")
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

class StagingConfig:
    """
    IFRS 9 staging policy: SICR thresholds, days-past-due backstops, qualitative
    switches and curing windows.

    Every parameter is keyword-only and required. Supply a complete policy
    rather than combining custom parameters with embedded assumptions. To
    select the complete embedded policy, omit ``config`` when calling
    ``classify_stage``. Explicit ``None`` disables the relative PD trigger or
    selects the default rating scale; no other field takes ``None``.

    Raises
    ------
    ValueError
        If a required keyword is missing, a keyword is unknown, a value does
        not have its wire form (``None`` for a non-optional field, a
        non-finite float), the absolute or enabled relative threshold is
        negative, or ``dpd_stage2_threshold`` is not below
        ``dpd_stage3_threshold``.
    TypeError
        If a positional argument is passed.

    Parameters
    ----------
    pd_delta_absolute : float
        Absolute remaining-window PD increase (decimal, ``0.01`` = 1pp) that
        fires the Stage 2 SICR trigger. The embedded policy uses ``0.01``.
    pd_delta_relative : float | None
        Finite non-negative relative remaining-window PD multiple that fires
        Stage 2; ``None`` disables the trigger. The embedded policy uses
        ``2.0`` (PD doubled).
    rating_downgrade_notches : int
        Downgrade notches from origination that fire Stage 2; ``0`` disables
        the trigger. The embedded policy uses ``3``. With the trigger enabled
        and no other SICR trigger active, classification rejects a lone
        rating or a rating absent from the scale.
    rating_scale_labels : list[str] | None
        Ordered best-to-worst rating labels used to count notches; ``None``
        uses the 10-state S&P/Fitch scale.
    dpd_stage2_threshold : int
        Days past due at or above which the Stage 2 backstop fires; must be
        below ``dpd_stage3_threshold``. The embedded policy uses ``30``.
    dpd_stage3_threshold : int
        Days past due at or above which Stage 3 is forced. The embedded
        policy uses ``90``.
    qualitative_triggers_enabled : bool
        Whether any active SICR flag fires Stage 2.
    stage3_qualitative_triggers_enabled : bool
        Whether default-evidence flags force Stage 3.
    cure_periods_stage2_to_1 : int
        Consecutive performing periods required to cure Stage 2 to Stage 1.
        The embedded policy uses ``3``.
    cure_periods_stage3_to_2 : int
        Consecutive performing periods required to cure Stage 3 to Stage 2.
        The embedded policy uses ``12``.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import StagingConfig
    >>> policy = StagingConfig(
    ...     pd_delta_absolute=0.02,
    ...     pd_delta_relative=None,
    ...     rating_downgrade_notches=3,
    ...     rating_scale_labels=None,
    ...     dpd_stage2_threshold=30,
    ...     dpd_stage3_threshold=90,
    ...     qualitative_triggers_enabled=True,
    ...     stage3_qualitative_triggers_enabled=True,
    ...     cure_periods_stage2_to_1=3,
    ...     cure_periods_stage3_to_2=12,
    ... )
    >>> policy.pd_delta_absolute
    0.02
    """
    def __init__(
        self,
        *,
        pd_delta_absolute: float,
        pd_delta_relative: float | None,
        rating_downgrade_notches: int,
        rating_scale_labels: list[str] | None,
        dpd_stage2_threshold: int,
        dpd_stage3_threshold: int,
        qualitative_triggers_enabled: bool,
        stage3_qualitative_triggers_enabled: bool,
        cure_periods_stage2_to_1: int,
        cure_periods_stage3_to_2: int,
    ) -> None: ...
    @property
    def pd_delta_absolute(self) -> float:
        """
        Absolute remaining-window PD increase (decimal) that fires Stage 2.

        This property does not raise.

        Returns
        -------
        float
            Absolute remaining-window PD increase (decimal) that fires Stage 2.
        """
    @property
    def pd_delta_relative(self) -> float | None:
        """
        Relative remaining-window PD multiple that fires Stage 2.

        This property does not raise.

        Returns
        -------
        float | None
            Finite non-negative relative threshold, or ``None`` when disabled.
        """
    @property
    def rating_downgrade_notches(self) -> int:
        """
        Downgrade notches that fire Stage 2 (``0`` = disabled).

        This property does not raise.

        Returns
        -------
        int
            Downgrade notches that fire Stage 2 (``0`` = disabled).
        """
    @property
    def rating_scale_labels(self) -> list[str] | None:
        """
        Ordered best-to-worst rating labels, or ``None`` for the default scale.

        This property does not raise.

        Returns
        -------
        list[str] | None
            Ordered best-to-worst rating labels, or ``None`` for the default scale.
        """
    @property
    def dpd_stage2_threshold(self) -> int:
        """
        Days past due at or above which the Stage 2 backstop fires.

        This property does not raise.

        Returns
        -------
        int
            Days past due at or above which the Stage 2 backstop fires.
        """
    @property
    def dpd_stage3_threshold(self) -> int:
        """
        Days past due at or above which Stage 3 is forced.

        This property does not raise.

        Returns
        -------
        int
            Days past due at or above which Stage 3 is forced.
        """
    @property
    def qualitative_triggers_enabled(self) -> bool:
        """
        Whether active SICR flags fire Stage 2.

        This property does not raise.

        Returns
        -------
        bool
            Whether active SICR flags fire Stage 2.
        """
    @property
    def stage3_qualitative_triggers_enabled(self) -> bool:
        """
        Whether default-evidence flags force Stage 3.

        This property does not raise.

        Returns
        -------
        bool
            Whether default-evidence flags force Stage 3.
        """
    @property
    def cure_periods_stage2_to_1(self) -> int:
        """
        Performing periods required to cure Stage 2 to Stage 1.

        This property does not raise.

        Returns
        -------
        int
            Performing periods required to cure Stage 2 to Stage 1.
        """
    @property
    def cure_periods_stage3_to_2(self) -> int:
        """
        Performing periods required to cure Stage 3 to Stage 2.

        This property does not raise.

        Returns
        -------
        int
            Performing periods required to cure Stage 3 to Stage 2.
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
            If a threshold is negative/non-finite or the value cannot be serialized to JSON.
        """
    @staticmethod
    def from_json(json: str) -> StagingConfig:
        """
        Deserialize from canonical JSON (unknown fields are rejected).

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`, in this type's
            canonical wire schema.

        Returns
        -------
        StagingConfig
            Deserialize from canonical JSON (unknown fields are rejected).

        Raises
        ------
        ValueError
            If ``json`` is malformed or a threshold is negative/non-finite.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import StagingConfig
        >>> StagingConfig.from_json("{")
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

class StageResult(_FactoryOnly):
    """Outcome of IFRS 9 stage classification with its trigger audit trail.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import StageResult
    >>> str(StageResult.from_json('{"stage":"stage1","triggers":["no_trigger"],"cured":false}').stage)
    'stage1'
    """
    @property
    def stage(self) -> Stage:
        """
        IFRS 9 impairment stage assigned to the exposure.

        This property does not raise.

        Returns
        -------
        Stage
            Stage 1, 2 or 3 as decided by the staging rules.
        """
    @property
    def triggers(self) -> list[str]:
        """
        Ordered trigger audit trail rendered by the canonical Rust display
        (``["no_trigger"]`` for a clean Stage 1).

        This property does not raise.

        Returns
        -------
        list[str]
            Ordered trigger audit trail rendered by the canonical Rust display (``["no_trigger"]`` for a clean Stage 1).
        """
    @property
    def cured(self) -> bool:
        """
        Whether the exposure was cured down from a higher previous stage.

        This property does not raise.

        Returns
        -------
        bool
            Whether the exposure was cured down from a higher previous stage.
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
    def from_json(json: str) -> StageResult:
        """
        Deserialize from canonical JSON.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`, in this type's
            canonical wire schema.

        Returns
        -------
        StageResult
            The value decoded from the supplied JSON document.

        Raises
        ------
        ValueError
            If ``json`` is not a valid ``StageResult`` document.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import StageResult
        >>> StageResult.from_json("{")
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

def classify_stage(
    exposure: Exposure, current_pd: float, origination_pd: float, config: StagingConfig | None = None
) -> StageResult:
    """Classify an exposure into an IFRS 9 stage.

    Runs the full Rust staging waterfall: the Stage 3 days-past-due backstop,
    default-evidence flags, the absolute and relative PD-delta SICR tests
    (``current_pd`` versus ``origination_pd``), the rating-downgrade notch test,
    qualitative SICR flags, the Stage 2 days-past-due backstop and curing.
    Both supplied PDs must cover ``min(remaining_maturity_years, 30.0)`` years from
    reporting; the original PD must be conditional on survival to reporting.
    The caller aligns these scalar risks to that window before classification.

    Parameters
    ----------
    exposure : Exposure
        The credit exposure; ``ead``, ``lgd`` and ``eir`` do not affect staging.
    current_pd : float
        Reporting-date probability of default over the capped remaining window,
        a decimal in ``[0, 1]``.
    origination_pd : float
        Initial-recognition expected probability in ``[0, 1]`` over the same
        window, conditional on survival to reporting. For original cumulative
        probabilities ``F``, elapsed years ``a`` and capped horizon ``h``, use
        ``(F(a + h) - F(a)) / (1 - F(a))``.
    config : StagingConfig | None
        Complete staging policy. ``None`` selects the complete embedded
        policy (1pp absolute PD delta, 2x relative multiple, 3 notches,
        30/90 DPD backstops, qualitative triggers on, 3/12 cure periods).

    Returns
    -------
    StageResult
        Assigned ``stage`` plus the ordered ``triggers`` audit trail and the
        ``cured`` flag.

    Raises
    ------
    TypeError
        If either PD is not a real numeric value.
    ValueError
        If PDs are non-finite or outside [0, 1], maturity or staging thresholds
        are invalid, or an applicable relative PD ratio is not finite. At zero
        origination PD, only the absolute PD increase is tested. With the
        notch trigger enabled and no other SICR trigger active, also raised
        for a lone rating or a rating absent from the scale. Stage 3
        backstops skip PD-delta testing.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import Exposure, classify_stage
    >>> exp = Exposure(
    ...     id="loan",
    ...     currency="USD",
    ...     ead=1_000_000.0,
    ...     lgd=0.45,
    ...     eir=0.06,
    ...     remaining_maturity_years=3.0,
    ...     days_past_due=35,
    ... )
    >>> str(classify_stage(exp, current_pd=0.02, origination_pd=0.015).stage)
    'stage2'
    """
