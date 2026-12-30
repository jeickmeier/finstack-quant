"""Cross-host fixture for ``ReturnContributionResult``, a plain object in WASM.

``tests/data/attribution_wasm_parity.json`` holds the Python
``attribute_return_contribution`` output for a fixed spec and the result's
property names. This module pins Python to that file and
``finstack-quant-wasm/tests/facade/attribution_parity.test.mjs`` pins
``attribution.attributeReturnContribution`` (which returns the same Rust result
as the TypeScript ``ReturnContributionResult`` object) to the same file.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest

from finstack_quant.attribution import ReturnContributionResult, attribute_return_contribution

GOLDEN: dict[str, Any] = json.loads((Path(__file__).parent / "data" / "attribution_wasm_parity.json").read_text())


def test_return_contribution_matches_the_shared_fixture() -> None:
    result = attribute_return_contribution(GOLDEN["spec"])
    # A gains 2, B loses 3 on a total starting value of 400. Check this
    # independently of the exact host wire snapshot (allow binary roundoff).
    assert result.portfolio_return == pytest.approx(-0.0025, abs=1e-16)
    actual = json.loads(result.to_json())
    assert actual["instrument_contribution"] == [
        {"id": "A", "weight": 0.25, "return": 0.02, "contribution": 0.005},
        {"id": "B", "weight": 0.75, "return": -0.01, "contribution": -0.0075},
    ]
    assert actual == GOLDEN["result"]
    assert ReturnContributionResult.from_json(result.to_json()).to_json() == result.to_json()


def test_return_contribution_properties_match_the_shared_fixture() -> None:
    properties = sorted(
        name
        for name in dir(ReturnContributionResult)
        if not name.startswith("_") and not callable(getattr(ReturnContributionResult, name))
    )
    # Charts are Python only, so WASM has no counterpart of `plot`.
    assert properties == sorted([*GOLDEN["properties"], "plot"])
    assert set(GOLDEN["result"]) <= set(GOLDEN["properties"])
