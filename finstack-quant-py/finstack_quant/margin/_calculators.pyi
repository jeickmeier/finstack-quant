"""Stub declarations mirroring ``finstack-quant-py/src/bindings/margin/calculators.rs``."""

from __future__ import annotations

from collections.abc import Sequence
import datetime
from typing import Any
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.currency import Currency
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable
from finstack_quant.margin._types.csa import CsaSpec
from finstack_quant.margin._types.enums import CollateralAssetClass, ImMethodology, MarginCallType
from finstack_quant.reporting.accessors import ImResultPlots, MarginCallSchedulePlots

class VmResult(_FactoryOnly):
    """
    Variation margin calculation result.

    Sign convention: ``gross_exposure`` is the signed mark-to-market from our
    side (positive = the counterparty owes us). ``post_amount`` is what we
    post and ``collect_amount`` what we receive back; at most one is non-zero.
    Monetary fields are exact :class:`~finstack_quant.core.money.Money` values
    in the CSA base currency.

    Parameters
    ----------
    (Returned by ``VmCalculator.calculate``; also loadable via ``from_json``.)

    Returns
    -------
    VmResult
        VM amounts and call flag.

    Examples
    --------
    >>> from finstack_quant.core.money import Money
    >>> r = VmCalculator(CsaSpec.usd_regulatory("USD-OIS")).calculate(1e6, 0.0, "USD", "2024-06-15")
    >>> isinstance(r.net_margin, Money)
    True
    """

    @staticmethod
    def from_json(json: str) -> VmResult:
        """
        Deserialize from the JSON produced by ``to_json``.

        Parameters
        ----------
        json : str
            Canonical JSON for a ``VmResult``.

        Returns
        -------
        VmResult
            Parsed value.

        Raises
        ------
        ValueError
            If the payload is malformed.

        Examples
        --------
        >>> original = VmCalculator(CsaSpec.usd_regulatory("USD-OIS")).calculate(1e6, 0.0, "USD", "2024-06-15")
        >>> VmResult.from_json(original.to_json()).to_json() == original.to_json()
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the canonical JSON accepted by ``from_json``.

        Returns
        -------
        str
            JSON string.

        Raises
        ------
        ValueError
            If serialization fails.

        Examples
        --------
        >>> isinstance(
        ...     VmCalculator(CsaSpec.usd_regulatory("USD-OIS")).calculate(1e6, 0.0, "USD", "2024-06-15").to_json(), str
        ... )
        True
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` via the ``to_json`` / ``from_json`` round-trip."""
        ...

    @property
    def date(self) -> datetime.date:
        """
        Business day on which the margin call is made.

        Returns
        -------
        datetime.date
            The ``as_of`` passed to ``VmCalculator.calculate``, rolled to the
            next business day of the CSA calendar when it is not one.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> r = VmCalculator(CsaSpec.usd_regulatory("USD-OIS")).calculate(1e6, 0.0, "USD", "2024-06-17")
        >>> r.date
        datetime.date(2024, 6, 17)
        """
        ...

    @property
    def settlement_date(self) -> datetime.date:
        """
        Settlement date of the margin transfer: the calculation date plus the
        CSA settlement lag, adjusted on the CSA calendar.

        Returns
        -------
        datetime.date
            Settlement date, strictly after ``date`` for a T+1 CSA.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> r = VmCalculator(CsaSpec.usd_regulatory("USD-OIS")).calculate(1e6, 0.0, "USD", "2024-06-17")
        >>> r.settlement_date
        datetime.date(2024, 6, 18)
        """
        ...

    @property
    def gross_exposure(self) -> Money:
        """
        Gross mark-to-market exposure (positive = counterparty owes us).

        Returns
        -------
        Money
            Exact gross exposure in the CSA base currency.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> r = VmCalculator(CsaSpec.usd_regulatory("USD-OIS")).calculate(1e6, 0.0, "USD", "2024-06-15")
        >>> r.gross_exposure.amount == 1e6
        True
        """
        ...

    @property
    def net_exposure(self) -> Money:
        """
        Net exposure after threshold and independent amount.

        Returns
        -------
        Money
            Exact net exposure in the CSA base currency.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> from finstack_quant.core.money import Money
        >>> r = VmCalculator(CsaSpec.usd_regulatory("USD-OIS")).calculate(1e6, 0.0, "USD", "2024-06-15")
        >>> isinstance(r.net_exposure, Money)
        True
        """
        ...

    @property
    def post_amount(self) -> Money:
        """
        Amount paid by the desk, including new postings and collateral returns.

        Returns
        -------
        Money
            Exact delivery amount in the CSA base currency.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> r = VmCalculator(CsaSpec.usd_regulatory("USD-OIS")).calculate(1e6, 0.0, "USD", "2024-06-15")
        >>> r.post_amount.amount == 0.0
        True
        """
        ...

    @property
    def collect_amount(self) -> Money:
        """
        Amount received by the desk, including new collections and collateral returns.

        Returns
        -------
        Money
            Exact return amount in the CSA base currency.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> r = VmCalculator(CsaSpec.usd_regulatory("USD-OIS")).calculate(1e6, 0.0, "USD", "2024-06-15")
        >>> r.collect_amount.amount == 1e6
        True
        """
        ...

    @property
    def net_margin(self) -> Money:
        """
        Net desk cash outflow (post minus collect).

        Returns
        -------
        Money
            Exact net margin in the CSA base currency.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> from finstack_quant.core.money import Money
        >>> r = VmCalculator(CsaSpec.usd_regulatory("USD-OIS")).calculate(1e6, 0.0, "USD", "2024-06-15")
        >>> isinstance(r.net_margin, Money)
        True
        """
        ...

    @property
    def requires_call(self) -> bool:
        """
        Whether a margin call is required.

        Returns
        -------
        bool
            Call required flag.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> r = VmCalculator(CsaSpec.usd_regulatory("USD-OIS")).calculate(1e6, 0.0, "USD", "2024-06-15")
        >>> isinstance(r.requires_call, bool)
        True
        """
        ...

    @property
    def threshold(self) -> Money:
        """
        CSA threshold applied symmetrically to ``abs(gross_exposure)``.

        Returns
        -------
        Money
            Non-negative threshold in the CSA base currency. Exposure inside
            the threshold needs no collateral.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> r = VmCalculator(CsaSpec.usd_regulatory("USD-OIS")).calculate(1e6, 0.0, "USD", "2024-06-15")
        >>> r.threshold.amount == 0.0
        True
        """
        ...

    @property
    def independent_amount(self) -> Money:
        """
        CSA independent amount added to the threshold-adjusted exposure.

        Returns
        -------
        Money
            Independent amount in the CSA base currency;
            ``net_exposure`` is the threshold-adjusted exposure plus this.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> r = VmCalculator(CsaSpec.usd_regulatory("USD-OIS")).calculate(1e6, 0.0, "USD", "2024-06-15")
        >>> r.independent_amount.amount == 0.0
        True
        """
        ...

    @property
    def collateral_balance(self) -> Money:
        """
        Signed collateral balance netted against ``net_exposure``.

        Returns
        -------
        Money
            The balance passed to the calculator, in the CSA base currency:
            positive when we hold collateral, negative when we have posted it.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> r = VmCalculator(CsaSpec.usd_regulatory("USD-OIS")).calculate(1e6, 0.0, "USD", "2024-06-15")
        >>> r.collateral_balance.amount
        0.0
        """
        ...

    @property
    def unrounded_call(self) -> Money:
        """
        Signed call before the minimum-transfer test and rounding.

        Returns
        -------
        Money
            ``net_exposure - collateral_balance`` in the CSA base currency;
            positive means collect, negative means we pay (post or return).

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> r = VmCalculator(CsaSpec.usd_regulatory("USD-OIS")).calculate(1e6, 0.0, "USD", "2024-06-15")
        >>> import numpy as np
        >>> np.testing.assert_allclose(
        ...     [r.net_exposure.amount, r.collateral_balance.amount, r.unrounded_call.amount],
        ...     [1e6, 0.0, 1e6],
        ...     atol=1e-10,
        ...     rtol=0,
        ... )
        """
        ...

    @property
    def mta(self) -> Money:
        """
        CSA minimum transfer amount.

        Returns
        -------
        Money
            Minimum transfer amount in the CSA base currency. When
            ``abs(unrounded_call) < mta`` no transfer is made.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> r = VmCalculator(CsaSpec.usd_regulatory("USD-OIS")).calculate(1e6, 0.0, "USD", "2024-06-15")
        >>> r.mta.amount == 500_000.0
        True
        """
        ...

    @property
    def rounding_increment(self) -> Money:
        """
        CSA rounding increment applied to the transfer.

        Returns
        -------
        Money
            Increment in the CSA base currency. A transfer that passes the MTA
            test is rounded to a multiple of it: up for a delivery, down for
            a return. Zero disables rounding.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> r = VmCalculator(CsaSpec.usd_regulatory("USD-OIS")).calculate(1e6, 0.0, "USD", "2024-06-15")
        >>> r.rounding_increment.amount == 10_000.0
        True
        """
        ...

    def __repr__(self) -> str: ...
    def to_arrow(self) -> ArrowTable:
        """
        Export the result as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``date``, ``settlement_date`` (civil dates, Arrow ``date32`` /
        ``datetime.date``), ``gross_exposure``, ``threshold``, ``independent_amount``,
        ``net_exposure``, ``collateral_balance``, ``unrounded_call``, ``mta``,
        ``rounding_increment``, ``post_amount``, ``collect_amount``,
        ``net_margin``, ``requires_call``, ``currency``.

        All amount columns are floats in the single CSA currency reported by
        ``currency``; positive ``post_amount`` means we post margin and
        positive ``collect_amount`` means cash received by the desk. The
        columns from ``gross_exposure`` to ``rounding_increment`` are in
        calculation order: threshold and independent amount turn the gross
        exposure into ``net_exposure``, subtracting ``collateral_balance``
        gives ``unrounded_call``, and the MTA test and rounding give the
        transfer.

        Returns
        -------
        ArrowTable
            One row describing the variation-margin result.

        Raises
        ------
        ValueError
            If the result cannot be serialized into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the result as a single-row pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            One row describing the variation-margin result.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the result as a single-row Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            One row describing the variation-margin result.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the result as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row describing the variation-margin result.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class MarginCall(_FactoryOnly):
    """One variation margin transfer in the CSA currency.

    Examples
    --------
    >>> vm = VmCalculator(CsaSpec.usd_regulatory("USD-OIS"))
    >>> call = vm.generate_margin_calls([("2024-06-17", 1e6)], 0.0).calls[0]
    >>> call.call_type
    MarginCallType.VARIATION_MARGIN_COLLECT
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this MarginCall to its native JSON representation.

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
    def from_json(json: str) -> MarginCall:
        """Read a MarginCall from its native JSON representation.

        Parameters
        ----------
        json : str
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        MarginCall
            The restored typed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or does not meet the MarginCall contract.

        Examples
        --------
        >>> from finstack_quant.margin import MarginCall
        >>> try:
        ...     MarginCall.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def call_date(self) -> datetime.date:
        """Read the issue date for this call.

        Returns
        -------
        datetime.date
            CSA business date on which the transfer was requested.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def settlement_date(self) -> datetime.date:
        """Read the payment date for the agreed transfer.

        Returns
        -------
        datetime.date
            Settlement date after applying the CSA business-day lag.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def call_type(self) -> MarginCallType:
        """Identify who pays the margin.

        Returns
        -------
        MarginCallType
            Transfer direction from the desk perspective, either post or collect.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def amount(self) -> Money:
        """Read the transfer size before assigning a direction.

        Returns
        -------
        Money
            Nonnegative transfer magnitude in the CSA base currency.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def collateral_type(self) -> CollateralAssetClass | None:
        """Identify any restriction on eligible collateral.

        Returns
        -------
        CollateralAssetClass | None
            Requested collateral class, or None for an unrestricted transfer.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def mtm_trigger(self) -> Money:
        """Read the exposure that prompted the call.

        Returns
        -------
        Money
            Signed mark-to-market exposure in the CSA currency, positive when owed to the desk.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def threshold(self) -> Money:
        """Read the applicable collateral threshold.

        Returns
        -------
        Money
            CSA threshold in force on the call date in the base currency.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def mta_applied(self) -> Money:
        """Read the CSA minimum transfer amount.

        Returns
        -------
        Money
            Minimum transfer amount applied to this call in the base currency.

        Notes
        -----
        This accessor does not raise.
        """
        ...

