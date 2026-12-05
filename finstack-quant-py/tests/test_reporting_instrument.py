"""Tests for the instrument tear sheet."""

from __future__ import annotations

import hashlib
import json
from pathlib import Path
from unittest.mock import patch

import pytest

from finstack_quant.reporting import instrument as ins
from finstack_quant.valuations.instruments import metric_metadata

REPO_ROOT = Path(__file__).resolve().parents[2]


class _FakeResult:
    """Stand-in for ValuationResult exposing the methods instrument.py uses."""

    def __init__(self, payload: dict) -> None:
        self._p = payload

    @property
    def instrument_id(self) -> str:
        return self._p["instrument_id"]

    @property
    def currency(self) -> str:
        return self._p["value"]["currency"]

    @property
    def price(self) -> float:
        return float(self._p["value"]["amount"])

    @property
    def metrics(self) -> dict[str, float]:
        return dict(self._p["measures"])

    def get_metric(self, key: str) -> float | None:
        return self._p["measures"].get(key)

    def metric_units(self) -> dict[str, str]:
        # Units come from the Rust metric classification, as on ValuationResult.
        keys = list(self._p["measures"].keys())
        return {row["key"]: row["unit"] for row in metric_metadata(keys)}

    def metric_series(self, base: str) -> list[tuple[list[str], float]]:
        # Test double of ValuationResult.metric_series: composite entries in
        # insertion order with their coordinates (the fixture keys are plain).
        prefix = f"{base}::"
        return [
            (key[len(prefix) :].split("::"), value)
            for key, value in self._p["measures"].items()
            if key.startswith(prefix)
        ]

    def to_json(self) -> str:
        return json.dumps(self._p)


def _fake_bond_result() -> _FakeResult:
    return _FakeResult({
        "schema_version": 1,
        "instrument_id": "TEST-BOND",
        "as_of": "2026-06-19",
        "value": {"amount": "10283500.0", "currency": "USD"},
        "measures": {
            "dv01": 6420.0,
            "ytm": 0.0394,
            "duration_mod": 6.42,
            "bucketed_dv01::USD-OIS::5y": 1350.0,
            "bucketed_dv01::USD-OIS::10y": 2620.0,
            "bucketed_dv01::USD-OIS::2y": 230.0,
        },
        "meta": {"numeric_mode": "Decimal", "fx_policy_applied": None, "version": "0.1.0"},
        "details": None,
    })


def test_parse_result_meta() -> None:
    m = ins._parse_result(_fake_bond_result())
    assert m["as_of"] == "2026-06-19"
    assert m["numeric_mode"] == "Decimal"


def test_bucketed_series_renders_rust_buckets_as_reported() -> None:
    labels, values, caption = ins._bucketed_series(_fake_bond_result(), "bucketed_dv01")
    # Tenor buckets are ordered by the Rust Tenor year fraction; the shared curve
    # becomes the caption.
    assert labels == ["2y", "5y", "10y"]
    assert values == [230.0, 1350.0, 2620.0]
    assert caption == "USD-OIS"
    # A non-standard tenor is kept, not dropped by a fixed grid.
    result = _fake_bond_result()
    result._p["measures"]["bucketed_dv01::USD-OIS::4y"] = 900.0
    labels, _, _ = ins._bucketed_series(result, "bucketed_dv01")
    assert labels == ["2y", "4y", "5y", "10y"]


def test_keyrate_section_shows_every_rust_vega_bucket() -> None:
    from finstack_quant.core.market_data import MarketContext
    from finstack_quant.valuations.instruments import price_instrument

    fixture = json.loads((REPO_ROOT / "finstack-quant/valuations/tests/fixtures/production_equity.json").read_text())
    spec = fixture["instrument"]["instrument"]["spec"]
    spec["exercise_style"] = "european"
    spec["strike"] = 120.0
    result = price_instrument(
        fixture["instrument"],
        MarketContext.from_json(json.dumps(fixture["market"])),
        fixture["as_of"],
        "black76",
        ["vega", "bucketed_vega"],
    )
    rust = result.metric_series("bucketed_vega")
    labels, values, _caption = ins._bucketed_series(result, "bucketed_vega")
    # Every (expiry, strike) bucket Rust computed is shown, none is summed away.
    assert len(labels) == len(rust) == 9
    assert sum(values) == pytest.approx(sum(v for _, v in rust))
    sheet = ins.instrument_tearsheet(result, definition=fixture["instrument"]["instrument"], sections=["keyrate"])
    assert [s.title for s in sheet.sections] == ["Bucketed Vega"]


