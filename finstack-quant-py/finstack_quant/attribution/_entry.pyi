"""Stub declarations mirroring ``finstack-quant-py/src/bindings/attribution/entry.rs``."""

from __future__ import annotations

from collections.abc import Sequence
import datetime
from typing import Any
import pandas as pd
import polars as pl
from finstack_quant.valuations.instruments._instrument_input import _InstrumentInput
from finstack_quant.core.currency import Currency
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable
from finstack_quant.attribution._pnl_attribution import PnlAttribution
from finstack_quant.attribution._result_envelope import AttributionResultEnvelope
from finstack_quant.attribution._return_contribution import ReturnContributionResult
from finstack_quant._wire.attribution import (
    AttributionInputsDict,
    AttributionMethod,
    CreditFactorDetailOptions,
    CreditFactorModel as CreditFactorModelInput,
    ExecutionPolicy,
    ModelParamsSnapshot,
)
from finstack_quant.models.factor.credit import CreditFactorModel

class AttributionInputs:
    """Capture dated market snapshots and a methodology for P&L attribution.

    Examples
    --------
    >>> from finstack_quant.attribution import AttributionInputs
    >>> from finstack_quant.core.market_data import MarketContext
    >>> start = MarketContext()
    >>> end = MarketContext()
    >>> inputs = AttributionInputs(start, end, "2025-01-01", "2025-01-02", "parallel")
    >>> isinstance(inputs, AttributionInputs)
    True
    """

    def __init__(
        self,
        market_t0: MarketContext,
        market_t1: MarketContext,
        as_of_t0: datetime.date | str,
        as_of_t1: datetime.date | str,
        method: AttributionMethod,
        *,
        model_params_t0: ModelParamsSnapshot | None = None,
        tolerance_abs: float | None = None,
        tolerance_pct: float | None = None,
        metrics: Sequence[str] | None = None,
        strict_validation: bool | None = None,
        rounding_scale: int | None = None,
        rate_bump_bp: float | None = None,
        target_currency: Currency | str | None = None,
        execution_policy: ExecutionPolicy | None = None,
        credit_factor_model: CreditFactorModelInput | None = None,
        credit_factor_detail_options: CreditFactorDetailOptions | None = None,
        full_cross_attribution: bool = False,
    ) -> None:
        """Snapshot the two markets before attributing their movement.

        Parameters
        ----------
        market_t0 : MarketContext
            Opening market, copied into the request at construction.
        market_t1 : MarketContext
            Closing market, copied into the request at construction.
        as_of_t0 : datetime.date or str
            Opening calendar date. Text uses YYYY-MM-DD.
        as_of_t1 : datetime.date or str
            Closing calendar date. Text uses YYYY-MM-DD. Attribution checks
            that this date is on or after the opening date.
        method : AttributionMethod
            Choose ``"parallel"``, ``"metrics_based"``, ``{"waterfall": [factor, ...]}``,
            or ``{"taylor": {options}}``. Waterfall factors use canonical names
            such as ``carry``, ``rates_curves``, and ``credit_curves``.
        model_params_t0 : ModelParamsSnapshot | None
            Opening model inputs used to isolate revaluation from model parameter
            changes. With ``None``, the opening parameters are taken from the
            instrument itself, so model-parameter P&L is zero.
        tolerance_abs : float | None
            Absolute residual validation tolerance in reporting currency units,
            or ``None`` to use the attribution engine default.
        tolerance_pct : float | None
            Relative residual validation tolerance in percent of ``|total P&L|``
            (``0.1`` means 0.1%), or ``None`` to use the attribution engine
            default. Must be finite and non-negative.
        metrics : Sequence[str] | None
            Metric identifiers to compute for metrics-based attribution, or
            ``None`` to use :func:`default_attribution_metrics`.
        strict_validation : bool | None
            Whether an attribution flagged invalid (a factor that could not be
            priced or measured, in any method) raises instead of being returned
            with the failure absorbed into residual. Defaults to ``True`` when
            omitted; pass ``False`` for diagnostic runs.
        rounding_scale : int | None
            Decimal places for currency output and ingest rounding overrides,
            or ``None`` to use the currency defaults.
        rate_bump_bp : float | None
            Parallel rate bump size in basis points for sensitivity-based
            attribution, or ``None`` to use the valuation engine default.
        target_currency : Currency | str | None
            Optional ISO-4217 reporting currency for P&L translation, or
            ``None`` to keep the instrument's native pricing currency.
        execution_policy : ExecutionPolicy | None
            Per-factor execution mode (``"serial"`` or ``"parallel"``). Defaults
            to ``"serial"`` when omitted.
        credit_factor_model : CreditFactorModelInput | None
            Calibrated credit hierarchy, as the typed model or its wire dictionary.
            Omit it to skip credit factor detail.
        credit_factor_detail_options : CreditFactorDetailOptions | None
            For a supported credit exposure, choose per-issuer adder and
            per-bucket breakdown detail. Defaults to adder off and breakdown on.
        full_cross_attribution : bool
            With the parallel method, request all 36 cross-factor pairs.
            Defaults to the seven economic pairs.

        Raises
        ------
        TypeError
            If either market is not a MarketContext or a date form is unsupported.
        ValueError
            If a date, market snapshot, method or configuration is invalid.
        """
        ...

    def to_json(self) -> str:
        """Serialize the attribution inputs as canonical compact JSON.

        Returns
        -------
        str
            Wire JSON with ISO dates and exact decimal strings for money.

        Raises
        ------
        ValueError
            If the request cannot be serialized.
        """
        ...

    @staticmethod
    def from_json(json: str) -> AttributionInputs:
        """Load the attribution inputs from its canonical JSON representation.

        Parameters
        ----------
        json : str
            Request JSON as written by :meth:`to_json`.

        Returns
        -------
        AttributionInputs
            A typed request ready for attribution.

        Raises
        ------
        ValueError
            If the request is malformed, has unknown fields, or violates its wire shape.

        Examples
        --------
        >>> from finstack_quant.attribution import AttributionInputs
        >>> from finstack_quant.core.market_data import MarketContext
        >>> inputs = AttributionInputs(MarketContext(), MarketContext(), "2025-01-01", "2025-01-02", "parallel")
        >>> AttributionInputs.from_json(inputs.to_json()).method
        'parallel'
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the deserializer and wire argument for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The class's ``from_json`` callable and a tuple of its canonical JSON argument.

        Raises
        ------
        ValueError
            If the request cannot be serialized.
        """
        ...

    @property
    def market_t0(self) -> MarketContext:
        """Reconstruct the opening market.

        Returns
        -------
        MarketContext
            A fresh market context independent of the captured opening state.

        Raises
        ------
        ValueError
            If the serialized opening snapshot is inconsistent.
        """
        ...

    @property
    def market_t1(self) -> MarketContext:
        """Reconstruct the closing market.

        Returns
        -------
        MarketContext
            A fresh market context independent of the captured closing state.

        Raises
        ------
        ValueError
            If the serialized closing snapshot is inconsistent.
        """
        ...

    @property
    def as_of_t0(self) -> datetime.date:
        """Read the opening valuation date.

        Returns
        -------
        datetime.date
            The opening local calendar date captured in the request.

        Raises
        ------
        ValueError
            If the date's year falls outside Python's datetime range.
        """
        ...

    @property
    def as_of_t1(self) -> datetime.date:
        """Read the closing valuation date.

        Returns
        -------
        datetime.date
            The closing local calendar date captured in the request.

        Raises
        ------
        ValueError
            If the date's year falls outside Python's datetime range.
        """
        ...

    @property
    def method(self) -> AttributionMethod:
        """Read the selected attribution method.

        Returns
        -------
        AttributionMethod
            The canonical label or tagged method dictionary.

        Raises
        ------
        ValueError
            If the method cannot be represented as wire data.
        """
        ...

    @property
    def model_params_t0(self) -> ModelParamsSnapshot | None:
        """Read the opening model parameters.

        Returns
        -------
        ModelParamsSnapshot | None
            The authored model-parameter snapshot, or ``None`` when the
            instrument's own parameters are used (zero model-parameter P&L).

        Raises
        ------
        ValueError
            If the snapshot cannot be represented as wire data.
        """
        ...

    @property
    def tolerance_abs(self) -> float | None:
        """Read the absolute residual tolerance override. This property does not raise.

        Returns
        -------
        float | None
            Absolute tolerance in currency units, or ``None`` when the engine default applies.
        """
        ...

    @property
    def tolerance_pct(self) -> float | None:
        """Read the percentage residual tolerance override. This property does not raise.

        Returns
        -------
        float | None
            Relative tolerance in percent of ``|total P&L|``, or ``None`` when defaulted.
        """
        ...

    @property
    def metrics(self) -> list[str] | None:
        """Read the configured metric identifiers for metrics-based attribution. This property does not raise.

        Returns
        -------
        list[str] | None
            Metric identifiers to compute, or ``None`` when the default set applies.
        """
        ...

    @property
    def strict_validation(self) -> bool | None:
        """Read the strict factor-validation override. This property does not raise.

        Returns
        -------
        bool | None
            Whether an invalid attribution raises, or ``None`` when the default ``True`` applies.
        """
        ...

    @property
    def rounding_scale(self) -> int | None:
        """Read the decimal rounding-scale override. This property does not raise.

        Returns
        -------
        int | None
            Number of decimal places for rounding overrides, or ``None`` when defaulted.
        """
        ...

    @property
    def rate_bump_bp(self) -> float | None:
        """Read the sensitivity rate bump override in basis points. This property does not raise.

        Returns
        -------
        float | None
            Rate bump size in basis points, or ``None`` when the engine default applies.
        """
        ...

    @property
    def target_currency(self) -> Currency | None:
        """Read the reporting currency override. This property does not raise.

        Returns
        -------
        Currency | None
            Reporting currency for P&L translation, or ``None`` to report in native currency.
        """
        ...

    @property
    def execution_policy(self) -> ExecutionPolicy | None:
        """Read the per-factor execution policy override.

        Returns
        -------
        ExecutionPolicy | None
            ``"serial"`` or ``"parallel"``, or ``None`` when the default serial policy applies.

        Raises
        ------
        ValueError
            If the policy cannot be represented as wire data.
        """
        ...

    @property
    def credit_factor_model(self) -> CreditFactorModel | None:
        """Read the captured credit hierarchy. This property does not raise.

        Returns
        -------
        CreditFactorModel | None
            A typed calibrated factor model, or ``None`` if omitted.
        """
        ...

    @property
    def credit_factor_detail_options(self) -> CreditFactorDetailOptions:
        """Read the requested credit diagnostics.

        Returns
        -------
        CreditFactorDetailOptions
            Flags controlling per-bucket breakdown and per-issuer adder detail.

        Raises
        ------
        ValueError
            If the flags cannot be represented as wire data.
        """
        ...

    @property
    def full_cross_attribution(self) -> bool:
        """Check whether all parallel cross-factor pairs were requested. This property does not raise.

        Returns
        -------
        bool
            Whether to compute all 36 pairs.
        """
        ...

