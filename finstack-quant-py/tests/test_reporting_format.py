from __future__ import annotations

import datetime as dt
from decimal import Decimal
from types import SimpleNamespace

from finstack_quant.reporting import format as fmt


def test_escape_html_preserves_current_byte_encoding() -> None:
    raw = """A & B <tag> "quoted" 'single'"""
    assert fmt._escape_html(raw) == "A &amp; B &lt;tag&gt; &quot;quoted&quot; &#x27;single&#x27;"
    assert fmt._escape_html(None) == "None"


def test_dates_of_normalizes_date_like_indexes_only() -> None:
    frame = SimpleNamespace(index=[dt.datetime(2024, 1, 2, 15, 30), dt.date(2024, 1, 3), "plain"])
    assert fmt._dates_of(frame) == [dt.date(2024, 1, 2), dt.date(2024, 1, 3), "plain"]


def test_missing_detects_missing_scalar_values() -> None:
    import pandas as pd

    assert fmt._missing(None)
    assert fmt._missing(float("nan"))
    assert fmt._missing(float("inf"))
    assert fmt._missing(float("-inf"))
    assert fmt._missing(Decimal("NaN"))
    assert fmt._missing(Decimal("Infinity"))
    assert fmt._missing(Decimal("-Infinity"))
    assert fmt._missing(pd.NA)
    assert fmt._missing(pd.NaT)
    assert not fmt._missing("nan")


def test_pct_basic_and_signed() -> None:
    assert fmt.pct(0.132 * 100) == "13.2%"
    assert fmt.pct(0.132 * 100, signed=True) == "+13.2%"
    assert fmt.pct(-0.146 * 100, signed=True) == "-14.6%"


def test_pct_handles_nan_and_none() -> None:
    assert fmt.pct(float("nan")) == "·"
    assert fmt.pct(None) == "·"


def test_ratio() -> None:
    assert fmt.ratio(1.4234) == "1.42"


def test_sign_class() -> None:
    assert fmt.sign_class(1.0) == "pos"
    assert fmt.sign_class(-1.0) == "neg"
    assert fmt.sign_class(0.0) == ""
    assert fmt.sign_class(float("nan")) == ""


def test_fmt_date_accepts_date_and_timestamp() -> None:
    assert fmt.fmt_date(dt.date(2026, 6, 19)) == "19 Jun 2026"


def test_fmt_date_renders_pandas_nat_as_placeholder() -> None:
    import pandas as pd

    assert fmt.fmt_date(pd.NaT) == "·"


def test_numeric_formatters_reject_bool_and_non_numeric_strings() -> None:
    for bad in (True, False, "N/A"):
        assert fmt.pct(bad) == "·"
        assert fmt.ratio(bad) == "·"
        assert fmt.money(bad) == "·"
        assert fmt.sign_class(bad) == ""
        assert fmt._decimal_pct(bad) == "·"
