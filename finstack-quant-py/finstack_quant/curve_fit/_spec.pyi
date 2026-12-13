"""The declarative model specification of a curve fit."""

from __future__ import annotations

from typing import Any

from finstack_quant._wire.curve_fit import ModelSpec as ModelSpecInput

class ModelSpec:
    """
    A penalized additive curve model, stated as data.

    One spec describes one fit path: the cohorts, the response column and its
    unit label, the weight scheme, the additive terms with their penalties,
    the loss, the hyperparameter values and the solve controls. Equal specs
    serialize to equal JSON, and two specs compare equal exactly when every
    field does.

    Examples
    --------
    >>> from finstack_quant.curve_fit import ModelSpec
    >>> spec = ModelSpec({
    ...     "schema": "finstack_quant.curve_fit_spec/1",
    ...     "cohort": {"mode": "independent", "column": "rating", "levels": ["A", "BBB"]},
    ...     "response": {"column": "spread", "transform": "identity", "unit": "bp"},
    ...     "weights": {"kind": "effective_sample_size", "column": "weight"},
    ...     "terms": [
    ...         {
    ...             "kind": "spline",
    ...             "name": "base",
    ...             "x": "duration",
    ...             "basis": "natural_cubic",
    ...             "knots": {"kind": "fixed", "values": [1.0, 3.0, 5.0, 10.0]},
    ...             "scope": "per_cohort",
    ...             "penalties": [{"kind": "curvature", "weight": "lambda_s"}],
    ...         },
    ...         {
    ...             "kind": "categorical",
    ...             "name": "currency",
    ...             "column": "currency",
    ...             "unseen": "zero",
    ...             "scope": "per_cohort",
    ...             "penalties": [{"kind": "ridge", "weight": "lambda_a"}],
    ...         },
    ...     ],
    ...     "loss": {"kind": "huber", "multiple": 1.345, "floor": 2.0, "burn_in": 5},
    ...     "search": {
    ...         "kind": "fixed",
    ...         "values": {
    ...             "lambda_a": {"scalar": 5.0},
    ...             "lambda_s": {"per_cohort": {"A": 5.0, "BBB": 2.0}},
    ...         },
    ...     },
    ...     "control": {"tolerance": 1e-8, "max_iterations": 400, "min_pivot": 1e-10},
    ... })
    >>> spec == ModelSpec.from_json(spec.to_json())
    True
    """

    def __init__(self, spec: ModelSpecInput) -> None:
        """
        Build a spec from its wire mapping and check it.

        Parameters
        ----------
        spec : ModelSpecInput
            Mapping in the ``ModelSpec`` wire shape, or another
            :class:`ModelSpec`. Required keys: ``schema`` (exactly
            ``"finstack_quant.curve_fit_spec/1"``); ``cohort`` (``{"mode":
            "independent", "column", "levels"}`` for one fit per declared
            level of a string column, ``{"mode": "joint", "column",
            "levels"}`` for one fit of every declared level together, or
            ``{"mode": "pooled", "label"}`` for one fit over every row);
            ``response`` (``column``, ``transform``
            ``"identity"``, and a ``unit`` label carried to the outputs
            unchanged); ``weights`` (``{"kind": "raw" |
            "effective_sample_size", "column"}``); ``terms`` (exactly one
            ``"spline"`` with ``name``, ``x``, ``basis`` ``"natural_cubic"``,
            ``knots`` ``{"kind": "fixed", "values"}``, ``scope`` and
            ``curvature`` penalties, plus any number of ``"categorical"``
            terms with ``name``, ``column``, ``unseen`` ``"error" |
            "zero"``, ``scope`` and ``ridge`` penalties; ``scope`` is
            ``"per_cohort"`` for one set of coefficients per cohort or
            ``"shared"`` for one set for every cohort of a joint fit);
            ``loss`` (``{"kind": "squared"}`` or
            ``{"kind": "huber", "multiple", "floor", "burn_in"}``, with
            ``floor`` on the fitting scale); ``search`` (``{"kind": "fixed",
            "values"}`` giving each hyperparameter a penalty names as
            ``{"scalar": x}`` or ``{"per_cohort": {cohort: x}}``, the
            latter not for a penalty of a ``"shared"`` term); and
            ``control`` (``tolerance`` and ``min_pivot`` strictly between 0
            and 1, ``max_iterations`` at least 1). No key has a default and
            an unknown key is rejected. A string is read as a string value,
            not as JSON text; use :meth:`from_json` for text.

        Raises
        ------
        ValueError
            If the mapping does not match the wire shape (a missing or
            unknown key, a wrong type, an unknown tag, a non-finite float),
            or the spec breaks a rule: an empty name; duplicate cohort levels
            or term names; no spline term or more than one; fixed knots that
            are not strictly increasing or fewer than three; a penalty kind
            its term does not take; a ``"shared"`` term under a cohort mode
            other than ``"joint"``; a hyperparameter that is negative, named
            but not supplied, or supplied but not named; per-cohort values
            whose keys are not exactly the declared cohorts, or that weight
            a penalty of a ``"shared"`` term; a Huber
            ``multiple`` or ``floor`` that is not positive; ``burn_in`` not
            below ``max_iterations``; ``max_iterations`` of zero; or a
            ``tolerance`` or ``min_pivot`` outside ``(0, 1)``.

        Examples
        --------
        >>> from finstack_quant.curve_fit import ModelSpec
        >>> ModelSpec({"schema": "finstack_quant.curve_fit_spec/1"})
        Traceback (most recent call last):
        ValueError: ...
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the canonical ``ModelSpec`` JSON that :meth:`from_json` loads.

        Returns
        -------
        str
            JSON document. Maps are written in key order, so equal specs give
            equal text.

        Raises
        ------
        ValueError
            If a value cannot be represented in JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> ModelSpec:
        """
        Strictly load a spec from JSON text.

        Parameters
        ----------
        json : str
            JSON document using schema ``finstack_quant.curve_fit_spec/1``.
            The loader limits input to 64 MiB, JSON nesting to 96 containers
            and retained diagnostics to 256 findings.

        Returns
        -------
        ModelSpec
            The loaded, checked spec.

        Raises
        ------
        ContractValidationError
            If the JSON is malformed, the ``schema`` marker is missing,
            malformed or unsupported, an unknown field is present at any
            level, or the spec breaks one of the rules the constructor lists.
            The ``report`` attribute holds the findings.
        ContractLimitExceededError
            If the input exceeds the byte or nesting-depth limit.

        Examples
        --------
        >>> from finstack_quant.curve_fit import ModelSpec
        >>> ModelSpec.from_json("{")
        Traceback (most recent call last):
        finstack_quant.portfolio.ContractValidationError: ...
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Pickle support via the JSON wire form.

        Returns
        -------
        tuple
            ``(from_json, (json,))`` reconstructor pair.

        Raises
        ------
        ValueError
            If a value cannot be represented in JSON.
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __repr__(self) -> str: ...
