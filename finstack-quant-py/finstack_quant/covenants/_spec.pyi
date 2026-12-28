"""Stub declarations mirroring ``finstack-quant-py/src/bindings/covenants/spec.rs``."""

from __future__ import annotations

from collections.abc import Sequence
from datetime import date
from decimal import Decimal
from typing import Literal

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.config import RoundingMode
from finstack_quant.core.dates import Tenor
from finstack_quant.core.money import Money

DateLike = date | str
TenorLike = Tenor | str
CovenantValue = Money | Decimal | float
ExactDecimalInput = Decimal | int | str
CovenantScope = Literal["maintenance", "incurrence"]
BoundKind = Literal["at_most", "at_least"]
TestDirection = Literal["maximum", "minimum"]
IndeterminatePolicy = Literal["indeterminate", "contractual_breach"]
CureBasis = Literal["numerical_recovery", "documented_cure"]
RateConflictRule = Literal["cumulative", "max_rate", "reject_conflict"]
SweepConflictRule = Literal["max_fraction", "reject_conflict"]
MaturityConflictRule = Literal["earliest_date", "reject_conflict"]

class ComparisonRounding:
    """Agreement-specified decimal rounding applied before covenant comparison.

    Examples
    --------
    >>> from finstack_quant.covenants import ComparisonRounding
    >>> rule = ComparisonRounding(2, "midpoint_away_from_zero")
    >>> rule.scale, rule.mode
    (2, 'midpoint_away_from_zero')
    """

    def __init__(self, scale: int, mode: RoundingMode | str) -> None:
        """Create a validated comparison rounding rule.

        Parameters
        ----------
        scale : int
            Decimal places to round to (``0..=28``).
        mode : RoundingMode | str
            Supported rounding mode (``"bankers"``, ``"midpoint_away_from_zero"``,
            ``"toward_zero"``, ``"floor"``, or ``"ceil"``).

        Raises
        ------
        ValueError
            If ``scale`` exceeds 28 or ``mode`` is invalid/unsupported.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ComparisonRounding:
        """Deserialize and validate a ``ComparisonRounding`` from JSON text.

        Parameters
        ----------
        json : str
            JSON string matching ``ComparisonRounding``.

        Returns
        -------
        ComparisonRounding
            Validated rounding rule.

        Raises
        ------
        ValueError
            If JSON is malformed or violates rounding invariants.

        Examples
        --------
        >>> from finstack_quant.covenants import ComparisonRounding
        >>> r = ComparisonRounding.from_json('{"scale": 2, "mode": "bankers"}')
        >>> r.scale
        2
        """
        ...

    def to_json(self) -> str:
        """Serialize this rounding rule to JSON text.

        Returns
        -------
        str
            Compact JSON string.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def scale(self) -> int:
        """Return the number of decimal places applied before comparison.

        Returns
        -------
        int
            Scale in ``0..=28``. Does not raise.
        """
        ...

    @property
    def mode(self) -> str:
        """Return the canonical rounding mode label.

        Returns
        -------
        str
            Snake-case rounding mode string.

        Raises
        ------
        ValueError
            If the stored mode cannot be serialized.
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and JSON argument used by pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            ``(ComparisonRounding.from_json, (canonical_json,))``.
        """
        ...

class ConsequenceConflictPolicy:
    """Agreement conflict rules for competing covenant breach consequences.

    Examples
    --------
    >>> from finstack_quant.covenants import ConsequenceConflictPolicy
    >>> policy = ConsequenceConflictPolicy(
    ...     rate_increase="max_rate",
    ...     cash_sweep="max_fraction",
    ...     cash_trap="max_fraction",
    ...     accelerate_maturity="earliest_date",
    ... )
    >>> policy.rate_increase
    'max_rate'
    """

    def __init__(
        self,
        *,
        rate_increase: RateConflictRule,
        cash_sweep: SweepConflictRule,
        cash_trap: SweepConflictRule,
        accelerate_maturity: MaturityConflictRule,
    ) -> None:
        """Create an explicit consequence conflict policy.

        Parameters
        ----------
        rate_increase : RateConflictRule
            ``"cumulative"``, ``"max_rate"``, or ``"reject_conflict"``.
        cash_sweep : SweepConflictRule
            ``"max_fraction"`` or ``"reject_conflict"``.
        cash_trap : SweepConflictRule
            ``"max_fraction"`` or ``"reject_conflict"``.
        accelerate_maturity : MaturityConflictRule
            ``"earliest_date"`` or ``"reject_conflict"``.

        Raises
        ------
        ValueError
            If any rule label is not recognized.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ConsequenceConflictPolicy:
        """Deserialize a ``ConsequenceConflictPolicy`` from strict JSON text.

        Parameters
        ----------
        json : str
            JSON string matching ``ConsequenceConflictPolicy``.

        Returns
        -------
        ConsequenceConflictPolicy
            Parsed conflict policy.

        Raises
        ------
        ValueError
            If JSON has duplicate keys, unknown fields, or invalid labels.

        Examples
        --------
        >>> from finstack_quant.covenants import ConsequenceConflictPolicy
        >>> p = ConsequenceConflictPolicy.from_json(
        ...     '{"rate_increase":"cumulative","cash_sweep":"max_fraction","cash_trap":"max_fraction","accelerate_maturity":"earliest_date"}'
        ... )
        >>> p.cash_sweep
        'max_fraction'
        """
        ...

    def to_json(self) -> str:
        """Serialize this policy to canonical JSON text.

        Returns
        -------
        str
            Compact canonical JSON string.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def rate_increase(self) -> RateConflictRule:
        """Return the conflict rule for ``rate_increase`` consequences.

        Returns
        -------
        RateConflictRule
            Configured rate conflict rule.

        Raises
        ------
        ValueError
            If the stored rule cannot be serialized.
        """
        ...

    @property
    def cash_sweep(self) -> SweepConflictRule:
        """Return the conflict rule for ``cash_sweep`` consequences.

        Returns
        -------
        SweepConflictRule
            Configured cash-sweep conflict rule.

        Raises
        ------
        ValueError
            If the stored rule cannot be serialized.
        """
        ...

    @property
    def cash_trap(self) -> SweepConflictRule:
        """Return the conflict rule for ``cash_trap`` consequences.

        Returns
        -------
        SweepConflictRule
            Configured cash-trap conflict rule.

        Raises
        ------
        ValueError
            If the stored rule cannot be serialized.
        """
        ...

    @property
    def accelerate_maturity(self) -> MaturityConflictRule:
        """Return the conflict rule for ``accelerate_maturity`` consequences.

        Returns
        -------
        MaturityConflictRule
            Configured maturity-acceleration conflict rule.

        Raises
        ------
        ValueError
            If the stored rule cannot be serialized.
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and JSON argument used by pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            ``(ConsequenceConflictPolicy.from_json, (canonical_json,))``.
        """
        ...

