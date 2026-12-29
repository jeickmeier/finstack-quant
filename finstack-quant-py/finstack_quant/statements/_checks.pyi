"""Stub declarations mirroring ``finstack-quant-py/src/bindings/statements/checks.rs``."""

from __future__ import annotations

from typing import Any, Literal
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable
from finstack_quant.reporting.accessors import CheckReportPlots
from finstack_quant.statements._types.model import FinancialModelSpec

def taxonomy_checks(model: FinancialModelSpec) -> CheckSuiteSpec:
    """
    Build the tie-outs of a model imported through a source mapping.

    Every check is a residual formula check that compares a reported figure
    with what it should equal, within the tolerance the mapping stated (one
    reported unit by default). All are of error severity except the
    derivation check, which is a warning:

    - ``tie_out.derived.<item>``: an item that is both reported and
      derivable, against its derivation (reported gross profit against
      ``revenue - cogs``). A missed sign or a wrong scale is listed here. A
      derivation is the standard definition, not an identity every filer's
      subtotal meets (other income, FX on cash), so a difference is a
      warning finding with the period and the amount and does not fail the
      suite.
    - ``tie_out.total.<row node>``: a row the mapping marks ``total_of``,
      against the signed sum of its children; in a cumulative column every
      child has, the check is ``tie_out.total.<row node>.ytd`` or
      ``.ltm``. A misread digit fails here, and the finding names the row,
      its section and position, and the period.
    - ``tie_out.ytd.<row node>`` and ``tie_out.ltm.<row node>``: a
      year-to-date or twelve-month column against the discrete series. A
      flow is compared with the sum over the model's reporting year or the
      trailing twelve months; a balance with the period-end figure. A row
      the mapping gives ``"unit": "scalar"`` (a margin, a headcount) is not
      compared.
    - ``tie_out.balance_sheet`` and ``tie_out.cash_roll_forward``, when the
      model has ``total_assets``, ``total_liabilities`` and
      ``total_equity``, or ``cash`` and ``net_change_in_cash``. These two
      read the items, which a forecast fills too, and run on actual periods
      only.

    A check runs in the periods that hold its reported figure, and a row
    with no figure at all in a column has no check for it. Where the other
    side has no value (a child with no cell, a year with a quarter missing,
    the first period of the roll-forward), the period is incomplete: not
    checkable, and never a pass. An item mapped from a row the mapping gives
    ``no_tie_out`` has no ``tie_out.derived`` check; the suite's description
    lists each exemption with its reason, and each cumulative figure it
    could not compare. Run the suite with
    :func:`finstack_quant.statements_analytics.run_checks`.

    Parameters
    ----------
    model : FinancialModelSpec
        A built model. The checks are read from what
        :meth:`ModelBuilder.import_mapped` and the taxonomy recorded in the
        nodes' ``meta``, so a model that was not imported through a mapping
        gets the two identities at most.

    Returns
    -------
    CheckSuiteSpec
        The suite ``taxonomy_tie_outs``.

    Raises
    ------
    ValueError
        If a recorded row or child is no longer a node of the model, or a
        recorded derivation is not a valid formula.

    Examples
    --------
    >>> from finstack_quant import statements as s
    >>> from finstack_quant.statements_analytics import run_checks
    >>> source = s.SourceTable.from_rows(
    ...     "balance",
    ...     ["FY2024"],
    ...     [("Cash", [40.0]), ("Receivables", [60.0]), ("Total current assets", [180.0])],
    ... )
    >>> mapping = s.SourceMapping.from_json(
    ...     '{"taxonomy": "corporate",'
    ...     ' "columns": [{"header": "FY2024", "period": "2024"}],'
    ...     ' "rows": ['
    ...     '  {"source": "Cash", "section": "balance", "to": "cash"},'
    ...     '  {"source": "Receivables", "section": "balance", "to": "accounts_receivable"},'
    ...     '  {"source": "Total current assets", "section": "balance", "to": "current_assets",'
    ...     '   "total_of": ["Cash", "Receivables"]}]}'
    ... )
    >>> b = s.ModelBuilder("borrower")
    >>> _ = b.periods("2024..2024", "2024")
    >>> _ = b.taxonomy(s.Taxonomy.load("corporate"))
    >>> _ = b.import_mapped(source, mapping)
    >>> model = b.build()
    >>> suite = s.taxonomy_checks(model)
    >>> suite.formula_check_count
    1
    >>> finding = run_checks(model, "full_snapshot", suite).findings[0]
    >>> (finding.check_id, finding.period)
    ('tie_out.total.src.balance.total_current_assets', '2024')

    """
    ...

