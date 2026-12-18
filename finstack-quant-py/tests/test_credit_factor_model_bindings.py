"""Smoke tests for the credit factor hierarchy Python bindings.

Covers:
- CreditFactorModel.from_json / to_json round-trip.
- CreditCalibrator.calibrate on a small synthetic panel.
- decompose_levels: single-snapshot decomposition.
- decompose_period: period-over-period delta.
- FactorCovarianceForecast: covariance_at + idiosyncratic_vol.
"""

from __future__ import annotations

from calendar import monthrange
from datetime import date as dt_date
import json
import math
from types import MappingProxyType

import pandas as pd
import pytest

from finstack_quant.models.factor import FactorCovarianceMatrix, FactorModelConfig
from finstack_quant.models.factor.credit import (
    CreditCalibrator,
    CreditFactorModel,
    FactorCovarianceForecast,
    LevelsAtDate,
    PeriodDecomposition,
    decompose_levels,
    decompose_period,
)

_N_MONTHS = 24


def _add_months_eom(origin: dt_date, months: int) -> dt_date:
    """Step `months` from `origin`, preserving end-of-month when origin is EOM."""
    year = origin.year + (origin.month - 1 + months) // 12
    month = (origin.month - 1 + months) % 12 + 1
    last = monthrange(year, month)[1]
    origin_eom = origin.day == monthrange(origin.year, origin.month)[1]
    day = last if origin_eom else min(origin.day, last)
    return dt_date(year, month, day)


def _monthly_dates(n: int, end_year: int, end_month: int, end_day: int) -> list[str]:
    """Generate n regular month-end-aware dates ending at the given day."""
    end = dt_date(end_year, end_month, end_day)
    origin = _add_months_eom(end, -(n - 1))
    return [_add_months_eom(origin, i).isoformat() for i in range(n)]


def _fixture_inputs() -> dict:
    """Synthetic 24-month panel with 6 issuers.

    6 issuers: 3 IG × (EU, NA, APAC) and
    3 HY × (EU, NA, APAC).  Structure mirrors the Rust integration test.
    """
    n = _N_MONTHS
    as_of_str = "2024-03-31"
    dates = _monthly_dates(n, 2024, 3, 31)

    generic_values = [0.0100 + 0.00005 * math.sin(i) for i in range(n)]

    issuer_specs = [
        ("ISSUER-A", "IG", "EU"),
        ("ISSUER-B", "IG", "NA"),
        ("ISSUER-C", "IG", "APAC"),
        ("ISSUER-D", "HY", "EU"),
        ("ISSUER-E", "HY", "NA"),
        ("ISSUER-F", "HY", "APAC"),
    ]

    spreads: dict[str, list[float | None]] = {}
    tags: dict[str, dict[str, str]] = {}
    as_of_spreads: dict[str, float] = {}

    for idx, (issuer_id, rating, region) in enumerate(issuer_specs):
        base = 0.0100 + idx * 0.0025
        beta_pc = 0.7 + 0.05 * idx
        series: list[float | None] = [
            base + beta_pc * (generic_values[i] - 0.0100) + 0.00001 * math.cos(idx + i * 0.5) for i in range(n)
        ]
        spreads[issuer_id] = series
        tags[issuer_id] = {"rating": rating, "region": region}
        as_of_spreads[issuer_id] = float(series[-1])  # type: ignore[arg-type]

    return {
        "history_panel": {
            "dates": dates,
            "spreads": spreads,
        },
        "issuer_tags": {
            "tags": tags,
        },
        "generic_factor": {
            "spec": {"name": "CDX IG 5Y", "series_id": "cdx.ig.5y"},
            "values": generic_values,
        },
        "as_of": as_of_str,
        "as_of_spreads": as_of_spreads,
        "idiosyncratic_overrides": {},
    }


def _calibration_config() -> dict:
    return {
        "policy": "globally_off",
        "hierarchy": {
            "levels": ["rating", "region"],
        },
        "min_bucket_size_per_level": {"per_level": [3, 3]},
        "vol_model": "sample",
        "covariance_strategy": "diagonal",
        "beta_shrinkage": "none",
        "use_returns_or_levels": "returns",
        "panel_frequency": "monthly",
        "bucket_weighting": "equal",
    }


