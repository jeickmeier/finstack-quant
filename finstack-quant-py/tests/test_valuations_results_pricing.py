"""ValuationResult ergonomics, metric-key rendering, pricing error kinds and typed pricing options."""

from __future__ import annotations

import datetime
import json
import pickle

import pandas as pd
import pytest

from finstack_quant.core.currency import Currency
from finstack_quant.core.dates import DayCount, StubKind, Tenor
from finstack_quant.core.market_data import DiscountCurve, MarketContext
from finstack_quant.core.money import Money
from finstack_quant.core.types import Rate
from finstack_quant.valuations import ValuationResult, VarResult, calculate_var, schema
from finstack_quant.valuations.instruments import (
    Bond,
    CdsOption,
    CreditDefaultSwap,
    FixedLegSpec,
    FloatLegSpec,
    InterestRateSwap,
    MarketHistory,
    MetricPricingOverrides,
    PriceExtras,
    TermLoan,
    instrument_cashflows,
    instrument_envelope_from_spec,
    metric_metadata,
    price_instrument,
    standard_option_greeks,
    validate_instrument_json,
)
from tests._bond_factory import make_fixed_bond
from tests.tests_typed_helpers import projection_curve

AS_OF = datetime.date(2024, 1, 15)


def _market() -> MarketContext:
    return (
        MarketContext()
        .insert(
            DiscountCurve(
                "USD-OIS",
                AS_OF,
                [(0.0, 1.0), (1.0, 0.96), (5.0, 0.82), (10.0, 0.67)],
                interp="monotone_convex",
                extrapolation="extend",
                day_count="act_365f",
            )
        )
        .insert(projection_curve("USD-SOFR-3M", AS_OF, [(0.0, 0.04), (5.0, 0.042), (10.0, 0.045)]))
    )


def _bond() -> Bond:
    return make_fixed_bond(
        "B1",
        Money(1_000_000.0, Currency("USD")),
        Rate(0.05),
        AS_OF,
        datetime.date(2029, 1, 15),
        StubKind.NONE,
        "USD-OIS",
    )


def _swap() -> InterestRateSwap:
    # Spot-starting 5y pay-fixed USD swap. The term leg keeps unadjusted
    # accrual dates and observes the benchmark on its publication calendar.
    start = datetime.date(2024, 1, 17)
    end = datetime.date(2029, 1, 17)
    fixed = FixedLegSpec(
        discount_curve_id="USD-OIS",
        rate="0.04",
        frequency=Tenor.semi_annual(),
        day_count=DayCount.THIRTY_360,
        business_day_convention="modified_following",
        start=start,
        end=end,
    )
    floating = FloatLegSpec(
        discount_curve_id="USD-OIS",
        index_id="USD-SOFR-3M",
        forward_curve_id="USD-SOFR-3M",
        spread_bp="0",
        frequency=Tenor.quarterly(),
        day_count=DayCount.ACT_360,
        business_day_convention="modified_following",
        start=start,
        end=end,
    )
    return (
        InterestRateSwap
        .builder()
        .id("SWP-5Y")
        .notional(Money(10_000_000.0, Currency("USD")))
        .side("pay")
        .fixed_leg(fixed)
        .float_leg(floating)
        .build()
    )


# Metric keys are literal (no Rust identifier escaping)


def test_metric_keys_have_no_rust_escaping() -> None:
    result = price_instrument(_swap(), _market(), AS_OF, metrics=["pv01", "bucketed_dv01"])
    keys = list(result.metrics)

    assert not any("_x2d" in key or "_x5f" in key for key in keys), keys
    assert "pv01::USD-OIS" in keys
    assert any(key.startswith("bucketed_dv01::USD-OIS::") and key.endswith("y") for key in keys), keys

    columns = list(result.to_pandas().columns)
    assert not any("_x2d" in column or "_x5f" in column for column in columns), columns
    assert "pv01::USD-OIS" in columns
    assert result.to_arrow().column_names() == columns
    assert result.to_polars().columns == columns
    assert result.to_pyarrow().column_names == columns

    payload = json.loads(result.to_json())
    assert "pv01::USD-OIS" in payload["measures"]
    assert not any("_x2d" in key for key in payload["measures"])

    round_trip = ValuationResult.from_json(result.to_json())
    assert list(round_trip.metrics) == keys
    assert round_trip == result

    assert result.get_metric("pv01::USD_x2dOIS") is None
    assert "pv01::USD_x2dOIS" not in result
    with pytest.raises(KeyError):
        result["pv01::USD_x2dOIS"]


@pytest.mark.parametrize("key", ["pv01::USD_x2dOIS", "pv01::curve_xray", "bucketed_dv01::"])
def test_noncanonical_keys_from_json_are_rejected(key: str) -> None:
    result = price_instrument(_bond(), _market(), AS_OF)
    payload = json.loads(result.to_json())
    payload["measures"] = {key: 12.5}
    with pytest.raises(ValueError, match="noncanonical"):
        ValuationResult.from_json(json.dumps(payload))


def test_canonical_keys_preserve_distinct_escape_labels() -> None:
    result = price_instrument(_bond(), _market(), AS_OF)
    payload = json.loads(result.to_json())
    payload["measures"] = {"pv01::USD-OIS": 12.5, "pv01::USD_x5fx2dOIS": 3.0}
    restored = ValuationResult.from_json(json.dumps(payload))
    assert restored.metric_series("pv01") == [(["USD-OIS"], 12.5), (["USD_x2dOIS"], 3.0)]
    assert restored.get_metric("pv01::USD-OIS") == 12.5
    assert restored.get_metric("pv01::USD_x5fx2dOIS") == 3.0


