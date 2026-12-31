"""SIMM netting and its rejected inputs."""


def test_standalone_simm_nets_trades_and_rejects_unsupported_inputs() -> None:
    import json

    import pytest

    from finstack_quant.core.market_data import DiscountCurve, ForwardCurve, MarketContext
    from finstack_quant.valuations import calculate_simm
    from finstack_quant.valuations.instruments import Deposit, InterestRateSwap

    as_of = "2023-12-20"
    market = MarketContext()
    market.insert(DiscountCurve.flat("USD-OIS", as_of, 0.04, "act_365f"))
    market.insert(ForwardCurve.flat("USD-SOFR-3M", as_of, 0.045, "act_360"))
    payer = InterestRateSwap.example()
    receiver = json.loads(payer.to_json())
    receiver["instrument"]["spec"]["id"] = "RECEIVER"
    receiver["instrument"]["spec"]["side"] = "receive"
    single = calculate_simm([payer], market, as_of)
    # Decision #5 Option A / Record 18 §3-4: upward +1 bp exact-vertex ISDA
    # SIMM v2.6 D.2 repricing with distinct USD-OIS and USD-SOFR-3M subcurves
    # (phi = 0.993). Half-cent USD finite difference allowance.
    assert single.amount.amount == pytest.approx(275068.37, abs=0.005)
    assert single.approximation
    assert calculate_simm([json.loads(payer.to_json())], market, as_of).amount == single.amount
    with pytest.raises(TypeError, match="typed instrument instance or a canonical instrument envelope dict"):
        calculate_simm([payer.to_json()], market, as_of)
    assert calculate_simm([payer, receiver], market, as_of).amount.amount == pytest.approx(0.0, abs=1e-5)
    with pytest.raises(ValueError, match="does not support SIMM"):
        calculate_simm([Deposit.example()], market, as_of)
    with pytest.raises(KeyError, match="USD-"):
        calculate_simm([payer], MarketContext(), as_of)
    with pytest.raises(ValueError, match="must be USD"):
        calculate_simm([payer], market, as_of, currency="EUR")


def test_schedule_im_classifies_trades_from_their_terms() -> None:
    import json

    import pytest

    from finstack_quant.core.market_data import DiscountCurve, ForwardCurve, MarketContext
    from finstack_quant.margin import ImMethodology
    from finstack_quant.valuations import calculate_schedule_im
    from finstack_quant.valuations.instruments import Deposit, InterestRateSwap

    as_of = "2023-12-20"
    market = MarketContext()
    market.insert(DiscountCurve.flat("USD-OIS", as_of, 0.04, "act_365f"))
    market.insert(ForwardCurve.flat("USD-SOFR-3M", as_of, 0.045, "act_360"))
    payer = InterestRateSwap.example()
    receiver = json.loads(payer.to_json())
    receiver["instrument"]["spec"]["id"] = "RECEIVER"
    receiver["instrument"]["spec"]["side"] = "receive"
    # USD 10m swaps ending 2 Jan 2029, 5.04 years out: BCBS-IOSCO interest-rate
    # schedule rate 4% above five years, USD 400,000 gross each. The payer and the
    # receiver marks cancel, so NGR is 0 and the netting factor is 0.4:
    # 0.4 x 800,000 = 320,000.
    both = calculate_schedule_im([payer, receiver], market, as_of)
    assert both.amount.amount == pytest.approx(320_000.0, abs=1e-6)
    assert str(both.amount.currency) == "USD"
    assert both.methodology == ImMethodology.SCHEDULE
    with pytest.raises(ValueError, match="at least one instrument"):
        calculate_schedule_im([], market, as_of)
    with pytest.raises(ValueError, match="schedule"):
        calculate_schedule_im([Deposit.example()], market, as_of)
    with pytest.raises(ValueError, match="calculation currency is EUR"):
        calculate_schedule_im([payer], market, as_of, currency="EUR")