class AttributionEnvelope:
    """Versioned attribution request containing one instrument and shared inputs.

    Examples
    --------
    >>> from finstack_quant.attribution import AttributionEnvelope, AttributionInputs
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.valuations.instruments import Bond
    >>> inputs = AttributionInputs(MarketContext(), MarketContext(), "2025-01-01", "2025-01-02", "parallel")
    >>> envelope = AttributionEnvelope(Bond.example(), inputs)
    >>> isinstance(AttributionEnvelope.from_json(envelope.to_json()), AttributionEnvelope)
    True
    """

    def __init__(self, instrument: _InstrumentInput, inputs: AttributionInputs) -> None:
        """Create a versioned attribution envelope for one instrument.

        Parameters
        ----------
        instrument : _InstrumentInput
            A typed instrument or its canonical versioned envelope dictionary.
        inputs : AttributionInputs
            Dated markets, attribution method and options to capture in the envelope.

        Raises
        ------
        TypeError
            If an argument is not an accepted instrument or attribution input.
        ValueError
            If the instrument or its wire envelope fails validation.
        """
        ...

    def to_json(self) -> str:
        """Serialize the versioned attribution envelope as canonical compact JSON.

        Returns
        -------
        str
            Wire JSON with ISO dates and exact decimal strings for money.

        Raises
        ------
        ValueError
            If the request cannot be serialized.
        """
        ...

    @staticmethod
    def from_json(json: str) -> AttributionEnvelope:
        """Load the versioned attribution envelope from its canonical JSON representation.

        Parameters
        ----------
        json : str
            Request JSON as written by :meth:`to_json`.

        Returns
        -------
        AttributionEnvelope
            A typed request ready for attribution.

        Raises
        ------
        ValueError
            If the request is malformed, has unknown fields, or violates its wire shape.

        Examples
        --------
        >>> from finstack_quant.attribution import AttributionEnvelope
        >>> try:
        ...     AttributionEnvelope.from_json("{}")
        ... except ValueError as exc:
        ...     "missing field" in str(exc)
        True
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the deserializer and wire argument for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The class's ``from_json`` callable and a tuple of its canonical JSON argument.

        Raises
        ------
        ValueError
            If the request cannot be serialized.
        """
        ...

