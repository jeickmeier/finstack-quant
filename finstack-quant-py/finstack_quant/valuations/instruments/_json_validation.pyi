"""Stub declarations mirroring ``finstack-quant-py/src/bindings/valuations/json_validation.rs``."""

from __future__ import annotations

from typing import Any
from finstack_quant._wire.valuations import InstrumentEnvelope, MetricPricingOverridesPatch

def validate_instrument_json(
    json: dict[str, Any] | str,
    metric_pricing_overrides: MetricPricingOverridesPatch | None = None,
) -> str:
    """
    Validate a canonical instrument envelope and return canonical JSON.

    Parameters
    ----------
    json : dict[str, Any] | str
        A ``finstack_quant.instrument/1`` envelope, as a dict (the form
        :func:`instrument_envelope_from_spec` returns) or JSON text. Bare
        instrument payloads are rejected.
    metric_pricing_overrides : MetricPricingOverridesPatch, optional
        Metric-time overrides merged into
        ``instrument.spec.metric_pricing_overrides`` before instrument
        validation; ``None`` (the default) retains the envelope configuration.
        A dict patch replaces only supplied fields, including individual
        ``bump_config`` fields; an explicit ``None`` clears an optional field.

    Returns
    -------
    str
        Canonical serialized instrument JSON after Rust validation and
        optional override merging.

    Raises
    ------
    ValueError
        If the JSON is malformed, ``metric_pricing_overrides`` is invalid
        override JSON, the merged payload has an unknown instrument tag, or
        instrument-specific validation fails.
    TypeError
        If ``json`` is neither a dict nor a string, or if the patch is
        neither a dict nor ``None``.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.valuations.instruments import TermLoan, validate_instrument_json
    >>> validated = json.loads(validate_instrument_json(TermLoan.example().to_json()))
    >>> validated["instrument"]["type"]
    'term_loan'

    """
    ...

def validate_typed_instrument_json(type_tag: str, json: dict[str, Any] | str) -> str:
    """
    Validate a payload as one exact instrument type and return the envelope.

    Parameters
    ----------
    type_tag : str
        Canonical instrument discriminator, such as ``"term_loan"`` or
        ``"fx_forward"``.
    json : dict[str, Any] | str
        A ``finstack_quant.instrument/1`` envelope, as a dict or JSON text,
        whose instrument type must match *type_tag*.

    Returns
    -------
    str
        Canonical instrument envelope for the validated instrument.

    Raises
    ------
    ValueError
        If ``json`` is malformed, carries a different instrument type, or
        fails instrument validation.
    TypeError
        If ``json`` is neither a dict nor a string.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.valuations.instruments import TermLoan, validate_typed_instrument_json
    >>> envelope = TermLoan.example().to_json()
    >>> json.loads(validate_typed_instrument_json("term_loan", envelope))["instrument"]["type"]
    'term_loan'

    """
    ...

def instrument_envelope_from_spec(type_tag: str, spec: dict[str, Any]) -> InstrumentEnvelope:
    """
    Wrap a bare instrument spec in the canonical envelope after validating it.

    Pure delegation to Rust ``pricer::instrument_envelope_from_spec``. This is
    dict construction route for a bare instrument spec. Look up its schema
    with ``finstack_quant.valuations.schema.get(f"{type_tag}.schema.json")``.
    Pass the returned envelope dict to :func:`price_instrument`,
    :func:`instrument_cashflows` or another instrument entry point.

    Parameters
    ----------
    type_tag : str
        Canonical instrument discriminator, one of
        ``finstack_quant.valuations.schema.instrument_types()`` (e.g.
        ``"forward_rate_agreement"``, ``"fx_spot"``).
    spec : dict[str, Any]
        The bare ``spec`` object for that type, as a dict. Tagged
        ``{"type", "spec"}`` payloads and envelopes are rejected.

    Returns
    -------
    InstrumentEnvelope
        The canonical ``finstack_quant.instrument/1`` envelope, with keys
        ``schema`` and ``instrument`` (``{"type", "spec"}``). Use
        ``json.dumps`` when the wire text is needed.

    Raises
    ------
    ValueError
        If ``spec`` is not a bare object, does not deserialize as a
        ``type_tag`` instrument (unknown tag, missing or unknown field), or
        fails instrument validation.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import instrument_envelope_from_spec
    >>> envelope = instrument_envelope_from_spec(
    ...     "fx_spot",
    ...     {
    ...         "id": "EURUSD-SPOT",
    ...         "base_currency": "EUR",
    ...         "quote_currency": "USD",
    ...         "settlement_date": "2025-01-17",
    ...         "quoted_spot": 1.2,
    ...         "notional": {"amount": "1000000", "currency": "EUR"},
    ...         "attributes": {},
    ...     },
    ... )
    >>> (envelope["instrument"]["type"], envelope["instrument"]["spec"]["id"])
    ('fx_spot', 'EURUSD-SPOT')
    """
    ...

def pretty_instrument_json(json: dict[str, Any] | str) -> str:
    """
    Re-render a canonical instrument envelope as pretty-printed JSON.

    Parameters
    ----------
    json : str
        A canonical ``finstack_quant.instrument/1`` envelope.

    Returns
    -------
    str
        The same envelope, pretty-printed.

    Raises
    ------
    ValueError
        If ``json`` is malformed or cannot be rendered.
    TypeError
        If ``json`` is neither a dict nor a string.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import TermLoan, pretty_instrument_json
    >>> "term_loan" in pretty_instrument_json(TermLoan.example().to_json())
    True

    """
    ...
