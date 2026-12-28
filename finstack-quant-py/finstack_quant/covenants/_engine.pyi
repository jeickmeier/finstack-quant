"""Stub declarations mirroring ``finstack-quant-py/src/bindings/covenants/engine.rs``."""

from __future__ import annotations

from collections.abc import Mapping, Sequence
from datetime import date
from typing import Any, Literal

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.covenants import (
    ConsequenceConflictPolicy as ConsequenceConflictPolicyWire,
    MonetaryTemplateTerm,
    ProjectFinanceDscrTiers,
    QualitativeTemplateTerm,
    RatioTemplateTerm,
)
from finstack_quant.core.table import ArrowTable
from finstack_quant.covenants._report import (
    CovenantReport,
    IndeterminateReason,
    ThresholdSource,
)
from finstack_quant.covenants._spec import (
    BoundKind,
    ComparisonRounding,
    ConsequenceConflictPolicy,
    CovenantConsequence,
    CovenantScope,
    CovenantSpec,
    CovenantValue,
    CovenantWaiver,
    CureRecord,
    DateLike,
)

class CovenantWindow:
    """Inclusive date window replacing the engine's top-level covenant specs.

    Examples
    --------
    >>> from finstack_quant.covenants import Covenant, CovenantSpec, CovenantType, CovenantWindow
    >>> cov = Covenant(CovenantType.negative("No liens"), "neg", "maintenance", "3M", True, None)
    >>> win = CovenantWindow("2025-01-01", "2025-12-31", [CovenantSpec.qualitative(cov)])
    >>> len(win.covenants)
    1
    """

    def __init__(self, start: DateLike, end: DateLike, covenants: Sequence[CovenantSpec]) -> None:
        """Create a replacement covenant window.

        Parameters
        ----------
        start : date | str
            Inclusive start date.
        end : date | str
            Inclusive end date.
        covenants : Sequence[CovenantSpec]
            Complete replacement specifications active during ``[start, end]``.

        Raises
        ------
        TypeError
            If ``start`` or ``end`` is not date-like or ISO text.
        ValueError
            If ``start`` or ``end`` cannot be parsed.
        """
        ...

    @staticmethod
    def from_json(json: str) -> CovenantWindow:
        """Deserialize a ``CovenantWindow`` from JSON text.

        Parameters
        ----------
        json : str
            JSON string matching ``CovenantWindow``.

        Returns
        -------
        CovenantWindow
            Parsed window.

        Raises
        ------
        ValueError
            If JSON is malformed or contains unknown fields.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantWindow
        >>> CovenantWindow.from_json('{"start":"2025-01-01","end":"2025-12-31","covenants":[]}').covenants
        []
        """
        ...

    def to_json(self) -> str:
        """Serialize this window to JSON text.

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
    def start(self) -> date:
        """Return the inclusive start date.

        Returns
        -------
        date
            Window start date.

        Raises
        ------
        ValueError
            If the stored date cannot be converted.
        """
        ...

    @property
    def end(self) -> date:
        """Return the inclusive end date.

        Returns
        -------
        date
            Window end date.

        Raises
        ------
        ValueError
            If the stored date cannot be converted.
        """
        ...

    @property
    def covenants(self) -> list[CovenantSpec]:
        """Return the replacement covenant specifications.

        Returns
        -------
        list[CovenantSpec]
            Specifications active during this window. Does not raise.
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and JSON argument used by pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            ``(CovenantWindow.from_json, (canonical_json,))``.
        """
        ...

class CovenantBreach(_FactoryOnly):
    """Immutable breach episode record and its cure and consequence progress.

    Constructed by :meth:`CovenantEngine.evaluate_and_track` or :meth:`from_json`.

    Examples
    --------
    >>> from finstack_quant.covenants import Covenant, CovenantEngine, CovenantSpec, CovenantType
    >>> cov = Covenant(CovenantType.max_debt_to_ebitda(4.0), "lev", "maintenance", "3M", True, 30)
    >>> eng = CovenantEngine([CovenantSpec.with_metric(cov, "lev").with_denominator_metric("ebitda")])
    >>> _ = eng.evaluate_and_track({"lev": 5.0, "ebitda": 100.0}, "2025-03-31", "maintenance")
    >>> breach = eng.active_breaches()[0]
    >>> breach.is_cured
    False
    """

    @staticmethod
    def from_json(json: str) -> CovenantBreach:
        """Deserialize and validate a ``CovenantBreach`` from strict JSON text.

        Parameters
        ----------
        json : str
            JSON string matching ``CovenantBreach``.

        Returns
        -------
        CovenantBreach
            Validated breach record.

        Raises
        ------
        ValueError
            If JSON has duplicate keys, unknown fields, or inconsistent episode state.

        Examples
        --------
        >>> from finstack_quant.covenants import Covenant, CovenantBreach, CovenantEngine, CovenantSpec, CovenantType
        >>> cov = Covenant(CovenantType.max_debt_to_ebitda(4.0), "lev", "maintenance", "3M", True, 30)
        >>> eng = CovenantEngine([CovenantSpec.with_metric(cov, "lev").with_denominator_metric("ebitda")])
        >>> _ = eng.evaluate_and_track({"lev": 5.0, "ebitda": 100.0}, "2025-03-31", "maintenance")
        >>> b = eng.breach_history[0]
        >>> CovenantBreach.from_json(b.to_json()) == b
        True
        """
        ...

    def to_json(self) -> str:
        """Serialize this breach record to canonical JSON text.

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
    def episode_id(self) -> str:
        """Return the stable unique breach episode identifier.

        Returns
        -------
        str
            Episode ID string. Does not raise.
        """
        ...

    @property
    def covenant_id(self) -> str:
        """Return the covenant instance label.

        Returns
        -------
        str
            Covenant label matching ``Covenant.label``. Does not raise.
        """
        ...

    @property
    def scope(self) -> CovenantScope:
        """Return the scope of the breached covenant.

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
    def action_id(self) -> str | None:
        """Return the completed incurrence action ID, or ``None`` for maintenance.

        Returns
        -------
        str | None
            Action identifier. Does not raise.
        """
        ...

    @property
    def covenant_type(self) -> str:
        """Return the human-readable description captured at breach.

        Returns
        -------
        str
            Description aligned with the breach threshold. Does not raise.
        """
        ...

    @property
    def bound_kind(self) -> BoundKind | None:
        """Return the comparison direction captured at breach.

        Returns
        -------
        BoundKind | None
            ``"at_most"``, ``"at_least"``, or ``None``.

        Raises
        ------
        ValueError
            If the stored label cannot be serialized.
        """
        ...

    @property
    def breach_date(self) -> date:
        """Return the date on which the breach episode opened.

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
    def actual_value(self) -> CovenantValue | None:
        """Return the observed value that caused the breach (``None`` if indeterminate).

        Returns
        -------
        Money | Decimal | float | None
            Observed value. Does not raise.
        """
        ...

    @property
    def threshold(self) -> CovenantValue | None:
        """Return the effective threshold captured at breach.

        Returns
        -------
        Money | Decimal | float | None
            Captured threshold. Does not raise.
        """
        ...

    @property
    def threshold_source(self) -> ThresholdSource | None:
        """Return the source of the captured threshold.

        Returns
        -------
        ThresholdSource | None
            ``"static"``, ``"schedule"``, ``"amendment"``, or ``None``.

        Raises
        ------
        ValueError
            If the stored label cannot be serialized.
        """
        ...

    @property
    def indeterminate_reason(self) -> IndeterminateReason | None:
        """Return the indeterminate reason for contractual-breach elections.

        Returns
        -------
        IndeterminateReason | None
            Reason label or ``None``.

        Raises
        ------
        ValueError
            If the stored label cannot be serialized.
        """
        ...

    @property
    def applied_rounding(self) -> ComparisonRounding | None:
        """Return the rounding rule applied when the breach occurred.

        Returns
        -------
        ComparisonRounding | None
            Applied rounding rule or ``None``. Does not raise.
        """
        ...

    @property
    def cure_rule(self) -> dict[str, Any]:
        """Return the immutable cure rule captured when the episode opened.

        Returns
        -------
        dict[str, Any]
            Tagged cure rule mapping.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def cure(self) -> CureRecord | None:
        """Return dated cure evidence if this episode has been cured.

        Returns
        -------
        CureRecord | None
            Cure evidence or ``None``. Does not raise.
        """
        ...

    @property
    def is_cured(self) -> bool:
        """Return ``True`` when dated cure evidence has closed this episode.

        Returns
        -------
        bool
            Cured status flag. Does not raise.
        """
        ...

    @property
    def cure_deadline(self) -> date | None:
        """Return the inclusive cure deadline if numerical recovery is permitted.

        Returns
        -------
        date | None
            Cure deadline or ``None``.

        Raises
        ------
        ValueError
            If the stored date cannot be converted.
        """
        ...

    @property
    def consequences(self) -> list[CovenantConsequence]:
        """Return the consequences captured immutably at breach.

        Returns
        -------
        list[CovenantConsequence]
            Ordered consequence list. Does not raise.
        """
        ...

    @property
    def consequence_applications(self) -> list[dict[str, Any]]:
        """Return the dated applied prefix of :attr:`consequences`.

        Returns
        -------
        list[dict[str, Any]]
            Committed application records.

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
            ``(CovenantBreach.from_json, (canonical_json,))``.
        """
        ...

class CovenantTemplate(_FactoryOnly):
    """Named covenant package assembled solely from explicit agreement terms.

    Examples
    --------
    >>> from finstack_quant.covenants import ConsequenceConflictPolicy, CovenantTemplate
    >>> terms = lambda lbl: {
    ...     "label": lbl,
    ...     "scope": "maintenance",
    ...     "test_frequency": {"count": 3, "unit": "months"},
    ...     "is_active": True,
    ...     "cure_period_days": 30,
    ...     "consequences": [],
    ... }
    >>> policy = ConsequenceConflictPolicy(
    ...     rate_increase="max_rate",
    ...     cash_sweep="max_fraction",
    ...     cash_trap="max_fraction",
    ...     accelerate_maturity="earliest_date",
    ... )
    >>> tmpl = CovenantTemplate.cov_lite(
    ...     total_leverage={
    ...         "terms": terms("max_total_leverage"),
    ...         "threshold": 6.0,
    ...         "metric_id": "total_leverage",
    ...         "denominator_metric_id": "ebitda",
    ...     },
    ...     senior_leverage={
    ...         "terms": terms("max_senior_leverage"),
    ...         "threshold": 4.0,
    ...         "metric_id": "senior_leverage",
    ...         "denominator_metric_id": "ebitda",
    ...     },
    ...     negative_restriction={"terms": terms("negative"), "description": "No liens"},
    ...     conflict_policy=policy,
    ... )
    >>> tmpl.kind
    'cov_lite'
    """

    @staticmethod
    def lbo_standard(
        *,
        debt_to_ebitda: RatioTemplateTerm,
        interest_coverage: RatioTemplateTerm,
        fixed_charge_coverage: RatioTemplateTerm,
        max_capex: MonetaryTemplateTerm,
        conflict_policy: ConsequenceConflictPolicyWire,
    ) -> CovenantTemplate:
        """Build an LBO standard covenant package template.

        Parameters
        ----------
        debt_to_ebitda : RatioTemplateTerm
            ``RatioTemplateTerm`` mapping for maximum Debt/EBITDA.
        interest_coverage : RatioTemplateTerm
            ``RatioTemplateTerm`` mapping for minimum interest coverage.
        fixed_charge_coverage : RatioTemplateTerm
            ``RatioTemplateTerm`` mapping for minimum fixed-charge coverage.
        max_capex : MonetaryTemplateTerm
            ``MonetaryTemplateTerm`` mapping using exact ``Money`` or ``Decimal``.
        conflict_policy : ConsequenceConflictPolicyWire
            Explicit conflict resolution policy.

        Returns
        -------
        CovenantTemplate
            Validated template.

        Raises
        ------
        ValueError
            If any required term is missing, invalid, or duplicated.

        Examples
        --------
        >>> from decimal import Decimal
        >>> from finstack_quant.covenants import ConsequenceConflictPolicy, CovenantTemplate
        >>> t = lambda lbl: {
        ...     "label": lbl,
        ...     "scope": "maintenance",
        ...     "test_frequency": {"count": 3, "unit": "months"},
        ...     "is_active": True,
        ...     "cure_period_days": 30,
        ...     "consequences": [],
        ... }
        >>> p = ConsequenceConflictPolicy(
        ...     rate_increase="max_rate",
        ...     cash_sweep="max_fraction",
        ...     cash_trap="max_fraction",
        ...     accelerate_maturity="earliest_date",
        ... )
        >>> CovenantTemplate.lbo_standard(
        ...     debt_to_ebitda={
        ...         "terms": t("lev"),
        ...         "threshold": 5.0,
        ...         "metric_id": "lev",
        ...         "denominator_metric_id": "ebitda",
        ...     },
        ...     interest_coverage={
        ...         "terms": t("icr"),
        ...         "threshold": 2.0,
        ...         "metric_id": "icr",
        ...         "denominator_metric_id": "int",
        ...     },
        ...     fixed_charge_coverage={
        ...         "terms": t("fcc"),
        ...         "threshold": 1.25,
        ...         "metric_id": "fcc",
        ...         "denominator_metric_id": "fc",
        ...     },
        ...     max_capex={"terms": t("capex"), "threshold": Decimal("50000000"), "metric_id": "capex"},
        ...     conflict_policy=p,
        ... ).kind
        'lbo_standard'
        """
        ...

    @staticmethod
    def cov_lite(
        *,
        total_leverage: RatioTemplateTerm,
        senior_leverage: RatioTemplateTerm,
        negative_restriction: QualitativeTemplateTerm,
        conflict_policy: ConsequenceConflictPolicyWire,
    ) -> CovenantTemplate:
        """Build a covenant-lite package template.

        Parameters
        ----------
        total_leverage : RatioTemplateTerm
            ``RatioTemplateTerm`` mapping for maximum total leverage.
        senior_leverage : RatioTemplateTerm
            ``RatioTemplateTerm`` mapping for maximum senior leverage.
        negative_restriction : QualitativeTemplateTerm
            ``QualitativeTemplateTerm`` mapping for the negative restriction.
        conflict_policy : ConsequenceConflictPolicyWire
            Explicit conflict resolution policy.

        Returns
        -------
        CovenantTemplate
            Validated template.

        Raises
        ------
        ValueError
            If any required term is missing, invalid, or duplicated.

        Examples
        --------
        >>> from finstack_quant.covenants import ConsequenceConflictPolicy, CovenantTemplate
        >>> t = lambda lbl: {
        ...     "label": lbl,
        ...     "scope": "maintenance",
        ...     "test_frequency": {"count": 3, "unit": "months"},
        ...     "is_active": True,
        ...     "cure_period_days": 30,
        ...     "consequences": [],
        ... }
        >>> p = ConsequenceConflictPolicy(
        ...     rate_increase="max_rate",
        ...     cash_sweep="max_fraction",
        ...     cash_trap="max_fraction",
        ...     accelerate_maturity="earliest_date",
        ... )
        >>> CovenantTemplate.cov_lite(
        ...     total_leverage={
        ...         "terms": t("tot"),
        ...         "threshold": 6.0,
        ...         "metric_id": "tot",
        ...         "denominator_metric_id": "ebitda",
        ...     },
        ...     senior_leverage={
        ...         "terms": t("sen"),
        ...         "threshold": 4.0,
        ...         "metric_id": "sen",
        ...         "denominator_metric_id": "ebitda",
        ...     },
        ...     negative_restriction={"terms": t("neg"), "description": "No liens"},
        ...     conflict_policy=p,
        ... ).kind
        'cov_lite'
        """
        ...

    @staticmethod
    def real_estate(
        *,
        min_dscr: RatioTemplateTerm,
        min_debt_yield: RatioTemplateTerm,
        max_ltv: RatioTemplateTerm,
        conflict_policy: ConsequenceConflictPolicyWire,
    ) -> CovenantTemplate:
        """Build a commercial real-estate package template.

        Parameters
        ----------
        min_dscr : RatioTemplateTerm
            ``RatioTemplateTerm`` mapping for minimum DSCR.
        min_debt_yield : RatioTemplateTerm
            ``RatioTemplateTerm`` mapping for minimum debt yield.
        max_ltv : RatioTemplateTerm
            ``RatioTemplateTerm`` mapping for maximum LTV.
        conflict_policy : ConsequenceConflictPolicyWire
            Explicit conflict resolution policy.

        Returns
        -------
        CovenantTemplate
            Validated template.

        Raises
        ------
        ValueError
            If any required term is missing, invalid, or duplicated.

        Examples
        --------
        >>> from finstack_quant.covenants import ConsequenceConflictPolicy, CovenantTemplate
        >>> t = lambda lbl: {
        ...     "label": lbl,
        ...     "scope": "maintenance",
        ...     "test_frequency": {"count": 3, "unit": "months"},
        ...     "is_active": True,
        ...     "cure_period_days": 30,
        ...     "consequences": [],
        ... }
        >>> p = ConsequenceConflictPolicy(
        ...     rate_increase="max_rate",
        ...     cash_sweep="max_fraction",
        ...     cash_trap="max_fraction",
        ...     accelerate_maturity="earliest_date",
        ... )
        >>> CovenantTemplate.real_estate(
        ...     min_dscr={"terms": t("dscr"), "threshold": 1.25, "metric_id": "dscr", "denominator_metric_id": "ds"},
        ...     min_debt_yield={
        ...         "terms": t("dy"),
        ...         "threshold": 0.09,
        ...         "metric_id": "dy",
        ...         "denominator_metric_id": "debt",
        ...     },
        ...     max_ltv={"terms": t("ltv"), "threshold": 0.65, "metric_id": "ltv", "denominator_metric_id": "val"},
        ...     conflict_policy=p,
        ... ).kind
        'real_estate'
        """
        ...

    @staticmethod
    def project_finance(
        *,
        dscr_tiers: ProjectFinanceDscrTiers,
        min_liquidity: MonetaryTemplateTerm,
        max_net_leverage: RatioTemplateTerm,
        conflict_policy: ConsequenceConflictPolicyWire,
    ) -> CovenantTemplate:
        """Build a project-finance package template with ordered DSCR tiers.

        Parameters
        ----------
        dscr_tiers : ProjectFinanceDscrTiers
            ``ProjectFinanceDscrTiers`` mapping requiring ``lockup_dscr > default_dscr``.
        min_liquidity : MonetaryTemplateTerm
            ``MonetaryTemplateTerm`` mapping using exact ``Money`` or ``Decimal``.
        max_net_leverage : RatioTemplateTerm
            ``RatioTemplateTerm`` mapping for maximum net leverage.
        conflict_policy : ConsequenceConflictPolicyWire
            Explicit conflict resolution policy.

        Returns
        -------
        CovenantTemplate
            Validated template.

        Raises
        ------
        ValueError
            If ``lockup_dscr <= default_dscr`` or any required term is invalid.

        Examples
        --------
        >>> from decimal import Decimal
        >>> from finstack_quant.covenants import ConsequenceConflictPolicy, CovenantTemplate
        >>> t = lambda lbl: {
        ...     "label": lbl,
        ...     "scope": "maintenance",
        ...     "test_frequency": {"count": 3, "unit": "months"},
        ...     "is_active": True,
        ...     "cure_period_days": 30,
        ...     "consequences": [],
        ... }
        >>> p = ConsequenceConflictPolicy(
        ...     rate_increase="max_rate",
        ...     cash_sweep="max_fraction",
        ...     cash_trap="max_fraction",
        ...     accelerate_maturity="earliest_date",
        ... )
        >>> CovenantTemplate.project_finance(
        ...     dscr_tiers={
        ...         "metric_id": "dscr",
        ...         "denominator_metric_id": "ds",
        ...         "default_dscr": 1.1,
        ...         "default_terms": t("def"),
        ...         "lockup_dscr": 1.25,
        ...         "lockup_terms": t("lock"),
        ...     },
        ...     min_liquidity={"terms": t("liq"), "threshold": Decimal("5000000"), "metric_id": "liq"},
        ...     max_net_leverage={
        ...         "terms": t("nl"),
        ...         "threshold": 4.0,
        ...         "metric_id": "nl",
        ...         "denominator_metric_id": "ebitda",
        ...     },
        ...     conflict_policy=p,
        ... ).kind
        'project_finance'
        """
        ...

    @staticmethod
    def from_json(json: str) -> CovenantTemplate:
        """Deserialize and validate a ``CovenantTemplate`` from strict JSON text.

        Parameters
        ----------
        json : str
            JSON string matching the tagged ``CovenantTemplate`` schema.

        Returns
        -------
        CovenantTemplate
            Validated template.

        Raises
        ------
        ValueError
            If JSON has duplicate keys, unknown fields, missing operative terms,
            or violates DSCR tier ordering.

        Examples
        --------
        >>> from finstack_quant.covenants import ConsequenceConflictPolicy, CovenantTemplate
        >>> t = lambda lbl: {
        ...     "label": lbl,
        ...     "scope": "maintenance",
        ...     "test_frequency": {"count": 3, "unit": "months"},
        ...     "is_active": True,
        ...     "cure_period_days": 30,
        ...     "consequences": [],
        ... }
        >>> p = ConsequenceConflictPolicy(
        ...     rate_increase="max_rate",
        ...     cash_sweep="max_fraction",
        ...     cash_trap="max_fraction",
        ...     accelerate_maturity="earliest_date",
        ... )
        >>> tmpl = CovenantTemplate.cov_lite(
        ...     total_leverage={
        ...         "terms": t("tot"),
        ...         "threshold": 6.0,
        ...         "metric_id": "tot",
        ...         "denominator_metric_id": "ebitda",
        ...     },
        ...     senior_leverage={
        ...         "terms": t("sen"),
        ...         "threshold": 4.0,
        ...         "metric_id": "sen",
        ...         "denominator_metric_id": "ebitda",
        ...     },
        ...     negative_restriction={"terms": t("neg"), "description": "No liens"},
        ...     conflict_policy=p,
        ... )
        >>> CovenantTemplate.from_json(tmpl.to_json()) == tmpl
        True
        """
        ...

    def to_json(self) -> str:
        """Serialize this validated template to canonical JSON text.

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
        """Return the template kind discriminant.

        Returns
        -------
        str
            ``"lbo_standard"``, ``"cov_lite"``, ``"real_estate"``, or ``"project_finance"``. Does not raise.
        """
        ...

    @property
    def conflict_policy(self) -> ConsequenceConflictPolicy:
        """Return the agreement conflict policy carried by this template.

        Returns
        -------
        ConsequenceConflictPolicy
            Conflict policy instance. Does not raise.
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and JSON argument used by pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            ``(CovenantTemplate.from_json, (canonical_json,))``.
        """
        ...

