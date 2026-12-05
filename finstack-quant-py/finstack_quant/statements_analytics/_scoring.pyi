"""Credit scoring on admitted annual monetary statement observations."""

from datetime import date
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.money import Money
from finstack_quant.models.credit.scoring import ScoringResult
from finstack_quant.statements import StatementResult

class StatementScoringMapping:
    """Identify the financial statement nodes used to construct credit ratios.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import StatementScoringMapping
    >>> mapping = StatementScoringMapping(total_assets="assets", total_liabilities="liabilities")
    >>> isinstance(mapping, StatementScoringMapping)
    True
    """

    def __init__(
        self,
        *,
        total_assets: str,
        total_liabilities: str,
        working_capital: str | None = None,
        retained_earnings: str | None = None,
        ebit: str | None = None,
        sales: str | None = None,
        book_equity: str | None = None,
        current_assets: str | None = None,
        current_liabilities: str | None = None,
        net_income: str | None = None,
    ) -> None:
        """Map model-specific financial inputs by exact node identifier.

        Parameters
        ----------
        total_assets : str
            Positive closing total assets in reporting currency.
        total_liabilities : str
            Closing total liabilities in reporting currency.
        working_capital : str or None
            Closing net working capital, required by the Altman models.
        retained_earnings : str or None
            Closing retained earnings, required by the Altman models.
        ebit : str or None
            Full-year EBIT, required by the Altman models.
        sales : str or None
            Full-year sales, required by the manufacturing Altman models.
        book_equity : str or None
            Closing book equity, required by the book-value Altman models.
        current_assets : str or None
            Closing current assets, required by Zmijewski.
        current_liabilities : str or None
            Positive closing current liabilities, required by Zmijewski.
        net_income : str or None
            Full-year net income, required by Zmijewski.

        Raises
        ------
        ValueError
            If any supplied field cannot be decoded as a node identifier.
        """
        ...

    def to_json(self) -> str:
        """Serialize this StatementScoringMapping to its native JSON representation.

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
    def from_json(json: str) -> StatementScoringMapping:
        """Read a StatementScoringMapping from its native JSON representation.

        Parameters
        ----------
        json : str
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        StatementScoringMapping
            The restored typed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or does not meet the StatementScoringMapping contract.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import StatementScoringMapping
        >>> try:
        ...     StatementScoringMapping.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def total_assets(self) -> str:
        """Return the node supplying closing total assets in statement currency.

        Reading this property never raises.

        Returns
        -------
        str
            The exact statement key for the same-currency closing assets denominator.
        """
        ...

    @property
    def total_liabilities(self) -> str:
        """Return the node supplying closing total liabilities in statement currency.

        Reading this property never raises.

        Returns
        -------
        str
            The exact statement key for same-currency liabilities at the selected close.
        """
        ...

    @property
    def working_capital(self) -> str | None:
        """Return the closing net working capital node, or None when omitted.

        Reading this property never raises.

        Returns
        -------
        str | None
            The exact key of the closing net working capital observation for the Altman ratios.
        """
        ...

    @property
    def retained_earnings(self) -> str | None:
        """Return the closing retained earnings node, or None when omitted.

        Reading this property never raises.

        Returns
        -------
        str | None
            The exact statement key for accumulated earnings at the selected year close.
        """
        ...

    @property
    def ebit(self) -> str | None:
        """Return the node supplying full-year EBIT, or None when omitted.

        Reading this property never raises.

        Returns
        -------
        str | None
            The exact period-flow key for earnings before interest and taxes in the Altman
            ratios.
        """
        ...

    @property
    def sales(self) -> str | None:
        """Return the node supplying full-year sales, or None when omitted.

        Reading this property never raises.

        Returns
        -------
        str | None
            The exact period-flow key for annual sales in the applicable Altman ratios.
        """
        ...

    @property
    def book_equity(self) -> str | None:
        """Return the closing book equity node, or None when omitted.

        Reading this property never raises.

        Returns
        -------
        str | None
            The exact statement key for closing book equity used by the applicable Altman
            variants.
        """
        ...

    @property
    def current_assets(self) -> str | None:
        """Return the closing current assets node, or None when omitted.

        Reading this property never raises.

        Returns
        -------
        str | None
            The exact statement key for closing current assets used in the Zmijewski ratios.
        """
        ...

    @property
    def current_liabilities(self) -> str | None:
        """Return the closing current liabilities node, or None when omitted.

        Reading this property never raises.

        Returns
        -------
        str | None
            The exact statement key for closing current liabilities used in the Zmijewski
            ratios.
        """
        ...

    @property
    def net_income(self) -> str | None:
        """Return the node supplying full-year net income, or None when omitted.

        Reading this property never raises.

        Returns
        -------
        str | None
            The exact period-flow key for earnings after interest and tax used by Zmijewski.
        """
        ...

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
    mapping: StatementScoringMapping,
    model: CreditScoringModel,
) -> ScoringResult:
    """Compute a canonical distress score from a statement period.

    Balance-sheet stocks are read at ``period`` while income-statement flows are
    summed over the complete trailing-twelve-month window ending at ``period``
    (1 annual, 2 semiannual, 4 quarterly, or 12 monthly periods).

    Parameters
    ----------
    results : StatementResult
        Authoritative period plan and evaluated monetary observations.
    period : str
        Period label (annual, semiannual, quarterly, or monthly) with a complete
        trailing-twelve-month flow window and closing balance-sheet observations.
    mapping : StatementScoringMapping
        Same-currency monetary node IDs required by the selected score.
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
        input is invalid.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import score_statement
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import CreditScoringModel, StatementScoringMapping
    >>> b = ModelBuilder("borrower").periods("2024..2024", "2024").currency("USD")
    >>> values = {
    ...     "assets": 1000,
    ...     "liabilities": 600,
    ...     "current_assets": 400,
    ...     "current_liabilities": 250,
    ...     "net_income": 60,
    ... }
    >>> for name, amount in values.items():
    ...     _ = b.value_money(name, [("2024", Money(amount, "USD"))])
    >>> results = Evaluator().evaluate(b.build())
    >>> mapping = StatementScoringMapping(
    ...     total_assets="assets",
    ...     total_liabilities="liabilities",
    ...     net_income="net_income",
    ...     current_assets="current_assets",
    ...     current_liabilities="current_liabilities",
    ... )
    >>> model = CreditScoringModel.zmijewski()
    >>> score_statement(results, "2024", mapping, model).implied_pd > 0
    True
    """
    ...