class CheckSuiteSpec:
    """
    A serializable suite specification describing which checks to run.

    Load from JSON (e.g. a team-wide check policy file) and inspect its
    composition (``builtin_check_count`` / ``formula_check_count``). Pass the
    suite to :meth:`Evaluator.with_checks` during evaluation or to
    :func:`finstack_quant.statements_analytics.run_checks` to obtain a check report.

    Examples
    --------
    >>> from finstack_quant.statements import CheckSuiteSpec
    >>> suite = CheckSuiteSpec.from_json('{"name":"basic","builtin_checks":[],"formula_checks":[]}')
    >>> (suite.name, suite.builtin_check_count, suite.formula_check_count)
    ('basic', 0, 0)

    """

    def __init__(
        self,
        name: str,
        builtin_checks: list[dict[str, Any]] | None = None,
        formula_checks: list[FormulaCheckSpec] | None = None,
        config: CheckConfig | None = None,
        description: str | None = None,
    ) -> None:
        """Compose a check policy with validated default configuration thresholds.

        Parameters
        ----------
        name : str
            Suite label used in display and logging.
        builtin_checks : list[dict] | None
            Ordered built-in specifications, each the Rust ``BuiltinCheckSpec``
            serde form: a dict with the check's canonical ``type`` tag plus its
            node fields, e.g. ``{"type": "non_finite", "nodes": "all"}`` or ``{"type":
            "balance_sheet_articulation", "assets_nodes": ["assets"],
            "liabilities_nodes": ["liabilities"], "equity_nodes":
            ["equity"]}``. None means no built-in checks.
        formula_checks : list[FormulaCheckSpec] | None
            Ordered DSL predicate or tolerance-based residual checks. None means no
            formula checks; syntax, node references, and per-check tolerances are
            validated when the suite executes against a model.
        config : CheckConfig | None
            Tolerance and reporting policy with finite, non-negative numeric
            thresholds. None uses the Rust ``CheckConfig`` defaults.
        description : str | None
            Optional human-readable explanation of the policy.

        Raises
        ------
        ValueError
            If a built-in check ``type`` is unknown, a dict lacks a required
            field, an entry is not a ``dict``, or a configuration threshold is
            negative or non-finite.

        Examples
        --------
        >>> from finstack_quant.statements import CheckSuiteSpec
        >>> CheckSuiteSpec("quality", builtin_checks=[{"type": "non_finite", "nodes": "all"}]).builtin_check_count
        1
        """
        ...

    @staticmethod
    def from_json(json: str) -> CheckSuiteSpec:
        """
        Deserialize a suite specification from JSON text.

        Parameters
        ----------
        json:
            JSON document matching the ``CheckSuiteSpec`` schema.

        Returns
        -------
        CheckSuiteSpec
            Parsed specification.

        Raises
        ------
        ValueError
            If ``json`` is malformed, fails schema validation, or a default
            configuration tolerance/materiality threshold is negative or non-finite.

        Notes
        -----
        Formula syntax, node references, and per-check tolerances are validated
        when the suite executes against a model.

        Examples
        --------
        >>> from finstack_quant.statements import CheckSuiteSpec
        >>> suite = CheckSuiteSpec.from_json('{"name":"basic","builtin_checks":[],"formula_checks":[]}')
        >>> suite.name
        'basic'

        """
        ...

    def to_json(self) -> str:
        """
        Serialize this specification to compact canonical JSON.

        Returns
        -------
        str
            JSON text.

            Canonical JSON representation of this `CheckSuiteSpec`, suitable for a matching `from_json` call.
        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def name(self) -> str:
        """
        Suite name, used for display and logging.

        Returns
        -------
        str
            The suite's name.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def builtin_check_count(self) -> int:
        """
        Number of built-in checks the spec will materialize.

        Built-ins are the crate-provided accounting-identity, reconciliation,
        and data-quality checks, selected by their ``type`` tag in the spec.

        Returns
        -------
        int
            Count of built-in check entries.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def formula_check_count(self) -> int:
        """
        Number of user-defined formula checks the spec will materialize.

        Formula checks are DSL expressions evaluated per period; their syntax
        is validated when the suite runs, not when the spec is loaded.

        Returns
        -------
        int
            Count of formula check entries.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def __repr__(self) -> str:
        """Return a concise summary of the suite spec.
        Returns
        -------
        str
        """
        ...

    @property
    def description(self) -> str | None:
        """Return the optional human-readable check-policy description.

        Returns
        -------
        str | None
            Stored description, or None when omitted.

        Notes
        -----
        This accessor does not raise; it returns stored or derived model data.
        """
        ...

    @property
    def builtin_checks(self) -> list[dict[str, Any]]:
        """Return built-in check specifications as canonical Python containers.

        Returns
        -------
        list[dict[str, Any]]
            Tagged built-in policies in suite order; their amounts and tolerances use the referenced nodes' units.

        Notes
        -----
        This accessor does not raise; it returns stored or derived model data.
        """
        ...

    @property
    def formula_checks(self) -> list[FormulaCheckSpec]:
        """Return configured formula checks in execution order.

        Returns
        -------
        list[FormulaCheckSpec]
            Copies of predicate or tolerance-based residual specifications.

        Notes
        -----
        This accessor does not raise; it returns stored or derived model data.
        """
        ...

    @property
    def config(self) -> CheckConfig:
        """Return the tolerances and severity policy used by this suite.

        Returns
        -------
        CheckConfig
            A copy of the suite's check configuration.

        Notes
        -----
        This accessor does not raise; it returns stored or derived model data.
        """
        ...

    @staticmethod
    def builtin_check_names() -> list[str]:
        """List the canonical built-in check discriminants.

        Returns
        -------
        list[str]
            Names accepted in built-in policy JSON, including "balance_sheet_articulation" and "non_finite".

        Notes
        -----
        This accessor does not raise; it returns stored or derived model data.

        Examples
        --------
        >>> from finstack_quant.statements import CheckSuiteSpec
        >>> "balance_sheet_articulation" in CheckSuiteSpec.builtin_check_names()
        True
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...

class CheckReport(_FactoryOnly):
    """
    Validation check report aggregating results and summary statistics.

    Loaded from JSON (``from_json``) produced by the Rust checks framework,
    then inspected via properties or rendered to text/HTML.

    Examples
    --------
    >>> from finstack_quant.statements import CheckReport
    >>> report = CheckReport.from_json(
    ...     '{"outcome":"unevaluated","results":[],"summary":{"total_checks":0,"passed":0,"failed":0,"incomplete":0,"unevaluated":0,"errors":0,"warnings":0,"infos":0}}'
    ... )
    >>> (report.outcome, report.passed, report.total_findings)
    ('unevaluated', False, 0)

    """

    @staticmethod
    def from_json(json: str) -> CheckReport:
        """
        Deserialize a check report from JSON text.

        Parameters
        ----------
        json:
            JSON document matching the ``CheckReport`` schema.

        Returns
        -------
        CheckReport
            Parsed report.

        Raises
        ------
        ValueError
            If ``json`` is not valid or fails schema validation.

        Examples
        --------
        >>> from finstack_quant.statements import CheckReport
        >>> payload = '{"outcome":"unevaluated","results":[],"summary":{"total_checks":0,"passed":0,"failed":0,"incomplete":0,"unevaluated":0,"errors":0,"warnings":0,"infos":0}}'
        >>> CheckReport.from_json(payload).total_checks
        0

        """
        ...

    def to_json(self) -> str:
        """
        Serialize this report to pretty-printed JSON.

        Returns
        -------
        str
            JSON text.

            Canonical JSON representation of this `CheckReport`, suitable for a matching `from_json` call.
        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    @property
    def plot(self) -> CheckReportPlots:
        """
        Charts of this report.

        ``report.plot()`` counts the checks by outcome.
        See :class:`~finstack_quant.reporting.accessors.CheckReportPlots`.

        Returns
        -------
        CheckReportPlots
            Chart helper bound to this report.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def outcome(self) -> Literal["pass", "fail", "incomplete", "unevaluated"]:
        """
        Verdict of the suite, decided from every check before any reporting filter.

        Returns
        -------
        str
            ``"fail"`` when any check has an error-severity finding, else
            ``"incomplete"`` when any check lacked required data, else
            ``"pass"`` when at least one check passed, else ``"unevaluated"``
            (an empty suite, or one in which no check had anything to
            examine).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def passed(self) -> bool:
        """
        Whether the report's outcome is ``"pass"``.

        A pass requires evaluated work and complete required coverage: an
        empty suite and an incomplete report are not passes. Warnings and
        info findings do not fail a report, and no reporting filter can
        change the outcome.

        Returns
        -------
        bool
            ``True`` when :attr:`outcome` is ``"pass"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def total_checks(self) -> int:
        """
        Number of checks that ran, one per row of :meth:`to_arrow`.

        Reads the canonical Rust ``CheckSummary.total_checks`` counter.

        Returns
        -------
        int
            Count of check results in the report.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def has_errors(self) -> bool:
        """
        Whether the report contains at least one error-severity finding.

        Delegates to the canonical Rust ``CheckReport::has_errors``.

        Returns
        -------
        bool
            ``True`` when any retained finding has error severity.

        Notes
        -----
        This method does not raise; it reads the stored summary.

        Examples
        --------
        >>> from finstack_quant.statements import CheckReport
        >>> report = CheckReport.from_json(
        ...     '{"outcome": "unevaluated", "results": [], "summary": {"total_checks": 0, "passed": 0,'
        ...     ' "failed": 0, "incomplete": 0, "unevaluated": 0, "errors": 0, "warnings": 0, "infos": 0}}'
        ... )
        >>> report.has_errors()
        False
        """
        ...

    def has_warnings(self) -> bool:
        """
        Whether the report contains at least one warning-severity finding.

        Delegates to the canonical Rust ``CheckReport::has_warnings``.

        Returns
        -------
        bool
            ``True`` when any retained finding has warning severity.

        Notes
        -----
        This method does not raise; it reads the stored summary.

        Examples
        --------
        >>> from finstack_quant.statements import CheckReport
        >>> report = CheckReport.from_json(
        ...     '{"outcome": "unevaluated", "results": [], "summary": {"total_checks": 0, "passed": 0,'
        ...     ' "failed": 0, "incomplete": 0, "unevaluated": 0, "errors": 0, "warnings": 0, "infos": 0}}'
        ... )
        >>> report.has_warnings()
        False
        """
        ...

    def findings_by_severity(self, severity: Literal["info", "warning", "error"]) -> list[CheckFinding]:
        """
        Return all retained findings of one severity as CheckFinding objects.

        Delegates to the canonical Rust ``CheckReport::findings_by_severity``.

        Parameters
        ----------
        severity:
            One of ``"info"``, ``"warning"``, ``"error"`` (the canonical
            snake_case severity discriminants).

        Returns
        -------
        list[CheckFinding]
            One ``CheckFinding`` object per matching retained finding.

        Raises
        ------
        ValueError
            If ``severity`` is not a canonical severity discriminant.

        Examples
        --------
        >>> from finstack_quant.statements import CheckReport
        >>> report = CheckReport.from_json(
        ...     '{"outcome": "unevaluated", "results": [], "summary": {"total_checks": 0, "passed": 0,'
        ...     ' "failed": 0, "incomplete": 0, "unevaluated": 0, "errors": 0, "warnings": 0, "infos": 0}}'
        ... )
        >>> report.findings_by_severity("error")
        []
        """
        ...

    @property
    def total_findings(self) -> int:
        """
        Number of retained findings across all checks.

        Counts what survived the suite's ``min_severity`` and
        ``materiality_threshold`` reporting filters, not every raw diagnostic
        the checks produced — it matches the row count of
        :meth:`to_findings_table`. Delegates to the Rust
        ``CheckReport::total_findings``.

        Returns
        -------
        int
            Retained error, warning and info findings combined.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def total_errors(self) -> int:
        """
        Number of retained error-severity findings across all checks.

        Returns
        -------
        int
            Retained error-severity finding count.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def total_warnings(self) -> int:
        """
        Number of retained warning-severity findings across all checks.

        Returns
        -------
        int
            Retained warning-severity finding count.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export one row per executed check as an ``ArrowTable``.

        Columns: ``check_id`` (stable identifier), ``check_name``
        (human-readable name), ``category`` (snake_case group, one of
        ``accounting_identity``, ``cross_statement_reconciliation``,
        ``internal_consistency``, ``credit_reasonableness``, ``data_quality``),
        ``outcome`` (``"pass"``, ``"fail"``, ``"incomplete"`` or
        ``"unevaluated"``, decided before the reporting filters),
        ``evaluated`` (periods or cells the check examined),
        ``finding_count`` (retained findings for this check, after the
        suite's reporting filters).

        One row per check result, so the row count equals
        :attr:`total_checks`. A report with no checks still yields the
        documented columns with zero rows. Per-finding detail — severity,
        message, and the observed-vs-reference materiality — lives in
        :meth:`to_findings_table`.

        Returns
        -------
        ArrowTable
            One row per check result.

        Raises
        ------
        ValueError
            If the result cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export one row per executed check as a pandas ``DataFrame``.

        Columns match :meth:`to_arrow`. One row per check result, so the row
        count equals :attr:`total_checks`. Per-finding detail lives in
        :meth:`to_findings_table`.

        Returns
        -------
        pandas.DataFrame
            One row per check result.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the result cannot be represented as a pandas DataFrame.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export one row per executed check as a Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            One row per check result.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the result cannot be represented as a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export one row per executed check as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row per check result.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the result cannot be represented as a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_findings_table(self) -> ArrowTable:
        """
        Export one row per retained finding as an ``ArrowTable``.

        Columns: ``check_id``, ``check_name``, ``category`` (as in
        :meth:`to_arrow`), ``severity`` (``info``, ``warning`` or
        ``error``), ``message`` (human-readable description), ``period``
        (period identifier string such as ``"2025Q1"``, ``None`` when the
        finding is not period-specific), ``nodes`` (comma-joined node
        identifiers involved, empty string when none), ``materiality_absolute``
        (size of the discrepancy in the compared nodes' own units — currency
        amounts for monetary nodes), ``materiality_relative`` (that
        discrepancy as a decimal fraction of the reference, such as 0.025 for 2.5%), ``materiality_reference_value`` (the denominator used),
        ``materiality_reference_label`` (what that denominator is, e.g.
        ``total_assets``), and ``comparison_actual``, ``comparison_expected``,
        ``comparison_tolerance`` (the two values the check compared and the
        absolute tolerance it allowed on their difference, all in the compared
        nodes' own units) with ``comparison_currency`` (their ISO currency code,
        ``None`` for a scalar comparison).

        The four materiality columns are null for findings that carry no
        materiality context, and the comparison columns are null for
        findings that do not compare two numbers. The row count equals
        :attr:`total_findings`; a report with no findings still yields the
        documented columns with zero rows.

        Returns
        -------
        ArrowTable
            One row per retained finding.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    def to_comparisons_table(self) -> ArrowTable:
        """
        Export one row per numeric comparison as an ``ArrowTable``.

        Lists every comparison the checks evaluated — passing and failing
        alike — so a passing check still shows the numbers it was judged on.
        Unlike :meth:`to_findings_table`, rows are not reduced by the
        suite's ``min_severity`` / ``materiality_threshold`` filters.

        Columns: ``check_id``, ``check_name``, ``category`` (as in
        :meth:`to_arrow`), ``identity`` (snake_case name of the tested
        identity, e.g. ``balance_sheet_articulation``, ``cash_roll_forward``,
        ``cash_flow_components``), ``period`` (period identifier string,
        ``None`` when not period-specific), ``actual`` (observed value),
        ``expected`` (value the identity requires), ``difference``
        (the exact residual the check computed), ``tolerance`` (absolute
        tolerance applied to ``|difference|``), ``currency`` (ISO code of the
        compared amounts, ``None`` for a scalar comparison) and
        ``within_tolerance`` (``True`` when ``|difference| <= tolerance``,
        judged on the exact values). ``actual``, ``expected``, ``difference``
        and ``tolerance`` are float views in the compared nodes' own units.

        Checks that do not compare two numbers, and periods a check skipped
        for missing inputs, contribute no rows. A report with no comparisons
        still yields the documented columns with zero rows.

        Returns
        -------
        ArrowTable
            One row per comparison, in check then evaluation order.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...

    def __repr__(self) -> str:
        """Return a concise summary of the check report.
        Returns
        -------
        str
        """
        ...

    @property
    def findings(self) -> list[CheckFinding]:
        """Return retained findings flattened across executed checks.

        Returns
        -------
        list[CheckFinding]
            Findings in check execution order after severity and materiality filtering.

        Notes
        -----
        This accessor does not raise; it returns stored or derived model data.
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...

