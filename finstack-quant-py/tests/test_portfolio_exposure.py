from datetime import date
import pickle

import pytest

from finstack_quant.core.config import FinstackConfig
from finstack_quant.core.market_data import MarketContext
from finstack_quant.core.money import Money
from finstack_quant.margin import CsaSpec, NettingSetId
from finstack_quant.portfolio import (
    ExposureCashVm,
    ExposureSimulationConfig,
    Portfolio,
    Position,
    instrument_exposure_profile,
    portfolio_exposure_profile,
)
from finstack_quant.valuations.instruments import Equity


def test_cash_vm_pickle_preserves_signed_opening_balance() -> None:
    vm = ExposureCashVm(terms=CsaSpec.usd_regulatory("USD-OIS"), opening_settled=Money(-250.25, "USD"))
    restored = pickle.loads(pickle.dumps(vm))  # noqa: S301
    assert isinstance(restored, ExposureCashVm)
    assert restored.to_json() == vm.to_json()
    assert restored.terms.to_json() == CsaSpec.usd_regulatory("USD-OIS").to_json()
    assert restored.opening_settled == Money(-250.25, "USD")


def test_dated_paths_reprice_signed_positions_without_mutating_the_market() -> None:
    dates = [date(2025, 1, 2), date(2026, 1, 2)]
    market = MarketContext().insert_price("AAPL-SPOT", 100, "USD")
    snapshot = market.to_json()
    equity = Equity.example()
    book = Portfolio.builder("short-book", "USD", dates[0]).position(Position("short", equity, -2)).build()

    def scope(position_ids: list[str]) -> ExposureSimulationConfig:
        return ExposureSimulationConfig(
            netting_set=NettingSetId.bilateral("dealer", "agreement"),
            netting_source_id="trading-book",
            position_ids=position_ids,
            dates=dates,
            factors=[{"kind": "equity", "state": 0, "price_id": "AAPL-SPOT"}],
            simulation={
                "process": {"type": "gbm", "r": 0.08, "q": 0.01, "sigma": 0.0},
                "scheme": "exact",
                "use_parallel": False,
                "initial_state": [100.0],
                "num_paths": 5,
                "seed": "42",
                "antithetic": True,
            },
        )

    standalone = instrument_exposure_profile(equity, "USD", market, FinstackConfig(), scope([equity.id]))
    config = scope(["short"])
    restored = pickle.loads(pickle.dumps(config))  # noqa: S301
    assert restored.to_json() == config.to_json()
    assert str(restored.netting_set) == "dealer:agreement"
    assert restored.netting_source_id == "trading-book"
    assert restored.position_ids == ["short"]
    assert restored.dates == dates
    assert restored.factors == [{"kind": "equity", "state": 0, "price_id": "AAPL-SPOT"}]
    assert restored.simulation["num_paths"] == 5
    assert restored.cash_vm is None
    book_result = portfolio_exposure_profile(book, market, FinstackConfig(), restored)
    assert standalone.dates == dates == book_result.dates
    # The process runs on the dates as ACT/365F year fractions.
    assert standalone.times == [0.0, 1.0]
    # Zero volatility, one year at 7% continuous net carry. The two
    # exposures cover 100 long shares and 200 short shares in USD.
    assert standalone.epe == pytest.approx([10_000.0, 10_725.081812542165], abs=1e-8)
    assert book_result.ene == pytest.approx([20_000.0, 21_450.16362508433], abs=1e-8)
    assert book_result.mtm_values[1] < book_result.mtm_values[0]
    assert book_result.basis["path_count"] == 10
    assert market.to_json() == snapshot

    invalid = ExposureSimulationConfig.from_json(scope(["wrong"]).to_json())
    with pytest.raises(ValueError, match="exact position IDs"):
        portfolio_exposure_profile(book, market, FinstackConfig(), invalid)