def _calibrate() -> CreditFactorModel:
    config = _calibration_config()
    cal = CreditCalibrator(config)
    inputs = _fixture_inputs()
    return cal.calibrate(inputs)


# Minimal golden JSON — just enough for from_json / to_json tests.
# We use a trivial model with no issuers and no factors.

_MINIMAL_MODEL_JSON = json.dumps({
    "schema": "finstack_quant.credit_factor_model/1",
    "as_of": "2024-03-29",
    "calibration_window": {
        "start": "2022-03-29",
        "end": "2024-03-29",
    },
    "policy": "globally_off",
    "generic_factor": {"name": "CDX IG", "series_id": "cdx.ig.5y"},
    "hierarchy": {"levels": ["rating", "region"]},
    "panel_frequency": "monthly",
    "use_returns_or_levels": "returns",
    "bucket_weighting": "equal",
    "config": {
        "factors": [],
        "covariance": {"n": 0, "factor_ids": [], "data": []},
        "matching": {"mapping_table": []},
    },
    "issuer_betas": [],
    "anchor_state": {"pc": 0.0, "by_level": []},
    "static_correlation": {"factor_ids": [], "data": []},
    "vol_state": {"factors": {}, "idiosyncratic": {}},
    "factor_histories": None,
    "diagnostics": {
        "mode_counts": {},
        "bucket_sizes_per_level": [],
        "fold_ups": [],
        "r_squared_histogram": None,
        "tag_taxonomy": {},
    },
})


# T1 — CreditFactorModel JSON round-trip


def test_credit_factor_model_from_json_minimal() -> None:
    model = CreditFactorModel.from_json(_MINIMAL_MODEL_JSON)
    assert model.schema == "finstack_quant.credit_factor_model/1"
    assert model.as_of == "2024-03-29"
    assert model.n_levels == 2
    assert model.n_issuers == 0
    assert model.n_factors == 0
    assert model.level_names() == ["rating", "region"]
    assert model.issuer_ids() == []
    assert model.factor_ids() == []

    parsed = json.loads(model.to_json())
    assert parsed["schema"] == "finstack_quant.credit_factor_model/1"
    assert parsed["as_of"] == "2024-03-29"
    assert len(parsed["issuer_betas"]) == 0


def test_credit_factor_model_repr_is_informative() -> None:
    model = CreditFactorModel.from_json(_MINIMAL_MODEL_JSON)
    r = repr(model)
    assert "CreditFactorModel" in r
    assert "2024-03-29" in r


def test_credit_factor_model_bad_json_raises() -> None:
    with pytest.raises(ValueError, match=r"missing field|unknown field|invalid"):
        CreditFactorModel.from_json('{"not": "a model"}')


# T2 — CreditCalibrator.calibrate produces a valid artifact


def test_calibrator_produces_valid_artifact() -> None:
    model = _calibrate()
    assert isinstance(model, CreditFactorModel)
    assert model.schema == "finstack_quant.credit_factor_model/1"
    # At least the generic factor should exist.
    assert model.n_factors >= 1
    # The panel has 6 issuers.
    assert model.n_issuers == 6


def test_calibrated_model_level_names() -> None:
    model = _calibrate()
    names = model.level_names()
    assert "rating" in names
    assert "region" in names
    # MODB-004: level names are the keys the model's own tag maps and JSON use.
    issuer_tags = json.loads(model.to_json())["issuer_betas"][0]["tags"]
    assert all(name in issuer_tags for name in names)


def test_calibrated_model_round_trips_json() -> None:
    """from_json(to_json(model)) should preserve key structural fields."""
    model = _calibrate()
    json1 = model.to_json()
    parsed = json.loads(json1)
    assert parsed["schema"] == "finstack_quant.credit_factor_model/1"
    assert len(parsed["issuer_betas"]) == 6

    model2 = CreditFactorModel.from_json(json1)
    # Schema version, as_of, issuer count, and factor count must be preserved.
    assert model2.schema == model.schema
    assert model2.as_of == model.as_of
    assert model2.n_issuers == model.n_issuers
    assert model2.n_factors == model.n_factors
    assert model2.n_levels == model.n_levels
    assert model2.issuer_ids() == model.issuer_ids()
    # Double round-trip: from_json(to_json(model2)) should also succeed.
    json2 = model2.to_json()
    model3 = CreditFactorModel.from_json(json2)
    assert model3.n_issuers == model.n_issuers


