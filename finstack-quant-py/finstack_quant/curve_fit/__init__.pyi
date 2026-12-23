"""
Curve fitting: penalized additive curve models stated as data.

Bindings for the ``finstack-quant-curve_fit`` crate
(``finstack_quant.curve_fit``). A model is a :class:`ModelSpec`: how rows are
grouped into cohorts, the response column, the weight scheme, the additive
terms (one natural cubic spline that carries the level, plus categorical
effects) with their penalties, the loss, the hyperparameter values, the solve
controls and the constraints the fitted curves are held to. The spec names
every column it reads and defaults nothing.

The toolkit never converts units: the response's ``unit`` label is carried to
the outputs unchanged. A penalty weight is not scale-free; it depends on the
weight scheme and on the units of the spline's ``x`` column.

:func:`fit` fits a spec to a data frame and returns a :class:`FittedModel`,
which predicts and reports a :class:`Diagnostics` entry for every declared
cohort. Cohorts are fitted one at a time, or together under the ``"joint"``
cohort mode, where a term of scope ``"shared"`` has one set of coefficients
for all of them. What the data of one cohort cannot support is an outcome in
those diagnostics, not an exception.

A spec may hold the fitted curves to orders, bounds and pins: one cohort's
curve at or above another's, a curve that does not fall, a curve at or above
zero, a curve through a known value. Each constraint compares two hypothetical
observations over a grid of the spline's ``x`` and is held at the grid points.
The diagnostics report, for every comparison, each grid row's slack and
whether it binds, and the largest violation: on a finer grid for an order, at
its own points for an equality. Constraints no fit satisfies are a
``ValueError`` naming the constraint and the grid point. A solve under the
constraints that does not finish, or that leaves a row outside the tolerance,
is the outcome ``"solve_failed"`` of its cohorts.

:meth:`FittedModel.publish` gives a :class:`PublishedCurve`: every cohort's
curve tabulated at nodes, with the spec that produced it. It is the form that
is stored, loaded by a strict loader and served: :meth:`PublishedCurve.value`
reads one point, named by a :class:`CurveQuery`, without the training data.

Examples
--------
>>> from finstack_quant.curve_fit import ModelSpec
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
>>> ModelSpec.from_json(spec.to_json()) == spec
True
"""

from __future__ import annotations

from finstack_quant.curve_fit._fit import (
    Diagnostics as Diagnostics,
    FittedModel as FittedModel,
    fit as fit,
)
from finstack_quant.curve_fit._publish import (
    CurveQuery as CurveQuery,
    PublishedCurve as PublishedCurve,
)
from finstack_quant.curve_fit._spec import (
    ModelSpec as ModelSpec,
)

__all__ = [
    "CurveQuery",
    "Diagnostics",
    "FittedModel",
    "ModelSpec",
    "PublishedCurve",
    "fit",
]
