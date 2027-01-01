"""Verify the public risk ladder against independent equity and bond valuations."""

from datetime import date
import json

import pytest

from finstack_quant.core.dates import StubKind
from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable
from finstack_quant.core.types import Rate
from finstack_quant.scenarios import OperationSpec, ScenarioSpec, apply_scenario
from finstack_quant.valuations import ValuationResult
from finstack_quant.valuations.instruments import Equity, RiskLadder, price_instrument, risk_ladder
from tests._bond_factory import make_fixed_bond

_AS_OF = date(2024, 1, 15)


def _stock(pct: float) -> ValuationResult:
    market = MarketContext().insert_price("AAPL-SPOT", 200, "USD")
    scenario = ScenarioSpec("equity", [OperationSpec.equity_price_pct(["AAPL-SPOT"], pct)])
    shifted = apply_scenario(scenario, market, _AS_OF)
    return price_instrument(Equity.example(), shifted.market, _AS_OF)


def test_percent_shocks_and_per_share_derivatives() -> None:
    ladder = risk_ladder(_stock, spot=200, shocks=(5, -5))
    assert isinstance(ladder, RiskLadder)
    assert ladder.instrument_id == Equity.example().id
    assert ladder.as_of == _AS_OF
    assert ladder.currency == "USD"
    assert ladder.shock_unit == "percent"
    assert ladder.step == 0.1
    assert ladder.shock == [-5, 5]
    assert ladder.spot == pytest.approx([190, 210])
    assert ladder.pv == pytest.approx([19_000, 21_000])
    assert ladder.pnl == pytest.approx([-1000, 1000])
    assert ladder.delta == pytest.approx([100, 100])
    assert ladder.gamma == pytest.approx([0, 0], abs=1e-8)
    table = ladder.to_arrow()
    assert isinstance(table, ArrowTable)
    rows = table.to_dict()
    assert rows["instrument_id"] == [Equity.example().id] * 2
    assert rows["as_of"] == [_AS_OF.isoformat()] * 2
    assert rows["currency"] == ["USD"] * 2
    assert rows["shock_unit"] == ["percent"] * 2
    assert rows["shock"] == [-5, 5]
    assert rows["step"] == [0.1, 0.1]
    assert rows["spot"] == pytest.approx([190, 210])
    assert rows["pv"] == pytest.approx([19_000, 21_000])
    assert rows["pnl"] == pytest.approx([-1000, 1000])
    assert rows["delta"] == pytest.approx([100, 100])
    assert rows["gamma"] == pytest.approx([0, 0], abs=1e-8)


def test_stored_ladder_rejects_inconsistent_columns_and_coordinates() -> None:
    ladder = risk_ladder(_stock, spot=200, shocks=[-5, 5])
    payload = json.loads(ladder.to_json())
    for invalid in ({"gamma": []}, {"shock_unit": "bp"}, {"shock": [5, -5]}, {"step": 0}):
        with pytest.raises(ValueError, match="invalid risk ladder"):
            RiskLadder.from_json(json.dumps({**payload, **invalid}))


