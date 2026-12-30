"""
Compiled-in JSON Schemas for the cashflow wire format.

Every cashflow schema (the amortization, coupon, default, fee, prepayment,
recovery and schedule specifications, plus the schedule, build-spec, accrual
and aggregation contracts) is embedded in the extension module, so they always
match the installed version and cannot drift from the wheel that ships them.
These are the documents that resolve the
``https://finstack_quant.dev/schemas/cashflow/1/...`` references appearing
inside instrument schemas.

Examples
--------
>>> import json
>>> from finstack_quant.cashflows import schema
>>> json.loads(schema.get("schedule_params.schema.json"))["title"]
'ScheduleParams'

"""

from __future__ import annotations

__all__ = [
    "get",
    "index",
    "validate",
]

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
        If registry metadata or a published example is invalid.
    RuntimeError
        If the registry cannot be rendered or compiled.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.cashflows import schema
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
        "canonical" (default) returns the published validation schema.
        "bundled" inlines referenced documents for standalone use.
        "compact" preserves assertions and limits descriptions to 240 Unicode
        characters. Use canonical for validation and complete conventions.

    Returns
    -------
    str
        Pretty-printed JSON Schema text.

    Raises
    ------
    KeyError
        If no artifact matches ``selector``.
    ValueError
        If the selector is blank or ambiguous, the profile is unknown,
        or a registry entry fails validation.
    RuntimeError
        If the registry cannot be rendered or compiled.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.cashflows import schema
    >>> json.loads(schema.get("schedule_params.schema.json"))["$schema"]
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
        JSON validation report with has_errors, truncated, max_diagnostics
        and diagnostics. Each diagnostic includes its original JSON Pointer,
        code, phase, severity and message. A union may fail at the union itself.

    Raises
    ------
    KeyError
        If no artifact matches ``selector``.
    ValueError
        If the selector is blank or ambiguous, or a registry entry fails validation.
    ContractValidationError
        If the JSON is malformed, contains duplicate keys or exceeds the loading limits.
    RuntimeError
        If the registry cannot be rendered or compiled.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.cashflows import schema
    >>> json.loads(schema.validate("schedule_params.schema.json", "{}"))["has_errors"]
    True

    """
