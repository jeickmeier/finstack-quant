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

from finstack_quant.curve_fit._spec import (
    ModelSpec as ModelSpec,
)

__all__ = [
    "ModelSpec",
]