def test_calibrator_bad_config_raises() -> None:
    with pytest.raises(ValueError, match=r"missing field|unknown field|invalid"):
        CreditCalibrator({"completely": "wrong"})


def test_calibrator_rejects_series_config() -> None:
    config = _calibration_config()
    with pytest.raises(TypeError):
        CreditCalibrator(pd.Series(config))


@pytest.mark.parametrize("vol_model", ["garch", "egarch"])
def test_calibrator_removed_vol_models_rejected_at_parse(vol_model: str) -> None:
    """Garch/Egarch were removed in 0.6: the config no longer parses."""
    config = _calibration_config()
    config["vol_model"] = vol_model
    with pytest.raises(ValueError, match="unknown variant"):
        CreditCalibrator(config)


def test_calibrator_ewma_vol_model_calibrates() -> None:
    """EWMA calibrates and persists the estimator in vol_state JSON."""
    config = _calibration_config()
    config["vol_model"] = {"ewma": {"lambda": 0.94}}
    cal = CreditCalibrator(config)
    model = cal.calibrate(_fixture_inputs())
    assert model.n_factors >= 1
    artifact = json.loads(model.to_json())
    factor_models = artifact["vol_state"]["factors"]
    assert factor_models, "vol_state.factors must not be empty"
    for entry in factor_models.values():
        assert "ewma" in entry, f"expected ewma vol model, got {entry}"
        assert set(entry["ewma"]) == {"variance"}
        assert entry["ewma"]["variance"] >= 0.0


def test_calibrator_ledoit_wolf_strategy_calibrates() -> None:
    """Ledoit-Wolf covariance strategy is accepted end-to-end via the config dict."""
    config = _calibration_config()
    config["covariance_strategy"] = "ledoit_wolf"
    cal = CreditCalibrator(config)
    model = cal.calibrate(_fixture_inputs())
    assert model.n_factors >= 1


def test_calibrator_ewma_bad_lambda_rejected() -> None:
    """Lambda outside (0, 1) fails calibration validation."""
    config = _calibration_config()
    config["vol_model"] = {"ewma": {"lambda": 1.0}}
    cal = CreditCalibrator(config)
    with pytest.raises(ValueError, match="ewma lambda"):
        cal.calibrate(_fixture_inputs())


def test_calibrator_bad_inputs_raises() -> None:
    config = _calibration_config()
    cal = CreditCalibrator(config)
    with pytest.raises(ValueError, match=r"missing field|unknown field|invalid"):
        cal.calibrate({"not_inputs": True})


# T3 — decompose_levels


def _simple_decompose_model_and_spreads() -> tuple[CreditFactorModel, dict[str, float]]:
    """Return a calibrated model + a spread map for decomposition tests."""
    model = _calibrate()
    # Use the as_of_spreads from the fixture as observed spreads.
    inputs = _fixture_inputs()
    observed: dict[str, float] = inputs["as_of_spreads"]
    return model, observed


def test_decompose_levels_runs_without_error() -> None:
    model, observed = _simple_decompose_model_and_spreads()
    snap = decompose_levels(model, observed, 0.0100, "2024-03-31")
    assert isinstance(snap, LevelsAtDate)
    assert snap.date == "2024-03-31"
    assert snap.generic == pytest.approx(100.0)
    assert snap.n_levels == model.n_levels
    for k in range(snap.n_levels):
        vals = snap.level_values(k)
        assert isinstance(vals, dict)
        for v in vals.values():
            assert isinstance(v, float)
    assert set(snap.adder()) == set(observed)


def test_decompose_levels_level_index_out_of_range_raises() -> None:
    model, observed = _simple_decompose_model_and_spreads()
    snap = decompose_levels(model, observed, 0.0100, "2024-03-31")
    with pytest.raises(ValueError, match=r"out of range"):
        snap.level_values(999)
    with pytest.raises(TypeError, match="bool"):
        snap.level_values(False)


