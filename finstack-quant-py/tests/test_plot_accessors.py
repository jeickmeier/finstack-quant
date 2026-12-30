"""Check that each `obj.plot` helper belongs to the class it is named after."""

from __future__ import annotations

import ast
import inspect
from typing import Any

import pytest

from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.reporting import accessors
from finstack_quant.valuations.instruments import Bond, price_instrument
from tests.parity.test_parity_ledger import PY
from tests.stub_helpers import stub_definitions


def _classes_with_plot() -> list[tuple[str, Any]]:
    return [
        (module, value)
        for module, names in PY.items()
        for value in names.values()
        if inspect.isclass(value) and "plot" in vars(value)
    ]


def _stub_plot(module: str, name: str) -> ast.FunctionDef:
    (owner,) = (node for node in stub_definitions(module) if isinstance(node, ast.ClassDef) and node.name == name)
    (plot,) = (node for node in owner.body if isinstance(node, ast.FunctionDef) and node.name == "plot")
    return plot


def test_each_helper_serves_exactly_one_engine_class() -> None:
    names = [f"{owner.__name__}Plots" for _, owner in _classes_with_plot()]
    assert sorted(names) == sorted(accessors.__all__)


@pytest.mark.parametrize(("module", "owner"), _classes_with_plot(), ids=lambda value: getattr(value, "__name__", value))
def test_stub_and_help_name_the_helper(module: str, owner: Any) -> None:
    helper = f"{owner.__name__}Plots"
    if module == "finstack_quant.reporting":
        assert inspect.signature(owner.plot.fget).return_annotation == helper
    else:
        returns = _stub_plot(module, owner.__name__).returns
        assert returns is not None
        assert ast.unparse(returns) == helper
    assert helper in owner.plot.__doc__


def test_valuation_result_has_no_main_chart() -> None:
    bond = Bond.example()
    curve = DiscountCurve.flat(bond.discount_curve_id, bond.issue_date, 0.04, "act_365f")
    mark = price_instrument(bond, MarketContext().insert(curve), bond.issue_date)
    assert isinstance(mark.plot, accessors.ValuationResultPlots)
    with pytest.raises(TypeError, match="not callable"):
        mark.plot()  # type: ignore[operator]
