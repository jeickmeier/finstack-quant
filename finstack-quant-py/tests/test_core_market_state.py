"""Credit-index references stay canonical across Python market mutations."""

import json
import pickle

import pytest

from finstack_quant.core.market_data import (
    BaseCorrelationCurve,
    CreditIndexData,
    DiscountCurve,
    HazardCurve,
    MarketContext,
)
from finstack_quant.portfolio import (
    ContractLimitExceededError,
    ContractValidationError,
)


def test_credit_index_resolves_canonical_curves_before_snapshot() -> None:
    canonical = HazardCurve.flat("HAZ", "2025-01-01", 0.02, 0.4, "act_365f")
    stale = HazardCurve.flat("HAZ", "2025-01-01", 0.10, 0.4, "act_365f")
    correlation = BaseCorrelationCurve("CORR", [(3.0, 0.2), (100.0, 0.3)])
    market = MarketContext().insert(canonical).insert(correlation)
    assert market.insert_credit_index("INDEX", CreditIndexData(125, 0.4, stale, correlation, [])) is market
    restored = MarketContext.from_json(market.to_json())
    market.insert(
        DiscountCurve(
            "UNRELATED",
            "2025-01-01",
            [(0.0, 1.0), (5.0, 0.9)],
            interp="monotone_convex",
            extrapolation="extend",
            day_count="act_365f",
        )
    )
    for context in (market, restored):
        assert context.get_credit_index("INDEX").index_credit_curve.sp(5.0) == pytest.approx(0.9048374180359595)


def test_credit_index_missing_or_wrong_type_reference_is_atomic() -> None:
    hazard = HazardCurve.flat("HAZ", "2025-01-01", 0.02, 0.4, "act_365f")
    correlation = BaseCorrelationCurve("CORR", [(3.0, 0.2), (100.0, 0.3)])
    index = CreditIndexData(125, 0.4, hazard, correlation, [])
    market = MarketContext().insert(correlation)
    before = market.to_json()
    with pytest.raises(KeyError, match="HAZ"):
        market.insert_credit_index("INDEX", index)
    assert market.to_json() == before

    market.insert(
        DiscountCurve(
            "HAZ",
            "2025-01-01",
            [(0.0, 1.0), (5.0, 0.9)],
            interp="monotone_convex",
            extrapolation="extend",
            day_count="act_365f",
        )
    )
    before = market.to_json()
    with pytest.raises(ValueError, match="HAZ"):
        market.insert_credit_index("INDEX", index)
    assert market.to_json() == before


def _state() -> dict[str, object]:
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", "2025-01-02", 0.04, "act_365f"))
    return json.loads(market.to_json())


def test_failed_condition_preserves_the_replayable_curve() -> None:
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", "2025-01-02", 0.04, "act_365f"))
    original = market.to_json()
    with pytest.raises(ValueError, match="on or after source base date"):
        market.condition("2025-01-01")
    assert market.to_json() == original
    horizon = MarketContext.from_json(market.to_json()).condition("2025-07-02")
    restored = MarketContext.from_json(horizon.to_json())
    # One ACT/365F year at 4% continuously compounded from the new anchor.
    assert restored.get_discount("USD-OIS").df(1.0) == pytest.approx(0.9607894391523232, abs=1e-14)


def test_from_json_is_the_strict_persisted_state_load() -> None:
    """Twin of the ``market re-ingestion`` tests in ``tests/facade/calibration_errors.test.mjs``."""
    state = _state()
    assert state["schema_version"] == 1
    assert json.loads(MarketContext.from_json(json.dumps(state)).to_json()) == state
    restored = pickle.loads(pickle.dumps(MarketContext.from_json(json.dumps(state))))  # noqa: S301
    assert json.loads(restored.to_json()) == state


def test_from_json_rejects_nesting_beyond_the_canonical_depth_limit() -> None:
    state = _state()
    node: dict[str, object] = {}
    for level in range(40):
        node = {"children": [{"name": f"Level{level}", "node": node}]}
    state["hierarchy"] = {"roots": [{"name": "Rates", "node": node}]}
    with pytest.raises(ContractLimitExceededError, match=r"JSON depth.*96") as excinfo:
        MarketContext.from_json(json.dumps(state))
    assert isinstance(excinfo.value, ContractValidationError)
    assert isinstance(excinfo.value, ValueError)
    assert excinfo.value.code == "limit_exceeded"
    assert excinfo.value.report is None


def test_from_json_requires_an_explicit_supported_schema_version() -> None:
    unversioned = _state()
    del unversioned["schema_version"]
    for state, code in (
        (unversioned, "contract/version-missing"),
        (dict(unversioned, schema_version=2), "contract/version-unsupported"),
    ):
        with pytest.raises(ContractValidationError) as excinfo:
            MarketContext.from_json(json.dumps(state))
        assert excinfo.value.code == "report"
        assert excinfo.value.report is not None
        assert [(item["code"], item["pointer"]) for item in excinfo.value.report["diagnostics"]] == [
            (code, "/schema_version")
        ]