def test_decompose_levels_unknown_issuer_raises() -> None:
    model, _ = _simple_decompose_model_and_spreads()
    # Supply a spread for an issuer not in the model and not in runtime_tags.
    bad = {"UNKNOWN-ISSUER": 0.0200}
    with pytest.raises(KeyError, match="UNKNOWN-ISSUER"):
        decompose_levels(model, bad, 0.0100, "2024-03-31")


def test_decompose_levels_runtime_tags_resolves_unknown_issuer() -> None:
    model, observed = _simple_decompose_model_and_spreads()
    extra = dict(observed)
    extra["RUNTIME-ISSUER"] = 0.0150
    runtime_tags = {"RUNTIME-ISSUER": {"rating": "IG", "region": "EU"}}
    snap = decompose_levels(
        model,
        extra,
        0.0100,
        "2024-03-31",
        runtime_tags,
    )
    adder = snap.adder()
    assert "RUNTIME-ISSUER" in adder


# T4 — decompose_period


def test_decompose_period_runs_without_error() -> None:
    model, observed = _simple_decompose_model_and_spreads()
    snap_t0 = decompose_levels(model, observed, 0.0100, "2024-02-29")
    snap_t1 = decompose_levels(model, observed, 0.01015, "2024-03-31")
    period = decompose_period(snap_t0, snap_t1)
    assert isinstance(period, PeriodDecomposition)
    assert period.from_date == "2024-02-29"
    assert period.to_date == "2024-03-31"
    assert period.d_generic == pytest.approx(1.5)


def test_decompose_period_level_deltas() -> None:
    model, observed = _simple_decompose_model_and_spreads()
    snap_t0 = decompose_levels(model, observed, 0.0100, "2024-02-29")
    snap_t1 = decompose_levels(model, observed, 0.0100, "2024-03-31")
    period = decompose_period(snap_t0, snap_t1)
    with pytest.raises(TypeError, match="bool"):
        period.level_deltas(True)
    # Same spreads + same generic → all deltas should be zero.
    for k in range(period.n_levels):
        deltas = period.level_deltas(k)
        for v in deltas.values():
            assert abs(v) < 1e-9, f"level {k} delta should be zero for unchanged spreads"


def test_decompose_period_date_order_error() -> None:
    model, observed = _simple_decompose_model_and_spreads()
    snap_t0 = decompose_levels(model, observed, 0.0100, "2024-01-31")
    snap_t1 = decompose_levels(model, observed, 0.0100, "2024-03-31")
    # Reverse order: from > to should raise.
    with pytest.raises(ValueError, match=r"from.*to|date"):
        decompose_period(snap_t1, snap_t0)


# T5 — FactorCovarianceForecast


def test_factor_covariance_forecast_annual_returns_typed_matrix() -> None:
    model = _calibrate()
    fcf = FactorCovarianceForecast(model)
    covariance = fcf.covariance_at(1.0)
    assert isinstance(covariance, FactorCovarianceMatrix)
    assert len(covariance.data) == covariance.n_factors * covariance.n_factors
    assert covariance.variance(covariance.factor_ids[0]) == pytest.approx(covariance.data[0])
    assert FactorCovarianceMatrix.from_json(covariance.to_json()).factor_ids == covariance.factor_ids


def test_calibrated_model_rejects_rescaled_matching_horizon_on_restore() -> None:
    doc = json.loads(_calibrate().to_json())
    doc["config"]["matching"]["credit_hierarchical"]["horizon_years"] = 0.25
    with pytest.raises(ValueError, match="annual calibration"):
        CreditFactorModel.from_json(json.dumps(doc))


@pytest.mark.parametrize("change", ["mismatched", "missing", "extra", "matching"])
def test_restoration_checks_the_entire_issuer_variance_basis(change: str) -> None:
    doc = json.loads(_calibrate().to_json())
    state = doc["vol_state"]["idiosyncratic"]
    if change == "mismatched":
        state["ISSUER-A"]["sample"]["variance"] = 999999.0
    elif change == "missing":
        del state["ISSUER-A"]
    elif change == "extra":
        state["UNKNOWN"] = state["ISSUER-A"]
    else:
        doc["config"]["matching"]["credit_hierarchical"]["issuer_betas"][0]["adder_vol_annualized"] = 4.0
    with pytest.raises(ValueError, match=r"issuer|matching"):
        CreditFactorModel.from_json(json.dumps(doc))


