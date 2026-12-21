"""Check the house style on rendered pandas reports and numeric matrices."""

import re

import pandas as pd
from pandas.io.formats.style import Styler
import pytest

from finstack_quant.reporting import tables


def _cell_css(html: str, row: int, col: int) -> str:
    """Read per-cell rules, including selectors grouped by pandas."""
    css = html.partition("</style>")[0].lower()
    selector = f"#t_fund_row{row}_col{col}"
    return " ".join(body for selectors, body in re.findall(r"([^{}]+)\{([^{}]+)\}", css) if selector in selectors)


def test_native_styler_escapes_html_and_preserves_source_data() -> None:
    frame = pd.DataFrame({"Issuer": ["A & B"], "<Rate>": [0.0125]}, index=["<Senior>"])
    frame.index.name = "<Rank>"
    before = frame.copy()
    report = frame.pipe(tables.style, caption="Rates <USD>", formats={"<Rate>": "{:.2%}"})
    assert isinstance(report, Styler)
    html = report.set_uuid("fund").to_html()
    for text in ("A &amp; B", "&lt;Rate&gt;", "&lt;Senior&gt;", "&lt;Rank&gt;", "Rates &lt;USD&gt;", "1.25%"):
        assert text in html
    assert "#T_fund" in html
    assert "#051c32" in html.lower()
    assert "&lt;Senior&gt;" not in report.hide(axis="index").to_html()
    pd.testing.assert_frame_equal(frame, before)


def test_only_selected_columns_receive_signs_and_bars() -> None:
    frame = pd.DataFrame({
        "Return": pd.array([0.04, -0.03, 0, pd.NA], dtype="Float64"),
        "Exposure": pd.array([0, -1, 2, pd.NA], dtype="Int64"),
    })
    html = tables.style(frame, signed=["Return"], bars=["Exposure"]).to_html(table_uuid="fund")
    assert "color: #145bec" in _cell_css(html, 0, 0)
    assert "color: #88580d" in _cell_css(html, 1, 0)
    for row in (2, 3):
        assert "color:" not in _cell_css(html, row, 0)
    assert "linear-gradient" in _cell_css(html, 1, 1)
    assert "#88580d" not in _cell_css(html, 1, 1)
    assert html.count("—") == 2


def test_heatmap_uses_one_scale_across_columns_and_clips_only_the_colors() -> None:
    frame = pd.DataFrame({"A": [-1.0, 0.0], "B": [0.0, 1.5]})
    levels = tables.heatmap(frame).to_html(table_uuid="fund")
    assert "#edf6ff" in _cell_css(levels, 0, 0)
    assert "#00295d" in _cell_css(levels, 1, 1)
    assert _cell_css(levels, 1, 0) == _cell_css(levels, 0, 1)
    signed = tables.heatmap(frame, limit=1, formats="{:+.2f}").to_html(table_uuid="fund")
    assert "#86551e" in _cell_css(signed, 0, 0)
    assert "#fafaf9" in _cell_css(signed, 1, 0)
    assert "#00295d" in _cell_css(signed, 1, 1)
    assert "+1.50" in signed


@pytest.mark.parametrize("values", [[], [pd.NA], [0, 0], [0.5, pd.NA]])
def test_sparse_and_constant_columns_render(values: list[object]) -> None:
    frame = pd.DataFrame({"Weight": pd.array(values, dtype="Float64")})
    for report in (tables.style(frame, bars=["Weight"]), tables.heatmap(frame)):
        html = report.to_html()
        assert "<table" in html
        assert html.count("—") == frame["Weight"].isna().sum()


@pytest.mark.parametrize("limit", [0, -1, float("nan"), float("inf")])
def test_signed_scale_requires_a_positive_finite_limit(limit: float) -> None:
    with pytest.raises(ValueError, match="limit"):
        tables.heatmap(pd.DataFrame({"A": [1]}), limit=limit).to_html()


def test_invalid_column_selections_fail_instead_of_silently_dropping_styles() -> None:
    frame = pd.DataFrame({"Issuer": ["A"], "Hedged": [True]})
    with pytest.raises(KeyError):
        tables.style(frame, formats={"Missing": "{:.2%}"}).to_html()
    with pytest.raises(KeyError):
        tables.style(frame, bars=["Missing"]).to_html()
    with pytest.raises(TypeError):
        tables.style(frame, signed=["Hedged"]).to_html()
    with pytest.raises(TypeError):
        tables.style(frame, bars=["Issuer"]).to_html()
    with pytest.raises(TypeError):
        tables.heatmap(frame).to_html()


def test_cell_styles_require_unambiguous_axes() -> None:
    frame = pd.DataFrame({"Weight": [0.2, 0.8]}, index=["A", "A"])
    with pytest.raises(ValueError, match=r"(?i)unique|duplicate"):
        tables.style(frame, signed=["Weight"]).to_html()
    with pytest.raises(ValueError, match=r"(?i)unique|duplicate"):
        tables.heatmap(frame.T).to_html()


