"""Stub declarations mirroring ``finstack-quant-py/src/bindings/calibration/envelope.rs``."""

from typing import Any
from finstack_quant.calibration._config import CalibrationConfig
from finstack_quant.calibration._quotes.market import (
    CdsTrancheQuote,
    FxSpotDatum,
    InflationQuote,
    PriceDatum,
    XccyQuote,
)
from finstack_quant.calibration._quotes.rates_vol import (
    CdsQuote,
    RateQuote,
    VolQuote,
)

from finstack_quant._wire.calibration import StepParams as StepParamsWire
from finstack_quant.core.market_data import (
    BaseCorrelationCurve,
    CreditIndexState,
    DiscountCurve,
    ForwardCurve,
    HazardCurve,
    InflationCurve,
    InflationIndex,
    PriceCurve,
    VolSurface,
)
from finstack_quant.calibration._step_params import StepParams

class CalibrationStep:
    """One calibration step: a target kind, parameters, and a named quote set.

    Use ``CalibrationStep(id, params)`` with native step parameters or the
    tagged ``StepParams`` dictionary returned by :attr:`params`. The
    constructor supplies default output identifiers for curve and surface steps.
    Quote payloads belong to
    ``CalibrationEnvelope.market_data`` and their IDs to ``plan.quote_sets``.

    Examples:
    --------
    >>> from finstack_quant.calibration import CalibrationStep, DiscountCurveParams
    >>> step = CalibrationStep("usd_ois", DiscountCurveParams(currency="USD", base_date="2024-06-28"))
    >>> step.id
    'usd_ois'

    """

    def __init__(self, id: str, params: StepParams | StepParamsWire, quote_set: str | None = None) -> None:
        """Construct a step from a typed calibration parameter object or tagged dict.

        Parameters
        ----------
        id : str
            Nonempty stable step and fit-report identifier.
        params : StepParams | StepParamsWire
            Native kind-specific parameters or a tagged ``StepParams`` dict
            (such as :attr:`params`). The parameter class or ``"kind"`` tag
            selects the solver. An omitted output curve or surface identifier
            uses the step ID. A hazard step defaults to senior unsecured debt,
            and a parametric step defaults to Nelson–Siegel.
        quote_set : str or None
            Name of the quotes in the parent plan. Omit to use the step ID.

        Raises
        ------
        TypeError
            If ``params`` is neither a typed calibration parameter object nor a dict.
        ValueError
            If the step or quote-set identifier is blank, or a dict ``params``
            fails ``StepParams`` schema validation.
        """
        ...

    @property
    def id(self) -> str:
        """
        Unique step identifier and residual key.

        This property does not raise.

        Returns
        -------
        str
            Unique step identifier and residual key.
        """

    @property
    def quote_set(self) -> str:
        """
        Name of the quote set this step consumes.

        This property does not raise.

        Returns
        -------
        str
            Name of the quote set this step consumes.
        """

    @property
    def kind(self) -> str:
        """
        Step variant tag, for example ``"discount"`` or ``"hazard"``.

        This property does not raise.

        Returns
        -------
        str
            Step variant tag, for example ``"discount"`` or ``"hazard"``.
        """

    @property
    def params(self) -> dict[str, Any]:
        """
        Step parameters as a plain dictionary, using the Rust field names.

        This property does not raise.

        Returns
        -------
        dict[str, Any]
            Step parameters as a plain dictionary, using the Rust field names.
        """

    def to_json(self) -> str:
        """
        Serialize the step to compact JSON.

        Returns
        -------
        str
            Compact JSON encoding of the step: its ``id``, ``quote_set``,
            ``kind`` and parameters.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """

    @staticmethod
    def from_json(json: str) -> CalibrationStep:
        """
        Rebuild a step from JSON.

        Parameters
        ----------
        json : str
            JSON produced by :meth:`to_json`.

        Returns
        -------
        CalibrationStep
            The decoded plain step with its quote-set reference.

        Raises
        ------
        ValueError
            If ``json`` is malformed or carries unknown fields.

        Examples
        --------
        >>> from finstack_quant.calibration import CalibrationStep, RateQuote, DiscountCurveParams
        >>> quotes = [RateQuote.deposit("D3M", "USD-SOFR-OIS", "3M", 0.052)]
        >>> step = CalibrationStep("USD-OIS", DiscountCurveParams(currency="USD", base_date="2026-05-08"))
        >>> CalibrationStep.from_json(step.to_json()).quote_set
        'USD-OIS'
        >>> CalibrationStep.from_json("{")
        Traceback (most recent call last):
        ValueError: ...
        """

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...
    def __repr__(self) -> str: ...