# ValuationResult ergonomics


def test_valuation_result_dict_access_and_money_value() -> None:
    result = price_instrument(_bond(), _market(), AS_OF, metrics=["ytm", "dv01", "duration_mod"])

    assert isinstance(result.value, Money)
    assert str(result.value.currency) == "USD"
    assert result.value.amount == pytest.approx(result.price)

    metrics = result.metrics
    assert list(metrics) == list(result.metrics)
    assert metrics["dv01"] == result["dv01"] == result.get_metric("dv01")
    assert "ytm" in result
    assert "vega" not in result

    with pytest.raises(KeyError) as excinfo:
        result["DV01"]
    assert "dv01" in str(excinfo.value)

    assert result.explanation is None

    units = result.metric_units()
    assert units["ytm"] == "decimal"
    assert units["dv01"] == "currency"
    assert units["duration_mod"] == "years"

    html = result._repr_html_()
    assert isinstance(html, str)
    assert "<table" in html
    assert ValuationResult.__doc__
    assert "Valuation envelope" in ValuationResult.__doc__


def test_valuation_result_structural_equality_and_pickle() -> None:
    result = price_instrument(_bond(), _market(), AS_OF, metrics=["ytm"])
    clone = pickle.loads(pickle.dumps(result))  # noqa: S301
    assert clone == result
    assert result != "not a result"

    other = price_instrument(_bond(), _market(), AS_OF, metrics=["dv01"])
    assert other != result


def test_long_and_series_dataframes() -> None:
    result = price_instrument(_swap(), _market(), AS_OF, metrics=["dv01", "bucketed_dv01"])

    long_table = result.to_long_table()
    assert long_table.column_names() == ["key", "metric", "curve", "bucket", "unit", "value"]
    long = long_table.to_pandas()
    assert list(long.columns) == ["key", "metric", "curve", "bucket", "unit", "value"]
    scalar = long[long["metric"] == "dv01"]
    assert len(scalar) == 1
    assert scalar["curve"].isna().all()
    buckets = long[(long["metric"] == "bucketed_dv01") & long["bucket"].notna()]
    assert set(buckets["curve"]) == {"USD-OIS", "USD-SOFR-3M"}

    series_table = result.metric_series_table("bucketed_dv01")
    series = series_table.to_pandas()
    assert list(series.columns) == ["key", "metric", "curve", "bucket", "unit", "value"]
    assert len(series) == len(result.metric_series("bucketed_dv01"))
    for (_, row), (path, value) in zip(series.iterrows(), result.metric_series("bucketed_dv01"), strict=True):
        assert [row["curve"], row["bucket"]] == path
        assert row["value"] == value


# Error kinds survive the pricer boundary


def test_missing_curve_raises_key_error() -> None:
    with pytest.raises(KeyError, match="USD-OIS"):
        price_instrument(_bond(), MarketContext(), AS_OF)


def test_cds_missing_curve_raises_key_error() -> None:
    with pytest.raises(KeyError, match="USD-OIS"):
        price_instrument(CreditDefaultSwap.example(), MarketContext(), AS_OF)


def test_validation_failure_raises_value_error() -> None:
    # A seasoned floating leg without a fixing series is a validation failure.
    start = datetime.date(2023, 7, 17)
    end = datetime.date(2028, 7, 17)
    seasoned = (
        InterestRateSwap
        .builder()
        .id("SWP-SEASONED")
        .notional(Money(1_000_000.0, Currency("USD")))
        .side("pay")
        .fixed_leg(
            FixedLegSpec(
                discount_curve_id="USD-OIS",
                rate="0.04",
                frequency=Tenor.semi_annual(),
                day_count=DayCount.THIRTY_360,
                business_day_convention="modified_following",
                start=start,
                end=end,
            )
        )
        .float_leg(
            FloatLegSpec(
                discount_curve_id="USD-OIS",
                index_id="USD-SOFR-3M",
                forward_curve_id="USD-SOFR-3M",
                spread_bp="0",
                frequency=Tenor.quarterly(),
                day_count=DayCount.ACT_360,
                business_day_convention="modified_following",
                start=start,
                end=end,
            )
        )
        .build()
    )
    with pytest.raises(ValueError, match="fixings"):
        price_instrument(seasoned, _market(), AS_OF)


def test_unknown_metric_error_is_short_and_case_folded() -> None:
    with pytest.raises(ValueError, match=r"Unknown metric") as excinfo:
        price_instrument(_bond(), _market(), AS_OF, metrics=["DV01"])
    message = str(excinfo.value)
    assert "dv01" in message
    suggestions = message.rsplit("Did you mean", maxsplit=1)[-1]
    assert suggestions.count(",") <= 4, message


# price_instrument signature: `instrument` keyword, typed/dict options