class CureRecord:
    """Dated evidence recording how and when a breach episode cured.

    Examples
    --------
    >>> from finstack_quant.covenants import CureRecord
    >>> rec = CureRecord("2025-04-15", "documented_cure", "Lender notice #12")
    >>> rec.basis
    'documented_cure'
    """

    def __init__(
        self,
        cured_date: DateLike,
        basis: CureBasis,
        evidence: str,
        *,
        observed_value: CovenantValue | None = None,
    ) -> None:
        """Create validated cure evidence.

        Parameters
        ----------
        cured_date : date | str
            Calendar date on which cure occurred.
        basis : Literal["numerical_recovery", "documented_cure"]
            Permitted cure basis.
        evidence : str
            Non-blank description or document reference.
        observed_value : Money | Decimal | float | None, default None
            Observed metric demonstrating recovery (required for ``numerical_recovery``).

        Raises
        ------
        TypeError
            If ``observed_value`` is ``bool`` or unsupported.
        ValueError
            If ``evidence`` is blank, ``basis`` is invalid, or ``numerical_recovery``
            omits ``observed_value``.
        """
        ...

    @staticmethod
    def from_json(json: str) -> CureRecord:
        """Deserialize and validate a ``CureRecord`` from JSON text.

        Parameters
        ----------
        json : str
            JSON string matching ``CureRecord``.

        Returns
        -------
        CureRecord
            Validated cure record.

        Raises
        ------
        ValueError
            If JSON is malformed or fails cure-record invariants.

        Examples
        --------
        >>> from finstack_quant.covenants import CureRecord
        >>> r = CureRecord.from_json('{"cured_date":"2025-04-15","basis":"documented_cure","evidence":"waiver"}')
        >>> r.evidence
        'waiver'
        """
        ...

    def to_json(self) -> str:
        """Serialize this cure record to JSON text.

        Returns
        -------
        str
            Compact JSON string.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def cured_date(self) -> date:
        """Return the calendar date on which cure occurred.

        Returns
        -------
        date
            Calendar date on which the breach episode was cured.

        Raises
        ------
        ValueError
            If the stored date cannot be converted to ``datetime.date``.
        """
        ...

    @property
    def basis(self) -> CureBasis:
        """Return the permitted cure basis label.

        Returns
        -------
        CureBasis
            ``"numerical_recovery"`` or ``"documented_cure"``.

        Raises
        ------
        ValueError
            If the stored basis cannot be serialized.
        """
        ...

    @property
    def observed_value(self) -> CovenantValue | None:
        """Return the observed metric proving numerical recovery, if supplied.

        Returns
        -------
        Money | Decimal | float | None
            Observed value, or ``None``. Does not raise.
        """
        ...

    @property
    def evidence(self) -> str:
        """Return the non-blank description or reference for this cure.

        Returns
        -------
        str
            Cure evidence text. Does not raise.
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and JSON argument used by pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            ``(CureRecord.from_json, (canonical_json,))``.
        """
        ...

class CovenantType(_FactoryOnly):
    """Financial, monetary, basket, custom, or qualitative covenant type.

    Construct via variant staticmethods or :meth:`from_json`.

    Examples
    --------
    >>> from finstack_quant.covenants import CovenantType
    >>> cov_type = CovenantType.max_debt_to_ebitda(4.5)
    >>> cov_type.covenant_id, cov_type.threshold, cov_type.bound_kind
    ('max_debt_ebitda', 4.5, 'at_most')
    """

    @staticmethod
    def max_debt_to_ebitda(threshold: float) -> CovenantType:
        """Create a maximum Debt/EBITDA covenant (turns).

        Parameters
        ----------
        threshold : float
            Finite non-negative maximum ratio in turns.

        Returns
        -------
        CovenantType
            Validated covenant type.

        Raises
        ------
        ValueError
            If ``threshold`` is non-finite or negative.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantType
        >>> CovenantType.max_debt_to_ebitda(4.5).threshold
        4.5
        """
        ...

    @staticmethod
    def min_interest_coverage(threshold: float) -> CovenantType:
        """Create a minimum interest coverage covenant (turns).

        Parameters
        ----------
        threshold : float
            Finite non-negative minimum ratio in turns.

        Returns
        -------
        CovenantType
            Validated covenant type.

        Raises
        ------
        ValueError
            If ``threshold`` is non-finite or negative.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantType
        >>> CovenantType.min_interest_coverage(2.0).threshold
        2.0
        """
        ...

    @staticmethod
    def min_fixed_charge_coverage(threshold: float) -> CovenantType:
        """Create a minimum fixed-charge coverage covenant (turns).

        Parameters
        ----------
        threshold : float
            Finite non-negative minimum ratio in turns.

        Returns
        -------
        CovenantType
            Validated covenant type.

        Raises
        ------
        ValueError
            If ``threshold`` is non-finite or negative.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantType
        >>> CovenantType.min_fixed_charge_coverage(1.25).threshold
        1.25
        """
        ...

    @staticmethod
    def max_total_leverage(threshold: float) -> CovenantType:
        """Create a maximum total leverage covenant (turns).

        Parameters
        ----------
        threshold : float
            Finite non-negative maximum ratio in turns.

        Returns
        -------
        CovenantType
            Validated covenant type.

        Raises
        ------
        ValueError
            If ``threshold`` is non-finite or negative.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantType
        >>> CovenantType.max_total_leverage(6.0).threshold
        6.0
        """
        ...

    @staticmethod
    def max_senior_leverage(threshold: float) -> CovenantType:
        """Create a maximum senior leverage covenant (turns).

        Parameters
        ----------
        threshold : float
            Finite non-negative maximum ratio in turns.

        Returns
        -------
        CovenantType
            Validated covenant type.

        Raises
        ------
        ValueError
            If ``threshold`` is non-finite or negative.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantType
        >>> CovenantType.max_senior_leverage(4.0).threshold
        4.0
        """
        ...

    @staticmethod
    def min_asset_coverage(threshold: float) -> CovenantType:
        """Create a minimum asset coverage covenant (turns).

        Parameters
        ----------
        threshold : float
            Finite non-negative minimum ratio in turns.

        Returns
        -------
        CovenantType
            Validated covenant type.

        Raises
        ------
        ValueError
            If ``threshold`` is non-finite or negative.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantType
        >>> CovenantType.min_asset_coverage(1.5).threshold
        1.5
        """
        ...

    @staticmethod
    def min_dscr(threshold: float) -> CovenantType:
        """Create a minimum debt service coverage ratio covenant (turns).

        Parameters
        ----------
        threshold : float
            Finite non-negative minimum ratio in turns.

        Returns
        -------
        CovenantType
            Validated covenant type.

        Raises
        ------
        ValueError
            If ``threshold`` is non-finite or negative.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantType
        >>> CovenantType.min_dscr(1.25).threshold
        1.25
        """
        ...

    @staticmethod
    def max_net_debt_to_ebitda(threshold: float) -> CovenantType:
        """Create a maximum net Debt/EBITDA covenant (turns).

        Parameters
        ----------
        threshold : float
            Finite non-negative maximum ratio in turns.

        Returns
        -------
        CovenantType
            Validated covenant type.

        Raises
        ------
        ValueError
            If ``threshold`` is non-finite or negative.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantType
        >>> CovenantType.max_net_debt_to_ebitda(4.0).threshold
        4.0
        """
        ...

    @staticmethod
    def max_ltv(threshold: float) -> CovenantType:
        """Create a maximum loan-to-value covenant (decimal fraction).

        Parameters
        ----------
        threshold : float
            Finite non-negative decimal fraction (e.g., ``0.65`` for 65%).

        Returns
        -------
        CovenantType
            Validated covenant type.

        Raises
        ------
        ValueError
            If ``threshold`` is non-finite or negative.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantType
        >>> CovenantType.max_ltv(0.65).threshold
        0.65
        """
        ...

    @staticmethod
    def min_debt_yield(threshold: float) -> CovenantType:
        """Create a minimum debt-yield covenant (decimal fraction).

        Parameters
        ----------
        threshold : float
            Finite non-negative decimal fraction (e.g., ``0.09`` for 9%).

        Returns
        -------
        CovenantType
            Validated covenant type.

        Raises
        ------
        ValueError
            If ``threshold`` is non-finite or negative.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantType
        >>> CovenantType.min_debt_yield(0.09).threshold
        0.09
        """
        ...

    @staticmethod
    def max_capex(threshold: Money | Decimal) -> CovenantType:
        """Create a maximum capital-expenditure covenant requiring exact ``Money`` or ``Decimal``.

        Parameters
        ----------
        threshold : Money | Decimal
            Non-negative exact monetary or decimal capex limit.

        Returns
        -------
        CovenantType
            Validated covenant type.

        Raises
        ------
        TypeError
            If ``threshold`` is ``bool`` or unsupported.
        ValueError
            If ``threshold`` is a binary ``float`` or negative.

        Examples
        --------
        >>> from decimal import Decimal
        >>> from finstack_quant.covenants import CovenantType
        >>> CovenantType.max_capex(Decimal("50000000")).threshold
        Decimal('50000000')
        """
        ...

    @staticmethod
    def min_liquidity(threshold: Money | Decimal) -> CovenantType:
        """Create a minimum liquidity covenant requiring exact ``Money`` or ``Decimal``.

        Parameters
        ----------
        threshold : Money | Decimal
            Non-negative exact monetary or decimal liquidity floor.

        Returns
        -------
        CovenantType
            Validated covenant type.

        Raises
        ------
        TypeError
            If ``threshold`` is ``bool`` or unsupported.
        ValueError
            If ``threshold`` is a binary ``float`` or negative.

        Examples
        --------
        >>> from decimal import Decimal
        >>> from finstack_quant.covenants import CovenantType
        >>> CovenantType.min_liquidity(Decimal("10000000")).threshold
        Decimal('10000000')
        """
        ...

    @staticmethod
    def negative(restriction: str) -> CovenantType:
        """Create a qualitative negative covenant requiring external assessment.

        Parameters
        ----------
        restriction : str
            Non-blank description of the prohibited action.

        Returns
        -------
        CovenantType
            Validated qualitative covenant type.

        Raises
        ------
        ValueError
            If ``restriction`` is blank.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantType
        >>> CovenantType.negative("No liens").covenant_id
        'negative'
        """
        ...

    @staticmethod
    def affirmative(requirement: str) -> CovenantType:
        """Create a qualitative affirmative covenant requiring external assessment.

        Parameters
        ----------
        requirement : str
            Non-blank description of the required action.

        Returns
        -------
        CovenantType
            Validated qualitative covenant type.

        Raises
        ------
        ValueError
            If ``requirement`` is blank.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantType
        >>> CovenantType.affirmative("Deliver audited financials").covenant_id
        'affirmative'
        """
        ...

    @staticmethod
    def custom(metric: str, test: TestDirection, value: CovenantValue) -> CovenantType:
        """Create a custom numeric covenant with an explicit bound direction.

        Parameters
        ----------
        metric : str
            Non-blank custom metric name.
        test : Literal["maximum", "minimum"]
            Inclusive comparison direction.
        value : Money | Decimal | float
            Finite threshold in the metric's native domain (may be negative).

        Returns
        -------
        CovenantType
            Validated custom covenant type.

        Raises
        ------
        TypeError
            If ``value`` is ``bool`` or unsupported.
        ValueError
            If ``metric`` is blank, ``test`` is invalid, or ``value`` is non-finite.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantType
        >>> CovenantType.custom("ebitda_margin", "minimum", 0.25).bound_kind
        'at_least'
        """
        ...

    @staticmethod
    def basket(name: str, limit: CovenantValue) -> CovenantType:
        """Create a basket utilization upper-bound covenant.

        Parameters
        ----------
        name : str
            Non-blank basket name.
        limit : Money | Decimal | float
            Non-negative finite utilization limit.

        Returns
        -------
        CovenantType
            Validated basket covenant type.

        Raises
        ------
        TypeError
            If ``limit`` is ``bool`` or unsupported.
        ValueError
            If ``name`` is blank or ``limit`` is negative or non-finite.

        Examples
        --------
        >>> from decimal import Decimal
        >>> from finstack_quant.covenants import CovenantType
        >>> CovenantType.basket("general_debt", Decimal("25000000")).bound_kind
        'at_most'
        """
        ...

    @staticmethod
    def from_json(json: str) -> CovenantType:
        """Deserialize and validate a ``CovenantType`` from strict JSON text.

        Parameters
        ----------
        json : str
            JSON string matching the tagged ``CovenantType`` schema.

        Returns
        -------
        CovenantType
            Validated covenant type.

        Raises
        ------
        ValueError
            If JSON has duplicate keys, unknown fields, or invalid values.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantType
        >>> CovenantType.from_json('{"kind":"max_debt_to_ebitda","threshold":4.5}').threshold
        4.5
        """
        ...

    def to_json(self) -> str:
        """Serialize this covenant type to canonical JSON text.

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
        """Return the stable discriminant identifier for this covenant type.

        Returns
        -------
        str
            For example ``"max_debt_ebitda"`` or ``"negative"``. Does not raise.
        """
        ...

    @property
    def threshold(self) -> CovenantValue | None:
        """Return the static threshold, or ``None`` for qualitative covenants.

        Returns
        -------
        Money | Decimal | float | None
            Configured typed threshold. Does not raise.
        """
        ...

    @property
    def bound_kind(self) -> BoundKind | None:
        """Return the inequality direction, or ``None`` for qualitative covenants.

        Returns
        -------
        Literal["at_most", "at_least"] | None
            Comparison direction.

        Raises
        ------
        ValueError
            If the stored label cannot be serialized.
        """
        ...

    @property
    def description(self) -> str:
        """Return the human-readable description with the static threshold.

        Returns
        -------
        str
            For example ``"Debt/EBITDA <= 4.50x"``. Does not raise.
        """
        ...

    def __str__(self) -> str: ...
    def __eq__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and JSON argument used by pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            ``(CovenantType.from_json, (canonical_json,))``.
        """
        ...

class CovenantConsequence(_FactoryOnly):
    """Contractual action triggered when a covenant breach becomes enforceable.

    Examples
    --------
    >>> from decimal import Decimal
    >>> from finstack_quant.covenants import CovenantConsequence
    >>> CovenantConsequence.rate_increase(Decimal("12.5")).kind
    'rate_increase'
    """

    @staticmethod
    def default() -> CovenantConsequence:
        """Create an event-of-default consequence.

        Returns
        -------
        CovenantConsequence
            Default consequence.

        Does not raise.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantConsequence
        >>> CovenantConsequence.default().kind
        'default'
        """
        ...

    @staticmethod
    def rate_increase(bp_increase: ExactDecimalInput) -> CovenantConsequence:
        """Create an exact basis-point margin step-up consequence.

        Parameters
        ----------
        bp_increase : Decimal | int | str
            Non-negative exact basis points (e.g., ``Decimal("12.5")`` or ``200``);
            binary ``float`` is rejected.

        Returns
        -------
        CovenantConsequence
            Validated rate-increase consequence.

        Raises
        ------
        TypeError
            If ``bp_increase`` is a ``float`` or ``bool``.
        ValueError
            If ``bp_increase`` is negative or malformed.

        Examples
        --------
        >>> from decimal import Decimal
        >>> from finstack_quant.covenants import CovenantConsequence
        >>> CovenantConsequence.rate_increase(Decimal("25.5")).kind
        'rate_increase'
        """
        ...

    @staticmethod
    def cash_sweep(sweep_fraction: ExactDecimalInput) -> CovenantConsequence:
        """Create a mandatory excess cash-flow sweep consequence.

        Parameters
        ----------
        sweep_fraction : Decimal | int | str
            Exact decimal fraction in ``[0, 1]``; binary ``float`` is rejected.

        Returns
        -------
        CovenantConsequence
            Validated cash-sweep consequence.

        Raises
        ------
        TypeError
            If ``sweep_fraction`` is a ``float`` or ``bool``.
        ValueError
            If ``sweep_fraction`` is outside ``[0, 1]`` or malformed.

        Examples
        --------
        >>> from decimal import Decimal
        >>> from finstack_quant.covenants import CovenantConsequence
        >>> CovenantConsequence.cash_sweep(Decimal("0.5")).kind
        'cash_sweep'
        """
        ...

    @staticmethod
    def block_distributions() -> CovenantConsequence:
        """Create an equity-distribution restriction consequence.

        Returns
        -------
        CovenantConsequence
            Distribution-block consequence.

        Does not raise.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantConsequence
        >>> CovenantConsequence.block_distributions().kind
        'block_distributions'
        """
        ...

    @staticmethod
    def require_collateral(description: str) -> CovenantConsequence:
        """Create a collateral-posting requirement consequence.

        Parameters
        ----------
        description : str
            Non-blank description of required collateral.

        Returns
        -------
        CovenantConsequence
            Validated collateral consequence.

        Raises
        ------
        ValueError
            If ``description`` is blank.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantConsequence
        >>> CovenantConsequence.require_collateral("Cash collateral").kind
        'require_collateral'
        """
        ...

    @staticmethod
    def accelerate_maturity(new_maturity: DateLike) -> CovenantConsequence:
        """Create a maturity-acceleration consequence.

        Parameters
        ----------
        new_maturity : date | str
            Accelerated maturity date.

        Returns
        -------
        CovenantConsequence
            Maturity-acceleration consequence.

        Raises
        ------
        TypeError
            If ``new_maturity`` is not date-like or ISO text.
        ValueError
            If ``new_maturity`` is invalid.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantConsequence
        >>> CovenantConsequence.accelerate_maturity("2026-07-01").kind
        'accelerate_maturity'
        """
        ...

    @staticmethod
    def draw_stop() -> CovenantConsequence:
        """Create a draw-stop consequence halting new DDTL/revolver drawings.

        Returns
        -------
        CovenantConsequence
            Draw-stop consequence.

        Does not raise.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantConsequence
        >>> CovenantConsequence.draw_stop().kind
        'draw_stop'
        """
        ...

    @staticmethod
    def cash_trap(
        trap_fraction: ExactDecimalInput,
        *,
        reserve_id: str | None = None,
    ) -> CovenantConsequence:
        """Create a cash-trap consequence with an explicit exact fraction.

        Parameters
        ----------
        trap_fraction : Decimal | int | str
            Exact decimal fraction in ``(0, 1]``; binary ``float`` is rejected.
        reserve_id : str | None, default None
            Optional non-blank waterfall reserve ID (traps to retained cash if ``None``).

        Returns
        -------
        CovenantConsequence
            Validated cash-trap consequence.

        Raises
        ------
        TypeError
            If ``trap_fraction`` is a ``float`` or ``bool``.
        ValueError
            If ``trap_fraction`` is outside ``(0, 1]`` or ``reserve_id`` is blank.

        Examples
        --------
        >>> from decimal import Decimal
        >>> from finstack_quant.covenants import CovenantConsequence
        >>> CovenantConsequence.cash_trap(Decimal("1.0"), reserve_id="dsra").kind
        'cash_trap'
        """
        ...

    @staticmethod
    def from_json(json: str) -> CovenantConsequence:
        """Deserialize and validate a ``CovenantConsequence`` from strict JSON text.

        Parameters
        ----------
        json : str
            JSON string matching the tagged ``CovenantConsequence`` schema.

        Returns
        -------
        CovenantConsequence
            Validated consequence.

        Raises
        ------
        ValueError
            If JSON has duplicate keys, unknown fields, or invalid values.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantConsequence
        >>> CovenantConsequence.from_json('{"kind":"draw_stop"}').kind
        'draw_stop'
        """
        ...

    def to_json(self) -> str:
        """Serialize this consequence to canonical JSON text.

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
    def kind(self) -> str:
        """Return the canonical serde tag for this consequence.

        Returns
        -------
        str
            Consequence kind string. Does not raise.
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and JSON argument used by pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            ``(CovenantConsequence.from_json, (canonical_json,))``.
        """
        ...

