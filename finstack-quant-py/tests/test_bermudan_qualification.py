"""Runtime qualification tests for Bermudan swaptions (Scope 2 #20) and Wave 13B synced APIs."""

from __future__ import annotations

import datetime
from decimal import Decimal
import json

import pytest

from finstack_quant.calibration import (
    calibrate_bermudan_lmm_base_vol,
    calibrate_bermudan_lmm_base_vol_with_config,
)
from finstack_quant.core.dates import DayCount, DayCountContext, Tenor, VolatilityClock
from finstack_quant.core.market_data import DiscountCurve, ForwardCurve, MarketContext, VolSurface
from finstack_quant.core.money import Money
from finstack_quant.valuations.instruments import (
    AswSwapLegSpec,
    BermudanSwaption,
    Bond,
    BondYieldRisk,
    Equity,
    FixedLegSpec,
    FloatLegSpec,
    FxForward,
    FxSwap,
    asw_market_with_spec,
    asw_par_at_price_with_forward,
    asw_par_with_forward,
    asw_par_with_spec,
    bond_yield_risk,
    horizon_constant_yield_value,
    moic_to_worst_with_issue_basis,
    moic_with_issue_basis,
    price_from_i_spread_on_path,
    price_from_moosmuller_ytm,
    price_instrument,
    resolve_settlement_date_strict,
)


def _jamshidian_1y1y_bermudan(
    option_type: str,
    model_config: dict[str, object],
    *,
    exercise_dates: list[str] | None = None,
) -> BermudanSwaption:
    """1Y into 1Y swap (N=1,000,000, K=4%, annual ACT/365F, flat 3% curve)."""
    start = "2026-01-01"
    end = "2027-01-01"
    dates = exercise_dates if exercise_dates is not None else [start]
    fixed_leg = FixedLegSpec(
        discount_curve_id="USD-OIS",
        rate=0.04,
        frequency=Tenor.annual(),
        day_count=DayCount.ACT_365F,
        business_day_convention="unadjusted",
        stub="none",
        start=start,
        end=end,
    )
    float_leg = FloatLegSpec(
        discount_curve_id="USD-OIS",
        index_id="USD_LIBOR_3M",
        forward_curve_id="USD-OIS",
        spread_bp="0",
        frequency=Tenor.annual(),
        day_count=DayCount.ACT_365F,
        business_day_convention="unadjusted",
        stub="none",
        start=start,
        end=end,
        compounding="simple",
    )
    return (
        BermudanSwaption
        .builder()
        .id(f"HW-QUAL-{option_type.upper()}")
        .option_type(option_type)
        .settlement("physical")
        .notional(Money(1_000_000.0, "USD"))
        .underlying_fixed_leg(fixed_leg)
        .underlying_float_leg(float_leg)
        .exercise_schedule({"exercise_dates": dates, "lockout_end": None})
        .vol_surface_id("USD-SWPN-VOL")
        .instrument_pricing_overrides({"model_config": model_config})
        .build()
    )


def _bermudan_market(as_of: datetime.date, *, rate: float = 0.03, vol: float = 0.20) -> MarketContext:
    surface = VolSurface(
        "USD-SWPN-VOL",
        [0.001, 15.0],
        [0.001, 0.20],
        [[vol, vol], [vol, vol]],
        secondary_axis="strike",
        quote_type="black_lognormal",
        interpolation_mode="vol",
        expiry_clock=VolatilityClock(as_of, DayCount.ACT_365F, DayCountContext()),
    )
    return MarketContext().insert(DiscountCurve.flat("USD-OIS", as_of, rate, "act_365f")).insert(surface)