def test_capture_scope_is_limited_to_the_base_price() -> None:
    market = _market()
    bond = _bond()
    baseline = price_instrument(bond, market, AS_OF, metrics=["dv01"])
    extras = PriceExtras(capture={"tree": {}}, explain=True)
    restored = PriceExtras.from_json(extras.to_json())
    assert restored.capture == extras.capture
    for instrument, options in [(bond, restored), (json.loads(bond.to_json()), json.loads(extras.to_json()))]:
        result = price_instrument(instrument, market, AS_OF, metrics=["dv01"], extras=options)
        assert result.price == baseline.price
        assert result.metrics == baseline.metrics
        assert result.explanation
        assert result.explanation["total_entries"] == len(result.explanation["entries"])
        assert "unavailable_reason" not in result.explanation
        assert result.capture.error
        assert result.capture.tree is None
        assert result.capture.paths is None
        assert ValuationResult.from_json(result.to_json()).capture.error == result.capture.error
        with pytest.raises(ValueError, match="capture"):
            standard_option_greeks(instrument, market, AS_OF, extras=options)
    with pytest.raises(ValueError, match="capture"):
        price_instrument(bond, market, AS_OF, extras={"capture": {}})


def test_price_instrument_keyword_and_typed_options() -> None:
    market = _market()
    by_keyword = price_instrument(instrument=_bond(), market=market, as_of=AS_OF, metrics=["theta"])
    assert "theta" in by_keyword

    opts = MetricPricingOverrides(theta_period="1W", theta_day_basis="trading_252")
    assert str(opts.theta_period) == "1W"
    assert opts.theta_day_basis == "trading_252"
    assert opts == MetricPricingOverrides.from_json(opts.to_json())
    assert pickle.loads(pickle.dumps(opts)) == opts  # noqa: S301
    assert 'theta_day_basis="trading_252"' in repr(opts)
    assert "theta_period=" in repr(opts)

    typed = price_instrument(
        _bond(),
        market,
        AS_OF,
        metrics=["theta"],
        extras=PriceExtras(metric_pricing_overrides=json.loads(opts.to_json())),
    )
    as_dict = price_instrument(
        _bond(),
        market,
        AS_OF,
        metrics=["theta"],
        extras={
            "metric_pricing_overrides": {
                "theta_period": {"count": 1, "unit": "weeks"},
                "theta_day_basis": "trading_252",
            }
        },
    )
    extras_text = json.dumps({
        "metric_pricing_overrides": {
            "theta_period": {"count": 1, "unit": "weeks"},
            "theta_day_basis": "trading_252",
        }
    })
    as_str = price_instrument(_bond(), market, AS_OF, metrics=["theta"], extras=json.loads(extras_text))
    with pytest.raises(TypeError, match="extras must be a PriceExtras or dict"):
        price_instrument(_bond(), market, AS_OF, metrics=["theta"], extras=extras_text)
    assert typed["theta"] == as_dict["theta"] == as_str["theta"]
    assert typed["theta"] != by_keyword["theta"]

    with pytest.raises(ValueError, match=r"Invalid tenor"):
        MetricPricingOverrides(theta_period="soon")
    with pytest.raises(ValueError, match=r"invalid theta_day_basis 'nope'.*expected.*calendar_365.*trading_252"):
        MetricPricingOverrides(theta_day_basis="nope")
    with pytest.raises(ValueError, match=r"MetricPricingOverrides"):
        MetricPricingOverrides.from_json('{"theta_period": "1W"}')  # schema-rejection-test: retired string form


def test_market_history_typed_twin() -> None:
    scenarios = [
        {
            "date": "2024-01-12",
            "shifts": [
                {
                    "factor": {
                        "type": "discount_rate",
                        "curve_id": "USD-OIS",
                        "tenor_years": 5.0,
                        "grid_years": [3.0, 5.0, 7.0],
                    },
                    "shift": 0.001,
                }
            ],
        },
        {
            "date": "2024-01-11",
            "shifts": [
                {
                    "factor": {
                        "type": "discount_rate",
                        "curve_id": "USD-OIS",
                        "tenor_years": 5.0,
                        "grid_years": [3.0, 5.0, 7.0],
                    },
                    "shift": -0.0005,
                }
            ],
        },
    ]
    history = MarketHistory(AS_OF, scenarios)
    assert len(history) == 2
    assert history.base_date == AS_OF
    assert set(json.loads(history.to_json())) == {"base_date", "scenarios"}
    # schema-rejection-test: history length is defined solely by the sample.
    with pytest.raises(ValueError, match="window_days"):
        MarketHistory.from_json('{"base_date":"2024-01-15","window_days":2,"scenarios":[]}')
    assert history.scenarios[0]["date"] == "2024-01-12"
    assert pickle.loads(pickle.dumps(history)).to_json() == history.to_json()  # noqa: S301

    frame = history.to_pandas()
    assert list(frame.columns)[:3] == ["date", "type", "curve_id"]
    assert frame["shift"].tolist() == [0.001, -0.0005]
    assert (frame["type"] == "discount_rate").all()
    assert history.to_arrow().num_rows == len(frame)
    assert history.to_polars().height == len(frame)

    cfg = {"confidence_level": 0.95, "method": "full_revaluation"}
    typed = price_instrument(
        _bond(),
        _market(),
        AS_OF,
        metrics=["hvar"],
        extras={"market_history": history, "metric_pricing_overrides": {"var_config": cfg}},
    )
    as_dict = price_instrument(
        _bond(),
        _market(),
        AS_OF,
        metrics=["hvar"],
        extras={"market_history": json.loads(history.to_json()), "metric_pricing_overrides": {"var_config": cfg}},
    )
    assert typed["hvar"] == as_dict["hvar"]


