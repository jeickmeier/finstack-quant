"""Inspect and validate econometric model specifications and results.

Field descriptions come from the Rust types that define the JSON format.
For a reference such as ``crate::LinearSpec``, look up ``LinearSpec`` in the
index or the enclosing schema's ``$defs``. Supply ordinary dictionaries with
the keys and enum strings in the schema. Use the Python function's help
for any separate arrays, callbacks or fitted objects it takes.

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
        JSON text. Parse it with json.loads() and read the "artifacts" list.
        Each record includes "path", "$id", "type_name", "kind", "title",
        "summary" and "bytes". Pass the path or ID to get() or validate().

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
        Exact filename, registry path or "$id" in this domain's index.
        For LinearSpec use "linear_spec.schema.json". The Python type name
        alone does not select a schema.
    profile : str
        Use "canonical" (default) for validation with the shared registry.
        Use "bundled" for a standalone validator that needs all referenced
        definitions in one document. Use "compact" for a labelled view
        with shortened descriptions. Validate generated data with validate().

    Returns
    -------
    str
        JSON Schema text in the requested profile.

    Raises
    ------
    TypeError
        The selector or profile is not a string.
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
        Exact filename, registry path or "$id" from index() for the expected
        input or result. The same selectors work with get().
    payload : str
        JSON text of the proposed specification or result. Encode a dictionary
        with json.dumps() or pass the string returned by a fitted object's to_json().

    Returns
    -------
    str
        JSON validation report with has_errors, truncated, max_diagnostics
        and diagnostics. Each diagnostic includes its original JSON Pointer,
        code, phase, severity and message. A union may fail at the union itself.

    Raises
    ------
    TypeError
        The selector or payload is not a string.
    KeyError
        If the selector is unknown.
    ValueError
        If the selector is blank or ambiguous, or a registry entry fails validation.
    ContractValidationError
        If the JSON is malformed, contains duplicate keys or exceeds the loading limits.
    RuntimeError
        If the registry cannot be rendered or compiled.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.econ import schema
    >>> json.loads(schema.validate("linear_spec.schema.json", "{}"))["has_errors"]
    True
    """
    ...