class CalibrationPlan:
    """An ordered set of calibration steps plus their shared settings.

    Examples:
    --------
    >>> from finstack_quant.calibration import CalibrationPlan
    >>> CalibrationPlan([], id="empty").step_ids
    []

    """

    def __init__(
        self,
        steps: list[CalibrationStep],
        id: str = "plan",
        description: str | None = None,
        settings: CalibrationConfig | dict[str, Any] | None = None,
        quote_sets: dict[str, list[str]] | None = None,
    ) -> None:
        """Build a calibration plan.

        Parameters
        ----------
        steps : list[CalibrationStep]
            Steps in dependency order; each step's ``id`` must be unique.
        id : str, default "plan"
            Plan identifier recorded in the result metadata.
        description : str | None, default None
            Free-text description recorded in the result metadata.
        settings : CalibrationConfig | dict | None, default None
            Plan-level solver and acceptance settings; Rust defaults when None.
        quote_sets : dict[str, list[str]] | None, default None
            Quote IDs grouped by set name. IDs resolve in the envelope market data.

        Raises
        ------
        ValueError
            If ``settings`` is invalid.

        """

    @property
    def id(self) -> str:
        """
        Plan identifier.

        This property does not raise.

        Returns
        -------
        str
            Plan identifier.
        """

    @property
    def description(self) -> str | None:
        """
        Free-text plan description, or None.

        This property does not raise.

        Returns
        -------
        str | None
            Free-text plan description, or None.
        """

    @property
    def step_ids(self) -> list[str]:
        """
        Step identifiers in plan order.

        This property does not raise.

        Returns
        -------
        list[str]
            Step identifiers in plan order.
        """

    @property
    def steps(self) -> list[CalibrationStep]:
        """
        The plain plan's steps in execution order.

        This property does not raise.

        Returns
        -------
        list[CalibrationStep]
            Plain steps referencing the plan's named quote sets.
        """

    @property
    def quote_sets(self) -> dict[str, Any]:
        """
        Named quote sets keyed by set name, as plain dictionaries.

        This property does not raise.

        Returns
        -------
        dict[str, Any]
            Named quote sets keyed by set name, as plain dictionaries.
        """

    @property
    def settings(self) -> CalibrationConfig:
        """
        Plan-level solver and acceptance settings.

        This property does not raise.

        Returns
        -------
        CalibrationConfig
            Plan-level solver and acceptance settings.
        """

    def to_json(self) -> str:
        """
        Serialize the plain plan to compact JSON.

        Returns
        -------
        str
            Compact JSON containing the plan ID, steps, quote sets, and settings.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """

    @staticmethod
    def from_json(json: str) -> CalibrationPlan:
        """
        Rebuild a plan from JSON.

        Parameters
        ----------
        json : str
            JSON produced by :meth:`to_json`.

        Returns
        -------
        CalibrationPlan
            The decoded plain plan. Quote resolution is checked on its envelope.

        Raises
        ------
        ValueError
            If ``json`` is malformed or carries
            unknown fields.

        Examples
        --------
        >>> from finstack_quant.calibration import (
        ...     CalibrationEnvelope,
        ...     CalibrationPlan,
        ...     CalibrationStep,
        ...     RateQuote,
        ...     DiscountCurveParams,
        ... )
        >>> quotes = [RateQuote.deposit("D3M", "USD-SOFR-OIS", "3M", 0.052)]
        >>> plan = CalibrationPlan(
        ...     [CalibrationStep("USD-OIS", DiscountCurveParams(currency="USD", base_date="2026-05-08"))],
        ...     quote_sets={"USD-OIS": [q.id for q in quotes]},
        ... )
        >>> restored = CalibrationPlan.from_json(plan.to_json())
        >>> restored.to_json() == plan.to_json(), restored.steps[0].quote_set
        (True, 'USD-OIS')
        >>> CalibrationPlan.from_json("{")
        Traceback (most recent call last):
        ValueError: ...
        """

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...
    def __repr__(self) -> str: ...