def test_instrument_cashflows_accepts_typed_instrument_and_date() -> None:
    envelope = instrument_cashflows(_bond(), _market(), AS_OF, "discounting")
    frame = envelope.to_pandas()
    assert envelope.instrument_id == "B1"
    assert isinstance(frame, pd.DataFrame)
    assert len(frame) > 0
    assert str(frame["date"].dtype).startswith("datetime64")
    arrow = envelope.to_arrow()
    assert arrow.num_rows == len(frame)
    assert ("date", "Date32", False) in arrow.schema()
    assert ("reset_date", "Date32", True) in arrow.schema()
    assert arrow.to_dict()["reset_date"] == [None] * len(frame)
    assert envelope.to_polars().height == len(frame)
    assert pickle.loads(pickle.dumps(envelope)).to_json() == envelope.to_json()  # noqa: S301
    assert envelope.total_pv == pytest.approx(price_instrument(_bond(), _market(), AS_OF).price, abs=0.01)


def test_metric_metadata_exposes_price_and_contract_conventions() -> None:
    quote, cash, vega, futures, charge_off = metric_metadata([
        "clean_price_pct",
        "clean_price",
        "embedded_option_vega",
        "futures_price",
        "abs_charge_off",
    ])
    assert (quote["unit"], quote["normalization"]) == ("percent", "per_hundred")
    assert quote["by_instrument"]["bond"]["denominator"] == "initial_face"
    assert quote["by_instrument"]["structured_credit"]["denominator"] == "current_face"
    assert (cash["unit"], cash["normalization"]) == ("currency", "amount")
    assert (vega["unit"], vega["denominator"]) == ("currency", "short_rate_sigma")
    assert charge_off["unit"] == "percent"
    assert futures["unit"] == "unknown"
    assert {key: row["unit"] for key, row in futures["by_instrument"].items()} == {
        "bond_future": "price_points",
        "interest_rate_future": "index_points",
        "equity_future": "price_points",
        "equity_total_return_future": "index_points",
        "fx_future": "fx_rate",
        "commodity_future": "currency_per_unit",
    }


def test_metric_metadata_describes_canonical_keys() -> None:
    keys = [
        "ytm",
        "bucketed_dv01::A_x3a_x3aB::5y",
        "custom_metric",
        "pv01::USD-OIS",
        "ytm",
    ]
    metadata = metric_metadata(keys)
    assert [entry["key"] for entry in metadata] == keys
    assert metadata[0] == {
        "key": "ytm",
        "metric": "ytm",
        "components": [],
        "coordinates": [],
        "unit": "decimal",
        "group": "Pricing",
        "bucketed": False,
    }
    assert metadata[1] == {
        "key": "bucketed_dv01::A_x3a_x3aB::5y",
        "metric": "bucketed_dv01",
        "components": ["A::B", "5y"],
        "coordinates": [{"group": "A::B", "value": None}, {"group": "", "value": 5.0}],
        "unit": "currency",
        "group": "Sensitivity",
        "bucketed": True,
    }
    assert metadata[2] == {
        "key": "custom_metric",
        "metric": "custom_metric",
        "components": [],
        "coordinates": [],
        "unit": "unknown",
        "group": None,
        "bucketed": False,
    }
    assert metadata[3]["components"] == ["USD-OIS"]
    assert metadata[3]["bucketed"] is False
    assert metric_metadata([]) == []
    with pytest.raises(ValueError, match="noncanonical composite metric key"):
        metric_metadata(["pv01::USD_x2dOIS"])


def test_validate_instrument_json_merges_overrides_before_validation() -> None:
    document = json.loads(_bond().to_json())
    document["instrument"]["spec"]["metric_pricing_overrides"] = {"theta_period": "invalid"}
    raw = json.dumps(document)

    with pytest.raises(ValueError, match="invalid instrument envelope JSON"):
        validate_instrument_json(raw)
    prepared = validate_instrument_json(raw, metric_pricing_overrides={"theta_period": {"count": 1, "unit": "weeks"}})
    assert json.loads(prepared)["instrument"]["spec"]["metric_pricing_overrides"]["theta_period"] == {
        "count": 1,
        "unit": "weeks",
    }
    assert validate_instrument_json(prepared) == prepared
    for text in ('{"theta_period":{"count":1,"unit":"weeks"}}', "{"):
        with pytest.raises(TypeError, match="metric_pricing_overrides"):
            validate_instrument_json(raw, metric_pricing_overrides=text)


@pytest.mark.parametrize("patch", [{}, {"theta_day_basis": "trading_252"}])
def test_partial_metric_override_patch_retains_existing_theta_period(patch: dict) -> None:
    document = json.loads(_bond().to_json())
    period = {"count": 1, "unit": "weeks"}
    document["instrument"]["spec"]["metric_pricing_overrides"] = {"theta_period": period}
    raw = json.dumps(document)
    baseline = price_instrument(document, _market(), AS_OF, metrics=["theta"])
    prepared = json.loads(validate_instrument_json(raw, metric_pricing_overrides=patch))
    assert prepared["instrument"]["spec"]["metric_pricing_overrides"]["theta_period"] == period
    patched = price_instrument(
        document, _market(), AS_OF, metrics=["theta"], extras={"metric_pricing_overrides": patch}
    )
    assert patched["theta"] == pytest.approx(baseline["theta"])


def test_explicit_null_metric_override_patch_clears_theta_period() -> None:
    document = json.loads(_bond().to_json())
    document["instrument"]["spec"]["metric_pricing_overrides"] = {
        "theta_period": {"count": 1, "unit": "weeks"},
    }
    patched = price_instrument(
        document, _market(), AS_OF, metrics=["theta"], extras={"metric_pricing_overrides": {"theta_period": None}}
    )
    baseline = price_instrument(_bond(), _market(), AS_OF, metrics=["theta"])
    assert patched["theta"] == pytest.approx(baseline["theta"])


