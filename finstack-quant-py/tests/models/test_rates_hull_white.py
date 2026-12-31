"""Hull-White one-factor scalar bindings.

Independent closed-form references use the Gaussian OU variance and
statistics.NormalDist for discounted lognormal bond and forward-ratio
options. For delayed payments the forward uses the covariance with the
payment bond under the accrual-end measure. Prices are per unit notional.
"""

import datetime
import json
import math
import pickle

import pytest

from finstack_quant.core.market_data import DiscountCurve
from finstack_quant.models.rates.hull_white import (
    HullWhiteParams,
    hw1f_cap_floor_price,
    hw1f_caplet_forward_rate_normal_vol,
    hw1f_convexity_adjustment,
    hw1f_zcb_option_price,
)


def test_params_constant_and_piecewise_agree_with_scalars() -> None:
    params = HullWhiteParams(0.05, 0.01)
    assert params.get_times() == [0.0]
    assert params.get_values() == [0.01]
    assert json.loads(params.to_json())["volatility"] == {"times": [0.0], "values": [0.01]}
    assert params.get_sigma(2.0) == 0.01
    assert params.bond_vol(0.0, 1.0, 2.0) == pytest.approx(0.009515267115656556, abs=1e-15)
    assert params.state_variance(1.0) == pytest.approx(9.516258196404042e-05, abs=1e-17)
    assert HullWhiteParams.from_json(params.to_json()) == params
    assert pickle.loads(pickle.dumps(params)) == params  # noqa: S301

    stepped = HullWhiteParams.piecewise(0.05, [0.0, 1.0], [0.01, 0.02])
    assert stepped.get_sigma(1.0) == 0.02
    assert stepped.get_sigma(1.5) == 0.02
    for bad_time in (-1.0, float("inf"), float("nan")):
        with pytest.raises(ValueError, match=r"finite nonnegative time"):
            stepped.get_sigma(bad_time)
    with pytest.raises(ValueError, match="finite nonnegative"):
        stepped.state_covariance(1.0, -1.0)
    with pytest.raises(RuntimeError):
        HullWhiteParams(0.05, 1e200).state_variance(1.0)
    assert HullWhiteParams(0.0, 0.01).state_variance(2.0) == pytest.approx(0.0002)
    with pytest.raises(ValueError, match=r"first knot must be 0.0"):
        HullWhiteParams.piecewise(0.05, [0.5, 1.0], [0.01, 0.02])


def test_hull_white_scales_before_rounding_requested_output() -> None:
    for sigma in (1e-200, 1e200):
        params = HullWhiteParams.piecewise(0.0, [0.0, 0.5], [sigma, sigma])
        with pytest.raises(RuntimeError):
            params.state_variance(1.0)
        assert params.bond_vol(0.0, 1.0, 2.0) == pytest.approx(sigma, rel=1e-13, abs=0.0)
        assert HullWhiteParams(0.0, sigma).bond_vol(0.0, 1.0, 2.0) == pytest.approx(sigma, rel=1e-13, abs=0.0)
    covariance = HullWhiteParams(1.0, 1e150).state_covariance(1.0, 801.0)
    assert covariance == pytest.approx(1.5857408692258135e-48, rel=2e-13, abs=0.0)
    assert hw1f_zcb_option_price(0.9, 0.81, 0.9, 0.0, True) == 1.3322676295501878e-17
    zero = HullWhiteParams(0.0, 0.0)
    for period in ((0.0, 1.0, 2.0, 2.0, 1.0), (1.0, 1.0, 2.0, 2.0, 0.0), (1.0, 1.0, 2.0, 0.0, 1.0)):
        with pytest.raises(ValueError, match="caplet"):
            hw1f_caplet_forward_rate_normal_vol(zero, period, (1.0, 1.0, 1.0), 1e-14, 1e-12)


def test_scalar_kernels_satisfy_known_identities() -> None:
    call = hw1f_zcb_option_price(0.98, 0.94, 0.96, 0.03, True)
    put = hw1f_zcb_option_price(0.98, 0.94, 0.96, 0.03, False)
    assert call == pytest.approx(0.010859061834979412, abs=1e-14)
    assert put == pytest.approx(0.01165906183497942, abs=1e-14)
    assert hw1f_zcb_option_price(1.0, 1.0, 1.0, 1e-16, True) > 0.0
    with pytest.raises(ValueError, match="bond option"):
        hw1f_zcb_option_price(1.0, 1.0, 1.0, -1.0, False)
    ho_lee = hw1f_convexity_adjustment(HullWhiteParams(1e-12, 0.01), 0.0, 1.0, 1.25, 0.25, 0.06)
    assert ho_lee == pytest.approx(7.612428633249662e-05)
    period = (4.0, 4.0, 5.0, 5.0, 1.0)
    factors = (1.04, 1.0, 0.97)
    sigma = hw1f_caplet_forward_rate_normal_vol(HullWhiteParams(0.05, 0.012), period, factors, 1e-14, 1e-12)
    assert sigma == pytest.approx(0.011051228604663598, abs=1e-15)
    assert hw1f_caplet_forward_rate_normal_vol(HullWhiteParams(0.05, 0.0), period, factors, 1e-14, 1e-12) == 0.0


