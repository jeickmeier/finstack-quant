"""
Every JSON Schema the workspace publishes, across all domains.

Use this registry to discover contracts across domains, including ``models``.
The nested ``finstack_quant.models.factor.schema`` namespace covers the
separate ``factor_model`` domain.

Each :func:`index` row carries ``domain`` alongside ``path``, ``$id``,
``title``, ``type_name`` (the Rust root type), ``summary``, ``bytes`` and ``kind``.

Examples
--------
>>> import json
>>> from finstack_quant import schema
>>> index = json.loads(schema.index())
>>> index["schema_index_version"]
1
>>> json.loads(schema.get("almgren_chriss_model.schema.json"))["title"]
'AlmgrenChrissModel'

"""

from __future__ import annotations

__all__ = [
    "domains",
    "get",
    "index",
    "validate",
]

def index() -> str:
    """
    List the published schemas and their domains.

    Returns
    -------
    str
        Pretty-printed JSON with an ``artifacts`` array. Each row carries
        ``domain`` (a name from :func:`domains`), ``path``, ``$id``, ``title``,
        ``type_name`` (the Rust root type), ``summary``, ``bytes`` and ``kind`` (``input`` for documents you author,
        ``output`` for documents the library emits, ``component`` for shared
        definitions). Rows are sorted by ``domain`` then ``path``.

    Raises
    ------
    ValueError
        If registry metadata or a published example is invalid.
    RuntimeError
        If the registry cannot be rendered or compiled.

    Examples
    --------
    >>> import json
    >>> from finstack_quant import schema
    >>> rows = json.loads(schema.index())["artifacts"]
    >>> any(row["domain"] == "models" and row["type_name"] == "AlmgrenChrissModel" for row in rows)
    True

    """

def get(selector: str, profile: str = "canonical") -> str:
    """
    Fetch one JSON Schema by path, ``$id``, or filename, from any domain.

    Parameters
    ----------
    selector : str
        A ``path`` or ``$id`` from :func:`index`, or just the trailing filename
        such as ``"bond.schema.json"``. Filename matching is anchored to a path
        separator, so ``"bond.schema.json"`` never resolves to
        ``convertible_bond.schema.json``.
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
    >>> from finstack_quant import schema
    >>> json.loads(schema.get("bond.schema.json"))["title"]
    'bond'

    """

def validate(selector: str, payload: str) -> str:
    """
    Validate a JSON payload against one published schema, from any domain.

    Parameters
    ----------
    selector : str
        A ``path`` or ``$id`` from :func:`index`, or just the trailing filename.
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
    >>> from finstack_quant import schema
    >>> json.loads(schema.validate("bond.schema.json", "{}"))["has_errors"]
    True

    """

def domains() -> list[str]:
    """
    List the domains that publish schemas.

    Returns
    -------
    list of str
        Sorted, unique ``domain`` values from :func:`index`. Some domains
        are available only through this workspace registry.

        This function does not raise. The domain list is compiled in.

    Examples
    --------
    >>> from finstack_quant import schema
    >>> "models" in schema.domains()
    True

    """