def test_credit_forecast_scales_annual_variances_once() -> None:
    inp = _fixture_inputs()
    inp["idiosyncratic_overrides"] = {"ISSUER-A": 0.001}
    model = CreditCalibrator(_calibration_config()).calibrate(inp)
    forecast = FactorCovarianceForecast(model)
    for years in (0.0, 10 / 252, 0.25, 2.0):
        config = forecast.factor_model_at(years=years)
        assert config.covariance.data == pytest.approx([v * years for v in model.covariance.data])
        assert forecast.idiosyncratic_vol("ISSUER-A", years) ** 2 == pytest.approx(100 * years)
        matching = json.loads(config.to_json())["matching"]["credit_hierarchical"]
        assert matching["horizon_years"] == years
        assert matching["issuer_betas"][0]["adder_vol_annualized"] == pytest.approx(10)
    assert forecast.covariance_at(1.0).data == model.covariance.data


def test_ten_business_days_of_annual_credit_variance() -> None:
    inp = _fixture_inputs()
    inp["idiosyncratic_overrides"] = {"ISSUER-A": math.sqrt(252) / 10_000}
    model = CreditCalibrator(_calibration_config()).calibrate(inp)
    forecast = FactorCovarianceForecast(model)
    assert forecast.idiosyncratic_vol("ISSUER-A", 10 / 252) ** 2 == pytest.approx(10.0)


def test_factor_covariance_forecast_idiosyncratic_vol_unknown_raises() -> None:
    model = _calibrate()
    fcf = FactorCovarianceForecast(model)
    with pytest.raises(ValueError, match="MISSING-ISSUER"):
        fcf.idiosyncratic_vol("MISSING-ISSUER", 1.0)


def test_factor_covariance_forecast_idiosyncratic_vol_known_issuers() -> None:
    model = _calibrate()
    fcf = FactorCovarianceForecast(model)
    for issuer_id in model.issuer_ids():
        vol = fcf.idiosyncratic_vol(issuer_id, 1.0)
        assert vol >= 0.0, f"idio vol must be non-negative for {issuer_id}"


@pytest.mark.parametrize("years", [-1.0, math.nan, math.inf, -math.inf])
def test_invalid_forecast_years(years: float) -> None:
    model = _calibrate()
    forecast = FactorCovarianceForecast(model)
    with pytest.raises(ValueError, match="finite and non-negative"):
        forecast.covariance_at(years)
    with pytest.raises(ValueError, match="finite and non-negative"):
        forecast.idiosyncratic_vol(model.issuer_ids()[0], years)
    with pytest.raises(ValueError, match="finite and non-negative"):
        forecast.factor_model_at(years)


@pytest.mark.parametrize("value", ["one_step", "unconditional", '{"years":1}', {"years": 1}, True, [1]])
def test_forecast_requires_numeric_years(value: object) -> None:
    model = _calibrate()
    forecast = FactorCovarianceForecast(model)
    with pytest.raises(TypeError):
        forecast.covariance_at(value)  # type: ignore[arg-type]
    with pytest.raises(TypeError):
        forecast.idiosyncratic_vol(model.issuer_ids()[0], value)  # type: ignore[arg-type]
    with pytest.raises(TypeError):
        forecast.factor_model_at(value)  # type: ignore[arg-type]


def test_factor_covariance_forecast_factor_model_at_runs() -> None:
    model = _calibrate()
    fcf = FactorCovarianceForecast(model)
    config = fcf.factor_model_at(1.0, "variance")
    assert isinstance(config, FactorModelConfig)
    assert config.factor_ids == config.covariance.factor_ids
    assert config.risk_measure.kind == "variance"
    assert config.risk_measure.confidence is None
    var_config = fcf.factor_model_at(2.0, {"var": {"confidence": 0.99}})
    assert var_config.risk_measure.kind == "var"
    assert var_config.risk_measure.confidence == pytest.approx(0.99)
    assert fcf.factor_model_at(1.0).risk_measure.kind == "variance"
    assert FactorModelConfig.from_json(config.to_json()).factor_ids == config.factor_ids


def test_factor_covariance_forecast_repr_is_informative() -> None:
    model = _calibrate()
    fcf = FactorCovarianceForecast(model)
    r = repr(fcf)
    assert "FactorCovarianceForecast" in r