# Entry Points

def attribute_pnl(instrument: _InstrumentInput, inputs: AttributionInputs) -> PnlAttribution:
    """Run profit and loss attribution for one instrument.

    Parameters
    ----------
    instrument : _InstrumentInput
        Typed instrument or canonical versioned instrument envelope dictionary.
    inputs : AttributionInputs
        Opening and closing market snapshots, valuation dates, method and options.

    Returns
    -------
    PnlAttribution
        The decomposition with factor P&L, residual and valuation metadata.

    Raises
    ------
    TypeError
        If an argument is not an accepted instrument or attribution input.
    ValueError
        If a valuation date, instrument, pricing setting or attribution configuration fails validation.
    KeyError
        If a required curve, market item, calendar or FX leg is missing.
    RuntimeError
        If the pricing or attribution engine fails internally.

    Examples
    --------
    >>> from finstack_quant.attribution import AttributionInputs, attribute_pnl
    >>> from finstack_quant.core.market_data import MarketContext
    >>> inputs = AttributionInputs(MarketContext(), MarketContext(), "2025-01-15", "2025-01-16", "parallel")
    >>> try:
    ...     attribute_pnl({}, inputs)
    ... except ValueError as exc:
    ...     "instrument envelope" in str(exc)
    True
    """
    ...