@pytest.mark.parametrize(
    ("payload", "code"),
    [
        ("{ malformed", "contract/parse-error"),
        (json.dumps({"schema_version": 1, "unexpected": 1}), "contract/structure-invalid"),
    ],
)
def test_from_json_reports_malformed_and_unknown_state_as_contract_errors(payload: str, code: str) -> None:
    with pytest.raises(ContractValidationError) as excinfo:
        MarketContext.from_json(payload)
    assert excinfo.value.report is not None
    assert [item["code"] for item in excinfo.value.report["diagnostics"]] == [code]


def test_replacing_overnight_source_preserves_and_refreshes_projection() -> None:
    curve = DiscountCurve.flat("OIS", "2025-01-01", 0.04, "act_365f")
    state = json.loads(MarketContext().insert(curve).to_json())
    state["overnight_projections"] = {"OIS": {"index_id": "SOFR", "projection_curve_id": "PROJ"}}
    market = MarketContext.from_json(json.dumps(state))
    for replacement, expected_df in [
        (market.get_discount("OIS"), 0.9607894391523232),
        (DiscountCurve.flat("OIS", "2025-01-01", 0.07, "act_365f"), 0.9323938199059483),
    ]:
        market.insert(replacement)
        assert sorted(market.curve_ids()) == ["OIS", "PROJ"]
        assert market.get_forward("PROJ").df(1.0) == pytest.approx(expected_df)
        assert json.loads(market.to_json())["overnight_projections"] == state["overnight_projections"]


def test_insert_discount_with_projection_sets_and_clears_the_role() -> None:
    curve = DiscountCurve.flat("OIS", "2025-01-01", 0.04, "act_365f")
    link = {"index_id": "SOFR", "projection_curve_id": "PROJ"}
    market = MarketContext().insert_discount_with_projection(curve, link)
    assert sorted(market.curve_ids()) == ["OIS", "PROJ"]
    assert json.loads(market.to_json())["overnight_projections"] == {"OIS": link}
    before = market.to_json()
    with pytest.raises(TypeError):
        market.insert_discount_with_projection(curve)  # type: ignore[call-arg]
    assert market.to_json() == before
    market.insert_discount_with_projection(curve, None)
    assert market.curve_ids() == ["OIS"]
    assert not json.loads(market.to_json()).get("overnight_projections")
    for invalid, message in [
        ({"index_id": "FIXING:SOFR", "projection_curve_id": "PROJ"}, "projection index for OIS"),
        ({"index_id": "SOFR"}, "invalid projection"),
    ]:
        with pytest.raises(ValueError, match=message):
            market.insert_discount_with_projection(curve, invalid)
        assert market.curve_ids() == ["OIS"]


def _tagged_curve(curve_id: str, kind: str, currency: str) -> dict:
    return {
        "name": curve_id,
        "node": {"tags": {"currency": currency}, "targets": [{"kind": kind, "id": curve_id}]},
    }


def test_set_hierarchy_attaches_reads_back_and_replaces() -> None:
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", "2025-01-01", 0.04, "act_365f"))
    assert market.hierarchy is None
    usd = _tagged_curve("USD-OIS", "discount_curve", "USD")
    assert market.set_hierarchy(hierarchy={"roots": [usd]}) is market
    assert market.hierarchy == {"roots": [usd]}

    # The reader returns a copy, and the tags outlive later inserts and copies of the market.
    market.hierarchy["roots"].clear()
    market.insert(DiscountCurve.flat("USD-OIS", "2025-01-01", 0.05, "act_365f"))
    restored = MarketContext.from_json(market.to_json())
    for context in (market, market.copy(), restored):
        assert context.hierarchy == {"roots": [usd]}
        assert context.get_discount("USD-OIS").zero_rate(1.0, "continuous") == pytest.approx(0.05)

    eur = _tagged_curve("EUR-OIS", "discount_curve", "EUR")
    assert market.set_hierarchy({"roots": [eur]}).hierarchy == {"roots": [eur]}


@pytest.mark.parametrize(
    ("hierarchy", "message"),
    [
        (None, "invalid hierarchy"),
        ({"roots": [], "extra": 1}, "unknown field `extra`"),
        ({"roots": [_tagged_curve("USD-OIS", "yield_curve", "USD")]}, "unknown variant `yield_curve`"),
        ({"roots": [_tagged_curve("USD/OIS", "discount_curve", "USD")]}, "must not contain '/'"),
        ({"roots": [_tagged_curve("USD-OIS", "discount_curve", "USD")] * 2}, "Duplicate root hierarchy node"),
        (
            {
                "roots": [
                    _tagged_curve("A", "discount_curve", "USD"),
                    {"name": "B", "node": {"targets": [{"kind": "discount_curve", "id": "A"}]}},
                ]
            },
            "appears in multiple hierarchy locations",
        ),
    ],
)
def test_set_hierarchy_rejects_a_malformed_tree_and_keeps_the_market(hierarchy: object, message: str) -> None:
    tagged = {"roots": [_tagged_curve("EUR-OIS", "discount_curve", "EUR")]}
    market = MarketContext().set_hierarchy(tagged)
    with pytest.raises(ValueError, match=message):
        market.set_hierarchy(hierarchy)
    assert market.hierarchy == tagged
