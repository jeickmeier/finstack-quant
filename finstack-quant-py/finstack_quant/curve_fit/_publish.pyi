"""The published curve of a fit, and the query that reads one value from it."""

from __future__ import annotations

import datetime
from typing import Any

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.curve_fit import CurveQuery as CurveQueryInput
from finstack_quant.core.table import ArrowTable
from finstack_quant.curve_fit._spec import ModelSpec
from finstack_quant.reporting.accessors import PublishedCurvePlots

class CurveQuery:
    """
    One point to read from a :class:`PublishedCurve`.

    A query names a cohort, a position ``x`` on the curve and, for each
    categorical term whose effect is wanted, a level. It is plain data: the
    constructor checks nothing, and :meth:`PublishedCurve.value` reports what
    the curve does not hold. Queries compare equal by value.

    Parameters
    ----------
    cohort : str
        Label of the cohort to read: a level the spec declares, or the pooled
        label.
    x : float
        Where to read the curve, in the units of the spline's ``x`` column.
        It is clamped to the range of ``x`` the cohort was fitted on.
    levels : dict[str, str] | None, default None
        Level of each categorical term to add, keyed by term name. A term the
        mapping omits contributes zero, which is the weighted-average mix
        of the rows that term was fitted on, so ``None`` or an empty mapping
        asks for the base curve.

    Raises
    ------
    TypeError
        If ``cohort`` is not text, ``x`` is not a number, or ``levels`` is
        not a mapping of text to text.

    Examples
    --------
    >>> from finstack_quant.curve_fit import CurveQuery
    >>> query = CurveQuery("A", 4.0, {"currency": "EUR"})
    >>> query
    CurveQuery(cohort="A", x=4.0, levels={"currency": "EUR"})
    >>> (query.cohort, query.x, query.levels)
    ('A', 4.0, {'currency': 'EUR'})
    >>> CurveQuery("A", 4.0).levels
    {}
    """

    def __init__(self, cohort: str, x: float, levels: dict[str, str] | None = None) -> None:
        """
        Build a query from its cohort, position and levels.

        Parameters
        ----------
        cohort : str
            Label of the cohort to read: a level the spec declares, or the
            pooled label.
        x : float
            Where to read the curve, in the units of the spline's ``x``
            column. It is clamped to the range of ``x`` the cohort was fitted
            on.
        levels : dict[str, str] | None, default None
            Level of each categorical term to add, keyed by term name. A term
            the mapping omits contributes zero, so ``None`` or an empty
            mapping asks for the base curve.

        Raises
        ------
        TypeError
            If ``cohort`` is not text, ``x`` is not a number, or ``levels``
            is not a mapping of text to text.
        """
        ...

    @property
    def cohort(self) -> str:
        """
        Label of the cohort to read.

        Returns
        -------
        str
            A level the spec declares, or the pooled label.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def x(self) -> float:
        """
        Position on the curve, before it is clamped to the cohort's range.

        Returns
        -------
        float
            The position, in the units of the spline's ``x`` column.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def levels(self) -> dict[str, str]:
        """
        Level of each categorical term to add, keyed by term name.

        Returns
        -------
        dict[str, str]
            A copy of the mapping, in key order. Empty for the base curve.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact JSON that :meth:`from_json` loads.

        Returns
        -------
        str
            JSON document with the keys ``cohort``, ``x`` and ``levels``, the
            levels in key order.

        Raises
        ------
        ValueError
            If ``x`` is not finite, which JSON cannot represent.
        """
        ...

    @staticmethod
    def from_json(json: str) -> CurveQuery:
        """
        Load a query from JSON text.

        Parameters
        ----------
        json : str
            JSON document in the ``CurveQuery`` wire shape:
            ``{"cohort": ..., "x": ..., "levels": {...}}`` with all three
            keys present. An unknown key is rejected.

        Returns
        -------
        CurveQuery
            The loaded query.

        Raises
        ------
        ValueError
            If the JSON is malformed, a key is missing or unknown, or a value
            has the wrong type.

        Examples
        --------
        >>> from finstack_quant.curve_fit import CurveQuery
        >>> query = CurveQuery.from_json('{"cohort": "A", "x": 4.0, "levels": {}}')
        >>> query == CurveQuery("A", 4.0)
        True
        >>> query.to_json()
        '{"cohort":"A","x":4.0,"levels":{}}'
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
            If ``x`` is not finite, which JSON cannot represent.
        """
        ...

    def __eq__(self, other: object) -> bool: ...
    def __repr__(self) -> str: ...