class CheckConfig:
    """Tolerances and severity floor applied by a check suite.

    Examples
    --------
    >>> from finstack_quant.statements import CheckConfig
    >>> CheckConfig(default_tolerance=0.05).default_tolerance
    0.05

    """

    def __init__(
        self,
        default_tolerance: float | None = None,
        default_relative_tolerance: float | None = None,
        materiality_threshold: float | None = None,
        min_severity: Literal["info", "warning", "error"] | None = None,
    ) -> None:
        """Configure check tolerances.

        Every parameter defaults to the Rust ``CheckConfig::default()`` value
        when omitted or ``None``.

        Parameters
        ----------
        default_tolerance : float | None
            Finite, non-negative absolute tolerance in the checked node's units
            (default ``0.0``: identities must hold exactly).
        default_relative_tolerance : float | None
            Finite, non-negative relative tolerance as a decimal fraction of
            the reference magnitude; zero disables relative tolerance (Rust
            default ``0.0``: no relative term).
        materiality_threshold : float | None
            Finite, non-negative absolute magnitude below which advisory
            findings are suppressed; error findings are retained (Rust default
            ``0.0``).
        min_severity : str | None
            Lowest severity retained: ``"info"`` (Rust default), ``"warning"``
            or ``"error"``.

        Raises
        ------
        ValueError
            If ``min_severity`` is unknown or a tolerance/materiality threshold is negative or non-finite.

        """
        ...

    @property
    def default_tolerance(self) -> float:
        """
        Absolute tolerance in the checked node's units.

        This property does not raise.

        Returns
        -------
        float
            Absolute tolerance in the checked node's units.
        """
        ...

    @property
    def default_relative_tolerance(self) -> float:
        """
        Relative tolerance as a decimal fraction.

        This property does not raise.

        Returns
        -------
        float
            Relative tolerance as a decimal fraction.
        """
        ...

    @property
    def materiality_threshold(self) -> float:
        """
        Absolute magnitude below which advisory findings are suppressed.

        This property does not raise.

        Returns
        -------
        float
            Absolute advisory-reporting threshold in the checked nodes' units;
            error findings are always retained.
        """
        ...

    @property
    def min_severity(self) -> str:
        """
        Lowest severity retained in the report.

        Returns
        -------
        str
            Lowest severity retained in the report.

        Raises
        ------
        RuntimeError
            If the stored enum cannot be rendered as its canonical Rust wire label.
        """
        ...

    def to_json(self) -> str:
        """Serialize to canonical JSON.

        Returns
        -------
        str
            Payload accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.

        """
        ...

    @staticmethod
    def from_json(json: str, /) -> CheckConfig:
        """
        Deserialize from canonical JSON.

        Parameters
        ----------
        json : str
            Payload produced by :meth:`to_json`.

        Returns
        -------
        CheckConfig
            Reconstructed configuration.

        Raises
        ------
        ValueError
            If the payload is malformed or a tolerance/materiality threshold is negative or non-finite.

        Examples
        --------
        >>> from finstack_quant.statements import CheckConfig
        >>> CheckConfig.from_json("{")
        Traceback (most recent call last):
        ValueError: ...
        """
        ...

    def __repr__(self) -> str: ...
    def validate(self) -> None:
        """Validate finite, non-negative check tolerances and materiality thresholds.

        Raises
        ------
        ValueError
            If a tolerance or the materiality threshold is negative or non-finite.
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...

class FormulaCheckSpec:
    """A user-defined check expressed as a statements DSL formula.

    The ``mode`` states how the formula is judged. A ``"predicate"`` formula
    is Boolean (a comparison) and a period passes when it is true. A
    ``"residual"`` formula is a scalar or monetary amount and a period passes
    when its absolute value is at most ``tolerance`` (zero when omitted).
    Truthiness is never inferred: a numeric predicate, a Boolean residual and
    a tolerance on a predicate are rejected when the suite runs.

    ``scope`` selects all periods, actual periods or forecast periods, and the
    optional Boolean ``eligibility`` formula selects periods within the scope:
    a period in which it is false is not covered, and one in which it has no
    value is incomplete. Evaluation is lazy, so ``coalesce(a, b)`` uses ``b``
    when ``a`` has no value and an untaken ``if`` branch never reads its
    inputs. A period whose formula needed an observation without a value (a
    missing or unavailable cell, a ``lag`` before the first period) carries a
    coverage finding and makes the check ``"incomplete"``. An invalid
    operation such as a division by zero is an execution error, not a finding.

    Examples
    --------
    >>> from finstack_quant.statements import FormulaCheckSpec
    >>> spec = FormulaCheckSpec(
    ...     id="c1",
    ...     name="Positive revenue",
    ...     category="internal_consistency",
    ...     severity="error",
    ...     mode="predicate",
    ...     scope="all_periods",
    ...     formula="revenue > 0",
    ...     message_template="revenue <= 0 in {period}",
    ... )
    >>> spec.mode, spec.scope
    ('predicate', 'all_periods')

    """

    def __init__(
        self,
        *,
        id: str,
        name: str,
        category: Literal[
            "accounting_identity",
            "cross_statement_reconciliation",
            "internal_consistency",
            "credit_reasonableness",
            "data_quality",
        ],
        severity: Literal["info", "warning", "error"],
        mode: Literal["predicate", "residual"],
        scope: Literal["all_periods", "actuals_only", "forecast_only"],
        formula: str,
        message_template: str,
        eligibility: str | None = None,
        tolerance: float | None = None,
    ) -> None:
        """Define a formula check from its canonical keyword fields.

        The keywords are read as one mapping into the Rust ``FormulaCheckSpec``,
        which rejects unknown keys and defaults nothing beyond the two optional
        fields.

        Parameters
        ----------
        id : str
            Unique identifier within a check suite.
        name : str
            Human-readable check name shown in reports.
        category : Literal["accounting_identity", "cross_statement_reconciliation", "internal_consistency", "credit_reasonableness", "data_quality"]
            Check category grouping.
        severity : Literal["info", "warning", "error"]
            Severity assigned to a breach finding.
        mode : Literal["predicate", "residual"]
            Whether ``formula`` evaluates to a Boolean predicate or a scalar/monetary residual.
        scope : Literal["all_periods", "actuals_only", "forecast_only"]
            Period subset over which the check runs.
        formula : str
            Statements DSL expression evaluated per covered period.
        message_template : str
            Finding message template; ``{period}`` is substituted at run time.
        eligibility : str | None, default None
            Optional Boolean DSL expression filtering periods within ``scope``.
        tolerance : float | None, default None
            Optional finite, non-negative absolute residual bound (residual mode
            only, in the residual's units; zero when omitted).

        Raises
        ------
        ValueError
            If a required keyword is missing, an unknown keyword is supplied,
            or a discriminant is not recognized. Formula compilation, node
            references, and mode/tolerance rules are validated when the suite
            executes.

        """
        ...

    @property
    def id(self) -> str:
        """
        Check identifier.

        This property does not raise.

        Returns
        -------
        str
            Check identifier.
        """
        ...

    @property
    def name(self) -> str:
        """
        Human-readable label.

        This property does not raise.

        Returns
        -------
        str
            Human-readable label.
        """
        ...

    @property
    def formula(self) -> str:
        """
        DSL formula judged per period.

        This property does not raise.

        Returns
        -------
        str
            A Boolean formula in predicate mode, an amount in residual mode.
        """
        ...

    @property
    def message_template(self) -> str:
        """
        Message emitted for a breach.

        This property does not raise.

        Returns
        -------
        str
            Message emitted for a breach.
        """
        ...

    @property
    def category(self) -> str:
        """
        Classification bucket.

        Returns
        -------
        str
            Classification bucket.

        Raises
        ------
        RuntimeError
            If the stored enum cannot be rendered as its canonical Rust wire label.
        """
        ...

    @property
    def severity(self) -> str:
        """
        Severity assigned to findings from this check.

        Returns
        -------
        str
            Severity assigned to findings from this check.

        Raises
        ------
        RuntimeError
            If the stored enum cannot be rendered as its canonical Rust wire label.
        """
        ...

    @property
    def mode(self) -> str:
        """
        How the formula is judged.

        Returns
        -------
        str
            ``"predicate"`` for a Boolean formula or ``"residual"`` for an
            amount compared with zero.

        Raises
        ------
        RuntimeError
            If the stored enum cannot be rendered as its canonical Rust wire label.
        """
        ...

    @property
    def scope(self) -> str:
        """
        Which periods the check covers.

        Returns
        -------
        str
            ``"all_periods"``, ``"actuals_only"`` or ``"forecast_only"``.

        Raises
        ------
        RuntimeError
            If the stored enum cannot be rendered as its canonical Rust wire label.
        """
        ...

    @property
    def eligibility(self) -> str | None:
        """
        Boolean formula selecting the covered periods within the scope.

        This property does not raise.

        Returns
        -------
        str | None
            The eligibility formula, or None when every in-scope period is covered.
        """
        ...

    @property
    def tolerance(self) -> float | None:
        """
        Absolute residual bound of a residual check.

        This property does not raise.

        Returns
        -------
        float | None
            Bound in the residual's units; None means zero, an exact
            comparison. Always None for a predicate.
        """
        ...

    def to_json(self) -> str:
        """Serialize to canonical JSON.

        Returns
        -------
        str
            Payload accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.

        """
        ...

    @staticmethod
    def from_json(json: str, /) -> FormulaCheckSpec:
        """
        Deserialize from canonical JSON.

        Parameters
        ----------
        json : str
            Payload produced by :meth:`to_json`.

        Returns
        -------
        FormulaCheckSpec
            Reconstructed check specification.

        Raises
        ------
        ValueError
            If the payload is malformed.

        Examples
        --------
        >>> from finstack_quant.statements import FormulaCheckSpec
        >>> FormulaCheckSpec.from_json("{")
        Traceback (most recent call last):
        ValueError: ...
        """
        ...

    def __repr__(self) -> str: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...

class CheckFinding(_FactoryOnly):
    """One breach reported by a check, with its materiality context.

    Examples
    --------
    >>> from finstack_quant.statements import CheckFinding
    >>> payload = '{"check_id":"c1","severity":"error","message":"broken","nodes":[]}'
    >>> CheckFinding.from_json(payload).severity
    'error'

    """

    @property
    def check_id(self) -> str:
        """
        Identifier of the check that produced this finding.

        This property does not raise.

        Returns
        -------
        str
            Identifier of the check that produced this finding.
        """
        ...

    @property
    def severity(self) -> str:
        """
        ``"info"``, ``"warning"`` or ``"error"``.

        Returns
        -------
        str
            ``"info"``, ``"warning"`` or ``"error"``.

        Raises
        ------
        RuntimeError
            If the stored enum cannot be rendered as its canonical Rust wire label.
        """
        ...

    @property
    def message(self) -> str:
        """
        Rendered description of the breach.

        This property does not raise.

        Returns
        -------
        str
            Rendered description of the breach.
        """
        ...

    @property
    def period(self) -> str | None:
        """
        Period id the breach was found in, or ``None`` if model-wide.

        This property does not raise.

        Returns
        -------
        str | None
            Period id the breach was found in, or ``None`` if model-wide.
        """
        ...

    @property
    def nodes(self) -> list[str]:
        """
        Node ids implicated in the breach.

        This property does not raise.

        Returns
        -------
        list[str]
            Node ids implicated in the breach.
        """
        ...

    @property
    def materiality_absolute(self) -> float | None:
        """
        Absolute breach magnitude in the node's units, or ``None``.

        This property does not raise.

        Returns
        -------
        float | None
            Absolute breach magnitude in the node's units, or ``None``.
        """
        ...

    @property
    def materiality_relative(self) -> float | None:
        """
        Breach magnitude as a decimal fraction of the reference value, or ``None``.

        This property does not raise.

        Returns
        -------
        float | None
            Breach magnitude as a decimal fraction of the reference value, or ``None``.
        """
        ...

    @property
    def materiality_reference_value(self) -> float | None:
        """
        Value the relative materiality is measured against, or ``None``.

        This property does not raise.

        Returns
        -------
        float | None
            Value the relative materiality is measured against, or ``None``.
        """
        ...

    @property
    def materiality_reference_label(self) -> str | None:
        """
        Label describing the reference value, or ``None``.

        This property does not raise.

        Returns
        -------
        str | None
            Label describing the reference value, or ``None``.
        """
        ...

    @property
    def comparison(self) -> dict[str, Any] | None:
        """
        The failed numeric comparison behind this finding, or ``None``.

        Returns
        -------
        dict[str, Any] | None
            ``{"identity", "period", "actual", "expected", "difference",
            "tolerance"}``:
            ``identity`` names the tested identity (e.g.
            ``"balance_sheet_articulation"``), ``period`` is the period id
            (omitted when not period-specific), ``actual`` and ``expected``
            are the two compared values, ``difference`` the exact residual
            and ``tolerance`` the absolute tolerance applied to
            ``|difference|``. Each is typed in the compared nodes' units: a
            number for a scalar, ``{"amount": "<decimal>", "currency": "<ISO>"}``
            for money.
            ``None`` for findings that do not compare two numbers (skipped
            periods, missing or non-finite inputs, sign-convention warnings,
            formula checks without a tolerance) and for findings serialized
            before the comparison was recorded.

        Raises
        ------
        ValueError
            If the comparison cannot be converted to Python objects.
        """
        ...

    def to_json(self) -> str:
        """Serialize to canonical JSON.

        Returns
        -------
        str
            Payload accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If serialization fails.

        """
        ...

    @staticmethod
    def from_json(json: str, /) -> CheckFinding:
        """
        Deserialize from canonical JSON.

        Parameters
        ----------
        json : str
            Payload produced by :meth:`to_json`.

        Returns
        -------
        CheckFinding
            Reconstructed finding.

        Raises
        ------
        ValueError
            If the payload is malformed.

        Examples
        --------
        >>> from finstack_quant.statements import CheckFinding
        >>> CheckFinding.from_json("{")
        Traceback (most recent call last):
        ValueError: ...
        """
        ...

    def __repr__(self) -> str: ...
    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...
