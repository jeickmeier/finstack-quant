"""The declarative model specification of a curve fit."""

from __future__ import annotations

from typing import Any

from finstack_quant._wire.curve_fit import ModelSpec as ModelSpecInput

class ModelSpec:
    """
    A penalized additive curve model, stated as data.

    One spec describes one fit path: the cohorts, the response column and its
    unit label, the weight scheme, the additive terms with their penalties,
    the loss, the hyperparameter values, the solve controls and the
    constraints the fitted curves are held to. Equal specs serialize to equal
    JSON, and two specs compare equal exactly when every field does.

    The spline's ``knots`` are ``{"kind": "fixed", "values"}``, the same
    knots for every cohort, or ``{"kind": "support", "candidates",
    "min_count"}``, which chooses them for each cohort from where its
    training rows lie. Each candidate owns the cell of ``x`` from the
    midpoint with the candidate below it up to, not including, the midpoint
    with the one above; the first and last cells are open-ended. A cohort
    keeps a candidate that lies inside the range of ``x`` of its rows, ends
    included, and whose cell holds at least ``min_count`` of its rows,
    counted as rows whatever their weights. A cohort that keeps fewer than
    three is ``unidentified`` with the check ``"knots"``. Support knots need
    the scope ``"per_cohort"``.
    A tie at a rounded midpoint goes to the upper candidate. A midpoint
    rounded onto the lower candidate moves to the next binary64 value
    so that each candidate retains its own coordinate.

    A constraint is an order, a bound or a pin on the fitting scale. It
    compares two hypothetical observations, never coefficients. Each side is
    ``{"kind": "row", "cohort", "effects"}``, a cohort with the way every
    categorical term enters, or ``{"kind": "constant", "value"}``. An effect
    is ``{"kind": "average", "term"}`` (the term contributes zero, which is
    the cohort's own weighted-average mix), ``{"kind": "level", "term",
    "level"}`` (one level) or ``{"kind": "mix", "term", "shares"}`` (shares
    of levels that sum to one). Two cohorts with different mixes are not
    compared like for like at ``average``; a level or a mix is the same
    hypothetical observation on both.

    The ``grid`` of a constraint names the spline's ``x`` column, its
    ``points`` and its ``pairing``. Points are ``{"kind": "fixed",
    "values"}`` or ``{"kind": "stepped", "over": "overlap" | "union",
    "step"}``; a stepped grid is built from the data, over the overlap or the
    union of the two sides' supported ranges: both ends of the span, each end
    of a side's range and each knot of either side's cohort inside it, and a
    point every ``step`` from the lower end, without a point closer than ``1e-6`` of the span to
    one already taken. Pairing ``"same"`` reads both sides at each
    point. Pairing ``"consecutive"`` reads the high side at each point and
    the low side at the point before it, which with one template on both
    sides and a gap of zero asks for a curve that does not fall. A side is
    read as it is served: past the end of its cohort's supported range it is
    flat.

    ``{"kind": "compare", "name", "high", "low", "grid", "relation", "gap"}``
    asks that ``high - low`` be at least ``gap`` (``relation`` ``"ge"``) or
    equal to it (``"eq"``) at every grid point. ``{"kind": "ordered_ladder",
    "name", "across", "within", "others", "grid", "gap"}`` stands for the
    ``"ge"`` comparisons of an order across the cohorts in ``across`` and,
    inside each, across the levels of one categorical term (``within``:
    ``{"term", "levels"}``, or ``None`` for cohorts only), both lists lowest
    first: each level against the one before it, and the lowest level of
    each cohort against the highest level of the cohort before. ``others``
    states every other categorical term for both sides. A constraint holds
    at its grid points only.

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
    ...     "control": {
    ...         "tolerance": 1e-8,
    ...         "max_iterations": 400,
    ...         "min_pivot": 1e-10,
    ...         "feasibility_tolerance": 1e-9,
    ...     },
    ...     "constraints": [
    ...         {
    ...             "kind": "compare",
    ...             "name": "a_not_negative",
    ...             "high": {
    ...                 "kind": "row",
    ...                 "cohort": "A",
    ...                 "effects": [{"kind": "average", "term": "currency"}],
    ...             },
    ...             "low": {"kind": "constant", "value": 0.0},
    ...             "grid": {
    ...                 "column": "duration",
    ...                 "points": {"kind": "stepped", "over": "overlap", "step": 0.5},
    ...                 "pairing": "same",
    ...             },
    ...             "relation": "ge",
    ...             "gap": 0.0,
    ...         }
    ...     ],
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
            ``knots`` ``{"kind": "fixed", "values"}`` or ``{"kind":
            "support", "candidates", "min_count"}``, ``scope`` and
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
            latter not for a penalty of a ``"shared"`` term);
            ``control`` (``tolerance`` and ``min_pivot`` strictly between 0
            and 1, ``max_iterations`` at least 1, and
            ``feasibility_tolerance``, the positive amount on the fitting
            scale within which a constraint row counts as satisfied and as
            binding; it is absolute, and cannot sit below the rounding of
            the fitted values); and ``constraints`` (a list of ``"compare"``
            and ``"ordered_ladder"`` items as the class describes, empty for
            none). No key has a default, except that a ladder's ``within``
            takes ``None``, and an unknown key is rejected. A string is read
            as a string value, not as JSON text; use :meth:`from_json` for
            text.

        Raises
        ------
        ValueError
            If the mapping does not match the wire shape (a missing or
            unknown key, a wrong type, an unknown tag, a non-finite float),
            or the spec breaks a rule: an empty name; duplicate cohort levels
            or term names; no spline term or more than one; fixed or
            candidate knots that are not strictly increasing or fewer than
            three; a ``min_count`` of zero; support knots on a ``"shared"``
            spline; a penalty kind its term does not take; a ``"shared"`` term under a cohort mode
            other than ``"joint"``; a hyperparameter that is negative, named
            but not supplied, or supplied but not named; per-cohort values
            whose keys are not exactly the declared cohorts, or that weight
            a penalty of a ``"shared"`` term; a Huber
            ``multiple`` or ``floor`` that is not positive; ``burn_in`` not
            below ``max_iterations``; ``max_iterations`` of zero; a
            ``tolerance`` or ``min_pivot`` outside ``(0, 1)``; a
            ``feasibility_tolerance`` that is not positive; or a constraint
            with an empty or repeated name, two constant sides, a cohort the
            spec does not declare, two different cohorts under a cohort mode
            other than ``"joint"``, a template or ladder that does not state
            every categorical term exactly once, an empty level, shares that
            are negative or do not sum to one within ``1e-9``, a grid column
            that is not the spline's ``x``, fixed points that are not
            strictly increasing or are fewer than the pairing needs, a step
            that is not positive, or a ladder that repeats a cohort or a
            level or orders nothing.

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
