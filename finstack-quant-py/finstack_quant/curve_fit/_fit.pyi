"""Fitting a model spec to a table: ``fit``, the fitted model and its diagnostics."""

from __future__ import annotations

import datetime
from typing import Any

import pandas as pd
import polars as pl

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable
from finstack_quant.curve_fit._publish import PublishedCurve
from finstack_quant.curve_fit._spec import ModelSpec
from finstack_quant.reporting.accessors import DiagnosticsPlots

class Diagnostics(_FactoryOnly):
    """
    What a fit recorded about each declared cohort and each constraint.

    One summary per cohort the spec declares, in declared order, whether or
    not the cohort was fitted, and one per comparison of the spec's
    constraints. What the data of one cohort cannot support is
    an outcome here, not an exception: a cohort with no rows, a cohort the
    data cannot identify and a cohort that ran out of iterations are each
    reported, and the other cohorts are fitted as usual. Under the ``joint``
    cohort mode the cohorts with enough data share one solve, so a rejected
    pivot or an exhausted iteration budget is the outcome of all of them; a
    cohort with no rows, with fewer than two distinct ``x``, or whose rows
    support fewer than three candidate knots is left out of that solve and
    reported on its own. Diagnostics compare equal by
    value.

    Construct via :meth:`FittedModel.get_diagnostics` or :meth:`from_json`.

    Examples
    --------
    >>> import json
    >>> from finstack_quant.curve_fit import Diagnostics
    >>> diagnostics = Diagnostics.from_json(
    ...     json.dumps({
    ...         "cohorts": [
    ...             {
    ...                 "cohort": "BB",
    ...                 "outcome": {"status": "no_data"},
    ...                 "observations": 0,
    ...                 "weight_sum": 0.0,
    ...                 "effective_sample_size": 0.0,
    ...                 "knots": [],
    ...                 "iterations": 0,
    ...                 "degrees_of_freedom": None,
    ...                 "binding_rows": None,
    ...                 "scale": None,
    ...                 "threshold": None,
    ...                 "min_pivot": None,
    ...                 "min_curve_value": None,
    ...                 "tabulation_error": None,
    ...             }
    ...         ],
    ...         "shared_degrees_of_freedom": None,
    ...         "constraints": [],
    ...     })
    ... )
    >>> diagnostics.cohorts[0]["outcome"]
    {'status': 'no_data'}
    >>> diagnostics.shared_degrees_of_freedom is None
    True
    >>> diagnostics.constraints
    []
    >>> diagnostics == Diagnostics.from_json(diagnostics.to_json())
    True
    """

    @property
    def plot(self) -> DiagnosticsPlots:
        """
        Charts of this fit.

        ``diagnostics.plot()`` compares row counts with effective sample sizes.
        See :class:`~finstack_quant.reporting.accessors.DiagnosticsPlots`.

        Returns
        -------
        DiagnosticsPlots
            Chart helper bound to this fit.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def cohorts(self) -> list[dict[str, Any]]:
        """
        One summary per declared cohort, in the order the spec declares them.

        Returns
        -------
        list[dict[str, Any]]
            Each summary has the keys ``cohort`` (the declared level, or the
            pooled label); ``outcome`` (``{"status": "converged"}``,
            ``{"status": "not_converged"}`` when the iteration budget ran
            out, ``{"status": "unidentified", "check": "distinct_x" |
            "knots" | "pivot"}`` when the data cannot identify the
            coefficients (``"distinct_x"``: fewer than two distinct ``x``;
            ``"knots"``: under ``support`` knots, the rows support fewer
            than three candidates; ``"pivot"``: a solve was rejected),
            ``{"status": "no_data"}``, or ``{"status": "solve_failed",
            "failure": "stopped" | "row_outside_tolerance"}`` when the fit
            without the constraints converged and the solve under them gave
            no fit that holds every constraint row within
            ``control.feasibility_tolerance`` (``"stopped"``: the solver
            ended without a fit and without a proof that the constraints
            cannot hold; ``"row_outside_tolerance"``: its fit left a row
            outside the tolerance, which is absolute and can be below what
            the arithmetic resolves); a cohort with that outcome is not
            predicted or published, the comparisons that name it are
            skipped, and in a joint fit every fitted cohort has it);
            ``observations`` (training rows);
            ``weight_sum`` (sum of the weight column as given);
            ``effective_sample_size`` (Kish ``(sum w)^2 / sum w^2``, zero for
            no rows); ``knots`` (the knots the cohort's rows give its
            spline, ascending: the spec's ``fixed`` knots as they are, or
            the ``support`` candidates the rows support, of which fewer
            than three is the outcome ``unidentified`` with the check
            ``"knots"``; empty for a cohort with no rows);
            ``iterations`` (reweighted solves run; zero under
            squared loss; the cohorts of a joint fit report the one count of
            their shared solve); ``degrees_of_freedom`` (effective degrees of
            freedom, ``None`` unless converged; in a joint fit the part on
            the cohort's own coefficients, with the coefficients of shared
            terms counted in :attr:`shared_degrees_of_freedom`; it does not
            subtract binding constraint rows, so it overstates the freedom
            of a fit that has any); ``binding_rows`` (the number of
            constraint rows that bind at the fit of the cohort's problem:
            its own fit, or the one fit of a joint spec, whose cohorts all
            report the same count; zero when the spec has no constraint;
            ``None`` unless converged); ``scale`` and
            ``threshold``
            (the Huber residual scale, 1.4826 times the weighted median
            absolute deviation, and the threshold set from it, both on the
            fitting scale; ``None`` under squared loss and for a cohort
            whose first solve was rejected); ``min_pivot`` (the smallest
            Cholesky pivot of the penalized matrix scaled to a unit
            diagonal, over every solve; for an unidentified cohort the pivot
            that failed; the cohorts of a joint fit report the pivot of
            their one matrix; ``None`` for a cohort that was not solved);
            ``min_curve_value`` (the smallest value of the served base curve
            over the check grid, which cuts every interval between two
            neighboring nodes of the published curve into eight equal steps,
            in the response's unit; a negative value flags a curve that goes
            below zero); and ``tabulation_error`` (the largest absolute
            difference over the same grid between the served base curve and
            the fitted one, in the response's unit; rounding error unless a
            range end lies just outside the merge tolerance of a knot). The
            last two are ``None`` unless the cohort converged.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def shared_degrees_of_freedom(self) -> float | None:
        """
        Degrees of freedom of a joint fit that lie on its shared terms.

        A joint fit has one coefficient vector. Each cohort's
        ``degrees_of_freedom`` counts the coefficients of its own
        ``per_cohort`` terms; this number counts the coefficients of the
        ``shared`` terms, which no cohort owns. Together they add up to the
        effective degrees of freedom of the whole fit.

        Returns
        -------
        float | None
            The shared part, zero when the spec shares no term. ``None``
            unless the cohort mode is ``joint`` and the fit converged.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def constraints(self) -> list[dict[str, Any]]:
        """
        What each comparison of the spec's constraints came to.

        One summary per plain comparison, in the order the spec declares its
        constraints, with every ladder replaced by the comparisons it stands
        for, each under the ladder's name. A comparison that could not be
        made is listed as skipped with its reason; it is never dropped
        silently and never raised.

        Returns
        -------
        list[dict[str, Any]]
            Empty when the spec has no constraint. Each summary includes
            ``comparison``, ``outcome``, ``rows`` and ``max_violation``. The
            comparison uses the spec's wire fields ``name``, ``high``, ``low``,
            ``grid``, ``relation`` and ``gap``.

            The outcome is ``{"status": "enforced"}`` when the comparison
            supplied rows, otherwise ``{"status": "skipped", "reason": ...}``.
            The reason is ``"cohort_not_fitted"`` when a named cohort has no
            converged fit. A level absent from its cohort's own observations
            gives ``"unseen_level"`` under either ``unseen`` policy. This
            includes shared terms and levels with zero share in a mix.
            A grid without a pair gives ``"empty_grid"``.
            The overlap may be empty, and ``"consecutive"`` needs two points
            or more.

            ``rows`` is empty when skipped. Each grid row reports
            ``high_x`` and ``low_x`` in the units of the spline's ``x``
            column. Its ``slack`` is ``high - low - gap`` on the fitting
            scale. The ``binding`` flag is true when the slack is within
            ``control.feasibility_tolerance`` of zero and the row has a
            nonzero coefficient. Reading the same template twice at the same
            clamped point leaves no such coefficient. The Lagrange
            ``multiplier`` uses the final solve's weights. It is zero for
            a nonbinding row and can be nonunique for dependent binding
            rows, as on a grid denser than the spline.

            The largest amount by which the served curves miss
            the comparison on the fitting scale is ``max_violation``,
            ``None`` when skipped. Under ``"ge"`` it is measured on a finer
            grid containing the comparison's own points and both ends of
            each side's supported range. Each interval is cut into eight
            equal steps. Under the ``"consecutive"`` pairing, neighboring
            points are compared with an eighth of the gap. This shows
            what the grid misses between points and beyond its ends.
            Under ``"eq"`` the largest absolute miss is measured at the
            comparison's own pairs only. The solver checks its row slacks
            before tabulation. Interpolation through the published nodes
            can give a miss above the feasibility tolerance even at a grid
            point, particularly near the node merge threshold.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def get_cohort_rows(self) -> ArrowTable:
        """
        Return one row per declared cohort, in declared order.

        Returns
        -------
        ArrowTable
            Columns ``cohort`` and ``status`` (text: ``"converged"``,
            ``"not_converged"``, ``"unidentified"``, ``"no_data"`` or
            ``"solve_failed"``); ``check`` (the failed identifiability check
            of an unidentified cohort, ``"distinct_x"``, ``"knots"`` or
            ``"pivot"``, else null); ``failure`` (``"stopped"`` or
            ``"row_outside_tolerance"`` for a solve that failed, else null);
            ``observations`` (integer); ``weight_sum`` and
            ``effective_sample_size`` (floats); ``knots`` (the cohort's knots
            as comma-separated text, ascending, empty for a cohort with no
            rows); ``iterations`` (integer); and the nullable
            ``degrees_of_freedom``, ``binding_rows``, ``scale``,
            ``threshold``, ``min_pivot``, ``min_curve_value`` and
            ``tabulation_error`` of :attr:`cohorts`.

        Raises
        ------
        ValueError
            If the table cannot be assembled, which diagnostics from a fit
            or from :meth:`from_json` do not cause.

        Examples
        --------
        >>> import json
        >>> from finstack_quant.curve_fit import Diagnostics
        >>> cohort = {
        ...     "cohort": "BB",
        ...     "outcome": {"status": "unidentified", "check": "distinct_x"},
        ...     "observations": 3,
        ...     "weight_sum": 3.0,
        ...     "effective_sample_size": 3.0,
        ...     "knots": [1.0, 3.0, 6.0],
        ...     "iterations": 0,
        ...     "degrees_of_freedom": None,
        ...     "binding_rows": None,
        ...     "scale": None,
        ...     "threshold": None,
        ...     "min_pivot": None,
        ...     "min_curve_value": None,
        ...     "tabulation_error": None,
        ... }
        >>> diagnostics = Diagnostics.from_json(
        ...     json.dumps({"cohorts": [cohort], "shared_degrees_of_freedom": None, "constraints": []})
        ... )
        >>> diagnostics.get_cohort_rows().to_pandas()[["cohort", "status", "check", "knots"]].values.tolist()
        [['BB', 'unidentified', 'distinct_x', '1, 3, 6']]
        """
        ...

    def get_constraint_rows(self) -> ArrowTable:
        """
        Return one row per comparison of the spec's constraints.

        The rows follow :attr:`constraints`: declared order, with every
        ladder replaced by the comparisons it stands for.

        Returns
        -------
        ArrowTable
            Columns ``name`` (text); ``high`` and ``low`` (the cohort each
            side reads, null for a constant side); ``relation`` (``"ge"`` or
            ``"eq"``); ``gap`` (float, on the fitting scale); ``status``
            (``"enforced"`` or ``"skipped"``); ``reason`` (``"cohort_not_fitted"``,
            ``"unseen_level"`` or ``"empty_grid"`` for a skipped comparison,
            else null); ``grid_points`` and ``binding_points`` (integers: the
            comparison's grid rows and how many of them bind); and
            ``max_violation`` (float on the fitting scale, null when
            skipped). An empty table when the spec has no constraint.

        Raises
        ------
        ValueError
            If the table cannot be assembled, which diagnostics from a fit
            or from :meth:`from_json` do not cause.

        Examples
        --------
        >>> from finstack_quant.curve_fit import Diagnostics
        >>> empty = Diagnostics.from_json('{"cohorts": [], "shared_degrees_of_freedom": null, "constraints": []}')
        >>> empty.get_constraint_rows().num_rows
        0
        """
        ...

    def get_constraint_grid_rows(self) -> ArrowTable:
        """
        Return every grid row of every comparison of the spec's constraints.

        Returns
        -------
        ArrowTable
            Columns ``name`` (text); ``high`` and ``low`` (the cohort each
            side reads, null for a constant side); ``high_x`` and ``low_x``
            (floats: where each side is read, in the units of the spline's
            ``x``); ``slack`` (``high - low - gap`` on the fitting scale);
            ``binding`` (boolean) and ``multiplier`` (float), in comparison
            order and then grid order. A skipped comparison has no rows.

        Raises
        ------
        ValueError
            If the table cannot be assembled, which diagnostics from a fit
            or from :meth:`from_json` do not cause.

        Examples
        --------
        >>> from finstack_quant.curve_fit import Diagnostics
        >>> empty = Diagnostics.from_json('{"cohorts": [], "shared_degrees_of_freedom": null, "constraints": []}')
        >>> empty.get_constraint_grid_rows().column_names()
        ['name', 'high', 'low', 'high_x', 'low_x', 'slack', 'binding', 'multiplier']
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact JSON that :meth:`from_json` loads.

        Returns
        -------
        str
            JSON document with the keys ``cohorts``,
            ``shared_degrees_of_freedom`` and ``constraints``.

        Raises
        ------
        ValueError
            If a value cannot be represented in JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> Diagnostics:
        """
        Load diagnostics from JSON text.

        Parameters
        ----------
        json : str
            JSON document in the ``Diagnostics`` wire shape: ``{"cohorts":
            [...], "shared_degrees_of_freedom": ..., "constraints": [...]}``
            with every key of each summary present. An unknown key is
            rejected.

        Returns
        -------
        Diagnostics
            The loaded diagnostics.

        Raises
        ------
        ValueError
            If the JSON is malformed, a key is missing or unknown, or a
            value has the wrong type.

        Examples
        --------
        >>> from finstack_quant.curve_fit import Diagnostics
        >>> Diagnostics.from_json('{"cohorts": [], "constraints": []}').cohorts
        []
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