def test_idiosyncratic_override_is_decimal_spread_per_sqrt_year() -> None:
    inputs = _fixture_inputs()
    inputs["idiosyncratic_overrides"] = {"ISSUER-A": 0.001}
    model = CreditCalibrator(_calibration_config()).calibrate(inputs)
    row = model.to_pandas().set_index("issuer_id").loc["ISSUER-A"]
    assert row["adder_vol_annualized"] == pytest.approx(10.0)
    assert row["adder_vol_source"] == "caller_supplied"


def test_generic_series_and_tables_align_on_exact_panel_dates() -> None:
    import polars as pl
    import pyarrow as pa

    inp = _fixture_inputs()
    panel = inp["history_panel"]
    spreads = pd.DataFrame(panel["spreads"], index=pd.to_datetime(panel["dates"]))
    generic = pd.Series(inp["generic_factor"]["values"], index=spreads.index, name="market")
    tags = MappingProxyType({k: MappingProxyType(v) for k, v in inp["issuer_tags"]["tags"].items()})
    spec = MappingProxyType(inp["generic_factor"]["spec"])
    durations = MappingProxyType({issuer: 3.0 + i for i, issuer in enumerate(tags)})
    config = {**_calibration_config(), "bucket_weighting": "dts"}

    def calibrate(frame: object, values: object, date_col: str | None = None) -> dict:
        result = CreditCalibrator.from_dataframe(
            frame, tags, values, spec, spread_durations=durations, config=config, date_col=date_col
        )
        return json.loads(result.to_json())

    inp["spread_durations"] = dict(durations)
    baseline = json.loads(CreditCalibrator(config).calibrate(inp).to_json())
    assert calibrate(spreads, generic.tolist()) == baseline
    reversed_series = generic.iloc[::-1]
    dated = {"day": reversed_series.index.date.tolist(), "market": reversed_series.tolist()}
    for values in (
        reversed_series,
        reversed_series.to_frame(),
        pl.DataFrame(dated),
        pa.table(dated),
        pd.Series(generic.tolist()),
        pd.DataFrame({"market": generic.tolist()}),
        pl.DataFrame({"market": generic.tolist()}),
        pa.table({"market": generic.tolist()}),
        pl.Series("market", generic.tolist()),
    ):
        assert calibrate(spreads, values) == baseline
    dated_spreads = spreads.rename_axis("day").reset_index()
    for values in (pd.DataFrame(dated), pl.DataFrame(dated), pa.table(dated), reversed_series):
        assert calibrate(dated_spreads, values, date_col="day") == baseline

    extra = pd.Series([0.0], index=[pd.Timestamp("2040-01-01")])
    for invalid in (
        generic.iloc[:-1],
        pd.concat([generic, extra]),
        pd.concat([generic.iloc[:-1], extra]),
        pd.concat([generic.iloc[:-1], generic.iloc[:1]]),
        generic.to_frame().assign(other=1.0),
    ):
        with pytest.raises(ValueError, match="generic"):
            calibrate(spreads, invalid)
    keyed = pd.Series(dict(durations)).iloc[::-1]
    table = {"issuer": keyed.index.tolist(), "duration": keyed.tolist()}
    for source in (keyed, pd.DataFrame(table), pl.DataFrame(table), pa.table(table)):
        model = CreditCalibrator.from_dataframe(spreads, tags, generic, spec, spread_durations=source, config=config)
        assert json.loads(model.to_json()) == baseline
    for unkeyed in (pl.Series(keyed.tolist()), pd.Series(keyed.tolist())):
        with pytest.raises(TypeError, match="issuer"):
            CreditCalibrator.from_dataframe(spreads, tags, generic, spec, spread_durations=unkeyed, config=config)


