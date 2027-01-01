"""SIMM for one selected set of instruments."""

from collections.abc import Sequence
from datetime import date

from finstack_quant.core.currency import Currency
from finstack_quant.core.market_data import MarketContext
from finstack_quant.margin import ImResult
from finstack_quant.valuations.instruments._instrument_input import _InstrumentInput

def calculate_simm(
    instruments: Sequence[_InstrumentInput],
    market: MarketContext,
    as_of: date | str,
    *,
    version: str | None = None,
    mpor_days: int | None = None,
    currency: Currency | str | None = None,
) -> ImResult:
    """Compute model SIMM for a set of trades already selected for netting.

    Each trade must price successfully at the valuation date. The result
    carries the approximation classification of the product estimators.

    Parameters
    ----------
    instruments : Sequence[_InstrumentInput]
        Typed instruments or canonical instrument envelopes from the same
        netting set. Each trade contributes at its own notional and direction.
    market : MarketContext
        Market snapshot containing each trade's risk
        factors, including any referenced curves and fixings.
    as_of : date | str
        Valuation date supplied as a Python date or ISO-8601 date text.
    version : str | None
        Registered SIMM version label such as ``"v2_6"``; None uses the
        registered default.
    mpor_days : int | None
        Positive margin period of risk in business days; None uses the rule
        set's default.
    currency : Currency | str | None
        USD calculation currency as a Currency or ISO code; None uses USD.
        Trade sensitivities must already be expressed in this currency.

    Returns
    -------
    ImResult
        Initial margin in USD with its risk breakdown, date, methodology and
        approximation flag. Thresholds and posted collateral are handled by the CSA.

    Raises
    ------
    TypeError
        If an input has the wrong Python type.
    ValueError
        If the netting set is empty, a contract does not support SIMM, or a
        date, contract, version, currency or margin period is invalid.
    KeyError
        If a required market factor is missing.
    RuntimeError
        If trade sensitivities or margin cannot be computed.
    OverflowError
        If mpor_days cannot be represented as an unsigned 32-bit integer.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.valuations import calculate_simm
    >>> try:
    ...     calculate_simm([], MarketContext(), "2025-01-15")
    ... except ValueError as error:
    ...     print("empty" in str(error))
    True
    """
    ...

def calculate_simm_with_model(
    instruments: Sequence[_InstrumentInput],
    market: MarketContext,
    as_of: date | str,
    *,
    version: str | None = None,
    mpor_days: int | None = None,
    currency: Currency | str | None = None,
    model: str | None = None,
) -> ImResult:
    """Compute model SIMM for a netting set using an explicit prepared valuation model basis.

    Each trade is validated and priced under ``model`` (or its registered default
    when ``model`` is ``None``) before SIMM sensitivities are merged. Selecting a
    non-default model that disagrees with the product sensitivity basis raises
    ``ValueError``.

    Parameters
    ----------
    instruments : Sequence[_InstrumentInput]
        Typed instruments or canonical instrument envelopes from the same
        netting set. Each trade contributes at its own notional and direction.
    market : MarketContext
        Market snapshot containing each trade's risk factors, curves, and fixings.
    as_of : date | str
        Valuation date supplied as a Python date or ISO-8601 date text.
    version : str | None, optional
        Registered SIMM version label such as ``"v2_6"``; ``None`` uses the
        registered default.
    mpor_days : int | None, optional
        Positive margin period of risk in business days; ``None`` uses the rule
        set's default.
    currency : Currency | str | None, optional
        USD calculation currency as a Currency or ISO code; ``None`` uses USD.
    model : str | None, optional
        Optional explicit ``ModelKey`` label (for example ``"discounting"``)
        selecting the prepared valuation basis; ``None`` uses each instrument's
        default model.

    Returns
    -------
    ImResult
        Initial margin in USD with its risk breakdown, date, methodology and
        approximation flag.

    Raises
    ------
    TypeError
        If an input has the wrong Python type.
    ValueError
        If the netting set is empty, a contract does not support SIMM, ``model``
        is unknown or disagrees with a trade's sensitivity model, or a date,
        contract, version, currency or margin period is invalid.
    KeyError
        If a required market factor is missing.
    RuntimeError
        If trade sensitivities or margin cannot be computed.
    OverflowError
        If ``mpor_days`` cannot be represented as an unsigned 32-bit integer.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.valuations import calculate_simm_with_model
    >>> try:
    ...     calculate_simm_with_model([], MarketContext(), "2025-01-15", model="discounting")
    ... except ValueError as error:
    ...     print("empty" in str(error))
    True
    """
    ...

def calculate_schedule_im(
    instruments: Sequence[_InstrumentInput],
    market: MarketContext,
    as_of: date | str,
    *,
    currency: Currency | str | None = None,
) -> ImResult:
    """Compute BCBS-IOSCO regulatory-schedule initial margin for a set of trades selected for netting.

    Each trade is priced for its mark and classified from its own terms: its
    regulatory notional, its schedule asset class (interest-rate swaps and
    fixed-income index total return swaps are ``interest_rate``, single-name
    and index CDS ``credit``, equity total return swaps ``equity``) and its
    residual maturity to contractual expiry on Act/365F. Gross IM is the sum
    of notional times the schedule rate (for 2 to 5 years left, 2% for rates
    and 5% for credit), scaled by ``0.4 + 0.6 * NGR``, where NGR is the net
    mark over the sum of the positive marks. The schedule is the embedded
    ``"bcbs_iosco"`` entry at its own margin period of risk. Expired trades
    contribute nothing.

    Parameters
    ----------
    instruments : Sequence[_InstrumentInput]
        Typed instruments or canonical instrument envelopes from the same
        netting set. Each trade contributes at its own notional and direction.
    market : MarketContext
        Market snapshot the trades are priced on.
    as_of : date | str
        Valuation date for the marks, maturities and result, as a Python
        date or ISO-8601 date text.
    currency : Currency | str | None
        Calculation currency as a Currency or ISO code; None uses USD. Every
        mark and notional must already be in this currency.

    Returns
    -------
    ImResult
        Schedule initial margin with its asset-class breakdown, methodology,
        margin period of risk and date. Thresholds and posted collateral are
        handled by the CSA.

    Raises
    ------
    TypeError
        If an input has the wrong Python type.
    ValueError
        If the set is empty or has no live trade, a trade does not support
        margin or has no schedule classification, regulatory notional or
        expiry, a mark or notional is in another currency, or a date or
        contract is invalid.
    KeyError
        If a market datum a trade prices from is missing.
    RuntimeError
        If a trade cannot be priced.

    Examples
    --------
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.valuations import calculate_schedule_im
    >>> try:
    ...     calculate_schedule_im([], MarketContext(), "2025-01-15")
    ... except ValueError as error:
    ...     print("at least one instrument" in str(error))
    True
    """
    ...