class FittedModel(_FactoryOnly):
    """
    A spec fitted to a table.

    Holds, for every cohort that converged, the prepared terms and the
    coefficients, and for every declared cohort its diagnostics. It predicts
    rows of a converged cohort. It is an in-memory result: it has no wire
    form, is not picklable and does not compare by value. :meth:`publish`
    gives the form that is stored and served.

    Construct via :func:`fit`.

    Examples
    --------
    >>> import pandas as pd
    >>> from finstack_quant.curve_fit import ModelSpec, fit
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
    >>> model = fit(spec, training)
    >>> model
    FittedModel(cohorts=1, converged=1)
    >>> # The affine 50 + 2x fit clamps outside [1, 10].
    >>> import numpy as np
    >>> np.testing.assert_allclose(
    ...     model.predict(pd.DataFrame({"duration": [4.0, 12.0]})), [58.0, 70.0], atol=1e-9, rtol=0
    ... )
    """

    def predict(self, data: pd.DataFrame | pl.DataFrame | Any) -> list[float]:
        """
        Predict one value per row, on the response's own scale.

        Each row is predicted from its own cohort's fit: the spline at the
        row's ``x``, clamped to the range of ``x`` the cohort was fitted on,
        plus the effect of the row's level in each categorical term. A level
        the term's training rows did not hold (the cohort's own rows, or the
        rows of every fitted cohort for a ``"shared"`` term) contributes
        zero when the term's ``unseen`` policy is ``"zero"``.

        Parameters
        ----------
        data : pd.DataFrame | pl.DataFrame | Any
            Rows to predict: a pandas DataFrame, a Polars DataFrame or an
            Arrow table. The cohort column (when cohorts are independent or
            joint), the spline's ``x`` and each categorical's column are
            read, each
            converted as :func:`fit` converts it. The response and weight
            columns are not needed and are not converted when present, and
            other columns are ignored.

        Returns
        -------
        list[float]
            One prediction per row of ``data``, in row order, in the
            response's unit.

        Raises
        ------
        TypeError
            If ``data`` is not a data frame or Arrow table, or a column the
            prediction reads holds neither numbers nor text.
        ValueError
            If a column is absent or has the wrong type; a value is missing,
            non-finite, an empty level or an undeclared cohort; a row's
            cohort has no converged fit; or a row holds a level its term did
            not see in training and the term's ``unseen`` policy is
            ``"error"``.
            The message names the column and the first offending row,
            counted from zero.

        Examples
        --------
        >>> import polars as pl
        >>> from finstack_quant.curve_fit import ModelSpec, fit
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
        >>> training = pl.DataFrame({
        ...     "duration": duration,
        ...     "spread": [52.0, 54.0, 56.0, 60.0, 66.0, 70.0],
        ...     "weight": [1.0] * 6,
        ... })
        >>> model = fit(spec, training)
        >>> # The affine 50 + 2x fit clamps outside [1, 10].
        >>> import numpy as np
        >>> np.testing.assert_allclose(
        ...     model.predict(pl.DataFrame({"duration": [0.0, 4.0]})), [52.0, 58.0], atol=1e-9, rtol=0
        ... )
        """
        ...

    def get_diagnostics(self) -> Diagnostics:
        """
        Return what the fit recorded about each declared cohort.

        Returns
        -------
        Diagnostics
            One summary per declared cohort, in declared order.

        Notes
        -----
        This accessor does not raise.

        Examples
        --------
        >>> import pandas as pd
        >>> from finstack_quant.curve_fit import ModelSpec, fit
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
        >>> summaries = fit(spec, training).get_diagnostics().cohorts
        >>> [(summary["cohort"], summary["outcome"]["status"]) for summary in summaries]
        [('A', 'converged'), ('BBB', 'no_data')]
        """
        ...

    def publish(self, as_of: datetime.date | str) -> PublishedCurve:
        """
        Publish the fit: the form that is stored and served.

        The result lists every declared cohort in declared order with its
        summary, and carries the tabulated curve and the categorical effects
        of each cohort that converged. It embeds the spec, so it is read and
        stored on its own. Equal fits published with equal dates give equal
        JSON.

        Parameters
        ----------
        as_of : datetime.date | str
            Date of the fitted universe: a ``datetime.date``, another object
            with ``year``, ``month`` and ``day`` (a ``datetime.datetime`` or
            ``pandas.Timestamp``, whose time and zone are dropped), or an ISO
            ``YYYY-MM-DD`` string. It is a label carried on the curve:
            nothing is computed from it.

        Returns
        -------
        PublishedCurve
            The published curve.

        Raises
        ------
        TypeError
            If ``as_of`` is not date-like.
        ValueError
            If ``as_of`` is a string that is not an ISO date, or a missing
            timestamp.

        Examples
        --------
        >>> import datetime
        >>> import pandas as pd
        >>> from finstack_quant.curve_fit import ModelSpec, fit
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
        >>> curve = fit(spec, training).publish(datetime.date(2026, 6, 30))
        >>> curve
        PublishedCurve(as_of=2026-06-30, cohorts=1, published=1)
        >>> [node["x"] for node in curve.cohorts[0]["curve"]["nodes"]]
        [1.0, 5.0, 10.0]
        """
        ...

    def __repr__(self) -> str: ...