def _units(*keys: str) -> dict[str, str]:
    return {row["key"]: row["unit"] for row in metric_metadata(list(keys))}


def test_metric_cell_formats_by_unit() -> None:
    units = _units("ytm", "z_spread", "dv01", "clean_price", "jump_to_default")
    assert ins._metric_cell("ytm", 0.0394, units) == ("Yield to Maturity", "3.94%", "")
    assert ins._metric_cell("z_spread", 0.0078, units)[1] == "78 bp"
    assert ins._metric_cell("dv01", 6420.0, units)[1] in ("6,420", "6,420.00")
    # clean_price is a full dollar amount (not per-100) — formatted as money (0dp)
    assert ins._metric_cell("clean_price", 9725674.0, units)[1] in ("9,725,674", "$9,725,674")
    _lbl, _val, cls = ins._metric_cell("jump_to_default", -5816000.0, units)
    assert cls == "neg"


def test_metric_cells_follow_rust_units_not_a_python_table() -> None:
    """PYPY-003: the unit family is read from Rust ``metric_units()``."""
    import datetime

    from finstack_quant.core.market_data import DiscountCurve, ForwardCurve, MarketContext, ScalarTimeSeries
    from finstack_quant.valuations.instruments import InterestRateSwap, price_instrument

    curve_base = datetime.date(2023, 1, 2)
    market = MarketContext()
    market = market.insert(DiscountCurve.flat("USD-OIS", curve_base, 0.04, "act_365f"))
    market = market.insert(ForwardCurve.flat("USD-SOFR-3M", curve_base, 0.04, "act_360"))
    market.insert_series(ScalarTimeSeries("FIXING:USD-SOFR-3M", [(datetime.date(2023, 12, 28), 0.04)], "step", "error"))
    result = price_instrument(
        InterestRateSwap.example(), market, datetime.date(2024, 1, 2), metrics=["annuity", "par_rate", "dv01"]
    )
    units = result.metric_units()
    assert units["annuity"] == "dimensionless"
    # A dimensionless annuity of ~4.49 used to render as a whole-currency "4"
    # with the P&L sign colour.
    label, value, cls = ins._metric_cell("annuity", result.get_metric("annuity"), units)
    assert (label, cls) == ("Annuity", "")
    assert value == f"{result.get_metric('annuity'):,.2f}"
    # Greeks and risky PV01 are currency amounts in Rust.
    greek_units = _units("delta", "vega", "risky_pv01", "risky_annuity")
    assert ins._metric_cell("delta", 1234.5, greek_units) == ("Delta", "1,234", "pos")
    assert ins._metric_cell("risky_annuity", 4.37, greek_units)[1:] == ("4.37", "")
    # Custom metrics are unknown to Rust: plain number, no sign class.
    assert ins._metric_cell("my_metric", -2.5, _units("my_metric")) == ("My Metric", "-2.50", "")


def test_definition_terms_bond() -> None:
    defn = {
        "type": "bond",
        "spec": {
            "id": "ACME-34",
            "notional": {"amount": "10000000", "currency": "USD"},
            "issue_date": "2024-03-15",
            "maturity": "2034-03-15",
            "cashflow_spec": {
                "fixed": {"rate": "0.0425", "frequency": {"count": 6, "unit": "months"}, "day_count": "30_360"}
            },
            "quote_compounding": {"periodic": 2},
            "discount_curve_id": "USD-OIS",
        },
    }
    cols = ins._definition_terms(defn)
    flat = [kv for col in cols for kv in col]
    keys = {k for k, _ in flat}
    assert "Notional" in keys
    assert "Maturity" in keys
    assert "Coupon" in keys
    assert ("Coupon", "4.250% Fixed") in flat


def test_definition_terms_generic_fallback() -> None:
    defn = {"type": "mystery", "spec": {"id": "X", "notional": {"amount": "5", "currency": "USD"}, "rate": 0.01}}
    cols = ins._definition_terms(defn)
    flat = [kv for col in cols for kv in col]
    assert flat  # produced something from spec scalars


def test_instrument_tearsheet_generic_from_fake_result() -> None:
    import datetime as dt

    from finstack_quant.reporting import instrument_tearsheet
    from finstack_quant.reporting.document import TearSheet

    ts = instrument_tearsheet(_fake_bond_result(), generated=dt.date(2026, 6, 19))
    assert isinstance(ts, TearSheet)
    html = ts.to_html()
    assert "TEST-BOND" in html
    assert "DV01" in html
    assert "Yield to Maturity" in html
    # key-rate bar present (bucketed_dv01 keys exist on the fake result)
    assert "Key-Rate" in html