def test_bar_range_handles_narrow_signed_integers() -> None:
    frame = pd.DataFrame({"Delta": [-123, 127]}, dtype="int8")
    html = tables.style(frame, bars=["Delta"], signed=["Delta"]).to_html(table_uuid="fund")
    for row in range(2):
        assert "linear-gradient" in _cell_css(html, row, 0)
    assert "49.2%" in _cell_css(html, 0, 0)


def test_show_keeps_plain_python_lesson_output(capsys: pytest.CaptureFixture[str]) -> None:
    frame = pd.DataFrame({"Return": [0.025, None]})
    tables.show(frame, index=False, float_format="{:.1%}".format, na_rep="--")
    expected = frame.to_string(index=False, float_format="{:.1%}".format, na_rep="--")
    assert capsys.readouterr().out == expected + "\n"


@pytest.fixture
def notebook_outputs(monkeypatch: pytest.MonkeyPatch) -> list[dict[str, str]]:
    ipython = pytest.importorskip("IPython")
    display = pytest.importorskip("IPython.display")
    outputs: list[dict[str, str]] = []

    def capture(bundle: dict[str, str], *, raw: bool) -> None:
        assert raw
        outputs.append(bundle)

    monkeypatch.setattr(ipython, "get_ipython", object)
    monkeypatch.setattr(display, "display", capture)
    return outputs


def test_show_preserves_formats_and_scopes_repeated_notebook_tables(notebook_outputs: list[dict[str, str]]) -> None:
    frame = pd.DataFrame(
        {"Issuer": ["<Bank>"], "Price": [102.375], "Yield": [0.04], "Delta": [float("nan")]}, index=["Bond"]
    )
    for _ in range(2):
        tables.show(
            frame,
            index=False,
            header=False,
            float_format="{:.2f}".format,
            formatters={"Yield": "{:.1%}".format, "Omitted": str},
            na_rep="missing",
        )

    assert len(notebook_outputs) == 2
    ids = []
    for bundle in notebook_outputs:
        html = bundle["text/html"]
        assert "&lt;Bank&gt;" in html
        assert "<Bank>" in bundle["text/plain"]
        for output in (html, bundle["text/plain"]):
            assert "Issuer" not in output
            assert "Bond" not in output
            for expected in ("102.38", "4.0%", "missing"):
                assert expected in output
        match = re.search(r'<table id="([^"]*?)(\d+)"', html)
        assert match
        assert f"#{match[1]}{match[2]} " in html
        ids.append((match[1], int(match[2])))
    assert ids[1] == (ids[0][0], ids[0][1] + 1)


def test_show_keeps_small_calibration_residuals_visible(notebook_outputs: list[dict[str, str]]) -> None:
    tables.show(pd.DataFrame({"Error": [0.0, -2.5e-13], "Value": [9500.25, 1240.0]}))
    html = notebook_outputs[0]["text/html"]
    assert ">0</td>" in html
    assert ">-2.500000e-13</td>" in html
    assert ">9,500.25</td>" in html
    assert ">1,240</td>" in html


def test_show_scales_amounts_in_text_and_notebook_views(notebook_outputs: list[dict[str, str]]) -> None:
    frame = pd.DataFrame({"Item": ["Revenue"], "Amount": [2_500_000.0], "Margin": [0.31]})
    tables.show(frame, index=False, scale={"Amount": 1e6}, float_format="{:,.2f}".format)
    bundle = notebook_outputs[0]
    for output in (bundle["text/html"], bundle["text/plain"]):
        assert "2.50" in output
        assert "0.31" in output
        assert "2,500,000" not in output
    with pytest.raises(KeyError):
        tables.show(frame, scale={"Missing": 1e6})
    with pytest.raises(ValueError, match="positive"):
        tables.show(frame, scale=0.0)


def test_show_scales_every_numeric_cell_when_given_one_divisor(capsys: pytest.CaptureFixture[str]) -> None:
    frame = pd.DataFrame({"2025": [12_000_000.0, None], "Label": ["EBITDA", "Capex"]})
    tables.show(frame, index=False, scale=1e6, float_format="{:,.0f}".format, na_rep="--")
    assert capsys.readouterr().out.split() == ["2025", "Label", "12", "EBITDA", "--", "Capex"]


def test_show_writes_missing_nullable_cells_with_na_rep(capsys: pytest.CaptureFixture[str]) -> None:
    frame = pd.DataFrame({
        "cost": pd.array([1500.0, None], dtype="Float64"),
        "count": pd.array([3, None], dtype="Int64"),
        "note": pd.array(["ok", None], dtype="string"),
    })
    tables.show(frame, index=False, float_format="{:,.0f}".format)
    assert capsys.readouterr().out.split("\n")[1:3] == ["1,500     3   ok", "    —     —    —"]
    tables.show(frame, index=False, na_rep="n/a", scale={"cost": 1e3})
    assert "<NA>" not in capsys.readouterr().out
