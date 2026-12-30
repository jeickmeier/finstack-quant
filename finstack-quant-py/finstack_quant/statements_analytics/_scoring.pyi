"""Credit scoring on admitted annual monetary statement observations."""

from __future__ import annotations

from datetime import date
from typing import Any
import pandas as pd
import polars as pl
from finstack_quant.reporting.accessors import ScoreSeriesPlots
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable
from finstack_quant.models.credit.scoring import ScoringResult
from finstack_quant.statements import StatementResult

class CreditScoringModel(_FactoryOnly):
    """Choose a native score and any matching non-statement observation.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import CreditScoringModel
    >>> isinstance(CreditScoringModel.zmijewski(), CreditScoringModel)
    True
    """

    @staticmethod
    def altman_z(market_equity: Money, as_of: date | str) -> CreditScoringModel:
        """Elect the original manufacturing score for public companies.

        Parameters
        ----------
        market_equity : Money
            Nonnegative closing market cap in the statement currency.
        as_of : date or str
            Date of the share valuation, required to match the annual statement close.

        Returns
        -------
        CreditScoringModel
            Original Altman model with its dated market equity.

        Raises
        ------
        ValueError
            If the date spelling is invalid.

        Examples
        --------
        >>> from finstack_quant.core.money import Money
        >>> from finstack_quant.statements_analytics import CreditScoringModel
        >>> isinstance(CreditScoringModel.altman_z(Money(900, "USD"), "2024-12-31"), CreditScoringModel)
        True
        """
        ...

    @staticmethod
    def altman_z_prime() -> CreditScoringModel:
        """Elect the Altman manufacturing score for privately held companies.

        This method does not raise.

        Returns
        -------
        CreditScoringModel
            A model that reads its inputs from annual statement observations.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import CreditScoringModel
        >>> isinstance(CreditScoringModel.altman_z_prime(), CreditScoringModel)
        True
        """
        ...

    @staticmethod
    def altman_z_double_prime() -> CreditScoringModel:
        """Elect the four-factor Altman score for nonmanufacturers.

        This method does not raise.

        Returns
        -------
        CreditScoringModel
            A model that reads its inputs from annual statement observations.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import CreditScoringModel
        >>> isinstance(CreditScoringModel.altman_z_double_prime(), CreditScoringModel)
        True
        """
        ...

    @staticmethod
    def altman_em() -> CreditScoringModel:
        """Elect the four-factor Altman emerging-market score.

        This method does not raise.

        Returns
        -------
        CreditScoringModel
            A model that reads its inputs from annual statement observations.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import CreditScoringModel
        >>> isinstance(CreditScoringModel.altman_em(), CreditScoringModel)
        True
        """
        ...

    @staticmethod
    def ohlson_o(price_level_index: float) -> CreditScoringModel:
        """Elect Ohlson's O-score, a nine-predictor logistic model with an implied PD.

        It reads ``total_assets``, ``total_liabilities``, ``working_capital``,
        ``current_assets``, ``current_liabilities`` and
        ``funds_from_operations``, and ``net_income`` for the year ending at
        the scored period and for the year before, so the statement must hold
        two complete years. Its size predictor is
        ``ln(total_assets / price_level_index)`` with total assets in
        statement currency units. Ohlson (1980) deflated assets by the GNP
        price-level index (1968 = 100); the published coefficients, zones and
        probability assume that scale, so another index or unit shifts the
        score by a constant and the probability is then not calibrated.

        This method does not raise; :func:`score_statement` rejects an index
        that is not positive and finite.

        Parameters
        ----------
        price_level_index : float
            Positive finite divisor of total assets in the size predictor.

        Returns
        -------
        CreditScoringModel
            A model that reads its inputs from two years of statement observations.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import CreditScoringModel
        >>> isinstance(CreditScoringModel.ohlson_o(100.0), CreditScoringModel)
        True
        """
        ...

    @staticmethod
    def zmijewski() -> CreditScoringModel:
        """Elect the Zmijewski accounting-ratio probit model.

        This method does not raise.

        Returns
        -------
        CreditScoringModel
            A model that reads its inputs from annual statement observations.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import CreditScoringModel
        >>> isinstance(CreditScoringModel.zmijewski(), CreditScoringModel)
        True
        """
        ...

    def to_json(self) -> str:
        """Serialize this CreditScoringModel to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> CreditScoringModel:
        """Read a CreditScoringModel from its native JSON representation.

        Parameters
        ----------
        json : str
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        CreditScoringModel
            The restored typed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or does not meet the CreditScoringModel contract.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import CreditScoringModel
        >>> try:
        ...     CreditScoringModel.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