@pytest.mark.parametrize(
    ("quote_field", "low_quote", "high_quote"),
    [("quoted_z_spread", 0.0, 0.05), ("quoted_clean_price_pct", 80.0, 110.0)],
)
def test_term_loan_cs01_uses_the_quote_anchor(quote_field: str, low_quote: float, high_quote: float) -> None:
    results = []
    for quote in (low_quote, high_quote):
        document = json.loads(TermLoan.example().to_json())
        document["instrument"]["spec"]["instrument_pricing_overrides"] = {
            "market_quotes": {quote_field: quote},
        }
        result = price_instrument(document, _market(), AS_OF, model="discounting", metrics=["cs01", "bucketed_cs01"])
        assert result["bucketed_cs01"] == pytest.approx(result["cs01"])
        results.append(result["cs01"])
    assert results[0] != pytest.approx(results[1])


def test_call_time_metric_patch_preserves_key_presence_in_both_extras_forms() -> None:
    market = _market()
    period = {"count": 1, "unit": "weeks"}
    envelope = json.loads(_bond().to_json())
    envelope["instrument"]["spec"]["metric_pricing_overrides"] = {"theta_period": period}
    stored = Bond.from_json(json.dumps(envelope))
    weekly = price_instrument(stored, market, AS_OF, metrics=["theta"])["theta"]
    daily = price_instrument(_bond(), market, AS_OF, metrics=["theta"])["theta"]
    assert weekly != pytest.approx(daily)
    for patch, expected in (({}, weekly), ({"theta_period": None}, daily)):
        for extras in (PriceExtras(metric_pricing_overrides=patch), {"metric_pricing_overrides": patch}):
            for instrument in (stored, envelope):
                result = price_instrument(instrument, market, AS_OF, metrics=["theta"], extras=extras)
                assert result["theta"] == pytest.approx(expected)
        prepared = json.loads(validate_instrument_json(stored.to_json(), metric_pricing_overrides=patch))
        controls = prepared["instrument"]["spec"].get("metric_pricing_overrides", {})
        assert controls.get("theta_period") == (period if not patch else None)


def test_call_time_metric_patch_rejects_non_dict_inputs() -> None:
    bond = _bond()
    market = _market()
    for patch in (MetricPricingOverrides(theta_period="1W"), "{}", []):
        with pytest.raises(TypeError, match="metric_pricing_overrides"):
            PriceExtras(metric_pricing_overrides=patch)
        with pytest.raises(TypeError, match="metric_pricing_overrides"):
            price_instrument(bond, market, AS_OF, extras={"metric_pricing_overrides": patch})
        with pytest.raises(TypeError, match="metric_pricing_overrides"):
            validate_instrument_json(bond.to_json(), metric_pricing_overrides=patch)


def test_call_time_market_quote_overrides_match_typed_and_wire_pricing() -> None:
    market = _market()
    bond = _bond()
    wire = bond.to_json()
    extras = {"instrument_pricing_overrides": {"market_quotes": {"quoted_clean_price_pct": 98.25}}}
    metrics = ["clean_price", "ytm"]

    typed = price_instrument(bond, market, AS_OF, metrics=metrics, extras=PriceExtras(**extras))
    assert typed["clean_price"] == pytest.approx(982_500.0)
    assert price_instrument(bond, market, AS_OF, metrics=metrics, extras=extras)["ytm"] == typed["ytm"]
    via_wire = price_instrument(json.loads(wire), market, AS_OF, metrics=metrics, extras=extras)
    assert via_wire["ytm"] == typed["ytm"]
    assert bond.to_json() == wire
    original = price_instrument(bond, market, AS_OF, metrics=metrics)
    assert original["clean_price"] != typed["clean_price"]
    marked = json.loads(wire)
    marked["instrument"]["spec"]["instrument_pricing_overrides"] = extras["instrument_pricing_overrides"]
    stored = Bond.from_json(json.dumps(marked))
    before = stored.to_json()
    cleared = price_instrument(
        stored,
        market,
        AS_OF,
        metrics=metrics,
        extras=PriceExtras(instrument_pricing_overrides={"market_quotes": {"quoted_clean_price_pct": None}}),
    )
    assert cleared["clean_price"] == original["clean_price"]
    assert stored.to_json() == before
    for instrument in [bond, json.loads(wire)]:
        with pytest.raises(ValueError, match="instrument_pricing_overrides"):
            price_instrument(
                instrument,
                market,
                AS_OF,
                extras={
                    "instrument_pricing_overrides": {"market_quotes": {"quoted_clean_pirce_pct": 98.25}},
                },
            )


def test_price_extras_rejects_unknown_keys_and_the_retired_keywords() -> None:
    market = _market()
    bond = _bond()
    with pytest.raises(ValueError, match="PriceExtras"):
        price_instrument(bond, market, AS_OF, extras={"explian": True})  # schema-rejection-test: unknown extras key
    with pytest.raises(ValueError, match="PriceExtras"):
        price_instrument(bond, market, AS_OF, extras={"history": {}})  # schema-rejection-test: unknown extras key
    with pytest.raises(TypeError):
        price_instrument(bond, market, AS_OF, explain=True)  # schema-rejection-test: retired kwarg explain
    with pytest.raises(TypeError):
        price_instrument(bond, market, AS_OF, market_history={})  # schema-rejection-test: retired kwarg market_history


