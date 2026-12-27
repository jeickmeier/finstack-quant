"""Dated leveraged buyout authoring and reporting."""

from collections.abc import Sequence
import datetime
from decimal import Decimal
from typing import Any, Literal

import pandas as pd
import polars as pl

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money
from finstack_quant.statements import CheckReport, FinancialModelSpec
from finstack_quant.statements_analytics._valuation.inputs import StatementValuationCut
from finstack_quant._wire.statements_analytics import LboAcquisition, LboQualification

from finstack_quant.core.table import ArrowTable
from finstack_quant.reporting.accessors import LboResultPlots

class LboEarnings:
    """Named, period-matched earnings and the corresponding valuation multiple.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import LboEarnings
    >>> entry = LboEarnings(node="ebitda", period="2025", multiple="8", basis="as_observed")
    >>> isinstance(entry, LboEarnings)
    True
    """
    def __init__(
        self, *, node: str, period: str, multiple: Decimal | str, basis: Literal["as_observed", "trailing_additive"]
    ) -> None:
        """Named, period-matched earnings and the corresponding valuation multiple.

        Parameters
        ----------
        node : str
            Exact same-currency monetary earnings node.
        period : str
            Period label of the elected earnings observation. At entry, an
            actual period whose last day is on or before the entry date: the
            deal may close any time after the accounts it is priced on, and
            no limit is set on that gap. At exit, the projected period whose
            last day is the exit date.
        multiple : Decimal | str
            Positive exact multiple in turns.
        basis : Literal["as_observed", "trailing_additive"]
            Whether to read one matching observation or sum twelve contiguous
            months ending at the close of ``period``, not at the entry date.

        Raises
        ------
        ValueError
            If a supplied field fails the native wire type or an unknown field is provided.
        TypeError
            If a field cannot be encoded as its declared input type.
        """
        ...
    def to_json(self) -> str:
        """Encode these assumptions using the canonical wire format.

        Returns
        -------
        str
            JSON for interchange with Rust and WASM.

        Raises
        ------
        ValueError
            If the assumptions cannot be encoded.
        """
        ...

    @staticmethod
    def from_json(json: str) -> LboEarnings:
        """Rebuild the native LboEarnings from its JSON record.

        Parameters
        ----------
        json : str
            JSON object with the dated evidence and fields of this record.

        Returns
        -------
        LboEarnings
            Decoded native value.

        Raises
        ------
        ValueError
            If the JSON syntax or field values are invalid.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import LboEarnings
        >>> try:
        ...     LboEarnings.from_json("null")
        ... except ValueError:
        ...     print("A record is required")
        A record is required
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and native JSON arguments for pickle."""
        ...

    @property
    def node(self) -> str:
        """Return the statement node identifier supplying dated earnings.

        Reading this property never raises.

        Returns
        -------
        str
            The case-sensitive key of a monetary earnings observation from the verified model.
        """
        ...

    @property
    def period(self) -> str:
        """Return the authored fiscal or calendar period label.

        Reading this property never raises.

        Returns
        -------
        str
            The exact statement reporting-period label containing the earnings observation.
        """
        ...

    @property
    def basis(self) -> Literal["as_observed", "trailing_additive"]:
        """Return the earnings basis associated with the valuation multiple.

        Returns
        -------
        Literal['as_observed', 'trailing_additive']
            The wire label ``as_observed`` for an authored observation or ``trailing_additive``
            for the trailing-year sum.

        Raises
        ------
        ValueError
            If the stored variant cannot be represented by its canonical label.
        """
        ...

    @property
    def multiple(self) -> Decimal:
        """Return the exact price-to-earnings multiple in turns.

        Reading this property never raises.

        Returns
        -------
        Decimal
            A positive exact ratio, such as Decimal('8') for eight turns of earnings.
        """
        ...

