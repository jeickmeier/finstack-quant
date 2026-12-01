"""Validation parity for core configuration bindings."""

from decimal import Decimal
import json
import math

import numpy as np
import pytest

from finstack_quant.core.config import FinstackConfig, ToleranceConfig
from finstack_quant.core.money import Money


@pytest.mark.parametrize("scale", [29, 2**31, 2**32 - 1])
@pytest.mark.parametrize("kind", ["ingest", "output"])
def test_config_scale_rejects_invalid_updates_and_json_values(scale: int, kind: str) -> None:
    base = FinstackConfig()
    base_json = base.to_json()
    config = getattr(base, f"with_{kind}_scale")("USD", 4)
    assert base.to_json() == base_json
    assert getattr(config, f"{kind}_scale")("USD") == 4

    with_scale = getattr(config, f"with_{kind}_scale")
    original = config.to_json()
    with pytest.raises(ValueError, match=r"0\.\.=28"):
        with_scale("USD", scale)
    assert config.to_json() == original
    with pytest.raises(ValueError, match=r"0\.\.=28"):
        with_scale("EUR", scale)
    assert config.to_json() == original

    payload = json.loads(original)
    payload["rounding"][f"{kind}_scale"]["overrides"]["USD"] = scale
    with pytest.raises(ValueError, match=r"0\.\.=28"):
        FinstackConfig.from_json(json.dumps(payload))


@pytest.mark.parametrize("scale", [True, np.bool_(False)])
@pytest.mark.parametrize("kind", ["ingest", "output"])
def test_config_scale_rejects_boolean_values(scale: bool | np.bool_, kind: str) -> None:
    config = FinstackConfig()
    with_scale = getattr(config, f"with_{kind}_scale")
    with pytest.raises(TypeError, match="scale must be an integer, not bool"):
        with_scale("USD", scale)


def test_config_maximum_scale_preserves_small_nonzero_money() -> None:
    config = FinstackConfig(rounding_mode="bankers")
    config = config.with_ingest_scale("USD", 28)
    config = config.with_output_scale("USD", 28)
    restored = FinstackConfig.from_json(config.to_json())
    assert restored.ingest_scale("USD") == 28
    assert restored.output_scale("USD") == 28
    money = Money.from_decimal(Decimal("1e-28"), "USD", config=restored)
    assert money.amount_decimal == Decimal("1e-28")


@pytest.mark.parametrize("bad", [0.0, -1.0, math.nan, math.inf])
def test_tolerance_config_rejects_nonpositive_and_nonfinite_values(bad: float) -> None:
    with pytest.raises(ValueError, match="finite and positive"):
        ToleranceConfig(generic_epsilon=bad)


def test_config_extension_insertion_validates_key() -> None:
    config = FinstackConfig()
    config.set_extension("calibration.config.v1", {"enabled": True})
    with pytest.raises(ValueError, match="invalid config extension key"):
        config.set_extension("not namespaced", {"enabled": True})
    assert "not namespaced" not in config.extension_keys()


@pytest.mark.parametrize("value", ["true", "null", "123", '{"enabled":true}', "text", True, None, [1, "true"]])
def test_extension_values_remain_native_json_values(value: object) -> None:
    config = FinstackConfig()
    config.set_extension("example.settings.v1", value)
    assert config.get_extension("example.settings.v1") == value


def test_currency_equality_is_typed_and_hash_consistent() -> None:
    from finstack_quant.core.currency import Currency

    usd = Currency("USD")
    same = Currency("usd")
    assert usd == same
    assert hash(usd) == hash(same)
    assert usd != "USD"
    assert usd != "usd"
    assert len({usd, same, "USD", "usd"}) == 3


def test_rating_scale_signed_zero_equality_matches_its_levels() -> None:
    from finstack_quant.core.rating_scales import RatingLevel, ScorecardScale

    positive = RatingLevel("A", 0.0, 0.0)
    negative = RatingLevel("A", -0.0, -0.0)
    assert positive == negative
    assert ScorecardScale("zero", [positive]) == ScorecardScale("zero", [negative])


def test_tiny_annual_zero_rate_avoids_subtractive_cancellation() -> None:
    from finstack_quant.core.market_data import DiscountCurve

    df = 1.0 - 1e-8
    curve = DiscountCurve(
        "TINY", "2025-01-01", [(0, 1), (1, df)], interp="log_linear", extrapolation="extend", day_count="act_365f"
    )
    assert abs(curve.zero_rate(1, "periodic(1)") - (1 - df) / df) < 1e-23
    with pytest.raises(ValueError, match="unknown compounding"):
        curve.zero_rate(1, "annual")
