"""Inspect and validate econometric model specifications and results.

Examples
--------
>>> import json
>>> from finstack_quant.econ import schema
>>> "coefficients" in json.loads(schema.get("linear_fit.schema.json"))["properties"]
True
"""

__all__ = ["get", "index", "validate"]

def index() -> str:
    """List the econometric schemas in this build.

    Returns
    -------
    str
        JSON object with an ordered artifacts array of paths, schema IDs,
        type names, input or output kinds, descriptions and sizes in bytes.

    Raises
    ------
    ValueError
        If the registry cannot render a document.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.econ import schema
    >>> any(row["type_name"] == "LinearFit" for row in json.loads(schema.index())["artifacts"])
    True
    """
    ...

def get(selector: str, profile: str = "canonical") -> str:
    """Read the contract for one specification or fitted result.

    Parameters
    ----------
    selector : str
        Complete filename, registry path or schema ID listed by the index.
    profile : str
        Use "canonical" (default) for validation, "bundled" to inline references,
        or "llm" for a simplified projection intended for structured generation.

    Returns
    -------
    str
        JSON Schema text in the requested profile.

    Raises
    ------
    KeyError
        If no registered document matches the selector.
    ValueError
        If the profile is unknown or the schema cannot be rendered.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.econ import schema
    >>> "intercept" in json.loads(schema.get("linear_spec.schema.json"))["properties"]
    True
    """
    ...

def validate(selector: str, payload: str) -> str:
    """Check the shape of a JSON document against the canonical schema.

    Parameters
    ----------
    selector : str
        Complete filename, registry path or schema ID for the expected type.
    payload : str
        JSON text of the proposed specification or result.

    Returns
    -------
    str
        JSON array of failures with pointers and messages. An empty array
        means the document matches the schema. Estimation checks such as
        design rank still run when the estimator is called.

    Raises
    ------
    KeyError
        If the selector is unknown.
    ValueError
        If the payload is invalid JSON or the schema cannot be built.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.econ import schema
    >>> bool(json.loads(schema.validate("linear_spec.schema.json", "{}")))
    True
    """
    ...