class LboDebtFunding:
    """One closing debt source with separate proceeds and face.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import LboDebtFunding
    >>> from finstack_quant.core.money import Money
    >>> debt = LboDebtFunding(name="term", cash_proceeds=Money(500, "USD"), opening_face=Money(520, "USD"))
    >>> isinstance(debt, LboDebtFunding)
    True
    """
    def __init__(self, *, name: str, cash_proceeds: Money, opening_face: Money) -> None:
        """One closing debt source with separate proceeds and face.

        Parameters
        ----------
        name : str
            Unique name identifying the borrowing.
        cash_proceeds : Money
            Cash actually received at closing in transaction currency.
        opening_face : Money
            Contractual face immediately after closing in transaction currency.

        Raises
        ------
        ValueError
            If a supplied field fails the native wire type or an unknown field is provided.
        TypeError
            If a field cannot be encoded as its declared input type.
        """
        ...
    def to_json(self) -> str:
        """Encode these assumptions using the canonical wire format.

        Returns
        -------
        str
            JSON for interchange with Rust and WASM.

        Raises
        ------
        ValueError
            If the assumptions cannot be encoded.
        """
        ...

    @staticmethod
    def from_json(json: str) -> LboDebtFunding:
        """Rebuild the native LboDebtFunding from its JSON record.

        Parameters
        ----------
        json : str
            JSON object with the dated evidence and fields of this record.

        Returns
        -------
        LboDebtFunding
            Decoded native value.

        Raises
        ------
        ValueError
            If the JSON syntax or field values are invalid.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import LboDebtFunding
        >>> try:
        ...     LboDebtFunding.from_json("null")
        ... except ValueError:
        ...     print("A record is required")
        A record is required
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and native JSON arguments for pickle."""
        ...

    @property
    def name(self) -> str:
        """Return the identifier of the source debt instrument.

        Reading this property never raises.

        Returns
        -------
        str
            The exact instrument identity matched to the capital structure at entry.
        """
        ...

    @property
    def cash_proceeds(self) -> Money:
        """Return the closing cash proceeds in transaction currency.

        Reading this property never raises.

        Returns
        -------
        Money
            Actual cash credited as a source at the closing date, in the transaction currency.
        """
        ...

    @property
    def opening_face(self) -> Money:
        """Return the opening contractual face in transaction currency.

        Reading this property never raises.

        Returns
        -------
        Money
            The contractual outstanding amount immediately after closing, in the transaction
            currency.
        """
        ...

class LboFunding:
    """Recognized cash sources and uses on the closing date.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import LboFunding
    >>> from finstack_quant.core.money import Money
    >>> funding = LboFunding(
    ...     date="2025-12-31",
    ...     acquisition={"kind": "cash_free_debt_free"},
    ...     transaction_fees=Money(20, "USD"),
    ...     closing_credits=Money(0, "USD"),
    ...     debt=[],
    ... )
    >>> isinstance(funding, LboFunding)
    True
    """
    def __init__(
        self,
        *,
        date: str,
        acquisition: LboAcquisition,
        transaction_fees: Money,
        closing_credits: Money,
        debt: Sequence[LboDebtFunding],
        sponsor_commitment: Money | None = None,
    ) -> None:
        """Recognized cash sources and uses on the closing date.

        Parameters
        ----------
        date : str
            Effective entry date in ISO YYYY-MM-DD format.
        acquisition : LboAcquisition
            Cash-free/debt-free purchase or explicit cash seller consideration, refinancing and reserves.
        transaction_fees : Money
            Nonnegative closing fees in transaction currency.
        closing_credits : Money
            Nonnegative offsets to the transaction uses in transaction currency.
        debt : Sequence[LboDebtFunding]
            Identified debt sources with cash proceeds and separate opening face.
        sponsor_commitment : Money | None
            Sponsor cash actually committed at entry, or None for a sizing case.

        Raises
        ------
        ValueError
            If a supplied field fails the native wire type or an unknown field is provided.
        TypeError
            If a field cannot be encoded as its declared input type.
        """
        ...
    def to_json(self) -> str:
        """Encode these assumptions using the canonical wire format.

        Returns
        -------
        str
            JSON for interchange with Rust and WASM.

        Raises
        ------
        ValueError
            If the assumptions cannot be encoded.
        """
        ...

    @staticmethod
    def from_json(json: str) -> LboFunding:
        """Rebuild the native LboFunding from its JSON record.

        Parameters
        ----------
        json : str
            JSON object with the dated evidence and fields of this record.

        Returns
        -------
        LboFunding
            Decoded native value.

        Raises
        ------
        ValueError
            If the JSON syntax or field values are invalid.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import LboFunding
        >>> try:
        ...     LboFunding.from_json("null")
        ... except ValueError:
        ...     print("A record is required")
        A record is required
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and native JSON arguments for pickle."""
        ...

    @property
    def transaction_fees(self) -> Money:
        """Return the cash transaction fees in transaction currency.

        Reading this property never raises.

        Returns
        -------
        Money
            The nonnegative cash amount paid as fees at entry, in the transaction currency.
        """
        ...

    @property
    def closing_credits(self) -> Money:
        """Return the credits applied against closing cash uses in transaction currency.

        Reading this property never raises.

        Returns
        -------
        Money
            A nonnegative amount applied as a reduction in closing uses, in the transaction
            currency.
        """
        ...

    @property
    def debt(self) -> list[LboDebtFunding]:
        """Return the authored cash debt sources in funding order.

        Reading this property never raises.

        Returns
        -------
        list[LboDebtFunding]
            Ordered typed records identifying debt proceeds and opening face separately.
        """
        ...

    @property
    def sponsor_commitment(self) -> Money | None:
        """Return actual sponsor cash in transaction currency, or None for a sizing case.

        Reading this property never raises.

        Returns
        -------
        Money | None
            Committed closing equity in the transaction currency. None leaves sponsor equity to
            be sized.
        """
        ...

    @property
    def date(self) -> datetime.date:
        """Return the effective funding and refinancing date.

        Returns
        -------
        date
            The effective calendar date required to match the entry cut.

        Raises
        ------
        ValueError
            If the stored date is outside the range of Python's calendar dates.
        """
        ...

    @property
    def acquisition(self) -> LboAcquisition:
        """Return the acquisition terms as their tagged wire value.

        Returns
        -------
        LboAcquisition
            A tagged wire record identifying the purchase convention and any explicitly elected
            seller and refinancing amounts.

        Raises
        ------
        ValueError
            If a stored record cannot be serialized to its canonical wire form.
        """
        ...

