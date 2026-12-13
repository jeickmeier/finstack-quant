"""
Curve fitting: penalized additive curve models stated as data.

Bindings for the ``finstack-quant-curve_fit`` crate
(``finstack_quant.curve_fit``). A model is a :class:`ModelSpec`: how rows are
grouped into cohorts, the response column, the weight scheme, the additive
terms (one natural cubic spline that carries the level, plus categorical
effects) with their penalties, the loss, the hyperparameter values and the
solve controls. The spec names every column it reads and defaults nothing.

The toolkit never converts units: the response's ``unit`` label is carried to
the outputs unchanged. A penalty weight is not scale-free; it depends on the
weight scheme and on the units of the spline's ``x`` column.

:func:`fit` fits a spec to a data frame, one cohort at a time, and returns a
:class:`FittedModel`, which predicts and reports a :class:`Diagnostics` entry
for every declared cohort. What the data of one cohort cannot support is an
outcome in those diagnostics, not an exception.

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
...     "control": {"tolerance": 1e-8, "max_iterations": 50, "min_pivot": 1e-10},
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