def test_basis_point_shocks_use_signed_slope_and_full_curvature() -> None:
    bond = make_fixed_bond(
        "B", Money(1_000_000, "USD"), Rate(0.05), _AS_OF, date(2029, 1, 15), StubKind.NONE, "USD-OIS"
    )

    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", _AS_OF, 0.04, "act_365f"))

    def reprice(bp: float) -> ValuationResult:
        scenario = ScenarioSpec("rates", [OperationSpec.curve_parallel_bp("discount", "USD-OIS", bp)])
        shifted = apply_scenario(scenario, market, _AS_OF)
        return price_instrument(bond, shifted.market, _AS_OF)

    ladder = risk_ladder(reprice)
    assert ladder.shock_unit == "bp"
    assert ladder.spot == [None] * 9
    rows = ladder.to_arrow().to_dict()
    assert rows["shock"] == [-50, -25, -10, -5, 0, 5, 10, 25, 50]
    assert rows["shock_unit"] == ["bp"] * 9
    assert rows["spot"] == [None] * 9
    assert rows["step"] == [1] * 9
    # Offline 48-digit Decimal ACT/365F DCF with $25,000 coupons and $1m principal.
    # QuantLib 1.43 US settlement calendar, Modified Following, USD per 1 bp.
    # The absolute tolerance covers binary64 cancellation on million-dollar marks.
    expected = {
        "pv": [
            1066540.0226015244,
            1054581.3199510404,
            1047474.8223930638,
            1045117.3598147213,
            1042765.5589997341,
            1040419.4060754087,
            1038078.8872033245,
            1031090.9970286184,
            1019555.9127397111,
        ],
        "pnl": [
            23774.46360179034,
            11815.760951306342,
            4709.263393329677,
            2351.8008149872,
            0.0,
            -2346.1529243253963,
            -4686.671796409702,
            -11674.561971115818,
            -23209.646260023055,
        ],
        "delta": [
            -481.23041153999617,
            -475.4776006766603,
            -472.05963713296995,
            -470.92589485758924,
            -469.794930553972,
            -468.66673735904925,
            -467.54130842677813,
            -464.18153899994354,
            -458.6365744839984,
        ],
        "gamma": [
            0.23152684776657217,
            0.22870383154356175,
            0.2270267060509359,
            0.22647042426558833,
            0.225915516799389,
            0.22536198024293025,
            0.22480981119528243,
            0.22316147522263816,
            0.22044128380085684,
        ],
    }
    for column, values in expected.items():
        assert rows[column] == pytest.approx(values, abs=1e-8, rel=0)


def test_callback_visits_each_distinct_shift_once() -> None:
    seen = []

    def reprice(pct: float) -> ValuationResult:
        seen.append(pct)
        return _stock(pct)

    ladder = risk_ladder(reprice, spot=200, shocks=[-2, 0, 2], step=2)
    assert ladder.to_arrow().to_dict()["step"] == [2, 2, 2]
    assert ladder.to_pandas()["shock"].tolist() == [-2, 0, 2]
    assert ladder.to_polars()["shock"].to_list() == [-2, 0, 2]
    assert ladder.to_pyarrow()["shock"].to_pylist() == [-2, 0, 2]
    assert sorted(seen) == [-4, -2, 0, 2, 4]


def test_callback_preserves_the_original_exception() -> None:
    missing = KeyError("missing quote on a bumped market")

    def reprice(pct: float) -> ValuationResult:
        if pct != 0:
            raise missing
        return _stock(pct)

    with pytest.raises(KeyError) as caught:
        risk_ladder(reprice, spot=200, shocks=[0])
    assert caught.value is missing


@pytest.mark.parametrize("attribute", ["id", "date", "currency"])
def test_inconsistent_callback_mark_is_rejected(attribute: str) -> None:
    currency = "CAD" if attribute == "currency" else "USD"
    identifier = "OTHER" if attribute == "id" else Equity.example().id
    as_of = date(2024, 1, 16) if attribute == "date" else _AS_OF
    equity = Equity.example().to_builder().id(identifier).currency(currency).build()
    other = price_instrument(equity, MarketContext().insert_price("AAPL-SPOT", 200, currency), as_of)
    with pytest.raises(ValueError, match="instrument_id, as_of and currency"):
        risk_ladder(lambda pct: _stock(0) if pct == 0 else other, spot=200, shocks=[0])


def test_invalid_callback_and_grid_are_rejected() -> None:
    with pytest.raises(TypeError, match="ValuationResult"):
        risk_ladder(lambda _bp: 42.0)
    with pytest.raises(TypeError):
        risk_ladder(_stock, 200)
    with pytest.raises(ValueError, match="step"):
        risk_ladder(_stock, spot=200, step=0)
    with pytest.raises(ValueError, match="distinct"):
        risk_ladder(_stock, spot=200, shocks=[1, 1])
    with pytest.raises(ValueError, match="positive stressed spots"):
        risk_ladder(_stock, spot=200, shocks=[-99.9])