def test_instrument_tearsheet_bond_with_definition_and_cashflows() -> None:
    import datetime as dt

    import pandas as pd

    from finstack_quant.reporting import instrument_tearsheet

    defn = {
        "type": "bond",
        "spec": {
            "id": "TEST-BOND",
            "notional": {"amount": "10000000", "currency": "USD"},
            "issue_date": "2024-03-15",
            "maturity": "2034-03-15",
            "cashflow_spec": {
                "fixed": {"rate": "0.0425", "frequency": {"count": 6, "unit": "months"}, "day_count": "30_360"}
            },
            "quote_compounding": {"periodic": 2},
            "discount_curve_id": "USD-OIS",
        },
    }
    cf = pd.DataFrame({
        "date": [dt.date(2027, 3, 15), dt.date(2034, 3, 15)],
        "kind": ["fixed", "notional"],
        "amount": [212500.0, 10000000.0],
        "currency": ["USD", "USD"],
        "rate": [0.0425, None],
        "discount_factor": [0.98, 0.71],
        "pv": [208000.0, 7100000.0],
    })
    html = instrument_tearsheet(
        _fake_bond_result(), definition=defn, cashflows=cf, generated=dt.date(2026, 6, 19)
    ).to_html()
    assert "Cashflow Ladder" in html
    assert "Cashflow Schedule" in html
    assert "Maturity" in html  # definition table


def test_instrument_tearsheet_unknown_section_raises_before_the_definition_is_read() -> None:
    import datetime as dt

    from finstack_quant.reporting import instrument_tearsheet

    with pytest.raises(ValueError, match="unknown section") as exc_info:
        instrument_tearsheet(
            _fake_bond_result(),
            definition="{",
            sections=["zzz", "definition", "aaa", "zzz"],
            generated=dt.date(2026, 6, 19),
        )

    assert str(exc_info.value) == (
        "unknown section(s): ['aaa', 'zzz']; valid: "
        "['definition', 'valuation', 'survival', 'keyrate', 'payoff', 'cashflows', 'schedule']"
    )


def test_definition_text_is_not_parsed_as_json() -> None:
    """A string definition is a non-mapping value; JSON text is loaded with ``json.loads`` first."""
    import datetime as dt

    from finstack_quant.reporting import instrument_tearsheet

    definition = {"type": "bond", "spec": {"id": "BOND-1"}}
    text = json.dumps(definition)
    generated = dt.date(2026, 6, 19)
    loads = ins.json.loads
    with (
        patch.object(ins.json, "loads", wraps=loads) as parse_json,
        pytest.raises(AttributeError, match="'str' object has no attribute 'get'"),
    ):
        instrument_tearsheet(_fake_bond_result(), definition=text, sections=["definition"], generated=generated)
    assert all(call.args[0] != text for call in parse_json.call_args_list)

    loaded = instrument_tearsheet(
        _fake_bond_result(), definition=json.loads(text), sections=["definition"], generated=generated
    ).to_html()
    typed = instrument_tearsheet(
        _fake_bond_result(), definition=definition, sections=["definition"], generated=generated
    ).to_html()
    assert loaded == typed
    assert "Definition" in loaded


@pytest.mark.parametrize(
    ("definition", "type_name"),
    [
        pytest.param("{", "str", id="malformed-json-text"),
        pytest.param('{"type": "bond"}', "str", id="json-object-text"),
        pytest.param("null", "str", id="json-null-text"),
        pytest.param([], "list", id="raw-list"),
        pytest.param(1, "int", id="raw-int"),
        pytest.param(object(), "object", id="raw-object"),
    ],
)
def test_non_mapping_definitions_preserve_attribute_error_matrix(definition: object, type_name: str) -> None:
    import datetime as dt

    from finstack_quant.reporting import instrument_tearsheet

    generated = dt.date(2026, 6, 19)
    nondependent = ["valuation", "keyrate", "cashflows", "schedule", "survival"]
    for sections in ([], ["valuation"], nondependent):
        expected = instrument_tearsheet(
            _fake_bond_result(), definition=None, sections=sections, generated=generated
        ).to_html()
        actual = instrument_tearsheet(
            _fake_bond_result(), definition=definition, sections=sections, generated=generated
        ).to_html()
        assert actual == expected
    for sections in (["definition"], ["payoff"], ["payoff", "definition"]):
        with pytest.raises(AttributeError) as exc_info:
            instrument_tearsheet(_fake_bond_result(), definition=definition, sections=sections, generated=generated)
        assert str(exc_info.value) == f"'{type_name}' object has no attribute 'get'"
    with pytest.raises(AttributeError):
        instrument_tearsheet(_fake_bond_result(), definition=definition, generated=generated)