class LboRequest:
    """Point-in-time assumptions for an acquisition and projected exit.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import LboRequest
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.statements_analytics import LboRequest, LboDebtFunding, LboEarnings
    >>> from finstack_quant.statements_analytics import LboFunding, StatementValuationCut
    >>> close, exit_valuation_date = "2025-12-31", "2026-12-31"
    >>> def usd(n):
    ...     return Money(n, "USD")
    >>> funding = LboFunding(
    ...     date=close,
    ...     acquisition={"kind": "cash_free_debt_free"},
    ...     transaction_fees=usd(20),
    ...     closing_credits=usd(0),
    ...     debt=[LboDebtFunding(name="term", cash_proceeds=usd(500), opening_face=usd(520))],
    ...     sponsor_commitment=usd(320),
    ... )
    >>> request = LboRequest(
    ...     cut=StatementValuationCut(close, close, "USD"),
    ...     exit_valuation_date=exit_valuation_date,
    ...     entry=LboEarnings(node="ebitda", period="2025", multiple="8", basis="as_observed"),
    ...     funding=funding,
    ...     exit=LboEarnings(node="ebitda", period="2026", multiple="9", basis="as_observed"),
    ... )
    >>> isinstance(request, LboRequest)
    True
    """
    def __init__(
        self,
        *,
        cut: StatementValuationCut,
        exit_valuation_date: str,
        entry: LboEarnings,
        funding: LboFunding,
        exit: LboEarnings,
        exit_claims_node: str | None = None,
        interim_distributions_node: str | None = None,
        include_waterfall_equity_distributions: bool = False,
        checks: LboQualification | None = None,
    ) -> None:
        """Point-in-time assumptions for an acquisition and projected exit.

        Parameters
        ----------
        cut : StatementValuationCut
            Dated observation cutoff, acquisition date and transaction currency.
        exit_valuation_date : str
            Projected exit date in ISO YYYY-MM-DD format.
        entry : LboEarnings
            Entry earnings and purchase multiple basis.
        funding : LboFunding
            Recognized entry cash sources and uses.
        exit : LboEarnings
            Projected earnings and exit multiple basis. The exit equity bridge
            reads the projected closing debt face from the standard item
            ``total_debt`` and the eligible cash from ``cash``, both at the
            exit period.
        exit_claims_node : str | None
            Optional node for other claims ranking ahead of common equity.
        interim_distributions_node : str | None
            Optional monetary statement node holding dated interim sponsor equity
            distributions between entry and exit. Each period's amount is one
            flow dated at the period's last day. A period that closes after
            the entry date and on or before the exit date counts in full, so
            the node must hold only what the sponsor receives after entry. Mutually exclusive with
            ``include_waterfall_equity_distributions``.
        include_waterfall_equity_distributions : bool
            When ``True``, include dated interim equity distributions from
            evaluated capital-structure waterfall cashflows. The entry date
            must then be the last day of a period, because a waterfall
            distribution is a whole period's cash. Mutually exclusive with
            ``interim_distributions_node``.
        checks : LboQualification | None
            Optional check suite and requirement policy:
            ``{"suite": ..., "required": bool}``. ``suite`` is a tagged choice:
            ``{"kind": "spec", "spec": CheckSuiteSpec}`` runs an explicit suite
            of built-in and formula checks, and
            ``{"kind": "lbo", "policies": LboCheckPolicies}`` runs the LBO model
            suite (three-statement and credit checks), which reads standard
            taxonomy items from the model by id; ``policies`` may be omitted.
            With ``required`` true, a suite that does not pass raises instead of
            returning a result.

        Raises
        ------
        ValueError
            If a supplied field fails the native wire type or an unknown field is provided.
        TypeError
            If a field cannot be encoded as its declared input type.
        """
        ...
    def to_json(self) -> str:
        """Encode these assumptions using the canonical wire format.

        Returns
        -------
        str
            JSON for interchange with Rust and WASM.

        Raises
        ------
        ValueError
            If the assumptions cannot be encoded.
        """
        ...

    @staticmethod
    def from_json(json: str) -> LboRequest:
        """Rebuild the native LboRequest from its JSON record.

        Parameters
        ----------
        json : str
            JSON object with the dated evidence and fields of this record.

        Returns
        -------
        LboRequest
            Decoded native value.

        Raises
        ------
        ValueError
            If the JSON syntax or field values are invalid.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import LboRequest
        >>> try:
        ...     LboRequest.from_json("null")
        ... except ValueError:
        ...     print("A record is required")
        A record is required
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and native JSON arguments for pickle."""
        ...

    @property
    def cut(self) -> StatementValuationCut:
        """Return the elected dated entry observation cut.

        Reading this property never raises.

        Returns
        -------
        StatementValuationCut
            The entry valuation date, observation cutoff, and transaction currency.
        """
        ...

    @property
    def entry(self) -> LboEarnings:
        """Return the sourced entry earnings and purchase multiple.

        Reading this property never raises.

        Returns
        -------
        LboEarnings
            The verified earnings source, period, basis, and purchase multiple at entry.
        """
        ...

    @property
    def funding(self) -> LboFunding:
        """Return the authored closing uses and funding sources.

        Reading this property never raises.

        Returns
        -------
        LboFunding
            The typed election identifying the consideration, closing uses, debt and sponsor
            sources.
        """
        ...

    @property
    def exit(self) -> LboEarnings:
        """Return the projected exit earnings and valuation multiple.

        Reading this property never raises.

        Returns
        -------
        LboEarnings
            The projected earnings source, period, basis, and sale multiple at exit.
        """
        ...

    @property
    def exit_claims_node(self) -> str | None:
        """Return the nondebt claims node, or None if no claims are elected.

        Reading this property never raises.

        Returns
        -------
        str | None
            The exact node for claims ahead of common equity, when the request supplies one.
        """
        ...

    @property
    def interim_distributions_node(self) -> str | None:
        """Return the optional statement node holding interim sponsor distributions.

        Reading this property never raises.

        Returns
        -------
        str | None
            Node identifier for dated sponsor dividend inflows, or ``None``.
        """
        ...

    @property
    def include_waterfall_equity_distributions(self) -> bool:
        """Return whether evaluated waterfall equity distributions feed sponsor returns.

        Reading this property never raises.

        Returns
        -------
        bool
            ``True`` when waterfall equity distributions are included in MOIC and XIRR.
        """
        ...

    @property
    def exit_valuation_date(self) -> datetime.date:
        """Return the elected projected exit valuation date.

        Returns
        -------
        date
            The projected calendar reporting date on which the exit proceeds are measured.

        Raises
        ------
        ValueError
            If the stored date is outside the range of Python's calendar dates.
        """
        ...

    @property
    def checks(self) -> LboQualification | None:
        """Return the check suite and its policy, or None if no checks are elected.

        Returns
        -------
        LboQualification | None
            The tagged qualification policy used to admit or report the transaction. None omits
            qualification checks.

        Raises
        ------
        ValueError
            If a stored record cannot be serialized to its canonical wire form.
        """
        ...