def test_pricing_entry_points_reject_retired_pricing_options_keyword() -> None:
    market = _market()
    bond = _bond()
    with pytest.raises(TypeError):
        price_instrument(
            bond, market, AS_OF, pricing_options={}
        )  # schema-rejection-test: retired kwarg pricing_options
    with pytest.raises(TypeError):
        validate_instrument_json(
            bond.to_json(), pricing_options="{}"
        )  # schema-rejection-test: retired kwarg pricing_options


# VALA-006 — multi-instrument historical VaR (calculate_var)


def _rate_history() -> MarketHistory:
    shift = lambda s: [  # noqa: E731
        {
            "factor": {
                "type": "discount_rate",
                "curve_id": "USD-OIS",
                "tenor_years": 5.0,
                "grid_years": [3.0, 5.0, 7.0],
            },
            "shift": s,
        }
    ]
    return MarketHistory(
        AS_OF,
        [
            {"date": "2024-01-12", "shifts": shift(0.0010)},
            {"date": "2024-01-11", "shifts": shift(-0.0005)},
            {"date": "2024-01-10", "shifts": shift(0.0020)},
        ],
    )


def test_calculate_var_single_instrument_matches_hvar_metric() -> None:
    history = _rate_history()
    cfg = {"confidence_level": 0.95, "method": "full_revaluation"}
    result = calculate_var([_bond()], _market(), history, AS_OF, cfg)
    metric = price_instrument(
        _bond(),
        _market(),
        AS_OF,
        metrics=["hvar", "expected_shortfall"],
        extras={"market_history": history, "metric_pricing_overrides": {"var_config": cfg}},
    )

    assert isinstance(result, VarResult)
    assert result.num_scenarios == 3
    assert result.confidence_level == 0.95
    # Independent QuantLib government-bond dates, Hagan-West discount
    # interpolation and triangular 3Y/5Y/7Y shocks. Linear lower-tail interpolation.
    assert result.pnl_distribution == pytest.approx(
        [-8605.670479881292, -4313.406310761195, 2164.6642507912907], abs=1e-9
    )
    assert result.var == pytest.approx(-8176.444062969282, abs=1e-9)
    assert result.expected_shortfall == pytest.approx(-8605.670479881292, abs=1e-9)
    assert metric["hvar"] == pytest.approx(-8176.444062969282, abs=1e-9)
    assert metric["expected_shortfall"] == pytest.approx(-8605.670479881292, abs=1e-9)


def test_calculate_var_diversifies_offsetting_positions() -> None:
    shift = lambda s: [  # noqa: E731
        {
            "factor": {
                "type": "discount_rate",
                "curve_id": "USD-OIS",
                "tenor_years": 5.0,
                "grid_years": [3.0, 5.0, 7.0],
            },
            "shift": s,
        },
        {
            "factor": {
                "type": "forward_rate",
                "curve_id": "USD-SOFR-3M",
                "tenor_years": 5.0,
                "grid_years": [3.0, 5.0, 7.0],
            },
            "shift": s,
        },
    ]
    history = MarketHistory(
        AS_OF,
        [
            {"date": "2024-01-12", "shifts": shift(0.0010)},
            {"date": "2024-01-11", "shifts": shift(-0.0005)},
            {"date": "2024-01-10", "shifts": shift(0.0020)},
        ],
    )
    cfg = {"confidence_level": 0.95, "method": "full_revaluation"}
    bond_var = calculate_var([_bond()], _market(), history, AS_OF, cfg).var
    swap_var = calculate_var([_swap()], _market(), history, AS_OF, cfg).var
    # Long bond (loses when rates rise) against a pay-fixed swap (gains).
    hedged = calculate_var([_bond(), json.loads(_swap().to_json())], _market(), history, AS_OF, cfg)

    # The independent joint scenarios use QuantLib SOFR T+2 value dates,
    # ACT/360 projection, weekend-adjusted payments and 30/360 fixed coupons.
    assert bond_var == pytest.approx(-8176.444062969282, abs=1e-9)
    assert swap_var == pytest.approx(-14688.073255740645, abs=1e-8)
    assert hedged.num_scenarios == 3
    assert hedged.pnl_distribution == pytest.approx(
        [-18798.004672178984, 37469.88143856484, 74772.24665924965], abs=1e-8
    )
    assert hedged.var == pytest.approx(-13171.216061104602, abs=1e-8)
    doubled = calculate_var([_bond(), _bond()], _market(), history, AS_OF, cfg)
    assert doubled.var == pytest.approx(-16352.888125938563, rel=1e-12)