def test_from_dataframe_matches_json_path_and_invents_no_generic_ids() -> None:
    """MODB-005: Rust derives the anchor; the caller names the generic series."""
    import pandas as pd

    cfg = _calibration_config()
    inp = _fixture_inputs()
    via_wire = CreditCalibrator(config=cfg).calibrate(inputs=inp)
    spreads = pd.DataFrame(inp["history_panel"]["spreads"], index=pd.to_datetime(inp["history_panel"]["dates"]).date)
    generic = pd.Series(inp["generic_factor"]["values"], index=spreads.index)
    via_frames = CreditCalibrator.from_dataframe(
        spreads, inp["issuer_tags"]["tags"], generic, inp["generic_factor"]["spec"], config=cfg
    )
    assert json.loads(via_frames.to_json()) == json.loads(via_wire.to_json())
    with pytest.raises(TypeError):
        CreditCalibrator.from_dataframe(spreads, inp["issuer_tags"]["tags"], generic, config=cfg)  # type: ignore[call-arg]
    with pytest.raises(TypeError):
        CreditCalibrator.from_dataframe(  # type: ignore[call-arg]
            spreads, inp["issuer_tags"]["tags"], generic, inp["generic_factor"]["spec"], as_of=spreads.index[-1]
        )
    with pytest.raises(ValueError, match=r"history_panel\.dates is empty"):
        CreditCalibrator.from_dataframe(
            spreads.iloc[0:0], inp["issuer_tags"]["tags"], [], inp["generic_factor"]["spec"], config=cfg
        )


def test_factor_covariance_dataframe_validates_labels_and_matrix_values() -> None:
    ids = ["rates", "credit"]
    frame = pd.DataFrame([[0.04, -0.005], [-0.005, 0.01]], index=ids, columns=ids)
    matrix = FactorCovarianceMatrix.from_dataframe(frame)
    assert matrix.factor_ids == ids
    rendered = matrix.to_pandas()
    assert rendered.index.tolist() == ids
    assert rendered.columns.tolist() == ids
    assert rendered.dtypes.tolist() == frame.dtypes.tolist()
    assert rendered.to_numpy().tolist() == frame.to_numpy().tolist()
    with pytest.raises(ValueError, match="identifiers must match in order"):
        FactorCovarianceMatrix.from_dataframe(frame.reindex(index=ids[::-1]))
    with pytest.raises(TypeError):
        FactorCovarianceMatrix.from_dataframe(frame.rename(index={"rates": 1}, columns={"rates": 1}))
    indefinite = pd.DataFrame([[0.04, 0.05], [0.05, 0.01]], index=ids, columns=ids)
    with pytest.raises(ValueError, match=r"Cauchy-Schwarz|positive semi-definite"):
        FactorCovarianceMatrix.from_dataframe(indefinite)


def test_mixed_unit_covariance_enforces_correlation_bounds() -> None:
    ids = ["index", "rate"]
    matrix = FactorCovarianceMatrix(ids, [[10_000.0, 0.005], [0.005, 1e-8]])
    assert matrix.correlation("index", "rate") == pytest.approx(0.5)
    with pytest.raises(ValueError, match=r"Cauchy-Schwarz|positive semi-definite"):
        FactorCovarianceMatrix(ids, [[10_000.0, 0.02], [0.02, 1e-8]])


def test_credit_calibrator_repr_names_struct_variants() -> None:
    cal = CreditCalibrator({
        "policy": {"dynamic": {"min_history": 12, "overrides": {}}},
        "hierarchy": {"levels": []},
        "vol_model": {"ewma": {"lambda": 0.94}},
        "covariance_strategy": {"ridge": {"alpha": 1.0}},
        "bucket_weighting": "equal",
    })
    rendered = repr(cal)
    assert 'policy="dynamic"' in rendered
    assert 'vol_model="ewma"' in rendered
    assert 'covariance_strategy="ridge"' in rendered
    assert 'bucket_weighting="equal"' in rendered


def test_factor_covariance_from_dataframe_propagates_square_table_errors() -> None:
    import polars as pl
    import pyarrow as pa

    bad_polars = pl.DataFrame({"rates": [0.04, 0.0], "credit": ["bad", "data"]})
    with pytest.raises((ValueError, TypeError)):
        FactorCovarianceMatrix.from_dataframe(bad_polars)

    bad_arrow = pa.table({"rates": [0.04, 0.0], "credit": ["bad", "data"]})
    with pytest.raises((ValueError, TypeError)):
        FactorCovarianceMatrix.from_dataframe(bad_arrow)