def score_statement_series(
    results: StatementResult,
    rows: list[tuple[str, CreditScoringModel]],
    mapping: StatementScoringMapping,
) -> list[ScoringResult]:
    """Calculate matched credit scores for an explicitly selected period series.

    Parameters
    ----------
    results : StatementResult
        Evaluated monetary observations on a common period plan.
    rows : list of pairs
        Distinct periods (annual, semiannual, quarterly, or monthly with complete
        LTM windows) paired with the model elected for each date.
    mapping : StatementScoringMapping
        Exact financial statement node names shared by the requested periods.

    Returns
    -------
    list[ScoringResult]
        Native scores and zones in the submitted period order.

    Raises
    ------
    ValueError
        If a period repeats or any requested score fails validation.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import score_statement_series
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.statements import Evaluator, ModelBuilder
    >>> from finstack_quant.statements_analytics import CreditScoringModel, StatementScoringMapping
    >>> b = ModelBuilder("borrower").periods("2024..2024", "2024").currency("USD")
    >>> values = {
    ...     "assets": 1000,
    ...     "liabilities": 600,
    ...     "current_assets": 400,
    ...     "current_liabilities": 250,
    ...     "net_income": 60,
    ... }
    >>> for name, amount in values.items():
    ...     _ = b.value_money(name, [("2024", Money(amount, "USD"))])
    >>> results = Evaluator().evaluate(b.build())
    >>> mapping = StatementScoringMapping(
    ...     total_assets="assets",
    ...     total_liabilities="liabilities",
    ...     net_income="net_income",
    ...     current_assets="current_assets",
    ...     current_liabilities="current_liabilities",
    ... )
    >>> model = CreditScoringModel.zmijewski()
    >>> len(score_statement_series(results, [("2024", model)], mapping))
    1
    """
    ...
