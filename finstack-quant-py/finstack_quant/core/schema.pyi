"""Compiled-in JSON Schemas for the core wire formats.

The registry covers the persisted market context, the columnar table
envelope, period plans, date schedules and their specifications, and
scorecard rating scales.

Schemas are rendered from the crate's registry on demand, so what you read here
always matches the installed wheel.

Use :func:`index` to see what this crate publishes, :func:`get` to fetch one
schema, and :func:`validate` to check a payload and get back the JSON Pointer of
anything that failed.

Examples
--------
>>> import json
>>> from finstack_quant.core import schema
>>> json.loads(schema.get("market_context_state.schema.json"))["$schema"]
'https://json-schema.org/draft/2020-12/schema'
"""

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
        If an artifact cannot be rendered.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.core import schema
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
        :func:`validate` checks against. ``"bundled"`` returns the same contract
        with every referenced document inlined under ``$defs``, for a
        validator that holds no other document. ``"llm"`` returns the projection:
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
    >>> from finstack_quant.core import schema
    >>> json.loads(schema.get("market_context_state.schema.json"))["$schema"]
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
    >>> from finstack_quant.core import schema
    >>> json.loads(schema.validate("market_context_state.schema.json", "{}")) != []
    True

    """