def attribute_pnl_many(inputs: AttributionInputs, instruments: Sequence[_InstrumentInput]) -> list[PnlAttribution]:
    """Run one attribution request against an ordered set of instruments.

    Parameters
    ----------
    inputs : AttributionInputs
        Opening and closing market snapshots, valuation dates, method and options
        applied to every instrument.
    instruments : Sequence[_InstrumentInput]
        Typed instruments or canonical versioned instrument envelope dictionaries.

    Returns
    -------
    list[PnlAttribution]
        One full attribution per instrument, in instrument order, with its
        notes, tolerances and detail payloads. Use
        :meth:`PnlAttribution.compare` for one wide table row per result.

    Raises
    ------
    TypeError
        If a supplied instrument or the attribution input has the wrong type.
    ValueError
        If an instrument or its attribution fails validation, or a result mixes currencies.
    KeyError
        If a required curve, market item, calendar or FX leg is missing.
    RuntimeError
        If the pricing or attribution engine fails internally.

    Examples
    --------
    >>> from finstack_quant.attribution import AttributionInputs, attribute_pnl_many
    >>> from finstack_quant.core.market_data import MarketContext
    >>> inputs = AttributionInputs(MarketContext(), MarketContext(), "2025-01-15", "2025-01-16", "parallel")
    >>> attribute_pnl_many(inputs, [])
    []
    """
    ...