def test_calculate_var_config_model_and_result_round_trip() -> None:
    history = _rate_history()
    cfg = {"confidence_level": 0.95, "method": "full_revaluation"}
    result = calculate_var(
        [_bond()],
        _market(),
        json.loads(history.to_json()),
        AS_OF,
        config={"confidence_level": 0.99, "method": "full_revaluation"},
        model="discounting",
    )
    assert result.confidence_level == 0.99
    assert VarResult.from_json(result.to_json()) == result
    assert pickle.loads(pickle.dumps(result)) == result  # noqa: S301
    frame = result.to_pandas()
    assert list(frame.columns) == ["pnl"]
    assert frame["pnl"].tolist() == result.pnl_distribution
    assert result.to_arrow().to_dict()["pnl"] == result.pnl_distribution
    assert result.to_polars()["pnl"].to_list() == result.pnl_distribution

    empty_empty = calculate_var(
        [],
        MarketContext(),
        MarketHistory(AS_OF, []),
        AS_OF,
        config={"confidence_level": 0.95, "method": "full_revaluation", "reporting_currency": "USD"},
    )
    assert (empty_empty.var, empty_empty.expected_shortfall, empty_empty.num_scenarios, empty_empty.tail_mass) == (
        None,
        None,
        0,
        0.0,
    )
    empty_valid = calculate_var(
        [],
        _market(),
        history,
        AS_OF,
        config={"confidence_level": 0.95, "method": "full_revaluation", "reporting_currency": "USD"},
    )
    assert (empty_valid.var, empty_valid.expected_shortfall, empty_valid.num_scenarios) == (0.0, 0.0, 3)
    assert empty_valid.tail_mass == pytest.approx(0.15)
    with pytest.raises(ValueError, match="reporting currency"):
        calculate_var([], _market(), history, AS_OF, cfg)
    with pytest.raises(ValueError, match="missing field"):
        calculate_var([_bond()], _market(), history, AS_OF, config={"confidence_level": 0.95})
    with pytest.raises(ValueError, match="missing field"):
        calculate_var([_bond()], _market(), history, AS_OF, config={"method": "full_revaluation"})
    with pytest.raises(ValueError, match="strictly between"):
        calculate_var(
            [_bond()], _market(), history, AS_OF, config={"confidence_level": 0.5, "method": "full_revaluation"}
        )
    with pytest.raises(ValueError, match="strictly between"):
        calculate_var(
            [_bond()], _market(), history, AS_OF, config={"confidence_level": 1.5, "method": "full_revaluation"}
        )
    with pytest.raises(ValueError, match="at least one market scenario"):
        calculate_var([_bond()], _market(), MarketHistory(AS_OF, []), AS_OF, cfg)
    with pytest.raises(ValueError, match="unknown field"):
        calculate_var([_bond()], _market(), history, AS_OF, config={"confidence": 0.99, "method": "full_revaluation"})
    with pytest.raises(ValueError, match="no_such_model"):
        calculate_var([_bond()], _market(), history, AS_OF, cfg, model="no_such_model")


def test_calculate_var_two_shock_bond_empirical_es_and_signed_gains() -> None:
    as_of = datetime.date(2024, 1, 2)
    market = MarketContext().insert(DiscountCurve.flat("USD-OIS", as_of, 0.04, "act_365f"))
    bond = make_fixed_bond(
        "A",
        Money(1e6, Currency("USD")),
        Rate(0.05),
        as_of,
        datetime.date(2029, 1, 2),
        StubKind.NONE,
        "USD-OIS",
    )
    shift = lambda s: [  # noqa: E731
        {
            "factor": {
                "type": "discount_rate",
                "curve_id": "USD-OIS",
                "tenor_years": 5.0,
                "grid_years": [3.0, 5.0, 7.0],
            },
            "shift": s,
        }
    ]
    cfg = {"confidence_level": 0.95, "method": "full_revaluation"}
    two_shock = MarketHistory(
        as_of,
        [{"date": "2023-12-29", "shifts": shift(0.0010)}, {"date": "2023-12-28", "shifts": shift(-0.0005)}],
    )
    res = calculate_var([bond], market, two_shock, as_of, cfg)
    assert res.pnl_distribution[0] == pytest.approx(-4310.40, abs=1.0)
    assert res.pnl_distribution[1] == pytest.approx(2163.16, abs=1.0)
    assert res.expected_shortfall == res.pnl_distribution[0]
    assert res.expected_shortfall <= res.var
    assert res.tail_mass == pytest.approx(0.10)

    # All-gain two-shock replay retains positive signed VaR and ES (no zero clipping).
    gains = MarketHistory(
        as_of,
        [{"date": "2023-12-29", "shifts": shift(-0.0005)}, {"date": "2023-12-28", "shifts": shift(-0.0010)}],
    )
    gain_res = calculate_var([bond], market, gains, as_of, cfg)
    assert gain_res.pnl_distribution[0] == pytest.approx(2163.16, abs=1.0)
    assert gain_res.pnl_distribution[1] == pytest.approx(4331.65, abs=1.0)
    assert gain_res.expected_shortfall == gain_res.pnl_distribution[0]
    assert gain_res.var > 0.0

    # Singleton history returns its single P&L for both measures.
    single = calculate_var(
        [bond],
        market,
        MarketHistory(as_of, [{"date": "2023-12-29", "shifts": shift(0.0010)}]),
        as_of,
        cfg,
    )
    assert single.var == single.pnl_distribution[0]
    assert single.expected_shortfall == single.pnl_distribution[0]


# VALA-007 — instrument_envelope_from_spec for JSON-only instrument types