def fit(spec: ModelSpec, data: pd.DataFrame | pl.DataFrame | Any) -> FittedModel:
    """
    Fit a model spec to a table.

    The whole table is checked before any cohort is fitted. The fit is a
    deterministic function of the rows as given, row order included. Nothing
    is dropped: clean the data before fitting.

    What the data of one cohort cannot support is not an exception. A cohort
    with no rows, a cohort the data cannot identify and a cohort that runs
    out of iterations each get an outcome in
    :meth:`FittedModel.get_diagnostics`, and the other cohorts are fitted as
    usual.

    Under the ``"independent"`` and ``"pooled"`` cohort modes each cohort is
    fitted on its own, in the order the spec declares them. Under
    ``"joint"`` every cohort with at least two distinct ``x`` and, under
    ``support`` knots, at least three kept knots is fitted in one problem: a
    ``"per_cohort"`` term has one set of coefficients per cohort and a
    ``"shared"`` term one set for all, estimated from the rows of every
    fitted cohort. The Huber scale and threshold stay one per cohort. Those
    cohorts share one solve, so a rejected pivot, an exhausted iteration
    budget or a failed solve under the constraints is the outcome of all of
    them.

    The spec's constraints are held at their grid points. A problem is first
    fitted without them. When that fit already satisfies every row it is the
    result, unchanged to the last bit. Otherwise the fit is the minimizer
    among the coefficients the rows allow; under the Huber loss the scale
    and threshold stay the ones the first fit froze, and the reweighted
    solves of both stages count against the one ``max_iterations``. A
    comparison that names a cohort with no converged fit, a level absent
    from that cohort's own rows (even for a shared term), or a grid with
    no pair is reported as skipped in :attr:`Diagnostics.constraints`.

    Parameters
    ----------
    spec : ModelSpec
        The model to fit.
    data : pd.DataFrame | pl.DataFrame | Any
        Training rows: a pandas DataFrame, a Polars DataFrame or an Arrow
        table. Only the columns the spec names are read: the cohort column
        (when cohorts are independent or joint), the response, the weights,
        the
        spline's ``x`` and each categorical's column. The response, weight
        and ``x`` columns must be numeric (an integer is read as a float);
        the cohort and categorical columns must be text. A missing number is
        read as not-a-number, and a missing text cell as null; both are
        rejected. Units are never converted: the response is fitted in the
        unit it is given in.

    Returns
    -------
    FittedModel
        The fitted model, with one outcome per declared cohort.

    Raises
    ------
    TypeError
        If ``spec`` is not a :class:`ModelSpec`, ``data`` is not a data
        frame or Arrow table, or a column the spec names holds neither
        numbers nor text.
    ValueError
        If a column the spec names is absent or has the wrong type, or a
        value is missing, non-finite, a weight that is not positive, an
        empty level or an undeclared cohort. The message names the column
        and the first offending row, counted from zero. Also if the
        constraints are proved contradictory,
        naming the constraint, its two sides and the grid point; or if a
        stepped grid would have more than 10,000 points. Equalities that
        are too close to resolve but not proved contradictory produce the
        cohort outcome ``"solve_failed"`` with failure ``"stopped"``.
    RuntimeError
        If the cohort's weight sum or a strictly positive fitting weight
        cannot be represented as a finite, nonzero binary64 value, or the
        solver library rejects the program. A constrained solve that stops
        or leaves a row outside ``control.feasibility_tolerance`` gives the
        affected cohorts the outcome ``"solve_failed"``. Other cohorts are
        fitted as usual.

    Examples
    --------
    >>> import pandas as pd
    >>> from finstack_quant.curve_fit import ModelSpec, fit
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
    >>> fit(spec, training).get_diagnostics().cohorts[0]["outcome"]
    {'status': 'converged'}
    >>> fit(spec, training.drop(columns="weight"))
    Traceback (most recent call last):
    ValueError: ...

    The same curve held at or below 65, which its long end exceeds:

    >>> import json
    >>> capped = json.loads(spec.to_json())
    >>> capped["constraints"] = [
    ...     {
    ...         "kind": "compare",
    ...         "name": "capped",
    ...         "high": {"kind": "constant", "value": 65.0},
    ...         "low": {"kind": "row", "cohort": "ALL", "effects": []},
    ...         "grid": {
    ...             "column": "duration",
    ...             "points": {"kind": "stepped", "over": "union", "step": 1.0},
    ...             "pairing": "same",
    ...         },
    ...         "relation": "ge",
    ...         "gap": 0.0,
    ...     }
    ... ]
    >>> held = fit(ModelSpec(capped), training)
    >>> held.get_diagnostics().constraints[0]["outcome"]
    {'status': 'enforced'}
    >>> held.get_diagnostics().cohorts[0]["binding_rows"]
    1
    >>> # Cardinal spline KKT solution with the endpoint fixed at 65. Compare at solver feasibility precision.
    >>> import numpy as np
    >>> np.testing.assert_allclose(
    ...     held.predict(training),
    ...     [51.55296843501516, 54.119714245024724, 56.56944574321488, 60.64980855685934, 63.915203568932434, 65.0],
    ...     atol=1e-9,
    ...     rtol=0,
    ... )
    """
    ...
