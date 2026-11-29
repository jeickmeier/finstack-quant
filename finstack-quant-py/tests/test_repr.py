"""Every public class prints as itself.

A class the package exports writes ``__repr__`` or takes it from its serde form (the bindings'
``serde_repr!``). The default ``<... object at 0x...>`` tells a reader nothing in a notebook or a failed
assertion. This test walks the compiled public surface and fails on a class with the default repr.

Classes that offer ``example()`` are also rendered: the text must name the class and hold no object address.
"""

from __future__ import annotations

import inspect
from types import ModuleType

import pytest

from finstack_quant import finstack_quant
from finstack_quant.core.rating_scales import RatingLevel, RatingScaleEntry, RatingScaleRegistry, ScorecardScale
from finstack_quant.portfolio import Position, StrategyAllocationInput
from finstack_quant.reporting.statements_common import StatementView
from finstack_quant.statements_analytics import (
    CorkscrewConfig,
    CorkscrewExtension,
    CreditScorecardExtension,
    ScorecardConfig,
)
from finstack_quant.valuations.instruments import Autocallable, BasisSwap, Deposit


def _public_classes() -> dict[str, type]:
    """Collect each class in the native module tree under its qualified name."""
    seen: set[int] = set()
    found: dict[str, type] = {}

    def walk(module: ModuleType) -> None:
        if id(module) in seen:
            return
        seen.add(id(module))
        for name in module.__all__:
            value = getattr(module, name)
            if inspect.ismodule(value):
                walk(value)
            elif inspect.isclass(value):
                found[f"{value.__module__}.{value.__name__}"] = value

    walk(finstack_quant)
    return found


CLASSES = _public_classes()


def test_the_walk_finds_the_public_classes() -> None:
    """An empty walk would make every check below vacuous."""
    assert len(CLASSES) > 500


def test_every_public_class_has_a_repr() -> None:
    """Every compiled public class must render more than its object address."""
    plain = sorted(name for name, cls in CLASSES.items() if cls.__repr__ is object.__repr__)
    assert plain == []


EXAMPLES = sorted(name for name, cls in CLASSES.items() if callable(getattr(cls, "example", None)))


@pytest.mark.parametrize("name", EXAMPLES)
def test_an_example_prints_as_its_class(name: str) -> None:
    """The repr of a real instance names the class and is not an object address."""
    cls = CLASSES[name]
    text = repr(cls.example())
    assert cls.__name__ in text
    assert " object at 0x" not in text


def test_position_repr_identifies_the_holding() -> None:
    """Show the two identifiers and signed holding size."""
    instrument = Deposit.example()
    position = Position("deposit-short", instrument, -2.0)
    assert repr(position) == (f'Position(position_id="deposit-short", instrument_id="{instrument.id}", quantity=-2.0)')


def test_extensions_repr_identifies_the_active_configuration() -> None:
    """Show the configured tolerance and resolved rating scale."""
    assert "tolerance=0.01" in repr(CorkscrewExtension(CorkscrewConfig()))

    scale = ScorecardScale("Internal", [RatingLevel("A", 90.0, 80.0), RatingLevel("B", 70.0, 0.0)])
    registry = RatingScaleRegistry([RatingScaleEntry("internal", "credit policy", scale)])
    extension = CreditScorecardExtension(ScorecardConfig("Internal"), registry)
    assert repr(extension) == 'CreditScorecardExtension(rating_scale="internal")'


def test_statement_view_repr_identifies_the_view() -> None:
    """Report a concise view summary in notebooks."""
    rendered = repr(StatementView({"revenue": {"2025": 100.0}}, numeric_mode="float64"))
    assert rendered.startswith("StatementView(")
    assert " object at 0x" not in rendered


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
