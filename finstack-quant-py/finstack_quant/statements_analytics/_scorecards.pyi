"""Stub declarations mirroring ``finstack-quant-py/src/bindings/statements_analytics/scorecards.rs``."""

from __future__ import annotations

import datetime
from collections.abc import Mapping, Sequence
from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.statements_analytics import AnalystScore, NotchAdjustment, ScorecardTemplate
from finstack_quant.core.table import ArrowTable
from finstack_quant.statements import FinancialModelSpec, StatementResult

def internal_scorecard_template() -> dict[str, Any]:
    """
    Return an illustrative scorecard template of our own for corporate borrowers.

    It is a matrix of business risk, entered by the analyst, by financial risk, read
    from ``total_debt``, ``ebitda`` and ``interest_expense``. Its numbers are examples
    and are not calibrated to defaults.

    Returns
    -------
    dict[str, Any]
        A new ``ScorecardTemplate`` dictionary, which you can edit.

    Raises
    ------
    ValueError
        If the template cannot be converted to a dictionary.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import internal_scorecard_template
    >>> template = internal_scorecard_template()
    >>> [group["name"] for group in template["groups"]]
    ['business_risk', 'financial_risk']

    """
    ...

class ScorecardConfig:
    """
    A scorecard template applied to one borrower and period.

    The template is a versioned method: groups of factors, each graded by bands on a
    statement formula or by the analyst, joined by weights or by a two-way matrix, and
    moved by capped notch adjustments. Its result is an internal score, never an agency
    rating.

    Parameters
    ----------
    template : Mapping[str, Any]
        The method, as a ``ScorecardTemplate`` dictionary.
    period : str
        Period to grade, such as ``"2025Q4"``.
    analyst_scores : Mapping[str, Mapping[str, Any]] or None
        Grade and rationale of each analyst factor, by factor name.
    adjustments : Sequence[Mapping[str, Any]] or None
        Dated notch adjustments with a rationale, at most one for each rule of the
        template.
    min_rating : str or None
        Lowest acceptable grade. Only a complete result can meet it.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import ScorecardConfig, internal_scorecard_template
    >>> strong = {"rating": "Strong", "rationale": "Leading share"}
    >>> config = ScorecardConfig(
    ...     internal_scorecard_template(),
    ...     "2025Q4",
    ...     analyst_scores={"market_position": strong, "diversification": strong, "earnings_stability": strong},
    ... )
    >>> config.validate()
    >>> config.period
    '2025Q4'

    """

    def __init__(
        self,
        template: ScorecardTemplate | Mapping[str, Any],
        period: str,
        analyst_scores: Mapping[str, AnalystScore | Mapping[str, Any]] | None = None,
        adjustments: Sequence[NotchAdjustment | Mapping[str, Any]] | None = None,
        min_rating: str | None = None,
    ) -> None:
        """
        Set the template, the period and the analyst's inputs.

        Parameters
        ----------
        template : Mapping[str, Any]
            The method, as a ``ScorecardTemplate`` dictionary.
        period : str
            Period to grade. Formulas read it and the periods before it.
        analyst_scores : Mapping[str, Mapping[str, Any]] or None, default None
            ``{"rating", "rationale"}`` of each analyst factor, by factor name.
            ``None`` means no analyst scores.
        adjustments : Sequence[Mapping[str, Any]] or None, default None
            ``{"name", "notches", "date", "rationale"}`` of each notch adjustment;
            positive notches raise the grade. ``None`` means none.
        min_rating : str or None, default None
            Lowest acceptable grade on the template's scale. ``None`` sets no minimum.

        Raises
        ------
        ValueError
            If an input does not have the required shape or ``period`` is not a period
            id. :meth:`validate` checks the contents.

        """
        ...

    @property
    def template(self) -> dict[str, Any]:
        """
        The scorecard method.

        Returns
        -------
        dict[str, Any]
            A copy of the template.

        Raises
        ------
        ValueError
            If the value cannot be converted through canonical JSON.
        """
        ...
    @property
    def period(self) -> str:
        """
        Statement period the scorecard grades.

        Returns
        -------
        str
            Period identifier, such as ``"2025Q4"`` or ``"2025"``.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def analyst_scores(self) -> dict[str, Any]:
        """
        Grades the analyst entered, by factor name.

        Returns
        -------
        dict[str, Any]
            A copy of the scores.

        Raises
        ------
        ValueError
            If the value cannot be converted through canonical JSON.
        """
        ...
    @property
    def adjustments(self) -> list[dict[str, Any]]:
        """
        Notch adjustments as entered.

        Returns
        -------
        list[dict[str, Any]]
            A copy of the adjustments.

        Raises
        ------
        ValueError
            If the value cannot be converted through canonical JSON.
        """
        ...
    @property
    def min_rating(self) -> str | None:
        """
        Lowest acceptable grade.

        Returns
        -------
        str or None
            Grade, or ``None`` without a minimum.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    def validate(self) -> None:
        """
        Check the template and the settings without evaluating a model.

        Raises
        ------
        ValueError
            If a label is blank, a name, scale or grade is repeated or unknown, a weight
            is negative or a total is zero, bands have a gap or an overlap, a formula
            does not parse, a matrix leaves out a pair, ``min_evidence`` is outside
            ``(0, 1]``, an analyst grade or adjustment has no rationale, or an
            adjustment goes beyond its rule. The message names the item.
        """
        ...
    def to_json(self) -> str:
        """
        Serialize this object to canonical JSON.

        Returns
        -------
        str
            JSON that :meth:`from_json` reads back.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...
    @staticmethod
    def from_json(json: str) -> ScorecardConfig:
        """
        Read a scorecard configuration from canonical JSON.

        Parameters
        ----------
        json : str
            JSON with the template, period, analyst scores and adjustments.

        Returns
        -------
        ScorecardConfig
            The configuration.

        Raises
        ------
        ValueError
            If ``json`` is malformed or violates the schema.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import ScorecardConfig, internal_scorecard_template
        >>> config = ScorecardConfig(internal_scorecard_template(), "2025Q1")
        >>> ScorecardConfig.from_json(config.to_json()).period
        '2025Q1'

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