class LboFundingResult(_FactoryOnly):
    """Reconciled closing cash sources and uses.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import LboFundingResult
    >>> hasattr(LboFundingResult, "funding_gap")
    True
    """

    @property
    def cash_uses(self) -> Money:
        """Get the reported cash uses.

        This property does not raise.

        Returns
        -------
        Money
            Transaction cash uses after elected credits.
        """
        ...

    @property
    def debt_cash_proceeds(self) -> Money:
        """Get the reported debt cash proceeds.

        This property does not raise.

        Returns
        -------
        Money
            Total actual debt cash proceeds.
        """
        ...

    @property
    def opening_debt_face(self) -> Money:
        """Get the reported opening debt face.

        This property does not raise.

        Returns
        -------
        Money
            Total contractual debt face at entry.
        """
        ...

    @property
    def required_sponsor_cash(self) -> Money:
        """Get the reported required sponsor cash.

        This property does not raise.

        Returns
        -------
        Money
            Uses less recognized debt proceeds.
        """
        ...

    @property
    def committed_cash_sources(self) -> Money | None:
        """Get the reported committed cash sources.

        This property does not raise.

        Returns
        -------
        Money | None
            Actual cash sources if all commitments were authored.
        """
        ...

    @property
    def funding_gap(self) -> Money | None:
        """Get the reported funding gap.

        This property does not raise.

        Returns
        -------
        Money | None
            Uses less committed cash sources, positive for a shortage, or None for sizing.
        """
        ...

    def to_json(self) -> str:
        """Serialize this LboFundingResult to its native JSON representation.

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
    def from_json(json: str) -> LboFundingResult:
        """Read a LboFundingResult from its native JSON representation.

        Parameters
        ----------
        json : str
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        LboFundingResult
            The restored typed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or does not meet the LboFundingResult contract.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import LboFundingResult
        >>> try:
        ...     LboFundingResult.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