def test_none_definition_is_missing() -> None:
    import datetime as dt

    from finstack_quant.reporting import instrument_tearsheet

    html = instrument_tearsheet(
        _fake_bond_result(),
        definition=None,
        sections=["definition", "payoff"],
        generated=dt.date(2026, 6, 19),
    ).to_html()
    assert "Definition" not in html
    assert "Payoff at Expiry" not in html


def test_generic_kpis_skip_composite_keys() -> None:
    r = _FakeResult({
        "schema_version": 1,
        "instrument_id": "X",
        "as_of": "2026-06-19",
        "value": {"amount": "100.0", "currency": "USD"},
        "measures": {
            "bucketed_dv01::C::5y": 1.0,
            "bucketed_dv01::C::10y": 2.0,  # composites FIRST
            "ytm": 0.04,
            "dv01": 500.0,
            "duration_mod": 6.0,
        },
        "meta": {"numeric_mode": "Decimal"},
        "details": None,
    })
    kpis = ins._kpis(r, "")
    labels = [k.label for k in kpis]
    assert "PV" in labels
    # the 3 non-composite metrics are included despite composites appearing first
    assert len([k for k in kpis if k.label != "PV"]) == 3


def test_cashflow_blocks_from_dataframe() -> None:
    import datetime as dt

    import pandas as pd

    df = pd.DataFrame({
        "date": [dt.date(2027, 3, 15), dt.date(2027, 9, 15), dt.date(2034, 3, 15)],
        "kind": ["fixed", "fixed", "notional"],
        "amount": [212500.0, 212500.0, 10000000.0],
        "currency": ["USD", "USD", "USD"],
        "rate": pd.array([0.0425, 0.0425, None], dtype="Float64"),
        "discount_factor": [0.98, 0.97, 0.71],
        "pv": [208000.0, 206000.0, 7100000.0],
    })
    ladders, schedule = ins._cashflow_blocks(df)
    ladder = ladders["USD"]
    # ladder grouped by year: 2027 has coupons; 2034 has the principal
    years = [p for p, _, _, _ in ladder]
    assert "2034" in years
    by_year = {p: (c, pr) for p, c, pr, _ in ladder}
    assert by_year["2034"][1] > 0  # principal present in 2034
    assert ladder[0][3] == pytest.approx(0.414)
    assert schedule[0]["PV"] == "208,000 USD"
    assert schedule[-1]["Rate"] == "—"


def test_instrument_schedule_reports_missing_values_and_preserves_section_order() -> None:
    import datetime as dt

    import pandas as pd

    frame = pd.DataFrame({
        "date": [dt.date(2027, 3, 15)],
        "kind": ["fixed"],
        "amount": [200.0],
        "currency": ["USD"],
        "native_pv": pd.array([None], dtype="Float64"),
    })
    sheet = ins.instrument_tearsheet(_fake_bond_result(), cashflows=frame, sections=["schedule", "valuation"])
    assert [section.title for section in sheet.sections] == ["Cashflow Schedule", "Valuation & Analytics"]
    assert '<td class="">·</td>' in sheet.sections[0].body
    assert '<td class="">0 USD</td>' not in sheet.sections[0].body

    for missing_native in (frame, frame.assign(pv=125.0)):
        with pytest.raises(ValueError, match="cashflow ladder requires an amount and native PV"):
            ins.instrument_tearsheet(_fake_bond_result(), cashflows=missing_native, sections=["cashflows"])


def test_incomplete_instrument_definition_omits_missing_numeric_terms() -> None:
    option = {"type": "equity_option", "spec": {"option_type": "call"}}
    terms = dict(term for column in ins._definition_terms(option) for term in column)
    assert terms["Strike"] == terms["Quantity"] == "·"
    sheet = ins.instrument_tearsheet(_fake_bond_result(), definition=option, sections=["payoff", "definition"])
    assert [section.title for section in sheet.sections] == ["Definition"]