def test_bermudan_hw1f_qualification_expected_exercise_time_and_paired_fd_ci() -> None:
    """Scope 2 #20: HW1F tree/LSMC against 60-digit Jamshidian refs, ExpectedExerciseTime, and paired FD CI."""
    # Offline 60-digit Decimal Jamshidian closed-form references (qualification_hw_lmm.rs):
    exact_payer_usd = 866.2410110131535
    exact_receiver_usd = 9855.82239012361
    as_of = datetime.date(2025, 1, 1)
    market = _bermudan_market(as_of, rate=0.03)

    # Discounting model on live future exercises must be rejected.
    bare = _jamshidian_1y1y_bermudan(
        "call",
        {"hw1f_mean_reversion": 0.03, "hw1f_sigma": 0.01, "tree_steps": 80, "mc_paths": 4000},
    )
    with pytest.raises((KeyError, ValueError), match=r"discounting|model|HullWhite1F|pricer"):
        price_instrument(bare, market, as_of, model="discounting")

    # Missing explicit tree_steps / mc_paths must be rejected.
    no_grid = _jamshidian_1y1y_bermudan("call", {"hw1f_mean_reversion": 0.03, "hw1f_sigma": 0.01})
    with pytest.raises((ValueError, RuntimeError), match="tree_steps"):
        price_instrument(no_grid, market, as_of, model="hull_white_1f")
    with pytest.raises((ValueError, RuntimeError), match="mc_paths"):
        price_instrument(no_grid, market, as_of, model="monte_carlo_hull_white_1f")

    for option_type, exact_ref in (("call", exact_payer_usd), ("put", exact_receiver_usd)):
        swaption = _jamshidian_1y1y_bermudan(
            option_type,
            {"hw1f_mean_reversion": 0.03, "hw1f_sigma": 0.01, "tree_steps": 120, "mc_paths": 8000},
        )
        tree_res = price_instrument(swaption, market, as_of, model="hull_white_1f", metrics=["expected_exercise_time"])
        assert tree_res.price == pytest.approx(exact_ref, rel=1e-2, abs=5.0)
        assert tree_res.get_metric("expected_exercise_time") == pytest.approx(1.0, abs=0.05)

        lsmc_res = price_instrument(
            swaption,
            market,
            as_of,
            model="monte_carlo_hull_white_1f",
            metrics=["hw_sigma_vega"],
        )
        se = lsmc_res.get_metric("mc_stderr")
        ci_low = lsmc_res.get_metric("mc_ci_95_low")
        ci_high = lsmc_res.get_metric("mc_ci_95_high")
        assert se > 0.0
        assert ci_low < lsmc_res.price < ci_high
        assert abs(lsmc_res.price - exact_ref) <= 3.5 * se + 2.0
        assert lsmc_res.get_metric("mc_num_paths") == pytest.approx(4000.0)
        assert lsmc_res.get_metric("mc_num_simulated_paths") >= 8000.0

        # Paired FD Student-t CI for hw_sigma_vega under MonteCarloHullWhite1F.
        vega = lsmc_res.get_metric("hw_sigma_vega")
        vega_se = lsmc_res.get_metric("hw_sigma_vega_mc_stderr")
        vega_lo = lsmc_res.get_metric("hw_sigma_vega_mc_ci_95_low")
        vega_hi = lsmc_res.get_metric("hw_sigma_vega_mc_ci_95_high")
        assert vega > 0.0
        assert vega_se > 0.0
        assert vega_lo < vega < vega_hi


def test_bermudan_lmm_config_and_calibration_runtime() -> None:
    """Scope 2 #20: explicit model_config.lmm_bermudan calibration and LMM MC pricing."""
    as_of = datetime.date(2025, 1, 1)
    market = _bermudan_market(as_of, rate=0.03, vol=0.20)
    lmm_cfg = {
        "displacement": 0.01,
        "loading_profile": "linear_two_factor_v1",
        "train_groups": 256,
        "price_groups": 512,
        "seed": "20260405",
        "antithetic": True,
        "min_steps_between_events": 2,
        "basis_degree": 2,
        "oos_lsmc": True,
    }
    swaption_uncalibrated = _jamshidian_1y1y_bermudan("call", {"lmm_bermudan": lmm_cfg})
    base_vol = calibrate_bermudan_lmm_base_vol(swaption_uncalibrated, market, as_of)
    base_vol_direct = calibrate_bermudan_lmm_base_vol_with_config(
        swaption_uncalibrated, market, as_of, 0.01, "linear_two_factor_v1"
    )
    assert base_vol > 0.0
    assert base_vol == pytest.approx(base_vol_direct, abs=1e-14)

    swaption = _jamshidian_1y1y_bermudan(
        "call",
        {"lmm_base_vol": base_vol, "lmm_bermudan": lmm_cfg},
    )
    res = price_instrument(
        swaption,
        market,
        as_of,
        model="lmm_monte_carlo",
        metrics=[],
    )
    assert res.price > 0.0
    assert res.get_metric("lmm_train_groups") == pytest.approx(256.0)
    assert res.get_metric("lmm_price_groups") == pytest.approx(512.0)
    se = res.get_metric("mc_stderr")
    assert se > 0.0
    assert res.get_metric("mc_ci_95_low") < res.price < res.get_metric("mc_ci_95_high")


