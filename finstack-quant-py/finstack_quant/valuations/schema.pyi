"""
Compiled-in JSON Schemas for the valuations wire format.

The instrument envelope, the per-type instrument schemas, and the valuation
result schema are embedded in the extension module, so they always match the
installed version and cannot drift from the wheel that ships them.

Each accessor returns JSON *text*; parse it with ``json.loads`` or hand it
straight to a validator such as ``jsonschema.Draft202012Validator``.

Examples
--------
>>> import json
>>> from finstack_quant.valuations import schema
>>> json.loads(schema.get("instrument.schema.json"))["title"]
'Finstack Quant Instrument'

"""

from __future__ import annotations

from typing import Any

__all__ = [
    "get",
    "index",
    "instrument_types",
    "validate",
    "validate_instrument_envelope_json",
    "validate_instrument_type_json",
]

def instrument_types() -> list[str]:
    """
    Return every canonical instrument discriminator, in registry order.

    The tagged-JSON registry is the single source of truth for decoding and
    schema generation, so this is the authoritative set of values accepted in
    an envelope's ``instrument.type`` field.

    Returns
    -------
    list of str
        Registered instrument type tags, for example ``"bond"`` and
        ``"interest_rate_swap"``. Fetch the corresponding schema with
        :func:`get` using the tag and the suffix ``.schema.json``.

        This function does not raise; the registry is compiled in.

    Examples
    --------
    >>> from finstack_quant.valuations import schema
    >>> "bond" in schema.instrument_types()
    True

    """

def validate_instrument_envelope_json(instrument_json: dict[str, Any] | str) -> str:
    """
    Validate an instrument envelope payload against the canonical schemas.

    Both the envelope schema and the schema selected by ``instrument.type`` are
    applied, exactly as the Rust loader does when it decodes tagged instrument
    JSON.

    Parameters
    ----------
    instrument_json : dict[str, Any] | str
        A ``finstack_quant.instrument/1`` envelope, as a dict (the form
        ``instrument_envelope_from_spec`` returns) or JSON text.

    Returns
    -------
    str
        Canonical compact JSON of the validated payload. A failure raises
        rather than returning a falsy value, so the individual schema
        violations are never discarded.

    Raises
    ------
    ValueError
        If ``instrument_json`` is not valid JSON, or if it violates the
        envelope or the selected type schema. The message enumerates every
        violation with its instance path.
    TypeError
        If ``instrument_json`` is neither a dict nor a string.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.valuations import schema
    >>> example = json.loads(schema.get("bond.schema.json"))["examples"][0]
    >>> json.loads(schema.validate_instrument_envelope_json(json.dumps(example)))["schema"]
    'finstack_quant.instrument/1'

    """

def validate_instrument_type_json(instrument_type: str, instrument_json: dict[str, Any] | str) -> str:
    """
    Validate a payload against one specific instrument type's schema.

    Unlike :func:`validate_instrument_envelope_json`, the type is chosen by the
    caller rather than read from the payload, which is what you want when
    checking that a draft payload conforms to an intended instrument type.

    Parameters
    ----------
    instrument_type : str
        Canonical registry discriminator whose schema is used for validation.
        Call :func:`instrument_types` for the complete set of valid values.
    instrument_json : dict[str, Any] | str
        Payload to validate against that type schema, as a dict or JSON text.

    Returns
    -------
    str
        Canonical compact JSON of the validated payload. A failure raises
        rather than returning a falsy value, so the individual schema
        violations are never discarded.

    Raises
    ------
    KeyError
        If ``instrument_type`` is not a registered discriminator.
    ValueError
        If ``instrument_json`` is not valid JSON, or if it violates the
        selected type schema.
    TypeError
        If ``instrument_json`` is neither a dict nor a string.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.valuations import schema
    >>> example = json.loads(schema.get("bond.schema.json"))["examples"][0]
    >>> json.loads(schema.validate_instrument_type_json("bond", json.dumps(example)))["schema"]
    'finstack_quant.instrument/1'

    """

def index() -> str:
    """
    List every JSON Schema this crate publishes.

    Returns
    -------
    str
        Pretty-printed JSON with an ``artifacts`` array. Each row carries
        ``path``, ``$id``, ``title``, ``type_name`` (the Rust root type), ``summary``, ``bytes`` and ``kind``
        (``input`` for documents you author, ``output`` for documents the
        library emits, ``component`` for shared definitions).

    Raises
    ------
    ValueError
        If an artifact cannot be rendered.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.valuations import schema
    >>> json.loads(schema.index())["schema_index_version"]
    1

    """

def get(selector: str, profile: str = "canonical") -> str:
    """
    Fetch one JSON Schema by path, ``$id``, or filename.

    Parameters
    ----------
    selector : str
        A ``path`` or ``$id`` from :func:`index`, or just the trailing
        filename.
    profile : str, optional
        ``"canonical"`` (default) returns the published contract, which is what
        :func:`validate` checks against. ``"llm"`` returns the projection:
        self-contained, unit enums flattened, Rust prose stripped, and shaped
        for structured-output subsets. The projection is deliberately **not** a
        validator.

    Returns
    -------
    str
        Pretty-printed JSON Schema text.

    Raises
    ------
    KeyError
        If no artifact matches ``selector``.
    ValueError
        If ``profile`` is unknown, or the artifact cannot be rendered.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.valuations import schema
    >>> json.loads(schema.get("bond.schema.json"))["$schema"]
    'https://json-schema.org/draft/2020-12/schema'

    """

def validate(selector: str, payload: str) -> str:
    """
    Validate a JSON payload against one published schema.

    Parameters
    ----------
    selector : str
        A ``path`` or ``$id`` from :func:`index`, or just the trailing
        filename.
    payload : str
        JSON text to check.

    Returns
    -------
    str
        Pretty-printed JSON array of failures, each with ``pointer`` (a JSON
        Pointer into the payload) and ``message``. An empty array means the
        payload validates.

    Raises
    ------
    KeyError
        If no artifact matches ``selector``.
    ValueError
        If ``payload`` is not valid JSON, or the schema cannot be built.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.valuations import schema
    >>> json.loads(schema.validate("bond.schema.json", "{}")) != []
    True

    """