def test_multicurrency_report_uses_native_pvs_for_envelopes_and_frames() -> None:
    from finstack_quant.valuations.instruments import InstrumentCashflowEnvelope

    fixture = Path(__file__).parent / "fixtures" / "currency_ladder.json"
    payload = json.loads(fixture.read_text())["envelope"]
    for row in payload["flows"]:
        for field in ("amount", "pv"):
            row[field] *= 1e6
        row["native_pv"]["amount"] = str(float(row["native_pv"]["amount"]) * 1e6)
    payload["total_pv"] *= 1e6
    envelope = InstrumentCashflowEnvelope.from_json(json.dumps(payload))
    result = _fake_bond_result()

    with patch(
        "finstack_quant.cashflows.aggregation.calendar_year_ladder",
        side_effect=AssertionError("typed envelope has its own ladder"),
    ):
        typed = ins.instrument_tearsheet(result, cashflows=envelope, sections=["cashflows", "schedule"])
    tabular = ins.instrument_tearsheet(result, cashflows=envelope.to_pandas(), sections=["cashflows", "schedule"])

    assert typed.sections == tabular.sections
    eur, usd, schedule = typed.sections
    assert eur.title == "Cashflow Ladder · EUR"
    assert "pv 9.00" in eur.body
    assert "pv 80.00" in eur.body
    assert usd.title == "Cashflow Ladder · USD"
    assert "pv 18.00" in usd.body
    assert "9,000,000 EUR" in schedule.body
    assert "80,000,000 EUR" in schedule.body
    assert "18,000,000 USD" in schedule.body


def test_survival_report_skips_missing_values_with_their_dates() -> None:
    import datetime as dt

    import pandas as pd

    frame = pd.DataFrame({
        "date": [dt.date(2026, 1, 10), dt.date(2026, 2, 20), dt.date(2026, 3, 30)],
        "survival_probability": pd.array([0.95, None, 0.90], dtype="Float64"),
    })
    sheet = ins.instrument_tearsheet(_fake_bond_result(), cashflows=frame, sections=["survival"])
    section = sheet.sections[0]

    assert 'data-label="10 Jan 2026" data-val="95.00%"' in section.body
    assert 'data-label="30 Mar 2026" data-val="90.00%"' in section.body
    assert 'data-label="20 Feb 2026"' not in section.body


# Task 8: Bond golden test + CDS/option smoke tests

DATA = Path(__file__).parent / "data"


def _bond_definition() -> dict:
    return {
        "type": "bond",
        "spec": {
            "id": "ACME 4.25% 2034",
            "notional": {"amount": "10000000", "currency": "USD"},
            "issue_date": "2024-03-15",
            "maturity": "2034-03-15",
            "cashflow_spec": {
                "fixed": {"rate": "0.0425", "frequency": {"count": 6, "unit": "months"}, "day_count": "30_360"}
            },
            "quote_compounding": {"periodic": 2},
            "discount_curve_id": "USD-OIS",
        },
    }


def test_valid_definition_preserves_exact_rendering_and_its_loaded_text_matches() -> None:
    import datetime as dt

    from finstack_quant.reporting import instrument_tearsheet

    definition = _bond_definition()
    definition_json = json.dumps(definition)
    generated = dt.date(2026, 6, 19)
    dict_html = instrument_tearsheet(_fake_bond_result(), definition=definition, generated=generated).to_html()
    loaded_html = instrument_tearsheet(
        _fake_bond_result(), definition=json.loads(definition_json), generated=generated
    ).to_html()

    assert loaded_html == dict_html
    assert len(dict_html.encode()) == 11507
    assert (
        hashlib.sha256(dict_html.encode()).hexdigest()
        == "030e2414388faddec2d3de7a843071cb8c464e2d0b2f0892c4a741029945c1e6"
    )


def _bond_golden_html() -> str:
    import datetime as dt

    import pandas as pd

    from finstack_quant.reporting import instrument_tearsheet
    from finstack_quant.valuations import ValuationResult

    result = ValuationResult.from_json((DATA / "instrument_bond_result.json").read_text())
    records = json.loads((DATA / "instrument_bond_cashflows.json").read_text())
    cf = pd.DataFrame(records)
    cf["date"] = pd.to_datetime(cf["date"]).dt.date
    ts = instrument_tearsheet(result, definition=_bond_definition(), cashflows=cf, generated=dt.date(2026, 6, 19))
    return ts.to_html()


def test_instrument_bond_matches_golden() -> None:
    golden = DATA / "instrument_bond_tearsheet_golden.html"
    assert golden.exists(), "golden missing — regenerate (Task 8 Step 4)"
    assert _bond_golden_html() == golden.read_text(encoding="utf-8")