def test_ridge_publishes_post_ridge_static_correlation_and_pre_ridge_diagnostic() -> None:
    inp = _fixture_inputs()
    cfg_zero = {
        "policy": "globally_off",
        "hierarchy": {"levels": ["rating"]},
        "min_bucket_size_per_level": {"per_level": [1]},
        "vol_model": "sample",
        "covariance_strategy": {"ridge": {"alpha": 0.0}},
        "bucket_weighting": "equal",
    }
    cfg_ridge = {**cfg_zero, "covariance_strategy": {"ridge": {"alpha": 0.5}}}
    m_zero = CreditCalibrator(cfg_zero).calibrate(inp)
    m_ridge = CreditCalibrator(cfg_ridge).calibrate(inp)

    cov_mat = m_ridge.covariance
    ids = cov_mat.factor_ids
    corr_data = m_ridge.static_correlation["data"]
    assert corr_data[0][1] == pytest.approx(cov_mat.correlation(ids[0], ids[1]), rel=1e-12, abs=1e-12)

    pre = m_ridge.diagnostics["covariance"]["pre_ridge_correlation"]
    assert pre["data"][0][1] == pytest.approx(m_zero.static_correlation["data"][0][1], rel=1e-12, abs=1e-12)

    restored = CreditFactorModel.from_json(m_ridge.to_json())
    assert FactorCovarianceForecast(restored).covariance_at(0.25).data == pytest.approx([
        v * 0.25 for v in m_ridge.covariance.data
    ])


def test_constant_changes_ewma_vs_sample_and_repair_validation() -> None:
    const_inputs = {
        "history_panel": {
            "dates": ["2024-01-31", "2024-02-29", "2024-03-31"],
            "spreads": {"A": [0.0100, 0.0102, 0.0104], "B": [0.0120, 0.0122, 0.0124]},
        },
        "issuer_tags": {"tags": {"A": {"rating": "IG"}, "B": {"rating": "HY"}}},
        "generic_factor": {
            "spec": {"name": "CDX", "series_id": "cdx"},
            "values": [0.0080, 0.0082, 0.0084],
        },
        "as_of": "2024-03-31",
        "as_of_spreads": {"A": 0.0104, "B": 0.0124},
        "idiosyncratic_overrides": {},
    }

    sample_diag = CreditCalibrator({
        "hierarchy": {"levels": ["rating"]},
        "min_bucket_size_per_level": {"per_level": [1]},
        "covariance_strategy": "diagonal",
        "bucket_weighting": "equal",
    }).calibrate(const_inputs)
    assert sample_diag.covariance.data[0] == 0.0
    assert sample_diag.static_correlation["data"][0][0] is None

    ewma_diag = CreditCalibrator({
        "hierarchy": {"levels": ["rating"]},
        "min_bucket_size_per_level": {"per_level": [1]},
        "vol_model": {"ewma": {"lambda": 0.94}},
        "covariance_strategy": "diagonal",
        "bucket_weighting": "equal",
    }).calibrate(const_inputs)
    assert ewma_diag.covariance.data[0] == pytest.approx(48.0, abs=1e-12)
    assert ewma_diag.static_correlation["data"][0][0] == 1.0

    with pytest.raises(ValueError, match="Pearson"):
        CreditCalibrator({
            "hierarchy": {"levels": ["rating"]},
            "min_bucket_size_per_level": {"per_level": [1]},
            "vol_model": {"ewma": {"lambda": 0.94}},
            "covariance_strategy": "full_sample_repaired",
            "bucket_weighting": "equal",
        }).calibrate(const_inputs)

    with pytest.raises(ValueError, match="max_distance"):
        CreditCalibrator({
            "correlation_repair": {"max_iter": 200, "tol": 1e-10, "max_distance": -0.01},
        }).calibrate(const_inputs)

    doc = json.loads(_calibrate().to_json())
    doc["static_correlation"]["data"][0][1] = 0.999
    doc["static_correlation"]["data"][1][0] = 0.999
    with pytest.raises(ValueError, match="static_correlation"):
        CreditFactorModel.from_json(json.dumps(doc))

    doc2 = json.loads(_calibrate().to_json())
    doc2["diagnostics"]["covariance"]["repair_applied"] = True
    doc2["diagnostics"]["covariance"]["repair_distance"] = 0.5
    doc2["diagnostics"]["covariance"]["max_repair_distance"] = 0.25
    with pytest.raises(ValueError, match="max_repair_distance"):
        CreditFactorModel.from_json(json.dumps(doc2))