def test_wave13b_equity_fx_and_promoted_bond_analytics() -> None:
    """Verify synced Equity.quantity, FxForward/FxSwap quote amounts, Bond fields, and promoted Bond APIs."""
    # Equity required finite signed quantity (including 0.0 and negative fractional).
    eq = (
        Equity
        .builder()
        .id("EQ-SHORT")
        .ticker("AAPL")
        .currency("USD")
        .quantity(-12.5)
        .quoted_spot(200.0)
        .discount_curve_id("USD-OIS")
        .build()
    )
    assert eq.quantity == -12.5
    with pytest.raises(ValueError, match="quantity"):
        Equity.builder().id("EQ-NAN").ticker("AAPL").currency("USD").quantity(float("nan")).discount_curve_id(
            "USD-OIS"
        ).build()

    # FxForward.quote_amount & FxSwap.{near_quote_amount, far_quote_amount}.
    fwd = FxForward.example().to_builder().quote_amount(Money(1_120_005.0, "USD")).build()
    assert fwd.quote_amount == Money(1_120_005.0, "USD")
    swap = (
        FxSwap
        .example()
        .to_builder()
        .near_quote_amount(Money(1_100_005.0, "USD"))
        .far_quote_amount(Money(1_110_005.0, "USD"))
        .build()
    )
    assert swap.near_quote_amount == Money(1_100_005.0, "USD")
    assert swap.far_quote_amount == Money(1_110_005.0, "USD")

    # Bond new fields & promoted functions.
    as_of = datetime.date(2024, 6, 30)
    bond = (
        Bond
        .example()
        .to_builder()
        .issue_price("par")
        .settled_history({"through_date": "2024-06-30", "flows": []})
        .yield_risk_compounding("street")
        .tree_grid_policy("exact_nodes")
        .instrument_pricing_overrides({
            "model_config": {
                "asw_forward_curve_id": "USD-SOFR-3M",
                "asw_index_id": "USD-SOFR-3M",
            }
        })
        .build()
    )
    assert bond.issue_price == "par"
    assert bond.settled_history == {"through_date": "2024-06-30", "flows": []}
    assert bond.yield_risk_compounding == "street"
    assert bond.tree_grid_policy == "exact_nodes"

    market = (
        MarketContext()
        .insert(DiscountCurve.flat("USD-OIS", as_of, 0.04, "act_365f"))
        .insert(DiscountCurve.flat("USD-TREASURY", as_of, 0.04, "act_365f"))
        .insert(ForwardCurve.flat("USD-SOFR-3M", as_of, 0.041, "act_365f"))
    )
    spec = AswSwapLegSpec(
        swap_discount_curve_id="USD-OIS",
        float_forward_curve_id="USD-SOFR-3M",
        float_index_id="USD-SOFR-3M",
        float_spread_bp=0.0,
    )
    assert spec.swap_discount_curve_id == "USD-OIS"
    assert json.loads(AswSwapLegSpec.from_json(spec.to_json()).to_json()) == json.loads(spec.to_json())

    par_spec = asw_par_with_spec(bond, market, as_of, 1_000_000.0, spec)
    mkt_spec = asw_market_with_spec(bond, market, as_of, 980_000.0, spec)
    par_fwd = asw_par_with_forward(bond, market, as_of, "USD-SOFR-3M", 0.0, 1_000_000.0)
    par_at_p = asw_par_at_price_with_forward(bond, market, as_of, "USD-SOFR-3M", 0.0, 980_000.0)
    assert all(isinstance(v, float) for v in (par_spec, mkt_spec, par_fwd, par_at_p))
    assert par_spec == pytest.approx(par_fwd, abs=1e-12)

    risk = bond_yield_risk(bond, market, as_of, "street")
    assert isinstance(risk, BondYieldRisk)
    assert risk.duration_mod > 0.0
    assert risk.yield_dv01 < 0.0
    assert json.loads(BondYieldRisk.from_json(risk.to_json()).to_json()) == json.loads(risk.to_json())

    hz = horizon_constant_yield_value(bond, market, datetime.date(2025, 6, 30), risk.yield_rate, "street")
    assert hz > 0.0

    moic = moic_with_issue_basis(bond, market, datetime.date(2024, 1, 15), "par")
    moic_worst = moic_to_worst_with_issue_basis(bond, market, datetime.date(2024, 1, 15), "par")
    assert moic == pytest.approx(moic_worst, abs=1e-12)
    assert moic > 1.0

    flows = [
        ("2024-07-15", Money.from_decimal(Decimal("21250"), "USD")),
        ("2025-01-15", Money.from_decimal(Decimal("1021250"), "USD")),
    ]
    moos_px = price_from_moosmuller_ytm(bond, flows, datetime.date(2024, 1, 15), 0.0425)
    assert moos_px > 0.0
    market_issue = (
        MarketContext()
        .insert(DiscountCurve.flat("USD-OIS", datetime.date(2024, 1, 15), 0.04, "act_365f"))
        .insert(DiscountCurve.flat("USD-TREASURY", datetime.date(2024, 1, 15), 0.04, "act_365f"))
        .insert(ForwardCurve.flat("USD-SOFR-3M", datetime.date(2024, 1, 15), 0.04, "act_365f"))
    )
    ispread_px = price_from_i_spread_on_path(
        bond, market_issue, datetime.date(2024, 1, 15), flows, datetime.date(2025, 1, 15), 0.01
    )
    assert ispread_px > 0.0

    assert resolve_settlement_date_strict(1, "usny", "following", "2024-01-15", "2024-06-28") == datetime.date(
        2024, 7, 1
    )