class PublishedCurve(_FactoryOnly):
    """
    The curves of one fit, as served and as stored.

    A published curve lists every cohort the spec declares, in declared
    order, each with the fit's summary. A cohort that converged also carries
    its base curve, tabulated at nodes, and the effect of every level of
    every categorical term. The value embeds the spec that produced it, so it
    is read on its own: :meth:`value` never needs the training data. It is
    the persisted form of a fit, under the contract
    ``finstack_quant.curve_fit_published_curve/1``. Equal fits published with
    equal dates give equal JSON, and published curves compare equal by value.

    The nodes are every knot of the cohort (under ``support`` knots, the
    candidates it kept), plus each end of the cohort's range of ``x`` that is
    not within ``1e-6`` of the node span of a node already present.
    In exact arithmetic, natural cubic interpolation through these nodes
    reproduces the fitted spline inside the range. Outside it the curve is
    flat. A range end just beyond the merge tolerance of a knot can amplify
    rounding errors. The cohort's ``tabulation_error`` reports the largest
    sampled difference between the served and fitted base curves in the
    response's unit.

    Construct via :meth:`FittedModel.publish` or :meth:`from_json`.

    Examples
    --------
    >>> import datetime
    >>> import pandas as pd
    >>> from finstack_quant.curve_fit import CurveQuery, ModelSpec, fit
    >>> spec = ModelSpec({
    ...     "schema": "finstack_quant.curve_fit_spec/1",
    ...     "cohort": {"mode": "pooled", "label": "ALL"},
    ...     "response": {"column": "spread", "transform": "identity", "unit": "bp"},
    ...     "weights": {"kind": "raw", "column": "weight"},
    ...     "terms": [
    ...         {
    ...             "kind": "spline",
    ...             "name": "base",
    ...             "x": "duration",
    ...             "basis": "natural_cubic",
    ...             "knots": {"kind": "fixed", "values": [1.0, 5.0, 10.0]},
    ...             "scope": "per_cohort",
    ...             "penalties": [{"kind": "curvature", "weight": "lambda"}],
    ...         },
    ...         {
    ...             "kind": "categorical",
    ...             "name": "currency",
    ...             "column": "currency",
    ...             "unseen": "zero",
    ...             "scope": "per_cohort",
    ...             "penalties": [],
    ...         },
    ...     ],
    ...     "loss": {"kind": "squared"},
    ...     "search": {"kind": "fixed", "values": {"lambda": {"scalar": 1.0}}},
    ...     "control": {
    ...         "tolerance": 1e-8,
    ...         "max_iterations": 50,
    ...         "min_pivot": 1e-10,
    ...         "feasibility_tolerance": 1e-9,
    ...     },
    ...     "constraints": [],
    ... })
    >>> duration = [1.0, 2.0, 3.0, 5.0, 8.0, 10.0]
    >>> currency = ["USD", "EUR", "USD", "EUR", "USD", "EUR"]
    >>> training = pd.DataFrame({
    ...     "duration": duration,
    ...     "currency": currency,
    ...     "spread": [48.0, 58.0, 52.0, 64.0, 62.0, 74.0],
    ...     "weight": [1.0] * 6,
    ... })
    >>> curve = fit(spec, training).publish(datetime.date(2026, 6, 30))
    >>> curve
    PublishedCurve(as_of=2026-06-30, cohorts=1, published=1)
    >>> # The affine 50 + 2x fit clamps outside [1, 10].
    >>> import numpy as np
    >>> np.testing.assert_allclose(curve.value(CurveQuery("ALL", 4.0)), 58.0, atol=1e-9, rtol=0)
    >>> np.testing.assert_allclose(
    ...     curve.value({"cohort": "ALL", "x": 4.0, "levels": {"currency": "EUR"}}), 62.0, atol=1e-9, rtol=0
    ... )
    >>> np.testing.assert_allclose(curve.value(CurveQuery("ALL", 25.0)), 70.0, atol=1e-9, rtol=0)
    >>> nodes = curve.get_curve_rows().to_pandas()
    >>> nodes["cohort"].to_list()
    ['ALL', 'ALL', 'ALL']
    >>> np.testing.assert_allclose(nodes[["x", "value"]], [[1, 52], [5, 60], [10, 70]], atol=1e-9, rtol=0)
    >>> effects = curve.get_effect_rows().to_pandas()
    >>> effects[["term", "level", "unit"]].to_dict("records")
    [{'term': 'currency', 'level': 'EUR', 'unit': 'bp'}, {'term': 'currency', 'level': 'USD', 'unit': 'bp'}]
    >>> np.testing.assert_allclose(effects["value"], [4, -4], atol=1e-9, rtol=0)
    >>> (curve.as_of, curve.spec == spec, curve.cohorts[0]["summary"]["outcome"])
    (datetime.date(2026, 6, 30), True, {'status': 'converged'})
    """

    @property
    def plot(self) -> PublishedCurvePlots:
        """
        Charts of this curve.

        ``curve.plot(xlabel=..., ylabel=...)`` draws each cohort's fitted curve.
        See :class:`~finstack_quant.reporting.accessors.PublishedCurvePlots`.

        Returns
        -------
        PublishedCurvePlots
            Chart helper bound to this curve.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def as_of(self) -> datetime.date:
        """
        Date of the fitted universe.

        Returns
        -------
        datetime.date
            The date given to :meth:`FittedModel.publish`. It is a label
            carried on the curve: nothing is computed from it.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def spec(self) -> ModelSpec:
        """
        The spec the curves were fitted from.

        Returns
        -------
        ModelSpec
            A copy of the embedded spec. Reading a value takes the response
            transform, the unit label and each term's ``unseen`` policy from
            it.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def cohorts(self) -> list[dict[str, Any]]:
        """
        One entry per declared cohort, in the order the spec declares them.

        Returns
        -------
        list[dict[str, Any]]
            Each entry has the keys ``summary`` (the cohort's entry in
            :attr:`Diagnostics.cohorts`, with the label under ``cohort``) and
            ``curve``, which is ``None`` unless the cohort converged. A curve
            has ``x_min`` and ``x_max`` (the range of ``x`` the cohort was
            fitted on, outside which the curve is flat); ``nodes`` (a list of
            ``{"x": ..., "value": ...}`` in ascending ``x``, the base curve
            in the response's unit at the weighted-average mix of the rows
            each categorical term was fitted on; a node outside the range is an
            interpolation node only); and ``effects`` (a list of
            ``{"term": ..., "level": ..., "value": ...}`` in term order and
            then level order, each level's offset from the base curve on the
            fitting scale).

        Raises
        ------
        ValueError
            If a value cannot be converted, which a curve built by a fit or
            loaded by :meth:`from_json` does not cause.
        """
        ...

    @property
    def shared_degrees_of_freedom(self) -> float | None:
        """
        Degrees of freedom of a joint fit that lie on its shared terms.

        The number :attr:`Diagnostics.shared_degrees_of_freedom` reported for
        the fit, carried on the curve because it belongs to no cohort's
        summary. It is a diagnostic: reading a value does not use it.

        Returns
        -------
        float | None
            The shared part of the fit's effective degrees of freedom, zero
            when the spec shares no term. ``None`` unless the cohort mode is
            ``joint`` and the fit converged.

        Raises
        ------
        ValueError
            If the value cannot be converted, which a curve built by a fit or
            loaded by :meth:`from_json` does not cause.
        """
        ...

    @property
    def constraints(self) -> list[dict[str, Any]]:
        """
        Whether the fit was held to each comparison of the spec's constraints.

        Each entry is the comparison's entry in :attr:`Diagnostics.constraints`
        without its grid rows, carried on the curve so that a reader of the
        stored curve knows which comparisons the curves were held to and which
        were skipped. It is a diagnostic: reading a value does not use it.

        Returns
        -------
        list[dict[str, Any]]
            One entry per plain comparison of the spec's constraints, in
            declared order, with each ladder replaced by the comparisons it
            stands for; empty when the spec has no constraint. Each entry has
            the keys ``comparison`` (the comparison itself: ``name``, ``high``,
            ``low``, ``grid``, ``relation`` and ``gap``), ``outcome``
            (``{"status": "enforced"}``, or ``{"status": "skipped", "reason":
            ...}`` with the reason ``"cohort_not_fitted"``, ``"unseen_level"``
            or ``"empty_grid"``) and ``max_violation``. This is the largest
            miss of the served curves on the fitting scale, measured on a
            finer grid over the union of the two ranges under ``"ge"`` and
            as an absolute difference at the comparison's own pairs under
            ``"eq"``. It can exceed the solver's feasibility tolerance even
            at a grid point due to interpolation error. It is ``None`` for
            a skipped comparison. A comparison requires local observations
            of every named level, even for shared effects.

        Raises
        ------
        ValueError
            If a value cannot be converted, which a curve built by a fit or
            loaded by :meth:`from_json` does not cause.
        """
        ...

    def value(self, query: CurveQueryInput) -> float:
        """
        Read the curve at one point, in the response's own unit.

        The cohort's base curve is read at ``x``, clamped to the range of
        ``x`` the cohort was fitted on, by natural cubic interpolation
        through the nodes. The effect of each level the query names is
        added, and the result is taken back to the response's scale. A
        shared term includes levels observed in any fitted cohort.
        Interpolation through the published nodes can differ numerically
        from :meth:`FittedModel.predict`, which uses the fitted coefficients.

        Every call rebuilds the interpolation from the cohort's nodes, at a
        cost that grows with the cube of the node count: about a microsecond
        for ten nodes and a tenth of a millisecond for sixty.

        Parameters
        ----------
        query : CurveQuery | dict
            The point to read: a :class:`CurveQuery`, or its wire dict
            ``{"cohort": ..., "x": ..., "levels": {...}}`` with all three
            keys present. A term the levels omit contributes zero, so the
            value is at the weighted-average mix of the rows that term was
            fitted on. A level the cohort's curve lists no effect for
            contributes zero when its term's ``unseen`` policy is
            ``"zero"``.

        Returns
        -------
        float
            The curve's value, in the response's unit.

        Raises
        ------
        KeyError
            If the curve lists no cohort of that label; the query names a
            term that is not a categorical term of the spec; or it names a
            level the cohort's curve lists no effect for, in a term whose
            ``unseen`` policy is ``"error"``.
        ValueError
            If ``x`` is not finite; the cohort is listed without a curve
            because it did not converge, with its outcome in the message; or
            ``query`` is a dict that is not in the ``CurveQuery`` wire shape.
        TypeError
            If ``query`` is neither a :class:`CurveQuery` nor a value JSON
            can represent.

        Examples
        --------
        >>> import pandas as pd
        >>> from finstack_quant.curve_fit import CurveQuery, ModelSpec, fit
        >>> spec = ModelSpec({
        ...     "schema": "finstack_quant.curve_fit_spec/1",
        ...     "cohort": {"mode": "independent", "column": "rating", "levels": ["A", "BBB"]},
        ...     "response": {"column": "spread", "transform": "identity", "unit": "bp"},
        ...     "weights": {"kind": "raw", "column": "weight"},
        ...     "terms": [
        ...         {
        ...             "kind": "spline",
        ...             "name": "base",
        ...             "x": "duration",
        ...             "basis": "natural_cubic",
        ...             "knots": {"kind": "fixed", "values": [1.0, 5.0, 10.0]},
        ...             "scope": "per_cohort",
        ...             "penalties": [{"kind": "curvature", "weight": "lambda"}],
        ...         }
        ...     ],
        ...     "loss": {"kind": "squared"},
        ...     "search": {"kind": "fixed", "values": {"lambda": {"scalar": 1.0}}},
        ...     "control": {
        ...         "tolerance": 1e-8,
        ...         "max_iterations": 50,
        ...         "min_pivot": 1e-10,
        ...         "feasibility_tolerance": 1e-9,
        ...     },
        ...     "constraints": [],
        ... })
        >>> duration = [1.0, 2.0, 3.0, 5.0, 8.0, 10.0]
        >>> training = pd.DataFrame({
        ...     "rating": ["A"] * 6,
        ...     "duration": duration,
        ...     "spread": [52.0, 54.0, 56.0, 60.0, 66.0, 70.0],
        ...     "weight": [1.0] * 6,
        ... })
        >>> curve = fit(spec, training).publish("2026-06-30")
        >>> # The affine 50 + 2x fit clamps outside [1, 10].
        >>> import numpy as np
        >>> np.testing.assert_allclose(curve.value(CurveQuery("A", 0.0)), 52.0, atol=1e-9, rtol=0)
        >>> curve.value(CurveQuery("BBB", 4.0))
        Traceback (most recent call last):
        ValueError: ...
        >>> curve.value(CurveQuery("CCC", 4.0))
        Traceback (most recent call last):
        KeyError: ...
        """
        ...

    def get_curve_rows(self) -> ArrowTable:
        """
        Return every node of every published cohort as rows.

        The rows are a view for stores that keep rows. They do not hold the
        range of ``x``, the transform or the ``unseen`` policies, so a
        :class:`PublishedCurve` is not rebuilt from them: store
        :meth:`to_json` for that.

        Returns
        -------
        ArrowTable
            Columns ``cohort`` (text), ``x`` and ``value`` (floats, the value
            in the response's unit), in cohort order and then ascending
            ``x``. A cohort that did not converge has no rows.

        Raises
        ------
        ValueError
            If the table cannot be assembled, which a curve built by a fit
            or loaded by :meth:`from_json` does not cause.
        """
        ...

    def get_effect_rows(self) -> ArrowTable:
        """
        Return every categorical effect of every published cohort as rows.

        Returns
        -------
        ArrowTable
            Columns ``cohort``, ``term`` and ``level`` (text), ``value``
            (float, the level's offset from the base curve on the fitting
            scale) and ``unit`` (text, the response's unit label on every
            row), in cohort order, then term order, then level order. A
            cohort that did not converge has no rows, and a spec with no
            categorical term gives an empty table.

        Raises
        ------
        ValueError
            If the table cannot be assembled, which a curve built by a fit
            or loaded by :meth:`from_json` does not cause.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the canonical JSON that :meth:`from_json` loads.

        Returns
        -------
        str
            JSON document with the keys ``schema``, ``as_of`` (an ISO
            ``YYYY-MM-DD`` date), ``spec``, ``cohorts``,
            ``shared_degrees_of_freedom`` and ``constraints``. Maps are written
            in key order and floats in their shortest exact form, so equal
            curves give equal text and loading it gives an equal curve.

        Raises
        ------
        ValueError
            If a value cannot be represented in JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> PublishedCurve:
        """
        Strictly load a published curve from JSON text.

        Parameters
        ----------
        json : str
            JSON document using schema
            ``finstack_quant.curve_fit_published_curve/1``. The loader limits
            input to 64 MiB, JSON nesting to 96 containers and retained
            diagnostics to 256 findings.

        Returns
        -------
        PublishedCurve
            The loaded, checked curve.

        Raises
        ------
        ContractValidationError
            If the JSON is malformed; the ``schema`` marker is missing,
            malformed or unsupported; an unknown field is present at any
            level; or the value is not one a fit can have published: the
            embedded spec breaks one of its rules, the cohorts are not the
            spec's declared cohorts in declared order, a cohort has a curve
            without having converged or has converged without a curve, a
            range is not finite with ``x_min`` below ``x_max``, a curve has
            fewer than three nodes or nodes that are not finite and strictly
            ascending in ``x``, or an effect names no categorical term of
            the spec, has an empty level or a non-finite value, or is out of
            term and level order. The ``report`` attribute holds the
            findings.
        ContractLimitExceededError
            If the input exceeds the byte or nesting-depth limit.

        Examples
        --------
        >>> import pandas as pd
        >>> from finstack_quant.curve_fit import ModelSpec, PublishedCurve, fit
        >>> spec = ModelSpec({
        ...     "schema": "finstack_quant.curve_fit_spec/1",
        ...     "cohort": {"mode": "pooled", "label": "ALL"},
        ...     "response": {"column": "spread", "transform": "identity", "unit": "bp"},
        ...     "weights": {"kind": "raw", "column": "weight"},
        ...     "terms": [
        ...         {
        ...             "kind": "spline",
        ...             "name": "base",
        ...             "x": "duration",
        ...             "basis": "natural_cubic",
        ...             "knots": {"kind": "fixed", "values": [1.0, 5.0, 10.0]},
        ...             "scope": "per_cohort",
        ...             "penalties": [{"kind": "curvature", "weight": "lambda"}],
        ...         }
        ...     ],
        ...     "loss": {"kind": "squared"},
        ...     "search": {"kind": "fixed", "values": {"lambda": {"scalar": 1.0}}},
        ...     "control": {
        ...         "tolerance": 1e-8,
        ...         "max_iterations": 50,
        ...         "min_pivot": 1e-10,
        ...         "feasibility_tolerance": 1e-9,
        ...     },
        ...     "constraints": [],
        ... })
        >>> duration = [1.0, 2.0, 3.0, 5.0, 8.0, 10.0]
        >>> training = pd.DataFrame({
        ...     "duration": duration,
        ...     "spread": [52.0, 54.0, 56.0, 60.0, 66.0, 70.0],
        ...     "weight": [1.0] * 6,
        ... })
        >>> curve = fit(spec, training).publish("2026-06-30")
        >>> loaded = PublishedCurve.from_json(curve.to_json())
        >>> loaded == curve
        True
        >>> loaded.to_json() == curve.to_json()
        True
        >>> PublishedCurve.from_json("{")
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