class LboExitBridge(_FactoryOnly):
    """Projected common equity bridge and available sponsor multiples.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import LboExitBridge
    >>> hasattr(LboExitBridge, "funded_moic")
    True
    """

    @property
    def enterprise_value(self) -> Money:
        """Get the reported enterprise value.

        This property does not raise.

        Returns
        -------
        Money
            Projected exit enterprise value.
        """
        ...

    @property
    def net_debt(self) -> Money:
        """Get the reported net debt.

        This property does not raise.

        Returns
        -------
        Money
            Closing face less eligible cash.
        """
        ...

    @property
    def other_claims(self) -> Money:
        """Get the reported other claims.

        This property does not raise.

        Returns
        -------
        Money
            Projected claims ranking ahead of equity.
        """
        ...

    @property
    def common_equity_residual(self) -> Money:
        """Get the reported common equity residual.

        This property does not raise.

        Returns
        -------
        Money
            Signed exit residual before limited liability.
        """
        ...

    @property
    def sponsor_proceeds(self) -> Money:
        """Get the reported sponsor proceeds.

        This property does not raise.

        Returns
        -------
        Money
            Projected proceeds floored at zero by limited liability.
        """
        ...

    @property
    def sized_moic(self) -> float | None:
        """Get the reported sized moic.

        This property does not raise.

        Returns
        -------
        float | None
            Sponsor multiple on the modeled required cash if meaningful.
        """
        ...

    @property
    def funded_moic(self) -> float | None:
        """Get the reported funded moic.

        This property does not raise.

        Returns
        -------
        float | None
            Sponsor multiple on committed cash when transaction funding reconciles.
        """
        ...

    @property
    def sized_irr(self) -> float | None:
        """Get the annualized ACT/365F sponsor XIRR on implied required sponsor cash.

        This property does not raise.

        Returns
        -------
        float | None
            Annualized decimal IRR (e.g. ``0.25`` = 25%), or ``None`` when
            required cash is non-positive, proceeds are wiped out, or undated.
        """
        ...

    @property
    def funded_irr(self) -> float | None:
        """Get the annualized ACT/365F sponsor XIRR on actual funded sponsor cash.

        This property does not raise.

        Returns
        -------
        float | None
            Annualized decimal IRR when transaction funding reconciles with zero
            funding gap, or ``None`` otherwise.
        """
        ...

    def to_json(self) -> str:
        """Serialize this LboExitBridge to its native JSON representation.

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
    def from_json(json: str) -> LboExitBridge:
        """Read a LboExitBridge from its native JSON representation.

        Parameters
        ----------
        json : str
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        LboExitBridge
            The restored typed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or does not meet the LboExitBridge contract.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import LboExitBridge
        >>> try:
        ...     LboExitBridge.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