def pnl_bridge(
    instrument: _InstrumentInput,
    market_t0: MarketContext,
    market_t1: MarketContext,
    as_of_t0: datetime.date | str,
    as_of_t1: datetime.date | str,
    target_currency: Currency | str,
) -> Money:
    """
    Headline P&L bridge ``value(T₁) − value(T₀)`` in one currency.

    The cheapest attribution entry point — two repricings, no factor loop.
    FX conversion into ``target_currency`` uses ``market_t0`` for the T₀
    value and ``market_t1`` for the T₁ value.

    Parameters
    ----------
    instrument : _InstrumentInput
        Typed instrument wrapper or canonical instrument envelope dict.
    market_t0 : MarketContext
        Opening market state.
    market_t1 : MarketContext
        Closing market state.
    as_of_t0 : datetime.date | datetime.datetime | pandas.Timestamp | str
        Opening valuation date.
    as_of_t1 : datetime.date | datetime.datetime | pandas.Timestamp | str
        Closing valuation date.
    target_currency : Currency | str
        ISO-4217 currency the P&L is reported in.

    Returns
    -------
    Money
        ``value(T₁) − value(T₀)`` in ``target_currency``.

    Raises
    ------
    ValueError
        If the instrument envelope, a date, or the currency is malformed, or
        pricing fails validation.
    KeyError
        If a curve or FX rate needed for pricing or conversion is missing.
    RuntimeError
        If a pricer's solver fails to converge.

    Examples
    --------
    >>> from finstack_quant.attribution import pnl_bridge
    >>> from finstack_quant.core.market_data import MarketContext
    >>> market = MarketContext()
    >>> try:
    ...     pnl_bridge({}, market, market, "2025-01-15", "2025-01-16", "USD")
    ... except ValueError as exc:
    ...     "instrument envelope" in str(exc)
    True
    """
    ...

def attribute_pnl_envelope(envelope: AttributionEnvelope) -> AttributionResultEnvelope:
    """Execute a versioned attribution request.

    Parameters
    ----------
    envelope : AttributionEnvelope
        Parsed request holding an instrument, dated market states and execution options.

    Returns
    -------
    AttributionResultEnvelope
        The attribution and its result policy stamp. Use its ``to_json()``
        for the canonical result JSON.

    Raises
    ------
    TypeError
        If the supplied value is not a typed attribution envelope.
    ValueError
        If attribution validation or pricing fails.
    KeyError
        If a required curve, market item, calendar or FX leg is missing.
    RuntimeError
        If calibration, solver convergence or another internal operation fails.

    Examples
    --------
    >>> from finstack_quant.attribution import AttributionEnvelope, AttributionInputs, attribute_pnl_envelope
    >>> from finstack_quant.core.market_data import MarketContext
    >>> from finstack_quant.valuations.instruments import Bond
    >>> inputs = AttributionInputs(MarketContext(), MarketContext(), "2025-01-15", "2025-01-16", "parallel")
    >>> envelope = AttributionEnvelope(Bond.example(), inputs)
    >>> try:
    ...     attribute_pnl_envelope(envelope)
    ... except KeyError:
    ...     print("requires the bond's market curves")
    requires the bond's market curves
    """
    ...