class SpringingCondition:
    """Inclusive deterministic activation trigger for a springing covenant.

    Examples
    --------
    >>> from finstack_quant.covenants import SpringingCondition
    >>> cond = SpringingCondition("revolver_util", "minimum", 0.35)
    >>> cond.metric_id, cond.test, cond.value
    ('revolver_util', 'minimum', 0.35)
    """

    def __init__(self, metric_id: str, test: TestDirection, value: CovenantValue) -> None:
        """Create a validated springing condition.

        Parameters
        ----------
        metric_id : str
            Non-blank trigger metric identifier.
        test : Literal["maximum", "minimum"]
            Inclusive threshold test direction.
        value : Money | Decimal | float
            Finite trigger value in the metric's native domain.

        Raises
        ------
        TypeError
            If ``value`` is ``bool`` or unsupported.
        ValueError
            If ``metric_id`` is blank, ``test`` is invalid, or ``value`` is non-finite.
        """
        ...

    @staticmethod
    def from_json(json: str) -> SpringingCondition:
        """Deserialize and validate a ``SpringingCondition`` from strict JSON text.

        Parameters
        ----------
        json : str
            JSON string matching ``SpringingCondition``.

        Returns
        -------
        SpringingCondition
            Validated springing condition.

        Raises
        ------
        ValueError
            If JSON has duplicate keys, unknown fields, or invalid values.

        Examples
        --------
        >>> from finstack_quant.covenants import SpringingCondition
        >>> c = SpringingCondition.from_json('{"metric_id":"util","test":{"kind":"minimum","value":0.35}}')
        >>> c.metric_id
        'util'
        """
        ...

    def to_json(self) -> str:
        """Serialize this condition to canonical JSON text.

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
    def metric_id(self) -> str:
        """Return the trigger metric identifier.

        Returns
        -------
        str
            Trigger metric key. Does not raise.
        """
        ...

    @property
    def test(self) -> TestDirection:
        """Return the inclusive comparison direction.

        Returns
        -------
        Literal["maximum", "minimum"]
            Test direction label. Does not raise.
        """
        ...

    @property
    def value(self) -> CovenantValue:
        """Return the typed trigger threshold.

        Returns
        -------
        Money | Decimal | float
            Trigger threshold value. Does not raise.
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and JSON argument used by pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            ``(SpringingCondition.from_json, (canonical_json,))``.
        """
        ...

class Covenant:
    """Financial, monetary, basket, custom, or qualitative covenant terms.

    All operative terms (scope, nominal cadence, activation flag, and cure
    period) must be supplied explicitly.

    Examples
    --------
    >>> from finstack_quant.covenants import Covenant, CovenantType
    >>> cov = Covenant(CovenantType.max_debt_to_ebitda(4.5), "lev", "maintenance", "3M", True, 30)
    >>> cov.label, cov.scope, cov.cure_period_days
    ('lev', 'maintenance', 30)
    """

    def __init__(
        self,
        covenant_type: CovenantType,
        label: str,
        scope: CovenantScope,
        test_frequency: TenorLike,
        is_active: bool,
        cure_period_days: int | None,
    ) -> None:
        """Create a validated covenant with explicit operative terms.

        Parameters
        ----------
        covenant_type : CovenantType
            Financial, monetary, basket, custom, or qualitative definition.
        label : str
            Exact non-blank instance key used in reports, waivers, and history.
        scope : Literal["maintenance", "incurrence"]
            Contractual testing scope.
        test_frequency : Tenor | str
            Nominal testing cadence (metadata; caller selects test dates).
        is_active : bool
            Whether the covenant is active in the agreement.
        cure_period_days : int | None
            Non-negative calendar-day cure window, or ``None`` for no cure period.

        Raises
        ------
        ValueError
            If any operative term violates domain invariants.
        """
        ...

    def with_consequence(self, consequence: CovenantConsequence) -> Covenant:
        """Return a copy with one consequence appended in order.

        Parameters
        ----------
        consequence : CovenantConsequence
            Action executed if breached past cure.

        Returns
        -------
        Covenant
            Updated covenant copy. Does not raise.
        """
        ...

    def with_consequences(self, consequences: Sequence[CovenantConsequence]) -> Covenant:
        """Return a copy with its ordered consequences replaced.

        Parameters
        ----------
        consequences : Sequence[CovenantConsequence]
            Ordered consequences (may be empty).

        Returns
        -------
        Covenant
            Updated covenant copy. Does not raise.
        """
        ...

    def with_springing_condition(self, condition: SpringingCondition) -> Covenant:
        """Return a copy with a springing activation condition attached.

        Parameters
        ----------
        condition : SpringingCondition
            Activation trigger definition.

        Returns
        -------
        Covenant
            Updated covenant copy. Does not raise.
        """
        ...

    def with_indeterminate_policy(self, policy: IndeterminatePolicy) -> Covenant:
        """Return a copy with the chosen invalid-ratio-domain policy.

        Parameters
        ----------
        policy : Literal["indeterminate", "contractual_breach"]
            Classification policy for invalid ratio domains.

        Returns
        -------
        Covenant
            Updated covenant copy.

        Raises
        ------
        ValueError
            If ``policy`` is not a recognized label.
        """
        ...

    def with_comparison_rounding(self, rounding: ComparisonRounding) -> Covenant:
        """Return a copy with agreement-specified comparison rounding attached.

        Parameters
        ----------
        rounding : ComparisonRounding
            Decimal scale and rounding mode applied before comparison.

        Returns
        -------
        Covenant
            Updated covenant copy. Does not raise.
        """
        ...

    @staticmethod
    def from_json(json: str) -> Covenant:
        """Deserialize and validate a ``Covenant`` from strict JSON text.

        Parameters
        ----------
        json : str
            JSON string matching ``Covenant``.

        Returns
        -------
        Covenant
            Validated covenant.

        Raises
        ------
        ValueError
            If JSON has duplicate keys, unknown fields, missing operative fields,
            or invalid terms.

        Examples
        --------
        >>> from finstack_quant.covenants import Covenant, CovenantType
        >>> c = Covenant(CovenantType.max_debt_to_ebitda(4.5), "lev", "maintenance", "3M", True, 30)
        >>> Covenant.from_json(c.to_json()) == c
        True
        """
        ...

    def to_json(self) -> str:
        """Serialize this covenant to canonical JSON text.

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
    def covenant_type(self) -> CovenantType:
        """Return the underlying covenant type definition.

        Returns
        -------
        CovenantType
            Covenant type value. Does not raise.
        """
        ...

    @property
    def test_frequency(self) -> Tenor:
        """Return the nominal agreement testing cadence.

        Returns
        -------
        Tenor
            Testing frequency metadata. Does not raise.
        """
        ...

    @property
    def cure_period_days(self) -> int | None:
        """Return the calendar-day cure window, or ``None`` for no cure period.

        Returns
        -------
        int | None
            Cure window in days. Does not raise.
        """
        ...

    @property
    def consequences(self) -> list[CovenantConsequence]:
        """Return the ordered breach consequences.

        Returns
        -------
        list[CovenantConsequence]
            Consequence actions in contractual order. Does not raise.
        """
        ...

    @property
    def is_active(self) -> bool:
        """Return whether the covenant is active.

        Returns
        -------
        bool
            Active flag. Does not raise.
        """
        ...

    @property
    def scope(self) -> CovenantScope:
        """Return the contractual testing scope.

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
    def springing_condition(self) -> SpringingCondition | None:
        """Return the springing activation trigger, if any.

        Returns
        -------
        SpringingCondition | None
            Activation trigger or ``None``. Does not raise.
        """
        ...

    @property
    def label(self) -> str:
        """Return the unique instance label.

        Returns
        -------
        str
            Report, waiver, and history key. Does not raise.
        """
        ...

    @property
    def indeterminate_policy(self) -> IndeterminatePolicy:
        """Return the invalid ratio-domain policy.

        Returns
        -------
        IndeterminatePolicy
            ``"indeterminate"`` or ``"contractual_breach"``.

        Raises
        ------
        ValueError
            If the stored policy cannot be serialized.
        """
        ...

    @property
    def comparison_rounding(self) -> ComparisonRounding | None:
        """Return the comparison rounding rule, if any.

        Returns
        -------
        ComparisonRounding | None
            Rounding rule or ``None``. Does not raise.
        """
        ...

    @property
    def description(self) -> str:
        """Return the human-readable description with the static threshold.

        Returns
        -------
        str
            Covenant description text. Does not raise.
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and JSON argument used by pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            ``(Covenant.from_json, (canonical_json,))``.
        """
        ...

class ThresholdSchedule:
    """Time-varying step-down or step-up threshold schedule.

    Examples
    --------
    >>> from finstack_quant.covenants import ThresholdSchedule
    >>> sched = ThresholdSchedule([("2025-01-01", 5.0), ("2026-01-01", 4.5)])
    >>> sched.threshold_for("2026-03-31")
    4.5
    """

    def __init__(self, entries: Sequence[tuple[DateLike, CovenantValue]]) -> None:
        """Create a validated threshold schedule sorted ascending by date.

        Parameters
        ----------
        entries : Sequence[tuple[date | str, Money | Decimal | float]]
            Non-empty ``(effective_date, threshold)`` pairs sharing one domain/currency.

        Raises
        ------
        TypeError
            If a threshold is ``bool`` or unsupported.
        ValueError
            If ``entries`` is empty, dates repeat, domains differ, or values are non-finite.
        """
        ...

    def threshold_for(self, test_date: DateLike) -> CovenantValue | None:
        """Return the effective threshold on ``test_date``.

        Parameters
        ----------
        test_date : date | str
            Calendar test date.

        Returns
        -------
        Money | Decimal | float | None
            Latest threshold with ``effective_date <= test_date``, or ``None`` if earlier.

        Raises
        ------
        TypeError
            If ``test_date`` is not date-like or ISO text.
        ValueError
            If ``test_date`` is invalid.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ThresholdSchedule:
        """Deserialize and validate a ``ThresholdSchedule`` from strict JSON text.

        Parameters
        ----------
        json : str
            JSON string representing sorted ``[iso_date, value]`` pairs.

        Returns
        -------
        ThresholdSchedule
            Validated schedule.

        Raises
        ------
        ValueError
            If JSON is malformed, unsorted/duplicated, or mixes domains.

        Examples
        --------
        >>> from finstack_quant.covenants import ThresholdSchedule
        >>> ThresholdSchedule.from_json('[["2025-01-01",5.0]]').threshold_for("2025-06-30")
        5.0
        """
        ...

    def to_json(self) -> str:
        """Serialize this schedule to canonical JSON text.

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
    def entries(self) -> list[tuple[date, CovenantValue]]:
        """Return the sorted ``(effective_date, threshold)`` pairs.

        Returns
        -------
        list[tuple[date, Money | Decimal | float]]
            Schedule entries.

        Raises
        ------
        ValueError
            If a stored date cannot be converted.
        """
        ...

    def __len__(self) -> int: ...
    def __eq__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and JSON argument used by pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            ``(ThresholdSchedule.from_json, (canonical_json,))``.
        """
        ...