class CovenantEngine:
    """Covenant package holding specs, windows, waivers, tracking log, and breach history.

    Examples
    --------
    >>> from finstack_quant.covenants import Covenant, CovenantEngine, CovenantSpec, CovenantType
    >>> cov = Covenant(CovenantType.max_debt_to_ebitda(4.5), "lev", "maintenance", "3M", True, 30)
    >>> eng = CovenantEngine([CovenantSpec.with_metric(cov, "lev").with_denominator_metric("ebitda")])
    >>> eng.evaluate({"lev": 3.25, "ebitda": 100.0}, "2025-03-31", "maintenance")["lev"].outcome
    'passed'
    """

    def __init__(self, specs: Sequence[CovenantSpec] | None = None) -> None:
        """Create an engine with optional initial covenant specifications.

        Parameters
        ----------
        specs : Sequence[CovenantSpec] | None, default None
            Initial specs in evaluation order (empty if ``None``).

        Does not raise.
        """
        ...

    @staticmethod
    def from_template(template: CovenantTemplate) -> CovenantEngine:
        """Build a covenant engine from a validated standard template.

        Parameters
        ----------
        template : CovenantTemplate
            Validated package template.

        Returns
        -------
        CovenantEngine
            Engine holding the expanded specs.

        Raises
        ------
        ValueError
            If template expansion or validation fails.

        Examples
        --------
        >>> from finstack_quant.covenants import ConsequenceConflictPolicy, CovenantEngine, CovenantTemplate
        >>> t = lambda lbl: {
        ...     "label": lbl,
        ...     "scope": "maintenance",
        ...     "test_frequency": {"count": 3, "unit": "months"},
        ...     "is_active": True,
        ...     "cure_period_days": 30,
        ...     "consequences": [],
        ... }
        >>> p = ConsequenceConflictPolicy(
        ...     rate_increase="max_rate",
        ...     cash_sweep="max_fraction",
        ...     cash_trap="max_fraction",
        ...     accelerate_maturity="earliest_date",
        ... )
        >>> tmpl = CovenantTemplate.cov_lite(
        ...     total_leverage={
        ...         "terms": t("tot"),
        ...         "threshold": 6.0,
        ...         "metric_id": "tot",
        ...         "denominator_metric_id": "ebitda",
        ...     },
        ...     senior_leverage={
        ...         "terms": t("sen"),
        ...         "threshold": 4.0,
        ...         "metric_id": "sen",
        ...         "denominator_metric_id": "ebitda",
        ...     },
        ...     negative_restriction={"terms": t("neg"), "description": "No liens"},
        ...     conflict_policy=p,
        ... )
        >>> len(CovenantEngine.from_template(tmpl))
        3
        """
        ...

    def add_spec(self, spec: CovenantSpec) -> CovenantEngine:
        """Append a top-level specification in place and return ``self``.

        Parameters
        ----------
        spec : CovenantSpec
            Specification to append.

        Returns
        -------
        CovenantEngine
            ``self`` for fluent chaining. Does not raise.
        """
        ...

    def add_window(self, window: CovenantWindow) -> CovenantEngine:
        """Append an inclusive replacement window in place and return ``self``.

        Parameters
        ----------
        window : CovenantWindow
            Replacement window to append.

        Returns
        -------
        CovenantEngine
            ``self`` for fluent chaining. Does not raise.
        """
        ...

    def add_waiver(self, waiver: CovenantWaiver) -> CovenantEngine:
        """Append a lender waiver or threshold amendment in place and return ``self``.

        Parameters
        ----------
        waiver : CovenantWaiver
            Waiver or amendment to append.

        Returns
        -------
        CovenantEngine
            ``self`` for fluent chaining. Does not raise.
        """
        ...

    def validate(self) -> None:
        """Validate all specs, windows, waivers, tracking log entries, and breach history.

        Raises
        ------
        ValueError
            If any engine invariant fails.
        """
        ...

    def active_breaches(self) -> list[CovenantBreach]:
        """Return every currently uncured breach episode in history order.

        Returns
        -------
        list[CovenantBreach]
            Uncured breach episodes. Does not raise.
        """
        ...

    def record_cure(self, episode_id: str, record: CureRecord) -> None:
        """Record dated cure evidence against an uncured breach episode.

        Parameters
        ----------
        episode_id : str
            Stable episode identifier to close.
        record : CureRecord
            Validated cure evidence.

        Raises
        ------
        ValueError
            If the episode is unknown or already cured, or date/rule invariants fail.
        """
        ...

    def evaluate(
        self,
        metrics: Mapping[str, CovenantValue] | Any,
        as_of: DateLike,
        scope: CovenantScope,
    ) -> dict[str, CovenantReport]:
        """Evaluate every applicable covenant in ``scope`` on ``as_of`` (read-only).

        Missing required metrics produce ``outcome == "incomplete"`` instead of raising.

        Parameters
        ----------
        metrics : Mapping[str, Money | Decimal | float] | pandas.Series
            Metric observations keyed by exact metric ID.
        as_of : date | str
            Calendar test date.
        scope : Literal["maintenance", "incurrence"]
            Explicit testing scope.

        Returns
        -------
        dict[str, CovenantReport]
            Reports keyed by covenant label in engine order.

        Raises
        ------
        TypeError
            If ``metrics`` or a metric value has an unsupported type (including ``bool``).
        ValueError
            If the engine, ``scope``, ``as_of``, or a read observation is invalid.
        """
        ...

    def evaluate_and_track(
        self,
        metrics: Mapping[str, CovenantValue] | Any,
        as_of: DateLike,
        scope: CovenantScope,
        *,
        action_id: str | None = None,
        occurrence_date: DateLike | None = None,
    ) -> dict[str, CovenantReport]:
        """Evaluate covenants in ``scope`` and atomically update breach history.

        Parameters
        ----------
        metrics : Mapping[str, Money | Decimal | float] | pandas.Series
            Metric observations keyed by exact metric ID.
        as_of : date | str
            Calendar test date.
        scope : Literal["maintenance", "incurrence"]
            Explicit testing scope.
        action_id : str | None, default None
            Required completed action ID when ``scope == "incurrence"``; forbidden for maintenance.
        occurrence_date : date | str | None, default None
            Required action occurrence date when ``scope == "incurrence"``; forbidden for maintenance.

        Returns
        -------
        dict[str, CovenantReport]
            Reports keyed by covenant label in engine order.

        Raises
        ------
        TypeError
            If ``metrics`` or a value has an unsupported type.
        ValueError
            If action evidence conflicts with ``scope``, a replay conflicts, the
            test date is backdated, or terms/observations are invalid.
        """
        ...

    def evaluate_series(
        self,
        metrics: Any,
        scope: CovenantScope,
        *,
        date_col: str | None = None,
        is_actual_col: str | None = None,
    ) -> ArrowTable:
        """Evaluate the engine in ``scope`` over dated metric rows (read-only).

        Parameters
        ----------
        metrics : pandas.DataFrame | polars.DataFrame | ArrowTable | pyarrow.Table
            Dated observation rows (sorted ascending; duplicates rejected).
        scope : Literal["maintenance", "incurrence"]
            Explicit testing scope.
        date_col : str | None, default None
            Optional explicit date column name.
        is_actual_col : str | None, default None
            Optional explicit boolean actual/projected flag column name.

        Returns
        -------
        ArrowTable
            Long report table ordered by date and covenant.

        Raises
        ------
        KeyError
            If ``date_col`` or ``is_actual_col`` is absent.
        TypeError
            If ``metrics`` is not DataFrame/Arrow-like or cells have invalid types.
        ValueError
            If duplicate columns/dates exist or engine/scope/values are invalid.
        """
        ...

    @staticmethod
    def from_json(json: str) -> CovenantEngine:
        """Deserialize and validate a ``CovenantEngine`` from strict JSON text.

        Parameters
        ----------
        json : str
            JSON string matching ``CovenantEngine``.

        Returns
        -------
        CovenantEngine
            Validated engine.

        Raises
        ------
        ValueError
            If JSON has duplicate keys, unknown fields, or fails engine validation.

        Examples
        --------
        >>> from finstack_quant.covenants import CovenantEngine
        >>> len(CovenantEngine.from_json('{"specs":[]}'))
        0
        """
        ...

    def to_json(self) -> str:
        """Serialize this validated engine to canonical JSON text.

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
    def specs(self) -> list[CovenantSpec]:
        """Return top-level specifications in insertion order.

        Returns
        -------
        list[CovenantSpec]
            Engine specifications. Does not raise.
        """
        ...

    @property
    def windows(self) -> list[CovenantWindow]:
        """Return inclusive replacement windows in insertion order.

        Returns
        -------
        list[CovenantWindow]
            Replacement windows. Does not raise.
        """
        ...

    @property
    def waivers(self) -> list[CovenantWaiver]:
        """Return waivers and threshold amendments in insertion order.

        Returns
        -------
        list[CovenantWaiver]
            Engine waivers. Does not raise.
        """
        ...

    @property
    def breach_history(self) -> list[CovenantBreach]:
        """Return breach episodes recorded by :meth:`evaluate_and_track`.

        Returns
        -------
        list[CovenantBreach]
            Breach history oldest first. Does not raise.
        """
        ...

    @property
    def tracking_log(self) -> list[dict[str, Any]]:
        """Return the chronological tracking replay log.

        Returns
        -------
        list[dict[str, Any]]
            Serialized ``TrackingRecord`` entries.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __len__(self) -> int: ...
    def __eq__(self, other: object) -> bool: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and JSON argument used by pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            ``(CovenantEngine.from_json, (canonical_json,))``.
        """
        ...

def covenant_template(template: CovenantTemplate) -> list[CovenantSpec]:
    """Expand a validated standard template into individual :class:`CovenantSpec` values.

    Parameters
    ----------
    template : CovenantTemplate
        Validated package template.

    Returns
    -------
    list[CovenantSpec]
        Expanded specs in package order.

    Raises
    ------
    ValueError
        If template expansion or validation fails.

    Examples
    --------
    >>> from finstack_quant.covenants import ConsequenceConflictPolicy, CovenantTemplate, covenant_template
    >>> t = lambda lbl: {
    ...     "label": lbl,
    ...     "scope": "maintenance",
    ...     "test_frequency": {"count": 3, "unit": "months"},
    ...     "is_active": True,
    ...     "cure_period_days": 30,
    ...     "consequences": [],
    ... }
    >>> p = ConsequenceConflictPolicy(
    ...     rate_increase="max_rate",
    ...     cash_sweep="max_fraction",
    ...     cash_trap="max_fraction",
    ...     accelerate_maturity="earliest_date",
    ... )
    >>> tmpl = CovenantTemplate.cov_lite(
    ...     total_leverage={"terms": t("tot"), "threshold": 6.0, "metric_id": "tot", "denominator_metric_id": "ebitda"},
    ...     senior_leverage={
    ...         "terms": t("sen"),
    ...         "threshold": 4.0,
    ...         "metric_id": "sen",
    ...         "denominator_metric_id": "ebitda",
    ...     },
    ...     negative_restriction={"terms": t("neg"), "description": "No liens"},
    ...     conflict_policy=p,
    ... )
    >>> len(covenant_template(tmpl))
    3
    """
    ...

def reports_table(reports: Mapping[str, CovenantReport]) -> ArrowTable:
    """Convert keyed covenant reports into an Arrow table preserving caller order.

    Parameters
    ----------
    reports : Mapping[str, CovenantReport]
        Ordered mapping of report keys to :class:`CovenantReport` instances.

    Returns
    -------
    ArrowTable
        Long table with ``covenant`` key and all canonical report columns.

    Raises
    ------
    ValueError
        If any report fails validation or table construction fails.

    Examples
    --------
    >>> from finstack_quant.covenants import Covenant, CovenantEngine, CovenantSpec, CovenantType, reports_table
    >>> cov = Covenant(CovenantType.max_debt_to_ebitda(4.5), "lev", "maintenance", "3M", True, 30)
    >>> eng = CovenantEngine([CovenantSpec.with_metric(cov, "lev").with_denominator_metric("ebitda")])
    >>> reports = eng.evaluate({"lev": 3.25, "ebitda": 100.0}, "2025-03-31", "maintenance")
    >>> reports_table(reports).to_pandas()["outcome"].tolist()
    ['passed']
    """
    ...