class MarginCallSchedule(_FactoryOnly):
    """Variation margin transfers generated from a dated exposure path.

    Examples
    --------
    >>> vm = VmCalculator(CsaSpec.usd_regulatory("USD-OIS"))
    >>> schedule = vm.generate_margin_calls([("2024-06-17", 1e6)], 0.0)
    >>> schedule.calls[0].call_date.isoformat()
    '2024-06-17'
    """

    def __repr__(self) -> str: ...
    def to_json(self) -> str:
        """Serialize this MarginCallSchedule to its native JSON representation.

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
    def from_json(json: str) -> MarginCallSchedule:
        """Read a MarginCallSchedule from its native JSON representation.

        Parameters
        ----------
        json : str
            Canonical JSON with field names and types from ``to_json``.

        Returns
        -------
        MarginCallSchedule
            The restored typed value.

        Raises
        ------
        ValueError
            If the JSON is malformed or does not meet the MarginCallSchedule contract.

        Examples
        --------
        >>> from finstack_quant.margin import MarginCallSchedule
        >>> try:
        ...     MarginCallSchedule.from_json("!")
        ... except ValueError:
        ...     print("Invalid JSON")
        Invalid JSON
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the restoration callable and JSON arguments used by pickle."""
        ...

    @property
    def calls(self) -> list[MarginCall]:
        """Read the individual transfers in call order.

        Returns
        -------
        list[MarginCall]
            A fresh list, empty when no transfer was required.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def plot(self) -> MarginCallSchedulePlots:
        """Show margin postings and collections by settlement date.

        Returns
        -------
        MarginCallSchedulePlots
            Call ``schedule.plot()`` for outflows from the desk's perspective.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the calls with civil call and settlement dates (Arrow date32).

        Returns
        -------
        ArrowTable
            One row per call: ``call_date``, ``settlement_date`` (civil dates,
        Arrow ``date32`` / ``datetime.date``), ``call_type``
        (``"variation_margin_post"`` or ``"variation_margin_collect"``),
        ``amount``, ``mtm_trigger``, ``threshold``, ``mta_applied`` (floats
        in ``currency``) and ``currency``. Dates without a call produce no
        row.

        Raises
        ------
        ValueError
            If the result cannot be serialized into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the transfers as a pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            One row per transfer in call order.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the transfers as a Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            One row per transfer in call order.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the transfers as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row per transfer in call order.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class VmCalculator:
    """
    Variation margin calculator following ISDA CSA rules.

    Parameters
    ----------
    csa : CsaSpec
        Credit Support Annex specification.

    Returns
    -------
    VmCalculator
        Calculator bound to ``csa``.

    Examples
    --------
    >>> calc = VmCalculator(CsaSpec.usd_regulatory("USD-OIS"))
    >>> out = calc.calculate(1e6, 0.0, "USD", "2024-06-15")
    >>> isinstance(out, VmResult)
    True
    """

    def __init__(self, csa: CsaSpec) -> None:
        """
        Bind a variation-margin calculator to one CSA specification.

        Parameters
        ----------
        csa : CsaSpec
            Thresholds, transfer minimums, rounding rules, eligible
            currencies, and calendar terms applied to each margin call.

        Notes
        -----
        Construction does not raise; arguments are stored as supplied.
        """
        ...

    @property
    def csa(self) -> CsaSpec:
        """
        CSA specification this calculator applies.

        Returns
        -------
        CsaSpec
            The spec passed to the constructor.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> VmCalculator(CsaSpec.usd_regulatory("USD-OIS")).csa.base_currency
        'USD'
        """
        ...

    def calculate(
        self,
        exposure: float,
        posted_collateral: float,
        currency: Currency | str,
        as_of: datetime.date | str,
    ) -> VmResult:
        """
        Calculate variation margin.

        Parameters
        ----------
        exposure : float
            Signed mark-to-market in ``currency``: positive means the
            counterparty owes us, negative means we owe them.
        posted_collateral : float
            Signed collateral balance in ``currency``: positive held, negative
            posted, including pending agreed calls.
        currency : Currency | str
            Currency instance or ISO currency code; must equal the CSA base currency.
        as_of : datetime.date | str
            Valuation date as ``datetime.date``, ``datetime.datetime``,
            ``pandas.Timestamp`` or ISO ``YYYY-MM-DD`` string. A date that is
            not a business day of the CSA calendar is rolled to the next one
            (Following); the settlement date is derived from that call date.

        Returns
        -------
        VmResult
            VM breakdown with delivery/return amounts, the call date (a CSA
            business day) and the settlement date.

        Raises
        ------
        ValueError
            If the currency is unknown or differs from the CSA base
            currency, an amount is non-finite, or a date string is not ISO
            8601.
        TypeError
            If ``as_of`` is neither a string nor date-like.

        Examples
        --------
        >>> vm = VmCalculator(CsaSpec.usd_regulatory("USD-OIS")).calculate(1e6, 0.0, "USD", "2024-06-17")
        >>> (
        ...     vm.date.isoformat(),
        ...     vm.post_amount.amount,
        ...     vm.collect_amount.amount,
        ...     vm.requires_call,
        ...     vm.settlement_date.isoformat(),
        ... )
        ('2024-06-17', 0.0, 1000000.0, True, '2024-06-18')
        """
        ...

    def generate_margin_calls(
        self,
        exposures: Sequence[tuple[datetime.date | str, float]] | pd.Series | pd.DataFrame | pl.DataFrame | Any,
        initial_collateral: float,
    ) -> MarginCallSchedule:
        """
        Run an exposure time series into a margin-call schedule.

        Enforces the CSA's ``vm_frequency`` call cadence and tracks settled
        collateral separately from in-flight agreed transfers settling after
        ``vm_settlement_lag`` business days. Pending agreed calls are credited
        in the effective collateral balance per ISDA 2016 VM CSA rules so
        multi-day settlement lags do not double-call or oscillate.

        Parameters
        ----------
        exposures : Sequence[tuple[datetime.date | str, float]] | pd.Series | pd.DataFrame | pl.DataFrame | Any
            Dated signed exposures in the CSA base currency (positive = the
            counterparty owes us) with strictly increasing valuation dates. A
            ``pandas.Series`` contributes its index as the dates; a two-column
            DataFrame or Arrow table reads dates from the first column and
            exposures from the second. Each valuation date is rolled Following
            on the CSA calendar, and periodic tenors (``daily``, ``weekly``,
            ``monthly``) evaluate only scheduled call dates from
            :meth:`margin_call_dates` (at most once per scheduled call date).
        initial_collateral : float
            Initial settled collateral balance before the first date, in the
            CSA base currency.

        Returns
        -------
        MarginCallSchedule
            Ordered calls with amounts in the CSA base currency. Dates without
            a transfer are omitted. Use ``to_arrow()`` for the flat table.

        Raises
        ------
        ValueError
            If dates are not strictly increasing, an amount is non-finite, a
            date string is not ISO 8601, or the CSA or its calendar is invalid.
        TypeError
            If a date entry is neither a string nor date-like.

        Examples
        --------
        >>> calc = VmCalculator(CsaSpec.usd_regulatory("USD-OIS"))
        >>> calls = calc.generate_margin_calls([("2024-06-17", 1e6), ("2024-06-18", 4e5)], 0.0)
        >>> calls.to_arrow().to_dict()["call_type"]
        ['variation_margin_collect', 'variation_margin_post']
        """
        ...

    def margin_call_dates(self, start: datetime.date | str, end: datetime.date | str) -> list[datetime.date]:
        """
        Contractual margin-call dates within the inclusive window ``[start, end]``.

        Follows the CSA VM frequency on the CSA calendar: every returned date
        is a CSA business day satisfying ``start <= d <= end``. Daily lists
        every business day, weekly/monthly roll from ``start`` with each date
        adjusted Following (omitting any adjusted date past ``end``), and
        on-demand returns the first (Following) and last (Preceding) business
        days inside ``[start, end]`` (empty for weekend-only or holiday-only
        windows).

        Parameters
        ----------
        start : datetime.date | str
            First date of the window (inclusive).
        end : datetime.date | str
            Last date of the window (inclusive); must satisfy ``start <= end``.

        Returns
        -------
        list[datetime.date]
            Call dates in ascending order within ``[start, end]``.

        Raises
        ------
        ValueError
            If ``start > end``, a date string is not ISO 8601, or the CSA
            calendar is not registered.

        Examples
        --------
        >>> calc = VmCalculator(CsaSpec.usd_regulatory("USD-OIS"))
        >>> calc.margin_call_dates("2024-06-14", "2024-06-17")
        [datetime.date(2024, 6, 14), datetime.date(2024, 6, 17)]
        """
        ...

    def __repr__(self) -> str: ...

class ImResult(_FactoryOnly):
    """
    Initial margin calculation result.

    ``amount`` is an exact :class:`~finstack_quant.core.money.Money` value.
    ``breakdown_keys`` are methodology-specific component labels: SIMM
    publishes ``IR_Delta``, ``IR_Vega``, ``IR_Curvature``,
    ``Credit_Qualifying_Delta``, ``Credit_Qualifying_Vega``,
    ``Credit_Qualifying_Curvature``, ``Credit_NonQualifying_Delta``,
    ``Credit_NonQualifying_Vega``, ``Credit_NonQualifying_Curvature``,
    ``Equity_Delta``, ``Equity_Vega``, ``Equity_Curvature``, ``FX_Delta``,
    ``FX_Vega``, ``FX_Curvature``, ``Commodity_Delta``, ``Commodity_Vega``,
    and ``Commodity_Curvature``; the schedule calculator publishes the
    normalised asset class (e.g. ``interest_rate``, or ``interest_rate_ngr``
    for the NGR path); the haircut calculator the collateral asset class.

    Parameters
    ----------
    (Produced by the IM calculators; also loadable via ``from_json``.)

    Returns
    -------
    ImResult
        IM amount and metadata.

    Examples
    --------
    >>> calc = ScheduleImCalculator.from_registry_id("bcbs_iosco")
    >>> result = calc.calculate_for_notional(1_000_000, "USD", "interest_rate", 5.0, "2025-01-15")
    >>> (result.amount.amount, result.breakdown_keys())
    (40000.0, ['interest_rate'])
    """

    @staticmethod
    def from_json(json: str) -> ImResult:
        """
        Deserialize from the JSON produced by ``to_json``.

        Parameters
        ----------
        json : str
            Canonical JSON for a ``ImResult``.

        Returns
        -------
        ImResult
            Parsed value.

        Raises
        ------
        ValueError
            If the payload is malformed.

        Examples
        --------
        >>> original = ScheduleImCalculator.from_registry_id("bcbs_iosco").calculate_for_notional(
        ...     1_000_000, "USD", "interest_rate", 5.0, "2025-01-15"
        ... )
        >>> ImResult.from_json(original.to_json()).to_json() == original.to_json()
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the canonical JSON accepted by ``from_json``.

        Returns
        -------
        str
            JSON string.

        Raises
        ------
        ValueError
            If serialization fails.

        Examples
        --------
        >>> isinstance(
        ...     ScheduleImCalculator
        ...     .from_registry_id("bcbs_iosco")
        ...     .calculate_for_notional(1_000_000, "USD", "interest_rate", 5.0, "2025-01-15")
        ...     .to_json(),
        ...     str,
        ... )
        True
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` via the ``to_json`` / ``from_json`` round-trip."""
        ...

    @property
    def plot(self) -> ImResultPlots:
        """
        Charts of this result.

        ``result.plot()`` ranks the initial margin components.
        See :class:`~finstack_quant.reporting.accessors.ImResultPlots`.

        Returns
        -------
        ImResultPlots
            Chart helper bound to this result.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def amount(self) -> Money:
        """
        Calculated initial margin amount.

        Returns
        -------
        Money
            Exact IM amount with its currency.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def methodology(self) -> ImMethodology:
        """
        Methodology used for calculation.

        Returns
        -------
        ImMethodology
            IM methodology.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def mpor_days(self) -> int:
        """
        Margin period of risk in business days.

        Returns
        -------
        int
            MPOR in business days (10 for SIMM/schedule, 2 for haircut IM).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def approximation(self) -> bool:
        """
        True when the amount is an approximation rather than an exact methodology result.

        Returns
        -------
        bool
            Whether the amount is an approximation (which need not be conservative) rather
            than an exact computation under the named methodology.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def as_of(self) -> datetime.date:
        """
        Calculation date.

        Returns
        -------
        datetime.date
            The ``as_of`` passed to the calculator.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> calc = ScheduleImCalculator.from_registry_id("bcbs_iosco")
        >>> calc.calculate_for_notional(1_000_000, "USD", "interest_rate", 5.0, "2025-01-15").as_of
        datetime.date(2025, 1, 15)
        """
        ...

    @property
    def simm_detail(self) -> dict[str, Any] | None:
        """
        SIMM aggregation detail behind ``breakdown_amount`` and ``amount``.

        Returns
        -------
        dict[str, Any] | None
            ``None`` unless the result came from the SIMM calculator. Otherwise
            ``components`` (one per breakdown key, each with ``component``,
            ``risk_class``, ``historical_volatility_ratio``, ``margin`` and
            ``buckets``), ``risk_class_margins`` and ``mpor_scale``. A bucket
            has ``bucket``, ``k``, ``signed_sum`` and
            ``weighted_sensitivities`` rows with ``risk_factor``, ``tenor``,
            ``sensitivity``, ``risk_weight``, ``concentration_factor`` and
            ``weighted_sensitivity``. Margins are in the result currency
            before the MPOR scale: ``margin * mpor_scale`` is the breakdown
            amount.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> calc = ScheduleImCalculator.from_registry_id("bcbs_iosco")
        >>> im = calc.calculate_for_notional(1_000_000, "USD", "interest_rate", 5.0, "2025-01-15")
        >>> im.simm_detail is None
        True
        """
        ...

    def breakdown_keys(self) -> list[str]:
        """
        Breakdown component labels present, in canonical sorted order (see
        the class docstring for the SIMM and schedule label sets).

        Returns
        -------
        list[str]
            Keys present in the breakdown map.

        Notes
        -----
        This method does not raise; it returns the stored or derived value.
        """
        ...

    def breakdown_amount(self, key: str) -> Money | None:
        """
        Get breakdown amount for a risk class.

        Parameters
        ----------
        key : str
            Component label such as ``"IR_Delta"`` (SIMM) or
            ``"interest_rate"`` (schedule).

        Returns
        -------
        Money or None
            Exact component amount if present.

        Notes
        -----
        This method does not raise; a missing result is ``None`` rather than an exception.
        """
        ...

    def __repr__(self) -> str: ...
    def to_arrow(self) -> ArrowTable:
        """
        Export the headline result as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``amount``, ``currency``, ``methodology``, ``mpor_days``,
        ``as_of``, ``approximation``.

        ``amount`` is a float in ``currency``; ``mpor_days`` is the margin
        period of risk in business days; ``as_of`` is a civil date (Arrow
        ``date32`` / ``datetime.date``).
        ``approximation`` is ``True`` when the amount uses a proxy methodology
        rather than an exact computation under the named methodology - do not
        reconcile an approximated figure against an actual margin call.
        Per-risk-class detail lives in ``to_breakdown_table``.

        Returns
        -------
        ArrowTable
            One row describing the initial-margin result.

        Raises
        ------
        ValueError
            If the result cannot be serialized into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the headline result as a single-row pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            One row describing the initial-margin result.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the headline result as a single-row Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            One row describing the initial-margin result.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the headline result as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row describing the initial-margin result.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def to_breakdown_table(self) -> ArrowTable:
        """
        Export the per-component breakdown as an :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``risk_class``, ``amount``, ``currency``. One row per
        component label (SIMM: ``IR_Delta``, ``IR_Vega``, ``IR_Curvature``,
        ``Equity_Curvature``, ``FX_Delta``, ``FX_Curvature``, ...; schedule:
        the asset class such as ``interest_rate``), sorted by ``risk_class`` so
        repeated runs are byte-identical. Methodologies that publish no
        breakdown yield a zero-row table that still carries all three columns.

        Breakdown components do not generally sum to ``amount``: SIMM and
        other methodologies aggregate risk classes with correlations.

        Returns
        -------
        ArrowTable
            One row per risk class, sorted by ``risk_class``.

        Notes
        -----
        This accessor does not raise; it returns the stored or derived value.
        """
        ...