class LboResult(_FactoryOnly):
    """Dated LBO investment and exit evidence.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import LboResult
    >>> hasattr(LboResult, "funding")
    True
    """

    @property
    def plot(self) -> LboResultPlots:
        """
        Charts of this result.

        ``result.plot()`` bridges exit enterprise value to the common-equity residual.
        See :class:`~finstack_quant.reporting.accessors.LboResultPlots`.

        Returns
        -------
        LboResultPlots
            Chart helper bound to this result.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def entry_date(self) -> datetime.date:
        """Get the acquisition date.

        Returns
        -------
        date
            Actual acquisition date used for the funding bridge.

        Raises
        ------
        OverflowError
            If the calendar year is outside the Python date domain.
        """
        ...

    @property
    def exit_valuation_date(self) -> datetime.date:
        """Get the projected exit date.

        Returns
        -------
        date
            Projected exit observation date.

        Raises
        ------
        OverflowError
            If the calendar year is outside the Python date domain.
        """
        ...

    @property
    def run(self) -> dict[str, object]:
        """Get the identity of the input statement run.

        Returns
        -------
        dict[str, object]
            Model, publication and valuation identities of the admitted statement run.

        Raises
        ------
        ValueError
            If the stored run identity cannot be serialized.
        """
        ...

    @property
    def checks(self) -> CheckReport | None:
        """Get the elected statement checks and their verdict.

        This property does not raise.

        Returns
        -------
        CheckReport | None
            Check outcomes and evidence, or None if no check suite was requested.
        """
        ...

    @property
    def entry_earnings(self) -> Money:
        """Get the reported entry earnings.

        This property does not raise.

        Returns
        -------
        Money
            Matched entry earnings in transaction currency.
        """
        ...

    @property
    def entry_enterprise_value(self) -> Money:
        """Get the reported entry enterprise value.

        This property does not raise.

        Returns
        -------
        Money
            Entry enterprise value at the chosen purchase multiple.
        """
        ...

    @property
    def funding(self) -> LboFundingResult:
        """Get the reported funding.

        This property does not raise.

        Returns
        -------
        LboFundingResult
            Reconciled entry cash flows and signed funding gap.
        """
        ...

    @property
    def exit_earnings(self) -> Money:
        """Get the reported exit earnings.

        This property does not raise.

        Returns
        -------
        Money
            Projected earnings at the exit date.
        """
        ...

    @property
    def exit(self) -> LboExitBridge:
        """Get the reported exit.

        This property does not raise.

        Returns
        -------
        LboExitBridge
            Projected signed residual and qualified sponsor returns.
        """
        ...

    def to_json(self) -> str:
        """Encode this result using the canonical wire format.

        Returns
        -------
        str
            JSON holding the run's provenance, both dates, the entry and exit
            earnings and values, the funding reconciliation, the exit bridge
            and the check report. It is the object WASM ``evaluateLbo``
            returns.

        Raises
        ------
        ValueError
            If the result cannot be encoded.
        """
        ...

    @staticmethod
    def from_json(json: str) -> LboResult:
        """Rebuild a dated LBO result from its JSON record.

        Parameters
        ----------
        json : str
            JSON written by :meth:`to_json`. Unknown fields are rejected.

        Returns
        -------
        LboResult
            Decoded result. Nothing is recomputed.

        Raises
        ------
        ValueError
            If the JSON syntax or field values are invalid.

        Examples
        --------
        >>> from finstack_quant.statements_analytics import LboResult
        >>> try:
        ...     LboResult.from_json("null")
        ... except ValueError:
        ...     print("A record is required")
        A record is required
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and native JSON arguments for pickle."""
        ...

    def to_arrow(self) -> ArrowTable:
        """Export the dated entry and exit measures with exact decimal amounts and currencies.

        Returns
        -------
        ArrowTable
            Arrow table in native row order.

        Raises
        ------
        ValueError
            If the export cannot be represented with the declared columns.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """Export the dated entry and exit measures with exact decimal amounts and currencies.

        Returns
        -------
        pd.DataFrame
            Pandas data frame in native row order.

        Raises
        ------
        ValueError
            If the export cannot be represented with the declared columns.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export the dated entry and exit measures with exact decimal amounts and currencies.

        Returns
        -------
        pl.DataFrame
            Polars data frame in native row order.

        Raises
        ------
        ValueError
            If the export cannot be represented with the declared columns.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export the dated entry and exit measures with exact decimal amounts and currencies.

        Returns
        -------
        Any
            Pyarrow table in native row order.

        Raises
        ------
        ValueError
            If the export cannot be represented with the declared columns.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

def evaluate_lbo(
    model: FinancialModelSpec,
    request: LboRequest,
    market: MarketContext | None = None,
) -> LboResult:
    """Reconcile dated acquisition funding and calculate projected sponsor returns.

    Parameters
    ----------
    model : FinancialModelSpec
        Identified statement model containing approved actual and projected periods.
    request : LboRequest
        Closing terms and exit assumptions in one transaction currency. The
        entry date is ``cut.as_of``; the entry earnings come from the latest
        accounts published by ``cut.observed_through``, which may have closed
        before the entry date.
    market : MarketContext or None
        Market data required by linked capital observations. None uses no market data.

    Returns
    -------
    LboResult
        Reconciled funding and only the sponsor multiples supported by the transaction.

    Raises
    ------
    ValueError
        If admitted periods, dates, currencies, source evidence or required checks are invalid:
        among them an entry period that is not an actual period closed on or
        before the entry date, entry figures published after
        ``cut.observed_through``, and an exit period that is not the projected
        period closing on the exit date; a model with no ``total_debt`` or
        ``cash`` at the exit period; waterfall distributions with an entry
        date that is not a period's last day; and an LBO check suite whose
        two policies state different ``config`` values.

    Examples
    --------
    >>> from finstack_quant.statements_analytics import evaluate_lbo
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.statements_analytics import LboRequest, LboDebtFunding, LboEarnings
    >>> from finstack_quant.statements_analytics import LboFunding, StatementValuationCut
    >>> close, exit_valuation_date = "2025-12-31", "2026-12-31"
    >>> def usd(n):
    ...     return Money(n, "USD")
    >>> funding = LboFunding(
    ...     date=close,
    ...     acquisition={"kind": "cash_free_debt_free"},
    ...     transaction_fees=usd(20),
    ...     closing_credits=usd(0),
    ...     debt=[LboDebtFunding(name="term", cash_proceeds=usd(500), opening_face=usd(520))],
    ...     sponsor_commitment=usd(320),
    ... )
    >>> request = LboRequest(
    ...     cut=StatementValuationCut(close, close, "USD"),
    ...     exit_valuation_date=exit_valuation_date,
    ...     entry=LboEarnings(node="ebitda", period="2025", multiple="8", basis="as_observed"),
    ...     funding=funding,
    ...     exit=LboEarnings(node="ebitda", period="2026", multiple="9", basis="as_observed"),
    ... )
    >>> from finstack_quant.statements import ModelBuilder
    >>> builder = ModelBuilder("buyout").periods("2025..2026", "2025").currency("USD")
    >>> _ = builder.source_snapshot("2025-close")
    >>> _ = builder.value_money("ebitda", [("2025", usd(100)), ("2026", usd(120))])
    >>> _ = builder.availability_dates("ebitda", [("2025", close)])
    >>> _ = builder.value_money("total_debt", [("2026", usd(440))])
    >>> _ = builder.value_money("cash", [("2026", usd(40))])
    >>> evaluate_lbo(builder.build(), request).exit.funded_moic
    2.125
    """
    ...