def test_instrument_tearsheet_accepts_cashflow_envelope_and_arrow_polars() -> None:
    import datetime as dt

    from finstack_quant.core.market_data import DiscountCurve, MarketContext
    from finstack_quant.reporting import instrument_tearsheet
    import finstack_quant.valuations.instruments as ins

    bond = ins.Bond.example()
    as_of = bond.issue_date
    market = MarketContext().insert(DiscountCurve.flat(bond.discount_curve_id, as_of, 0.04, "act_365f"))
    result = ins.price_instrument(bond, market, as_of, metrics=["ytm", "dv01"])
    envelope = ins.instrument_cashflows(bond, market, as_of, "discounting")
    generated = dt.date(2026, 6, 19)
    expected = instrument_tearsheet(result, cashflows=envelope, generated=generated).to_html()
    assert "Cashflow Ladder" in expected
    for cf_input in (envelope.to_arrow(), envelope.to_polars(), envelope.to_pandas()):
        assert instrument_tearsheet(result, cashflows=cf_input, generated=generated).to_html() == expected


def test_instrument_cds_renders_credit_blocks() -> None:
    import datetime as dt

    from finstack_quant.reporting import instrument_tearsheet

    cds = _FakeResult({
        "schema_version": 1,
        "instrument_id": "ACME-5Y-CDS",
        "as_of": "2026-06-19",
        "value": {"amount": "184200.0", "currency": "USD"},
        "measures": {
            "par_spread": 137.0,
            "cs01": 4930.0,
            "jump_to_default": -5816000.0,
            "bucketed_cs01::ACME-SR::5y": 2510.0,
            "bucketed_cs01::ACME-SR::3y": 940.0,
            "default01": 9690.0,
        },
        "meta": {"numeric_mode": "Decimal"},
        "details": None,
    })
    defn = {
        "type": "credit_default_swap",
        "spec": {
            "id": "ACME",
            "notional": {"amount": "10000000", "currency": "USD"},
            "side": "pay",
            "premium_leg": {
                "date_regime": "standard",
                "start": "2024-06-20",
                "end": "2029-06-20",
                "coupon_bp": "100",
                "frequency": {"count": 3, "unit": "months"},
            },
            "protection_leg": {"credit_curve_id": "ACME-SR", "recovery_rate": 0.4},
            "doc_clause": "XR14",
        },
    }
    html = instrument_tearsheet(cds, definition=defn, generated=dt.date(2026, 6, 19)).to_html()
    assert "Bucketed CS01" in html
    assert "Par Spread" in html


def test_instrument_option_renders_payoff() -> None:
    import datetime as dt

    from finstack_quant.reporting import instrument_tearsheet

    opt = _FakeResult({
        "schema_version": 1,
        "instrument_id": "SPX-5000-C",
        "as_of": "2026-06-19",
        "value": {"amount": "218.40", "currency": "USD"},
        "measures": {
            "delta": 0.512,
            "vega": 9.83,
            "implied_vol": 0.176,
            "theta": -1.42,
            "gamma": 0.0021,
        },
        "meta": {"numeric_mode": "Decimal"},
        "details": None,
    })
    defn = {
        "type": "equity_option",
        "spec": {
            "id": "SPX-5000-C",
            "underlying_ticker": "SPX",
            "strike": 5000.0,
            "option_type": "call",
            "exercise_style": "european",
            "expiry": "2026-12-18",
            "discount_curve_id": "USD-OIS",
            "vol_surface_id": "SPX-VOL",
        },
    }
    html = instrument_tearsheet(opt, definition=defn, generated=dt.date(2026, 6, 19)).to_html()
    assert "Payoff at Expiry" in html
    assert "Delta" in html
    assert "Gamma" in html  # gamma KPI replaces the quote-gated implied_vol slot


def test_instrument_tearsheet_requires_precomputed_result() -> None:
    from finstack_quant.reporting import instrument_tearsheet

    for unpriced in ('{"schema":"finstack_quant.instrument/1"}', {"schema": "finstack_quant.instrument/1"}):
        with pytest.raises(TypeError, match="precomputed ValuationResult"):
            instrument_tearsheet(unpriced)


def test_instrument_tearsheet_remains_pure_formatter() -> None:
    import datetime as dt

    from finstack_quant.reporting import instrument_tearsheet

    ts = instrument_tearsheet(_fake_bond_result(), generated=dt.date(2026, 6, 19))
    assert "TEST-BOND" in ts.to_html()
