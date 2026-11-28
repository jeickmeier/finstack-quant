"""Every public class prints as itself.

A class the package exports writes ``__repr__`` or takes it from its serde form (the bindings'
``serde_repr!``). The default ``<... object at 0x...>`` tells a reader nothing in a notebook or a failed
assertion. This test walks the public surface and fails on a class with the default repr, unless the class is
listed in ``NO_REPR`` with its reason. An entry for a class that has a repr is an error, so the list cannot go
stale.

Classes that offer ``example()`` are also rendered: the text must name the class and hold no object address.
"""

from __future__ import annotations

import importlib
import inspect
import pkgutil
import types

import pytest

import finstack_quant
from finstack_quant.portfolio import StrategyAllocationInput
from finstack_quant.valuations.instruments import Autocallable, BasisSwap

_NO_SERDE_FORM = "its Rust type has no serde form to render from"

# Public classes that keep the default repr: class name to reason.
NO_REPR: dict[str, str] = {
    "CorkscrewExtension": _NO_SERDE_FORM,
    "CreditScorecardExtension": _NO_SERDE_FORM,
    "Position": _NO_SERDE_FORM,
    "StatementView": "a pure-Python reporting helper; the reporting package is outside the bindings",
}


def _public_classes() -> dict[str, type]:
    """Every public class: start at ``finstack_quant.__all__``, follow modules and on-disk subpackages."""
    seen: set[str] = set()
    found: dict[int, tuple[str, type]] = {}

    def walk(name: str) -> None:
        if name in seen:
            return
        seen.add(name)
        try:
            module = importlib.import_module(name)
        except ImportError:
            return
        names = getattr(module, "__all__", None)
        public = list(names) if names is not None else [item for item in dir(module) if not item.startswith("_")]
        for item in public:
            value = getattr(module, item, None)
            if isinstance(value, types.ModuleType):
                if value.__name__.startswith("finstack_quant"):
                    walk(value.__name__)
            elif inspect.isclass(value) and not issubclass(value, BaseException):
                found.setdefault(id(value), (item, value))
        if hasattr(module, "__path__"):
            for child in pkgutil.iter_modules(module.__path__):
                if not child.name.startswith("_"):
                    walk(f"{name}.{child.name}")

    for top in sorted(finstack_quant.__all__):
        if top != "__version__":
            walk(f"finstack_quant.{top}")
    return dict(sorted(found.values()))


CLASSES = _public_classes()


def test_the_walk_finds_the_public_classes() -> None:
    """An empty walk would make every check below vacuous."""
    assert len(CLASSES) > 500


def test_every_public_class_has_a_repr() -> None:
    """A class with the default object repr is listed with its reason, or fails here."""
    plain = sorted(name for name, cls in CLASSES.items() if cls.__repr__ is object.__repr__)
    assert plain == sorted(NO_REPR)


EXAMPLES = sorted(name for name, cls in CLASSES.items() if callable(getattr(cls, "example", None)))


@pytest.mark.parametrize("name", EXAMPLES)
def test_an_example_prints_as_its_class(name: str) -> None:
    """The repr of a real instance names the class and is not an object address."""
    text = repr(CLASSES[name].example())
    assert name in text
    assert " object at 0x" not in text


def test_serde_repr_formats_scalar_fields() -> None:
    """Strings, numbers, Booleans and nulls use Python-style spelling."""
    allocation = StrategyAllocationInput("core", fixed_weight=0.75)
    text = repr(allocation)
    assert 'id="core"' in text
    assert "fixed_weight=0.75" in text
    assert "risk_budget=None" in text
    assert "allow_calendar_fallback=False" in repr(BasisSwap.example())


def test_serde_repr_summarizes_collections() -> None:
    """Collection fields report their size without expanding their contents."""
    text = repr(Autocallable.example())
    assert "attributes={<0 fields>}" in text
    assert "autocall_barriers=[<4 items>]" in text


def test_serde_repr_caps_fields_after_id() -> None:
    """A wide repr leads with its ID and shows at most six fields."""
    instrument = Autocallable.example()
    text = repr(instrument)
    assert text.startswith(f'Autocallable(id="{instrument.id}", ')
    assert text.endswith(", ...)")
    assert len(text.removesuffix(", ...)").split(", ")) == 6
