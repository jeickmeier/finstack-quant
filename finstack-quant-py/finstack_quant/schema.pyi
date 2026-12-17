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
        If an artifact cannot be rendered.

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
        ``"canonical"`` (default) returns the published contract, which is what
        :func:`validate` checks against; it names shared contracts by
        absolute ``$id``. ``"bundled"`` returns the same contract with every
        referenced document inlined under ``$defs``, so a validator that holds
        no other document (a browser, another service) accepts exactly the
        same payloads. ``"llm"`` returns the projection:
        self-contained, unit enums flattened, Rust prose trimmed to its leading
        paragraph, oversized definitions stood down to handles, and unreachable
        definitions pruned. The projection is deliberately **not** a validator.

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
    >>> from finstack_quant import schema
    >>> json.loads(schema.get("bond.schema.json"))["title"]
    'bond'

    """

def validate(selector: str, payload: str) -> str:
    """
    Validate a JSON payload against one published schema, from any domain.

    Union failures are reported at the offending field rather than at the
    enclosing ``oneOf``, and unit-enum mismatches list the accepted spellings.

    Parameters
    ----------
    selector : str
        A ``path`` or ``$id`` from :func:`index`, or just the trailing filename.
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
    >>> from finstack_quant import schema
    >>> json.loads(schema.validate("bond.schema.json", "{}")) != []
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
