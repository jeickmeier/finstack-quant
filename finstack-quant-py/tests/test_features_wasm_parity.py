"""Cross-host fixtures for the features members that WASM binds as free functions.

``tests/data/features_wasm_parity.json`` holds fixed references for a fixed
panel pipeline and for every operation selector. This module pins Python to
that file and ``finstack-quant-wasm/tests/facade/features_parity.test.mjs``
pins the WASM functions (``transformPanel``, ``panelTransformResultGetColumn``,
``timeSeriesOpValues`` / ``timeSeriesOpParamKeys`` and their cross-sectional and
pairwise twins) to the same file.

The panel has one missing A observation. The consecutive valid price
ratios give A returns 1% and 2.97029702970297%, and B returns 10%, 10%,
-10%. Per-date ranks cover [0, 1] and skip missing entries. The moving
average uses the last two rows, omitting missing prices.
"""

from __future__ import annotations

import json
from pathlib import Path
import re
from typing import Any

import pytest

from finstack_quant.features import (
    CrossSectionalOp,
    PairwiseOp,
    PanelTransformSpec,
    TimeSeriesOp,
    transform_panel,
)

PARITY: dict[str, Any] = json.loads((Path(__file__).parent / "data" / "features_wasm_parity.json").read_text())
OPS = {"TimeSeriesOp": TimeSeriesOp, "CrossSectionalOp": CrossSectionalOp, "PairwiseOp": PairwiseOp}


def exact(message: str) -> str:
    """Regex matching exactly ``message``."""
    return f"^{re.escape(message)}$"


def test_transform_panel_matches_the_shared_fixture() -> None:
    spec = PARITY["spec"]
    result = transform_panel(spec)
    assert result.get_column("ret") == pytest.approx(
        [None, 0.01, None, 0.0297029702970297, None, 0.10, 0.10, -0.10], abs=2e-16
    )
    assert result.get_column("rank") == [None, 0.0, None, 1.0, None, 1.0, 0.0, 0.0]
    assert result.get_column("ma") == [100.0, 100.5, 101.0, 104.0, 50.0, 52.5, 57.75, 57.475]
    assert json.loads(result.to_json()) == PARITY["expected"]
    typed = PanelTransformSpec.from_json(json.dumps(spec))
    assert json.loads(transform_panel(typed).to_json()) == PARITY["expected"]
    assert result.columns == list(PARITY["columns"])
    for name, values in PARITY["columns"].items():
        assert result.get_column(name) == values


def test_transform_panel_errors_match_the_shared_fixture() -> None:
    spec = PARITY["spec"]
    with pytest.raises(KeyError) as missing:
        transform_panel(spec).get_column("nope")
    assert missing.value.args[0] == PARITY["missing_column_error"]["message"]
    reserved = {**spec, "operations": [{"family": "timeseries", "name": "values", "op": "diff"}]}
    with pytest.raises(ValueError, match=exact(PARITY["reserved_name_error"]["message"])):
        transform_panel(reserved)


@pytest.mark.parametrize("type_name", sorted(OPS))
def test_operation_selectors_match_the_shared_fixture(type_name: str) -> None:
    op_type = OPS[type_name]
    parity = PARITY["ops"][type_name]
    assert op_type.values() == parity["values"]
    assert {name: op_type.from_name(name).param_keys for name in op_type.values()} == parity["param_keys"]
    with pytest.raises(ValueError, match=exact(parity["unknown_error"]["message"])):
        op_type.from_name("nope")