@pytest.mark.parametrize("invalid", [math.nan, math.inf, -math.inf, -0.01])
def test_convexity_invalid_parameters_remain_visible_at_zero_expiry(invalid: float) -> None:
    with pytest.raises(ValueError, match="kappa"):
        HullWhiteParams(invalid, 0.01)
    with pytest.raises(ValueError, match="non-negative"):
        HullWhiteParams(0.05, invalid)
    with pytest.raises(ValueError, match="accrual"):
        hw1f_convexity_adjustment(HullWhiteParams(0.05, 0.01), 0.0, 0.0, 1.0, invalid, 0.06)


def test_short_bond_vol_and_delayed_floor() -> None:
    assert HullWhiteParams(5e-324, 1.0).bond_vol(0.0, 1.0, 2.5) == 1.5
    model = HullWhiteParams(1e-10, 0.01)
    assert model.bond_vol(0.0, 1e-7, 1.0000001) == pytest.approx(3.16227766e-6, abs=1e-15)
    with pytest.raises(ValueError, match="bond option times"):
        HullWhiteParams(0.0, 0.01).bond_vol(1.0, 0.5, 2.0)
    flat = DiscountCurve.flat("USD", datetime.date(2025, 1, 1), 0.0, "act_365f")
    periods = [(1.0, 1.0, 2.0, 3.0, 1.0)]
    assert hw1f_cap_floor_price(HullWhiteParams(0.0, 30.0), periods, 0.0, False, flat, flat) == 1.0
    with pytest.raises(RuntimeError):
        hw1f_cap_floor_price(HullWhiteParams(0.0, 0.0), [(1.0, 1.0, 2.0, 2.0, 1e-200)], 1e-200, False, flat, flat)


def test_cap_floor_prices_with_distinct_discount_and_projection_curves() -> None:
    curve = DiscountCurve.flat("USD-OIS", datetime.date(2025, 1, 1), 0.03, "act_365f")
    periods = [(0.99, 1.0, 2.0, 2.0, 1.0)]
    cap = hw1f_cap_floor_price(HullWhiteParams(0.05, 0.01), periods, 0.025, True, curve, curve)
    floor = hw1f_cap_floor_price(HullWhiteParams(0.05, 0.01), periods, 0.025, False, curve, curve)
    assert cap == pytest.approx(0.0067831424366822084, abs=1e-13)
    assert floor == pytest.approx(0.0016462558120290591, abs=1e-13)
    projection = DiscountCurve.flat("USD-FWD", datetime.date(2025, 1, 1), 0.04, "act_365f")
    projected_cap = hw1f_cap_floor_price(HullWhiteParams(0.05, 0.01), periods, 0.025, True, curve, projection)
    projected_floor = hw1f_cap_floor_price(HullWhiteParams(0.05, 0.01), periods, 0.025, False, curve, projection)
    assert projected_cap == pytest.approx(0.015095468658792188, abs=1e-13)
    assert projected_floor == pytest.approx(0.0002054422758917246, abs=1e-13)
    assert projected_cap > cap
    other_discount = DiscountCurve.flat("USD-OIS-OTHER", datetime.date(2025, 1, 1), 0.06, "act_365f")
    other_cap = hw1f_cap_floor_price(HullWhiteParams(0.05, 0.01), periods, 0.025, True, other_discount, projection)
    assert other_cap == pytest.approx(0.014216377000683069, abs=1e-13)
    with pytest.raises(TypeError):
        hw1f_cap_floor_price(HullWhiteParams(0.05, 0.01), periods, 0.025, True, curve)
    with pytest.raises(TypeError):
        hw1f_cap_floor_price(HullWhiteParams(0.05, 0.01), periods, 0.025, True, curve, None)
    with pytest.raises(ValueError, match="invalid term caplet"):
        hw1f_cap_floor_price(HullWhiteParams(0.05, 0.01), [(1.0, 0.5, 2.0, 2.0, 1.0)], 0.025, True, curve, curve)


def test_payment_lag_uses_projection_accrual_dates_and_payment_numeraire() -> None:
    curve = DiscountCurve.flat("USD", datetime.date(2025, 1, 1), 0.03, "act_365f")
    params = HullWhiteParams(0.07, 0.025)
    for payment, expected_cap, expected_floor in [
        (2.5, 0.007373450649835084, 0.0049394744083284415),
        (2.52, 0.007363523221230918, 0.00494072366056926),
        (2.72, 0.007265310391743439, 0.004952844691991822),
    ]:
        periods = [(2.0, 2.02, 2.52, payment, 0.5)]
        cap = hw1f_cap_floor_price(params, periods, 0.025, True, curve, curve)
        floor = hw1f_cap_floor_price(params, periods, 0.025, False, curve, curve)
        assert cap == pytest.approx(expected_cap, abs=1e-13)
        assert floor == pytest.approx(expected_floor, abs=1e-13)