class CovenantWaiver:
    """Lender waiver or threshold amendment over an inclusive date window.

    Examples
    --------
    >>> from finstack_quant.covenants import CovenantWaiver
    >>> w = CovenantWaiver("lev", "2025-01-01", "2025-06-30", 5.5, "Q1-Q2 amendment")
    >>> w.amended_threshold
    5.5
    """

    def __init__(
        self,
        covenant_id: str,
        effective_date: DateLike,
        expiry_date: DateLike | None = None,
        amended_threshold: CovenantValue | None = None,
        description: str = "",
    ) -> None:
        """Create a validated covenant waiver or amendment.

        Parameters
        ----------
        covenant_id : str
            Non-blank label of the target covenant.
        effective_date : date | str
            Inclusive start date.
        expiry_date : date | str | None, default None
            Inclusive end date (``None`` for open-ended).
        amended_threshold : Money | Decimal | float | None, default None
            Amended threshold (``None`` for a full waiver).
        description : str, default ""
            Free-text explanation.

        Raises
        ------
        TypeError
            If ``amended_threshold`` is ``bool`` or unsupported.
        ValueError
            If ``covenant_id`` is blank, ``expiry_date < effective_date``, or value is non-finite.
        """
        ...

    @staticmethod
    def from_json(json: str) -> CovenantWaiver:
        """Deserialize and validate a ``CovenantWaiver`` from strict JSON text.

        Parameters
        ----------
        json : str
            JSON string matching ``CovenantWaiver``.

        Returns
        -------
        CovenantWaiver
            Validated waiver.

        Raises
        ------
        ValueError
            If JSON has duplicate keys, unknown fields, or invalid values.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantWaiver
        >>> w = CovenantWaiver("lev", "2025-01-01")
        >>> CovenantWaiver.from_json(w.to_json()) == w
        True
        """
        ...

    def to_json(self) -> str:
        """Serialize this waiver to canonical JSON text.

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
        """Return the target covenant label.

        Returns
        -------
        str
            Covenant instance identifier. Does not raise.
        """
        ...

    @property
    def effective_date(self) -> date:
        """Return the inclusive start date.

        Returns
        -------
        date
            Effective start date.

        Raises
        ------
        ValueError
            If the stored date cannot be converted.
        """
        ...

    @property
    def expiry_date(self) -> date | None:
        """Return the inclusive end date, or ``None`` if open-ended.

        Returns
        -------
        date | None
            Expiry date.

        Raises
        ------
        ValueError
            If the stored date cannot be converted.
        """
        ...

    @property
    def amended_threshold(self) -> CovenantValue | None:
        """Return the amended threshold, or ``None`` for a full waiver.

        Returns
        -------
        Money | Decimal | float | None
            Amended threshold value. Does not raise.
        """
        ...

    @property
    def description(self) -> str:
        """Return the free-text description of the waiver.

        Returns
        -------
        str
            Waiver description. Does not raise.
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and JSON argument used by pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            ``(CovenantWaiver.from_json, (canonical_json,))``.
        """
        ...

class CovenantSpec(_FactoryOnly):
    """Covenant specification pairing terms with explicit metric and denominator bindings.

    Construct via :meth:`with_metric`, :meth:`qualitative`, or :meth:`from_json`.

    Examples
    --------
    >>> from finstack_quant.covenants import Covenant, CovenantSpec, CovenantType
    >>> cov = Covenant(CovenantType.custom("debt_to_ebitda", "maximum", 4.5), "lev", "maintenance", "3M", True, 30)
    >>> spec = CovenantSpec.with_metric(cov, "debt_to_ebitda").with_denominator_metric("ebitda")
    >>> spec.metric_id, spec.denominator_metric_id
    ('debt_to_ebitda', 'ebitda')
    """

    @staticmethod
    def with_metric(covenant: Covenant, metric_id: str) -> CovenantSpec:
        """Create a numeric covenant specification with an explicit metric ID.

        Parameters
        ----------
        covenant : Covenant
            Operative covenant terms.
        metric_id : str
            Exact identifier of the tested metric in the source.

        Returns
        -------
        CovenantSpec
            Numeric specification (built-in ratios also require :meth:`with_denominator_metric`).

        Does not raise.

        Examples
        --------
        >>> from finstack_quant.covenants import Covenant, CovenantSpec, CovenantType
        >>> cov = Covenant(CovenantType.custom("debt_to_ebitda", "maximum", 4.5), "lev", "maintenance", "3M", True, 30)
        >>> CovenantSpec.with_metric(cov, "debt_to_ebitda").metric_id
        'debt_to_ebitda'
        """
        ...

    @staticmethod
    def qualitative(covenant: Covenant) -> CovenantSpec:
        """Create a qualitative (``negative`` / ``affirmative``) specification.

        Parameters
        ----------
        covenant : Covenant
            Qualitative covenant terms.

        Returns
        -------
        CovenantSpec
            Validated qualitative specification.

        Raises
        ------
        ValueError
            If ``covenant`` is numeric or fails validation.

        Examples
        --------
        >>> from finstack_quant.covenants import Covenant, CovenantSpec, CovenantType
        >>> cov = Covenant(CovenantType.negative("No liens"), "neg", "maintenance", "3M", True, None)
        >>> CovenantSpec.qualitative(cov).metric_id is None
        True
        """
        ...

    def with_denominator_metric(self, metric_id: str) -> CovenantSpec:
        """Return a copy bound to an explicit same-period denominator metric.

        Parameters
        ----------
        metric_id : str
            Exact denominator metric identifier.

        Returns
        -------
        CovenantSpec
            Updated specification copy. Does not raise.
        """
        ...

    def with_threshold_schedule(self, schedule: ThresholdSchedule) -> CovenantSpec:
        """Return a copy with a time-varying threshold schedule attached.

        Parameters
        ----------
        schedule : ThresholdSchedule
            Schedule sharing the covenant threshold domain.

        Returns
        -------
        CovenantSpec
            Updated specification copy. Does not raise.
        """
        ...

    @staticmethod
    def from_json(json: str) -> CovenantSpec:
        """Deserialize and validate a ``CovenantSpec`` from strict JSON text.

        Parameters
        ----------
        json : str
            JSON string matching ``CovenantSpec``.

        Returns
        -------
        CovenantSpec
            Validated specification.

        Raises
        ------
        ValueError
            If JSON has duplicate keys, unknown fields, missing required bindings,
            or domain/sign mismatches.

        Examples
        --------
        >>> from finstack_quant.covenants import Covenant, CovenantSpec, CovenantType
        >>> cov = Covenant(CovenantType.negative("No liens"), "neg", "maintenance", "3M", True, None)
        >>> s = CovenantSpec.qualitative(cov)
        >>> CovenantSpec.from_json(s.to_json()) == s
        True
        """
        ...

    def to_json(self) -> str:
        """Serialize this specification to canonical JSON text.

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
    def covenant(self) -> Covenant:
        """Return the operative covenant terms.

        Returns
        -------
        Covenant
            Covenant instance. Does not raise.
        """
        ...

    @property
    def metric_id(self) -> str | None:
        """Return the bound metric ID, or ``None`` for qualitative covenants.

        Returns
        -------
        str | None
            Metric identifier. Does not raise.
        """
        ...

    @property
    def denominator_metric_id(self) -> str | None:
        """Return the bound denominator metric ID, if any.

        Returns
        -------
        str | None
            Denominator identifier. Does not raise.
        """
        ...

    @property
    def threshold_schedule(self) -> ThresholdSchedule | None:
        """Return the attached threshold schedule, if any.

        Returns
        -------
        ThresholdSchedule | None
            Threshold schedule or ``None``. Does not raise.
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and JSON argument used by pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            ``(CovenantSpec.from_json, (canonical_json,))``.
        """
        ...