def test_instrument_envelope_from_spec_wraps_and_validates_bare_spec() -> None:
    spec = {
        "id": "EURUSD-SPOT",
        "position": "long",
        "base_currency": "EUR",
        "quote_currency": "USD",
        "settlement_date": "2025-01-17",
        "contract_rate": 1.2,
        "quoted_spot": 1.2,
        "notional": {"amount": "1000000", "currency": "EUR"},
        "attributes": {},
    }
    envelope = instrument_envelope_from_spec("fx_spot", spec)
    # FUP-003: the envelope is a value (dict), not JSON text.
    assert isinstance(envelope, dict)
    assert envelope["schema"] == "finstack_quant.instrument/1"
    assert envelope["instrument"]["type"] == "fx_spot"
    assert json.loads(validate_instrument_json(envelope)) == envelope
    assert instrument_envelope_from_spec("fx_spot", json.loads(json.dumps(spec))) == envelope
    with pytest.raises(ValueError, match="bare spec object"):
        instrument_envelope_from_spec("fx_spot", json.dumps(spec))

    with pytest.raises(ValueError, match="bare spec"):
        instrument_envelope_from_spec("fx_spot", {"type": "fx_spot", "spec": spec})
    with pytest.raises(ValueError, match="unknown_field"):
        instrument_envelope_from_spec("fx_spot", {**spec, "unknown_field": 1})


def test_instrument_envelope_dict_is_accepted_by_instrument_entry_points() -> None:
    """The generated envelope dict goes directly into pricing and domain validation."""
    bond = _bond()
    envelope = instrument_envelope_from_spec("bond", bond.to_dict())
    assert isinstance(envelope, dict)

    priced = price_instrument(envelope, _market(), AS_OF)
    assert priced.price == price_instrument(bond, _market(), AS_OF).price
    with pytest.raises(TypeError, match="typed instrument instance or a canonical instrument envelope dict"):
        price_instrument(json.dumps(envelope), _market(), AS_OF)

    canonical = validate_instrument_json(envelope)
    assert json.loads(canonical) == envelope
    assert validate_instrument_json(envelope, type_tag="bond") == canonical
    with pytest.raises(ValueError, match="expected instrument type `term_loan`, got `bond`"):
        validate_instrument_json(envelope, type_tag="term_loan")
    payload = json.dumps(envelope)
    assert not json.loads(schema.validate("instrument.schema.json", payload))["has_errors"]
    assert not json.loads(schema.validate("bond.schema.json", payload))["has_errors"]
    assert instrument_cashflows(envelope, _market(), AS_OF, "discounting").to_json() == (
        instrument_cashflows(bond, _market(), AS_OF, "discounting").to_json()
    )

    cfg = {"confidence_level": 0.95, "method": "full_revaluation"}
    var = calculate_var([envelope], _market(), _rate_history(), AS_OF, cfg)
    assert var.var == calculate_var([bond], _market(), _rate_history(), AS_OF, cfg).var

    with pytest.raises(TypeError, match="typed instrument instance or a canonical instrument envelope dict"):
        price_instrument(1.5, _market(), AS_OF)
    with pytest.raises(TypeError, match="dict or JSON string"):
        validate_instrument_json(1.5)


# VALB-007 — typed CdsOption


def test_cds_option_typed_wrapper_round_trips_and_matches_example_json() -> None:

    option = CdsOption.example()
    assert CdsOption.from_json(option.to_json()).to_json() == option.to_json()
    assert pickle.loads(pickle.dumps(option)).to_json() == option.to_json()  # noqa: S301
    assert option.strike == {"spread": "0.01"}
    assert (option.option_type, option.settlement) == ("call", "cash")
    assert option.expiry == datetime.date(2025, 6, 20)
    assert option.notional.amount == 10_000_000.0
    assert option.coupon_bp is None
    assert option.underlying_convention == "isda_na"
    assert option.spread_model == "dated"
    assert option.to_dict()["vol_surface_id"] == "CDSOPT-VOL"
    assert validate_instrument_json(option.to_json()) == option.to_json()


def test_cds_option_builder_sets_every_field_and_validates() -> None:
    import decimal

    option = (
        CdsOption
        .builder()
        .id("CDXO-1")
        .strike({"clean_price_pct": "107.0"})
        .option_type("put")
        .expiry("2025-06-20")
        .underlying_maturity(datetime.date(2030, 6, 20))
        .notional(Money(25_000_000.0, Currency("USD")))
        .settlement("physical")
        .recovery_rate(0.3)
        .discount_curve_id("USD-OIS")
        .credit_curve_id("CDX-HY-HAZARD")
        .vol_surface_id("CDX-HY-VOL")
        .underlying_is_index(True)
        .index_factor(0.98)
        .strike_index_factor(1.0)
        .num_constituents(value=100)
        .coupon_bp(decimal.Decimal("500"))
        .underlying_convention("isda_na")
        .protection_start_convention("forward")
        .build()
    )
    assert option.strike == {"clean_price_pct": "107"}
    assert option.coupon_bp == decimal.Decimal("500")
    assert (option.underlying_is_index, option.index_factor, option.strike_index_factor) == (True, 0.98, 1.0)
    assert option.num_constituents == 100
    assert CdsOption.example().num_constituents is None
    assert option.protection_start_convention == "forward"
    assert CdsOption.from_json(option.to_json()).to_json() == option.to_json()
    assert option.spread_model == "cdx_market"
    spread = option.to_builder().strike({"spread": "0.01"}).build()
    assert spread.to_builder().knockout(True).build().spread_model == "dated"
    dated = spread.to_builder().spread_model("dated").build()
    assert CdsOption.from_json(dated.to_json()).spread_model == "dated"
    assert dated.to_builder().spread_model("cdx_market").build().to_dict()["spread_model"] == "cdx_market"

    with pytest.raises(ValueError, match="spread_model"):
        CdsOption.builder().spread_model("unknown")
    with pytest.raises(ValueError, match="missing required field"):
        CdsOption.builder().id("X").build()
    with pytest.raises(ValueError, match="strike"):
        CdsOption.builder().strike({"strike": "0.01"})