class ScorecardReport(_FactoryOnly):
    """
    An internal credit score. It is not an agency rating.

    Returned by :meth:`CreditScorecardExtension.execute`. ``rating`` is ``None`` when
    too little of the weight has evidence.

    Examples
    --------
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import (
    ...     CreditScorecardExtension,
    ...     ScorecardConfig,
    ...     internal_scorecard_template,
    ... )
    >>> model = (
    ...     ModelBuilder("borrower")
    ...     .source_snapshot("accounts-2025")
    ...     .periods("2025..2025", "2025")
    ...     .value("total_debt", [("2025", 400.0)])
    ...     .value("ebitda", [("2025", 100.0)])
    ...     .value("interest_expense", [("2025", 25.0)])
    ...     .build()
    ... )
    >>> strong = {"rating": "Strong", "rationale": "Leading share"}
    >>> config = ScorecardConfig(
    ...     internal_scorecard_template(),
    ...     "2025",
    ...     analyst_scores={"market_position": strong, "diversification": strong, "earnings_stability": strong},
    ... )
    >>> report = CreditScorecardExtension(config).execute(model, Evaluator().evaluate(model))
    >>> (report.status, report.rating, report.message)
    ('complete', '2', 'Internal score: 2')

    """

    @property
    def status(self) -> str:
        """
        Whether there is a grade.

        Returns
        -------
        str
            ``"complete"``, ``"partial"`` (an advisory grade on part of the evidence) or
            ``"incomplete"`` (no grade).

        Raises
        ------
        RuntimeError
            If the stored enum cannot be rendered as its wire label.
        """
        ...
    @property
    def message(self) -> str:
        """
        One-line summary.

        Returns
        -------
        str
            Summary with the grade, or the share of evidence when there is none.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def template(self) -> str:
        """
        Name of the template.

        Returns
        -------
        str
            Template name.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def source(self) -> str:
        """
        Publisher or policy of the template.

        Returns
        -------
        str
            Source text.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def edition(self) -> str:
        """
        Edition of the template.

        Returns
        -------
        str
            Edition or version.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def edition_date(self) -> datetime.date:
        """
        Date of the template's edition.

        Returns
        -------
        datetime.date
            Edition date.

        Raises
        ------
        ValueError
            If the date cannot be represented in Python.
        """
        ...
    @property
    def period(self) -> str:
        """
        Statement period the report grades.

        Returns
        -------
        str
            Period identifier, such as ``"2025Q4"`` or ``"2025"``.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def forecast(self) -> bool:
        """
        Whether the graded period is a forecast.

        Returns
        -------
        bool
            ``True`` for a forecast period.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def rating_scale(self) -> str:
        """
        Id of the grade's scale.

        Returns
        -------
        str
            Identifier of the rating scale the final grade is on.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def rating_scale_source(self) -> str:
        """
        Source of the grade's scale.

        Returns
        -------
        str
            Source text.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def total_score(self) -> float | None:
        """
        Weighted average score, 0 to 100.

        Returns
        -------
        float or None
            Score, or ``None`` for a matrix or when there is no grade.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def anchor_rating(self) -> str | None:
        """
        Grade before notch adjustments.

        Returns
        -------
        str or None
            Grade, or ``None`` when there is none.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def notches(self) -> int | None:
        """
        Notches applied after the caps and the ends of the scale.

        Returns
        -------
        int or None
            Notches, positive when up, or ``None`` when there is no grade.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def rating(self) -> str | None:
        """
        Final grade after any adjustment notches.

        Returns
        -------
        str or None
            Grade, or ``None`` when evidence is too short.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def coverage(self) -> float:
        """
        Share of the weight with evidence.

        Returns
        -------
        float
            Decimal from 0 to 1. For a matrix, that of the group with least.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def min_rating(self) -> str | None:
        """
        Minimum grade that was set.

        Returns
        -------
        str or None
            Grade, or ``None``.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    @property
    def minimum_check(self) -> str | None:
        """
        Outcome of the minimum-grade check.

        Returns
        -------
        str or None
            ``"passed"``, ``"failed"``, ``"incomplete"`` when there is no complete grade, or
            ``None`` without a minimum.

        Raises
        ------
        RuntimeError
            If the stored enum cannot be rendered as its wire label.
        """
        ...
    @property
    def groups(self) -> list[dict[str, Any]]:
        """
        Results by group.

        Returns
        -------
        list[dict[str, Any]]
            ``group``, ``rating_scale``, ``weight``, ``coverage``, ``score`` and ``rating`` of
            each.

        Raises
        ------
        ValueError
            If the value cannot be converted through canonical JSON.
        """
        ...
    @property
    def factors(self) -> list[dict[str, Any]]:
        """
        Results by factor.

        Returns
        -------
        list[dict[str, Any]]
            Value, units, grade, score and weights of each, with the ``reason`` when there is
            no evidence.

        Raises
        ------
        ValueError
            If the value cannot be converted through canonical JSON.
        """
        ...
    @property
    def adjustments(self) -> list[dict[str, Any]]:
        """
        Notch adjustments as entered, before the total cap.

        Returns
        -------
        list[dict[str, Any]]
            ``name``, ``notches``, ``date`` and ``rationale`` of each.

        Raises
        ------
        ValueError
            If the value cannot be converted through canonical JSON.
        """
        ...
    def to_json(self) -> str:
        """
        Serialize this object to canonical JSON.

        Returns
        -------
        str
            JSON that :meth:`from_json` reads back.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...
    @staticmethod
    def from_json(json: str) -> ScorecardReport:
        """
        Read a scorecard report from canonical JSON.

        Parameters
        ----------
        json : str
            JSON written by :meth:`to_json`.

        Returns
        -------
        ScorecardReport
            The report.

        Raises
        ------
        ValueError
            If ``json`` is malformed or violates the schema.

        Examples
        --------
        >>> from finstack_quant.statements import Evaluator, ModelBuilder
        >>> from finstack_quant.statements_analytics import (
        ...     CreditScorecardExtension,
        ...     ScorecardConfig,
        ...     internal_scorecard_template,
        ... )
        >>> model = (
        ...     ModelBuilder("borrower")
        ...     .source_snapshot("accounts-2025")
        ...     .periods("2025..2025", "2025")
        ...     .value("total_debt", [("2025", 400.0)])
        ...     .value("ebitda", [("2025", 100.0)])
        ...     .value("interest_expense", [("2025", 25.0)])
        ...     .build()
        ... )
        >>> strong = {"rating": "Strong", "rationale": "Leading share"}
        >>> config = ScorecardConfig(
        ...     internal_scorecard_template(),
        ...     "2025",
        ...     analyst_scores={"market_position": strong, "diversification": strong, "earnings_stability": strong},
        ... )
        >>> report = CreditScorecardExtension(config).execute(model, Evaluator().evaluate(model))
        >>> type(report).from_json(report.to_json()).rating
        '2'

        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the grade as a single-row ``ArrowTable``.

        Columns: ``status``, ``message``, ``rating``, ``anchor_rating``, ``notches``,
        ``total_score``, ``coverage``, ``min_rating``, ``minimum_check``, ``period``,
        ``forecast``, ``rating_scale``, ``template``, ``edition``. Values that do not
        apply are null.

        Returns
        -------
        ArrowTable
            One row describing the scorecard run.

        Raises
        ------
        ValueError
            If the result cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the grade as a single-row pandas ``DataFrame``.

        Columns match :meth:`to_arrow`. Factor detail is in
        :meth:`to_factors_table`.

        Returns
        -------
        pandas.DataFrame
            One row describing the scorecard run.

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
        Export the grade as a single-row Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            One row describing the scorecard run.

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
        Export the grade as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row describing the scorecard run.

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
    def to_groups_table(self) -> ArrowTable:
        """
        Export one row for each group.

        Columns: ``group``, ``rating_scale``, ``weight``, ``coverage``, ``score``,
        ``rating``. Weights and coverage are decimals from 0 to 1.

        Returns
        -------
        ArrowTable
            One row for each group, in template order.

        Raises
        ------
        ValueError
            If the result cannot be represented as an Arrow table.
        """
        ...
    def to_factors_table(self) -> ArrowTable:
        """
        Export one row for each factor.

        Columns: ``group``, ``factor``, ``value``, ``unit``, ``rating``, ``score``,
        ``weight``, ``effective_weight``, ``rationale``, ``reason``. ``unit`` is
        ``"scalar"`` or a currency code. ``weight`` is the share of the total weight (of
        the group's in a matrix) and ``effective_weight`` the share after missing
        evidence is left out.

        Returns
        -------
        ArrowTable
            One row for each factor, in template order.

        Raises
        ------
        ValueError
            If the result cannot be represented as an Arrow table.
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

class CreditScorecardExtension:
    """
    Give a borrower an internal credit grade from a scorecard template.

    Parameters
    ----------
    config : ScorecardConfig
        Template, period to grade, analyst grades and adjustments.

    Examples
    --------
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import (
    ...     CreditScorecardExtension,
    ...     ScorecardConfig,
    ...     internal_scorecard_template,
    ... )
    >>> model = (
    ...     ModelBuilder("borrower")
    ...     .source_snapshot("accounts-2025")
    ...     .periods("2025..2025", "2025")
    ...     .value("total_debt", [("2025", 400.0)])
    ...     .value("ebitda", [("2025", 100.0)])
    ...     .value("interest_expense", [("2025", 25.0)])
    ...     .build()
    ... )
    >>> strong = {"rating": "Strong", "rationale": "Leading share"}
    >>> config = ScorecardConfig(
    ...     internal_scorecard_template(),
    ...     "2025",
    ...     analyst_scores={"market_position": strong, "diversification": strong, "earnings_stability": strong},
    ... )
    >>> report = CreditScorecardExtension(config).execute(model, Evaluator().evaluate(model))
    >>> report.rating
    '2'

    """

    def __repr__(self) -> str:
        """Display the name of the template.

        Returns
        -------
        str
            A summary naming the extension and its template.
        """
        ...

    def __init__(self, config: ScorecardConfig) -> None:
        """
        Validate a scorecard and make it ready to run.

        Parameters
        ----------
        config : ScorecardConfig
            Template, period to grade, analyst grades and adjustments.

        Returns
        -------
        None

        Raises
        ------
        ValueError
            If :meth:`ScorecardConfig.validate` rejects ``config``.
        """
        ...
    @property
    def config(self) -> ScorecardConfig:
        """
        The configuration this extension runs.

        Returns
        -------
        ScorecardConfig
            Configuration supplied at construction.

        Notes
        -----
        This accessor does not raise.
        """
        ...
    def execute(self, model: FinancialModelSpec, results: StatementResult) -> ScorecardReport:
        """
        Grade the configured period.

        A factor whose formula has no value, fails or falls outside its bands gives no
        evidence and is reported with the reason.

        Parameters
        ----------
        model : FinancialModelSpec
            The model that gave ``results``, with a source snapshot.
        results : StatementResult
            Its evaluation. Formulas read the configured period and the periods before
            it, never later ones.

        Returns
        -------
        ScorecardReport
            The grade and how it was reached.

        Raises
        ------
        ValueError
            If ``results`` did not come from ``model``, the model has no source snapshot
            or lacks the period, or a formula has units other than its factor declares.

        """
        ...