def score_statement(
    results: StatementResult,
    period: str,
    model: CreditScoringModel,
) -> ScoringResult:
    """Compute a canonical distress score from a statement period.

    Balance-sheet stocks are read at ``period`` while income-statement flows are
    summed over the complete trailing-twelve-month window ending at ``period``
    (1 annual, 2 semiannual, 4 quarterly, or 12 monthly periods).

    The inputs are standard taxonomy items read from ``results`` by id. Every
    model reads ``total_assets`` and ``total_liabilities``. The Altman models
    add ``working_capital``, ``retained_earnings`` and ``ebit``; the original
    Z-score and Z-prime add ``revenue``; every Altman model but the original
    Z-score adds ``total_equity`` as book equity. Zmijewski adds
    ``net_income``, ``current_assets`` and ``current_liabilities``. Ohlson adds
    ``working_capital``, ``current_assets``, ``current_liabilities``,
    ``funds_from_operations`` and ``net_income`` for the twelve months before
    the scored window as well.

    Parameters
    ----------
    results : StatementResult
        Authoritative period plan and evaluated monetary observations.
    period : str
        Period label (annual, semiannual, quarterly, or monthly) with a complete
        trailing-twelve-month flow window and closing balance-sheet observations.
    model : CreditScoringModel
        Elected model form and any required dated market capitalization.

    Returns
    -------
    ScoringResult
        Native score, classification zone and implied PD when the model defines one.

    Raises
    ------
    ValueError
        If the period, LTM window, observation, currency, denominator or model
        input is invalid, or ``results`` lacks a standard item the model reads.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import score_statement
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import CreditScoringModel
    >>> b = ModelBuilder("borrower").periods("2024..2024", "2024").currency("USD")
    >>> values = {
    ...     "total_assets": 1000,
    ...     "total_liabilities": 600,
    ...     "current_assets": 400,
    ...     "current_liabilities": 250,
    ...     "net_income": 60,
    ... }
    >>> for name, amount in values.items():
    ...     _ = b.value_money(name, [("2024", Money(amount, "USD"))])
    >>> results = Evaluator().evaluate(b.build())
    >>> model = CreditScoringModel.zmijewski()
    >>> # Published 1984 probit with ROA 6%, liabilities/assets 60%, current ratio 1.6.
    >>> abs(score_statement(results, "2024", model).implied_pd - 0.11643860295709905) < 1e-12
    True
    """
    ...

def score_statement_series(
    results: StatementResult,
    rows: list[tuple[str, CreditScoringModel]],
) -> ScoreSeries:
    """Calculate matched credit scores for an explicitly selected period series.

    Each score reads the standard taxonomy items of its model from
    ``results`` by id, as :func:`score_statement` does.

    Parameters
    ----------
    results : StatementResult
        Evaluated monetary observations on a common period plan.
    rows : list of pairs
        Distinct periods (annual, semiannual, quarterly, or monthly with complete
        LTM windows) paired with the model elected for each date.

    Returns
    -------
    ScoreSeries
        Fiscal periods, native scores and zones in the submitted period order.

    Raises
    ------
    ValueError
        If a period repeats or any requested score fails validation.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import score_statement_series
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import CreditScoringModel
    >>> b = ModelBuilder("borrower").periods("2024..2024", "2024").currency("USD")
    >>> values = {
    ...     "total_assets": 1000,
    ...     "total_liabilities": 600,
    ...     "current_assets": 400,
    ...     "current_liabilities": 250,
    ...     "net_income": 60,
    ... }
    >>> for name, amount in values.items():
    ...     _ = b.value_money(name, [("2024", Money(amount, "USD"))])
    >>> results = Evaluator().evaluate(b.build())
    >>> model = CreditScoringModel.zmijewski()
    >>> series = score_statement_series(results, [("2024", model)])
    >>> series.periods
    ['2024']
    >>> series.to_arrow().column_names()
    ['period', 'model', 'score', 'zone', 'implied_pd']
    """
    ...

class ScoreSeries:
    """Credit scores paired with their fiscal periods in the supplied order.

    Examples
    --------
    >>> from finstack_quant.models.credit import scoring
    >>> from finstack_quant.statements_analytics import ScoreSeries
    >>> inputs = scoring.ZmijewskiInput(
    ...     net_income_to_total_assets=0.05,
    ...     total_liabilities_to_total_assets=0.5,
    ...     current_assets_to_current_liabilities=1.5,
    ... )
    >>> series = ScoreSeries(["2025"], [scoring.zmijewski_score(inputs)])
    >>> series.to_pandas()["period"].tolist()
    ['2025']
    """

    def __init__(self, periods: list[str], scores: list[ScoringResult]) -> None:
        """Pair existing scoring results with their fiscal periods.

        Parameters
        ----------
        periods : list[str]
            Distinct period labels such as ``"2024"`` or ``"2025Q2"`` in display order.
        scores : list[ScoringResult]
            One result per period in matching order. A table may contain multiple
            models. A chart requires a single model for a consistent scale.

        Raises
        ------
        ValueError
            A period is invalid or repeated, or the counts differ.
        """
        ...

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this ScoreSeries to its native JSON representation.

        Returns
        -------
        str
            Compact JSON accepted by ``from_json``.

        Raises
        ------
        ValueError
            If the value cannot be represented as JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ScoreSeries:
        """Read a ScoreSeries from its native JSON representation.

        Parameters
        ----------
        json : str
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        ScoreSeries
            The restored typed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or does not meet the ScoreSeries contract.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import ScoreSeries
        >>> try:
        ...     ScoreSeries.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def periods(self) -> list[str]:
        """Read the canonical fiscal labels in request order.

        Returns
        -------
        list[str]
            One label for each reported credit score.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def scores(self) -> list[ScoringResult]:
        """Read the individual model outputs without recomputing scores.

        Returns
        -------
        list[ScoringResult]
            Raw scores, zones and available implied probabilities in period order.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> ScoreSeriesPlots:
        """Follow a single model's raw scores and risk zones over time.

        Returns
        -------
        ScoreSeriesPlots
            Call ``series.plot()`` to draw the path.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the scores as a table in fiscal period order.

        Returns
        -------
        ArrowTable
            One row per period with ``period``, ``model``, raw ``score``, risk ``zone``
            and decimal ``implied_pd`` (null for an uncalibrated Altman score).

        Raises
        ------
        ValueError
            If the result cannot be serialized into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the scores as a pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            One row per score in request order.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the scores as a Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            One row per score in request order.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the scores as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row per score in request order.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