def attribute_return_contribution(
    spec: dict[str, Any] | str | pd.DataFrame | pl.DataFrame | Any,
    as_of: datetime.date | str | None = None,
    weighting: str | None = None,
    factors: list[dict[str, Any]] | pd.DataFrame | pl.DataFrame | Any | None = None,
) -> ReturnContributionResult:
    """
    Compute single-period return contribution attribution.

    Parameters
    ----------
    spec : dict[str, Any] or str or pandas.DataFrame or polars.DataFrame or Any
        A ``dict`` carries ``as_of``, ``positions``, optional
        ``factors`` and ``weighting`` exactly as the wire schema (``as_of``
        may be a ``datetime.date`` in the dict form). A ``str`` is that
        document as JSON and takes no keywords. A DataFrame (pandas or
        Polars) or Arrow table is one position per row with columns ``id`` (or
        the pandas index), exactly one of ``market_value`` / ``weight``,
        ``return``, optional ``benchmark_weight`` / ``benchmark_return``, and
        any number of ``group:<dimension>`` label columns; missing optional
        cells may be ``NaN`` / ``null``.
    as_of : datetime.date or str, optional
        Attribution date label, set as the spec's ``as_of`` field for every
        form. Required with a DataFrame or Arrow table spec (which has no
        other place for it).
    weighting : str, optional
        ``"gross"`` or ``"net_market_value"`` for market-value positions, set
        as the spec's ``weighting`` field for every form; when neither the
        keyword nor the spec gives it, the wire default ``"gross"`` applies.
    factors : list[dict[str, Any]] or pandas.DataFrame or polars.DataFrame or Any, optional
        Factor rows ``{"factor", "exposure", "factor_return"}`` (record list
        or DataFrame/Arrow table), set as the spec's ``factors`` field for
        every form.

    A keyword that duplicates a field the dict spec already carries
    raises ``ValueError``; pass each field once.

    Returns
    -------
    ReturnContributionResult
        Typed result. Use ``.to_json()`` for the wire form,
        ``.to_pandas()`` / ``.to_polars()`` / ``.to_arrow()`` /
        ``.to_group_table()`` / ``.to_factor_table()`` for tabular views, and
        ``.to_series()`` for contributions indexed by instrument id.

    Examples
    --------
    >>> import pandas as pd
    >>> from finstack_quant.attribution import attribute_return_contribution
    >>> spec = {
    ...     "as_of": "2026-01-02",
    ...     "positions": [{"id": "A", "market_value": 100.0, "return": 0.02}],
    ... }
    >>> attribute_return_contribution(spec).portfolio_return
    0.02
    >>> frame = pd.DataFrame({
    ...     "id": ["A", "B"],
    ...     "weight": [0.6, 0.4],
    ...     "return": [0.02, -0.01],
    ...     "group:sector": ["tech", "energy"],
    ... })
    >>> round(attribute_return_contribution(frame, as_of="2026-01-02").portfolio_return, 6)
    0.008
    >>> long_short = {
    ...     "as_of": "2026-01-02",
    ...     "positions": [
    ...         {"id": "A", "market_value": 100.0, "return": 0.02},
    ...         {"id": "B", "market_value": -60.0, "return": 0.01},
    ...     ],
    ... }
    >>> attribute_return_contribution(long_short, weighting="net_market_value").portfolio_return
    0.035

    Raises
    ------
    ValueError
        If the spec is malformed (including invalid JSON); ``as_of`` is
        missing for a DataFrame; a keyword is passed with a JSON string spec
        or duplicates a spec field; position ids repeat; the market values
        are all zero, or net market value is negative under
        ``"net_market_value"`` weighting; ``weighting`` or ``factors`` is
        invalid;
        required identifiers or positions are empty; numeric inputs are
        non-finite, or a derived weight, contribution, or aggregate overflows;
        position weighting modes are mixed or incomplete; factor
        or benchmark inputs are incomplete; or benchmark-relative weights do
        not sum to one; or a Brinson group has zero net weight but nonzero
        return contribution. Split offsetting long/short positions into distinct groups.
    TypeError
        If ``spec`` is none of ``dict``, ``str``, a pandas or Polars
        ``DataFrame``, or an Arrow table.
    RuntimeError
        If result serialization fails or an internal post-validation invariant
        is violated.
    """
    ...

def default_waterfall_order() -> list[str]:
    """
    Return the default waterfall factor ordering.

    Returns
    -------
    list[str]
        Canonical snake-case factor tokens in the default waterfall order
        (``carry``, ``rates_curves``, ``credit_curves``, ``inflation_curves``,
        ``correlations``, ``fx``, ``volatility``, ``model_parameters``,
        ``market_scalars``); pass a prefix or reordering as the ``method``
        key ``{"waterfall": [...]}`` of the ``attribute_pnl`` inputs.

    Notes
    -----
    This method does not raise; it returns the stored or derived value.

    Examples
    --------
    >>> from finstack_quant.attribution import default_waterfall_order
    >>> default_waterfall_order()[:3]
    ['carry', 'rates_curves', 'credit_curves']
    """
    ...

def default_attribution_metrics() -> list[str]:
    """
    Return the default metric IDs used by metrics-based attribution.

    Returns
    -------
    list[str]
        Canonical snake-case metric ids (``theta``, ``dv01``, ``cs01``,
        ``bucketed_dv01``, ``bucketed_cs01``, ``vega``, ...) — the tokens accepted by
        ``AttributionInputs(..., metrics=[...])`` and returned by
        :meth:`PnlAttribution.required_metrics`.

    Notes
    -----
    This method does not raise; it returns the stored or derived value.

    Examples
    --------
    >>> from finstack_quant.attribution import default_attribution_metrics
    >>> default_attribution_metrics()[:3]
    ['theta', 'dv01', 'cs01']
    """
    ...
