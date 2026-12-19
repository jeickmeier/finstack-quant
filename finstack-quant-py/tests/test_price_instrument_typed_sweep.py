"""Every typed instrument class is priced by ``price_instrument``.

A typed instrument has no pricing method of its own: ``price_instrument`` is
the one verb, and it takes a typed object through a hand-kept cast list
(``extract_instrument`` in ``src/bindings/extract.rs``). A class missing from
that list is rejected with ``TypeError``. The example identifies the class's
type tag. The catalogue supplies the trade, market, as-of date and model.
"""

from __future__ import annotations

import inspect
import json
import math

import pytest

from finstack_quant.valuations import instruments as ins
from tests.tests_typed_helpers import CASES, pricing_inputs


def _typed_classes() -> list[str]:
    """Exported classes with ``example()`` and the ``Instrument`` trait surface."""
    return [
        name
        for name in ins.__all__
        if inspect.isclass(cls := getattr(ins, name))
        and hasattr(cls, "example")
        and hasattr(cls, "market_dependencies")
    ]


TYPED_CLASSES = _typed_classes()


def test_the_sweep_finds_the_typed_instrument_classes() -> None:
    assert {"Bond", "InterestRateSwap", "EquityFutureOption", "StructuredCreditTranche"} <= set(TYPED_CLASSES)
    kinds = {json.loads(getattr(ins, name).example().to_json())["instrument"]["type"] for name in TYPED_CLASSES}
    # These two catalogue entries use the composite and DCF APIs.
    assert kinds == CASES.keys() - {"composite", "discounted_cash_flow"}


@pytest.mark.parametrize("name", TYPED_CLASSES)
def test_price_instrument_accepts_every_typed_instrument_class(name: str) -> None:
    cls = getattr(ins, name)
    kind = json.loads(cls.example().to_json())["instrument"]["type"]
    envelope, market, day, model = pricing_inputs(kind)
    instrument = cls.from_json(json.dumps(envelope))
    typed = ins.price_instrument(instrument, market, day, model)
    wire = ins.price_instrument(envelope, market, day, model)
    assert math.isfinite(typed.price)
    assert str(typed.value.currency) == CASES[kind]["reference"]["baseline"]["currency"]
    assert typed.value == wire.value
