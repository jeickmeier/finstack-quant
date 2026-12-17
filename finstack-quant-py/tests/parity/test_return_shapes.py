"""Serialization and typed accessors for public Python results.

The domain tests check the concrete output of each computation, including
list elements and in-place model builders. The pickle suite exercises the
JSON round trip and reads a representative getter on each restored result.
"""

from __future__ import annotations

import importlib
import inspect
import math
from typing import Any

import pytest
from tests.pickle_value_fixtures import RESULT_GETTERS


def _resolve(module_name: str, attr: str) -> Any:
    module = importlib.import_module(module_name)
    assert hasattr(module, attr), f"{module_name}.{attr} is missing"
    return getattr(module, attr)


@pytest.mark.parametrize(("name", "getter"), RESULT_GETTERS.items(), ids=list(RESULT_GETTERS))
def test_result_class_contract(name: str, getter: str) -> None:
    """Require both JSON operations and a typed public accessor on each result."""
    module_name, _, class_name = name.rpartition(".")
    cls = _resolve(module_name, class_name)
    assert callable(cls.to_json)
    assert isinstance(inspect.getattr_static(cls, "from_json"), staticmethod)
    assert callable(cls.from_json)
    descriptor = inspect.getattr_static(cls, getter.partition(".")[0])
    assert inspect.isgetsetdescriptor(descriptor) or isinstance(descriptor, property)


def test_statement_result_uses_orient_parameter() -> None:
    """Orientation is a parameter on unified tabular exports, not separate method pairs."""
    cls = _resolve("finstack_quant.statements", "StatementResult")
    for method in ("to_arrow", "to_pandas", "to_polars", "to_pyarrow"):
        assert hasattr(cls, method), f"StatementResult is missing {method}()"
    for removed in ("to_dataframe", "to_arrow_long", "to_arrow_wide", "to_pandas_long", "to_pandas_wide"):
        assert not hasattr(cls, removed), f"{removed} survived the unified orient=... migration"


def test_json_round_trip_survives_non_finite_values() -> None:
    """A result whose ratio is ``+inf`` must still round-trip.

    ``serde_json`` writes non-finite floats as JSON ``null`` and then refuses
    to read ``null`` back as a float, so metrics documented to reach ``+inf``
    (a profit factor with wins and no losses) used to lose their value — and
    take ``pickle`` down with them, since ``__reduce__`` rebuilds via
    ``from_json``.
    """
    import datetime as dt
    import pickle

    import pandas as pd

    analytics = importlib.import_module("finstack_quant.analytics")

    # With no observed losses, profit factor is infinite while conditional
    # payoff/CPC are unavailable; the wire preserves each distinct outcome.
    index = [dt.date(2024, 1, day) for day in range(1, 6)]
    returns = pd.DataFrame({"asset": [0.01, 0.02, 0.03, 0.01, 0.02]}, index=index)
    stats = analytics.Performance.from_returns(returns, dt.date(2023, 12, 31)).period_stats(
        0, aggregation_frequency="monthly"
    )

    assert stats.profit_factor == float("inf"), "fixture no longer exercises the +inf path"

    restored = analytics.PeriodStats.from_json(stats.to_json())
    assert math.isnan(restored.payoff_ratio)
    assert restored.profit_factor == float("inf")

    # Round-tripping our own object, matching tests/test_pickle_roundtrip.py.
    assert pickle.loads(pickle.dumps(stats)).profit_factor == float("inf")  # noqa: S301


_LEGACY_TABULAR_NAMES = {
    "to_dataframe",
    "to_arrow_long",
    "to_arrow_wide",
    "to_pandas_long",
    "to_pandas_wide",
    "to_polars_long",
    "to_polars_wide",
}
_TABULAR_QUARTET = {"to_arrow", "to_pandas", "to_polars", "to_pyarrow"}


def _iter_public_surface() -> tuple[dict[str, list[str]], list[type[Any]]]:
    root = importlib.import_module("finstack_quant")
    seen_modules: set[str] = set()
    module_exports: dict[str, list[str]] = {}
    classes: dict[tuple[str, str], type[Any]] = {}

    def walk(module: Any, path: str) -> None:
        if path in seen_modules:
            return
        seen_modules.add(path)
        exports = list(getattr(module, "__all__", None) or [])
        module_exports[path] = exports
        for name in exports:
            val = getattr(module, name)
            if inspect.ismodule(val):
                walk(val, f"{path}.{name}")
            elif inspect.isclass(val):
                classes.setdefault((val.__module__, val.__name__), val)

    walk(root, "finstack_quant")
    return module_exports, list(classes.values())


def test_no_legacy_dataframe_exits_anywhere() -> None:
    """No public module or class may re-introduce ``to_dataframe`` or orient-suffixed exits."""
    module_exports, classes = _iter_public_surface()

    def _is_legacy(name: str) -> bool:
        return name in _LEGACY_TABULAR_NAMES or (name.startswith("to_") and name.endswith("_dataframe"))

    offenders = [
        f"{mod_path}.{name}" for mod_path, exports in module_exports.items() for name in exports if _is_legacy(name)
    ]
    offenders.extend(
        f"{cls.__module__}.{cls.__name__}.{name}"
        for cls in classes
        for name in dir(cls)
        if not name.startswith("_") and _is_legacy(name)
    )
    assert not offenders, f"legacy tabular exits found: {sorted(offenders)}"


def test_tabular_classes_expose_complete_quartet() -> None:
    """Every class exposing a tabular conversion exposes the full Arrow/pandas/Polars/PyArrow quartet."""
    _, classes = _iter_public_surface()
    capsule_protocols = {"__arrow_c_stream__", "__arrow_c_schema__"}
    required_by_class = {
        "finstack_quant.core.table.ArrowTable": (_TABULAR_QUARTET - {"to_arrow"}) | capsule_protocols,
        "finstack_quant.core.table.LabeledSeries": _TABULAR_QUARTET | capsule_protocols,
    }
    incomplete: list[str] = []
    for cls in classes:
        names = set(dir(cls))
        qualname = f"{cls.__module__}.{cls.__name__}"
        required = required_by_class.get(qualname)
        if required is None and names.isdisjoint(_TABULAR_QUARTET):
            continue
        missing = sorted((required or _TABULAR_QUARTET) - names)
        if missing:
            incomplete.append(f"{qualname} missing {missing}")
    assert not incomplete, f"incomplete tabular accessors: {incomplete}"