class CalibrationEnvelope:
    """A calibration plan together with its market data and optional prior market.

    This is the versioned wire object Rust consumes; the schema marker is
    ``finstack_quant.calibration/1``.

    Examples:
    --------
    >>> from finstack_quant.calibration import CalibrationEnvelope, CalibrationPlan
    >>> CalibrationEnvelope(CalibrationPlan([], id="smoke"), []).schema
    'finstack_quant.calibration/1'

    """

    def without_quote(self, quote_id: str) -> CalibrationEnvelope:
        """Remove a quote and every reference to it from a derived envelope.

        Parameters
        ----------
        quote_id : str
            Exact identifier of a quoted calibration observation.

        Returns
        -------
        CalibrationEnvelope
            Independent envelope with matching quote-set references removed.

        Raises
        ------
        ValueError
            If the ID is unknown or names a non-quote market observation.
        """
        ...
    def bump_quotes_bp(self, quote_set: str | None, bp: float) -> CalibrationEnvelope:
        """Apply signed basis points to rates and spreads in a derived envelope.

        Parameters
        ----------
        quote_set : str | None
            Exact name of a quote set, or ``None`` to select all quotes once.
        bp : float
            Finite shock in basis points. A positive basis point adds 0.0001
            to a decimal rate, subtracts 0.01 from a rate-futures price, or
            adds one to a spread already quoted in basis points.

        Returns
        -------
        CalibrationEnvelope
            Independent envelope with the selected quotes shifted.

        Raises
        ------
        ValueError
            For nonfinite shocks, unknown sets or references, or selected
            entries without a rate or spread bump basis, such as volatility
            and upfront credit quotes.
        """
        ...
    def __init__(
        self,
        plan: CalibrationPlan,
        market_data: list[
            RateQuote
            | CdsQuote
            | VolQuote
            | InflationQuote
            | XccyQuote
            | CdsTrancheQuote
            | FxSpotDatum
            | PriceDatum
            | InflationIndex
            | CreditIndexState
            | dict[str, Any]
        ],
        prior_market: list[
            DiscountCurve
            | ForwardCurve
            | HazardCurve
            | InflationCurve
            | BaseCorrelationCurve
            | PriceCurve
            | VolSurface
            | dict[str, Any]
        ]
        | None = None,
    ) -> None:
        """Build a calibration envelope.

        Parameters
        ----------
        plan : CalibrationPlan
            Plain plan whose quote IDs resolve in ``market_data``.
        market_data : list[RateQuote | CdsQuote | VolQuote | InflationQuote | XccyQuote | CdsTrancheQuote | FxSpotDatum | PriceDatum | InflationIndex | CreditIndexState | dict[str, Any]]
            Flat market data: typed quotes and datums, ``InflationIndex``
            fixings, ``CreditIndexState`` index descriptions, or
            ``{"kind": ...}`` dicts.
            Dividend schedules use ``{"kind": "dividend_schedule", "id": ...,
            "underlying": ..., "share_basis": ..., "events": [...], "currency": ...}``
            with a security and share basis. Each event supplies a unique event ID,
            ISO ex-date and pay date, and gross cash per share in that currency. The former nested
            ``schedule`` field is rejected. Duplicate kind-and-ID inputs are
            rejected during validation.
        prior_market : list[DiscountCurve | ForwardCurve | HazardCurve | InflationCurve | BaseCorrelationCurve | PriceCurve | VolSurface | dict] | None, default None
            Pre-built curves and surfaces loaded before any step runs, for
            example ``market.get_hazard("CDX-HAZ")``, or ``{"kind": ..., ...}``
            dicts. A price curve of kind ``"vol_index"`` is carried as a
            volatility-index curve.

        Raises
        ------
        ValueError
            If a market-data or prior-market entry has an invalid shape, or a
            price curve's kind does not match its prior-market tag.

        """

    @property
    def schema(self) -> str:
        """
        Schema marker, ``"finstack_quant.calibration/1"``.

        This property does not raise.

        Returns
        -------
        str
            Schema marker, ``"finstack_quant.calibration/1"``.
        """

    @property
    def plan(self) -> CalibrationPlan:
        """
        The plain plan carried by this envelope.

        This property does not raise.

        Returns
        -------
        CalibrationPlan
            Plain steps, quote-set IDs, and settings. Market data stays on the envelope.
        """

    @property
    def market_data(self) -> list[dict[str, Any]]:
        """
        Flat market data containing quotes and other observed inputs.

        This property does not raise.

        Returns
        -------
        list[dict[str, Any]]
            Flat list of serde-shaped market datums (quotes, fixings and other
            observations) in envelope order.
        """

    @property
    def prior_market(self) -> list[dict[str, Any]]:
        """
        Prior market objects (curves, surfaces and other already-built inputs).

        This property does not raise.

        Returns
        -------
        list[dict[str, Any]]
            Serde-shaped prior market objects in envelope order; an empty list
            when the envelope carries none.
        """

    def content_hash(self) -> str:
        """Stable content hash of the canonical envelope JSON.

        Returns
        -------
        str
            Hex digest identifying this envelope's exact content; equal
            envelopes hash equal regardless of key ordering.

        Raises
        ------
        RuntimeError
            If the envelope cannot be canonicalized.

        """

    def to_json(self) -> str:
        """
        Serialize the envelope to compact canonical JSON.

        Returns
        -------
        str
            Compact JSON with the ``finstack_quant.calibration/1`` marker.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """

    @staticmethod
    def from_json(json: str) -> CalibrationEnvelope:
        """
        Strictly load an envelope from JSON.

        Parameters
        ----------
        json : str
            Envelope JSON carrying the ``finstack_quant.calibration/1`` marker.

        Returns
        -------
        CalibrationEnvelope
            The loaded envelope.

        Raises
        ------
        CalibrationEnvelopeError
            If the JSON is malformed, the schema marker is wrong, unknown fields
            are present, or resource limits are exceeded. The exception's
            ``diagnostics`` list carries a JSON pointer, message and expected
            value for each failure.

        Examples
        --------
        >>> from finstack_quant.calibration import CalibrationEnvelope
        >>> CalibrationEnvelope.from_json("{")
        Traceback (most recent call last):
        finstack_quant.calibration.CalibrationEnvelopeError: ...
        """

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Return the reconstruction callable and its arguments for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The ``from_json`` callable and its single canonical JSON string argument.
        """
        ...
    def __repr__(self) -> str: ...
