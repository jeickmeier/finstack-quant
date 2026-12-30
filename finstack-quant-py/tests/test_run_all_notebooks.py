"""Tests for the example notebook runner."""

from __future__ import annotations

import importlib.util
import json
from pathlib import Path
from types import ModuleType

import nbformat
from nbformat.v4 import new_code_cell, new_notebook
import pytest

RUNNER_PATH = Path(__file__).resolve().parents[1] / "examples" / "notebooks" / "run_all_notebooks.py"
NOTEBOOKS_DIR = RUNNER_PATH.parent


@pytest.fixture
def module() -> ModuleType:
    """Load the example notebook runner module from disk."""
    assert RUNNER_PATH.exists(), f"Missing runner at {RUNNER_PATH}"

    spec = importlib.util.spec_from_file_location("run_all_notebooks", RUNNER_PATH)
    assert spec is not None
    assert spec.loader is not None

    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def _write_notebook(path: Path, source: str) -> None:
    """Create a minimal executable notebook at *path*."""
    notebook = new_notebook(cells=[new_code_cell(source=source)])
    path.write_text(nbformat.writes(notebook), encoding="utf-8")


def test_find_notebooks_skips_checkpoints(module: ModuleType, tmp_path: Path) -> None:
    """Discovery should skip notebook checkpoints."""
    _write_notebook(tmp_path / "01_ok.ipynb", "print('ok')")

    checkpoints = tmp_path / ".ipynb_checkpoints"
    checkpoints.mkdir()
    _write_notebook(checkpoints / "bad.ipynb", "raise RuntimeError('skip')")

    notebooks = module.find_notebooks(tmp_path)

    assert [path.name for path in notebooks] == ["01_ok.ipynb"]


def test_cli_executes_copy_outside_original_root(
    module: ModuleType, tmp_path: Path, monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    """Saved outputs go to the copied tree; the authored notebook is unchanged."""
    source = tmp_path / "authored.ipynb"
    _write_notebook(source, "import finstack_quant\nprint('copied tree')")
    before = source.read_bytes()
    copy_root = tmp_path / "build"
    copy_root.mkdir()
    copy = copy_root / source.name
    copy.write_bytes(before)
    monkeypatch.setattr("sys.argv", [str(RUNNER_PATH), "--notebook-root", str(copy_root), "--save-outputs"])
    assert module.main() == 0
    assert source.read_bytes() == before
    assert nbformat.read(copy, as_version=4).cells[0].outputs
    assert "authored.ipynb" in capsys.readouterr().out


def test_cli_rejects_notebook_outside_selected_root(
    module: ModuleType, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    _write_notebook(tmp_path / "outside.ipynb", "assert True")
    root = tmp_path / "selected"
    root.mkdir()
    monkeypatch.setattr("sys.argv", [str(RUNNER_PATH), "--notebook-root", str(root), "--directory", "../outside.ipynb"])
    with pytest.raises(SystemExit, match="2"):
        module.main()


def test_run_notebook_reports_success(module: ModuleType, tmp_path: Path) -> None:
    """A successful notebook should report success and elapsed time."""
    notebook = tmp_path / "success.ipynb"
    _write_notebook(notebook, "print('success')")

    ok, message, elapsed = module.run_notebook(notebook, timeout=30)

    assert ok is True
    assert "Executed 1 code cells" in message
    assert elapsed >= 0


def test_run_notebook_uses_ipc_transport(module: ModuleType, tmp_path: Path) -> None:
    """Notebook kernels use local IPC."""
    notebook = tmp_path / "ipc_transport.ipynb"
    _write_notebook(
        notebook,
        "from ipykernel.connect import get_connection_info\n"
        "assert get_connection_info(unpack=True)['transport'] == 'ipc'",
    )

    ok, message, _elapsed = module.run_notebook(notebook, timeout=30)

    assert ok is True, message


def test_run_notebook_reports_failure(module: ModuleType, tmp_path: Path) -> None:
    """A failing notebook should return a concise error message."""
    notebook = tmp_path / "failure.ipynb"
    _write_notebook(notebook, "raise RuntimeError('boom')")

    ok, message, elapsed = module.run_notebook(notebook, timeout=30)

    assert ok is False
    assert "boom" in message
    assert elapsed >= 0


def test_run_notebook_rejects_python_warning_without_saving_source(module: ModuleType, tmp_path: Path) -> None:
    """A warning is a failed verification run and must not persist outputs."""
    notebook = tmp_path / "warning.ipynb"
    _write_notebook(notebook, "import warnings\nwarnings.warn('visible warning', UserWarning)")
    before = notebook.read_bytes()

    ok, message, _elapsed = module.run_notebook(notebook, timeout=30, save_outputs=True)

    assert ok is False
    assert "visible warning" in message
    assert notebook.read_bytes() == before


def test_run_notebook_rejects_stderr_without_saving_source(module: ModuleType, tmp_path: Path) -> None:
    """Nonempty stderr fails even when the cell raises no Python exception."""
    notebook = tmp_path / "stderr.ipynb"
    _write_notebook(notebook, "import sys\nprint('plain stderr diagnostic', file=sys.stderr)")
    before = notebook.read_bytes()

    ok, message, _elapsed = module.run_notebook(notebook, timeout=30, save_outputs=True)

    assert ok is False
    assert "plain stderr diagnostic" in message
    assert notebook.read_bytes() == before


def test_run_notebook_rejects_missing_cell_id_without_saving_source(module: ModuleType, tmp_path: Path) -> None:
    """A raw v4.5 notebook must retain explicit IDs instead of relying on normalization."""
    notebook = tmp_path / "missing_id.ipynb"
    notebook.write_text(
        json.dumps({
            "cells": [
                {
                    "cell_type": "code",
                    "execution_count": None,
                    "metadata": {},
                    "outputs": [],
                    "source": ["assert True"],
                }
            ],
            "metadata": {},
            "nbformat": 4,
            "nbformat_minor": 5,
        }),
        encoding="utf-8",
    )
    before = notebook.read_bytes()

    ok, message, _elapsed = module.run_notebook(notebook, timeout=30, save_outputs=True)

    assert ok is False
    assert "missing an id field" in message
    assert notebook.read_bytes() == before


def test_run_notebook_rejects_invalid_schema_without_saving_source(module: ModuleType, tmp_path: Path) -> None:
    """Schema-invalid notebooks fail before a kernel starts or outputs are saved."""
    notebook = tmp_path / "invalid_schema.ipynb"
    notebook.write_text(
        json.dumps({
            "cells": [
                {
                    "id": "invalid-metadata",
                    "cell_type": "code",
                    "execution_count": None,
                    "metadata": {},
                    "outputs": [],
                    "source": 42,
                }
            ],
            "metadata": {},
            "nbformat": 4,
            "nbformat_minor": 5,
        }),
        encoding="utf-8",
    )
    before = notebook.read_bytes()

    ok, message, _elapsed = module.run_notebook(notebook, timeout=30, save_outputs=True)

    assert ok is False
    assert "not valid" in message or "not of type" in message
    assert notebook.read_bytes() == before


@pytest.mark.parametrize("tag", ["skip-execution", "raises-exception"])
def test_execution_tags_cannot_hide_failures(module: ModuleType, tmp_path: Path, tag: str) -> None:
    """Every nonempty lesson cell must execute and unexpected errors must fail."""
    path = tmp_path / "tagged.ipynb"
    notebook = new_notebook(cells=[new_code_cell("assert 2 + 2 == 5", metadata={"tags": [tag]})])
    path.write_text(nbformat.writes(notebook))
    ok, _, _ = module.run_notebook(path, timeout=30)
    assert not ok


def test_chart_log_names_the_charts_a_notebook_draws(module: ModuleType, tmp_path: Path) -> None:
    """The kernel logs functions and `.plot` methods that ran, not charts that were only looked up."""
    notebook = tmp_path / "charts.ipynb"
    _write_notebook(
        notebook,
        "from finstack_quant.core.market_data import DiscountCurve\n"
        "from finstack_quant.reporting import plots\n"
        "curve = DiscountCurve.flat('USD', '2025-01-15', 0.03, 'act_365f')\n"
        "ax = curve.plot()\n"
        "plots.metric_comparison, curve.plot.discount_factors",
    )
    chart_log = tmp_path / "charts.log"

    ok, message, _elapsed = module.run_notebook(notebook, timeout=30, chart_log=chart_log)

    assert ok is True, message
    charts = module._public_charts()
    started = set(chart_log.read_text(encoding="utf-8").splitlines())
    assert {charts[code] for code in started & set(charts)} == {"DiscountCurve.plot"}
    assert {"plots.metric_comparison", "DiscountCurve.plot.discount_factors"} <= set(charts.values())


def test_public_charts_rejects_a_function_alias_for_an_accessor(
    module: ModuleType, monkeypatch: pytest.MonkeyPatch
) -> None:
    """Moving a chart onto an object must remove its old function export."""
    from finstack_quant.reporting import accessors, plots

    monkeypatch.setattr(plots, "discount_factors", accessors.DiscountCurvePlots.discount_factors, raising=False)
    monkeypatch.setattr(plots, "__all__", [*plots.__all__, "discount_factors"])
    with pytest.raises(ValueError, match=r"plots\.discount_factors and DiscountCurve\.plot\.discount_factors"):
        module._public_charts()


def test_chart_example_check_needs_every_chart_in_its_linked_notebook(
    module: ModuleType, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    """The check names a chart nobody drew, and a guide link to a notebook that did not draw it."""
    codes = {name: code for code, name in module._public_charts().items()}
    linked = dict(module._chart_index())
    other = linked["DiscountCurve.plot"]
    assert linked["SabrSmile.plot"] != other

    def check(name: str, notebooks: dict[str, Path]) -> tuple[bool, str]:
        for chart, notebook in notebooks.items():
            log = (tmp_path / name / notebook).with_suffix(".log")
            log.parent.mkdir(parents=True, exist_ok=True)
            with log.open("a", encoding="utf-8") as lines:
                lines.write(f"{codes[chart]}\n")
        return module._check_chart_examples(tmp_path / name), capsys.readouterr().out

    ok, report = check("complete", linked)
    assert ok
    assert "without a notebook example: none\n" in report
    assert "does not draw the chart: none\n" in report

    ok, report = check(
        "undrawn", {chart: path for chart, path in linked.items() if chart != "plots.scenario_comparison"}
    )
    assert not ok
    assert "without a notebook example: plots.scenario_comparison\n" in report

    ok, report = check("elsewhere", {**linked, "SabrSmile.plot": other})
    assert not ok
    assert "without a notebook example: none\n" in report
    assert f"does not draw the chart: SabrSmile.plot ({linked['SabrSmile.plot']})\n" in report


def test_chart_guide_lists_every_public_chart_once(module: ModuleType) -> None:
    """The guide's index has each public chart once and links notebooks that exist."""
    index = module._chart_index()

    assert sorted(chart for chart, _ in index) == sorted(module._public_charts().values())
    assert [str(notebook) for _, notebook in index if not (NOTEBOOKS_DIR / notebook).is_file()] == []


def test_vol_surfaces_notebook_runs_successfully(module: ModuleType) -> None:
    """The volatility surfaces notebook should execute end-to-end."""
    notebook = NOTEBOOKS_DIR / "01_foundations" / "market_data" / "vol_surfaces.ipynb"

    ok, message, _elapsed = module.run_notebook(notebook, timeout=60)

    assert ok is True, message


def test_liquidity_notebook_runs_successfully(module: ModuleType) -> None:
    """The liquidity risk notebook should execute end-to-end."""
    notebook = NOTEBOOKS_DIR / "05_portfolio" / "liquidity_risk.ipynb"

    ok, message, _elapsed = module.run_notebook(notebook, timeout=60)

    assert ok is True, message


def test_credit_factor_hierarchy_notebook_runs_successfully(module: ModuleType) -> None:
    """The credit factor hierarchy notebook should execute end-to-end."""
    notebook = NOTEBOOKS_DIR / "05_portfolio" / "credit_factor_hierarchy.ipynb"

    ok, message, _elapsed = module.run_notebook(notebook, timeout=60)

    assert ok is True, message


def test_resolve_jobs_precedence_and_validation(module: ModuleType, monkeypatch: pytest.MonkeyPatch) -> None:
    """CLI --jobs overrides FQ_NOTEBOOK_JOBS, which overrides CPU count; invalid values exit 2."""
    import argparse

    parser = argparse.ArgumentParser()
    monkeypatch.delenv("FQ_NOTEBOOK_JOBS", raising=False)
    monkeypatch.setattr(module, "_available_cpus", lambda: 6)
    assert module._resolve_jobs(None, parser) == 6
    assert module._resolve_jobs(3, parser) == 3

    monkeypatch.setenv("FQ_NOTEBOOK_JOBS", "")
    assert module._resolve_jobs(None, parser) == 6

    monkeypatch.setenv("FQ_NOTEBOOK_JOBS", "2")
    assert module._resolve_jobs(None, parser) == 2
    assert module._resolve_jobs(1, parser) == 1

    for bad_cli in (0, -2):
        with pytest.raises(SystemExit, match="2"):
            module._resolve_jobs(bad_cli, parser)

    for bad_env in ("0", "-1", "bogus", "   "):
        monkeypatch.setenv("FQ_NOTEBOOK_JOBS", bad_env)
        with pytest.raises(SystemExit, match="2"):
            module._resolve_jobs(None, parser)


def test_main_hashes_extension_once_for_multiple_notebooks(
    module: ModuleType, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    """main() computes _extension_sha256 once and forwards the digest to every run_notebook call."""
    _write_notebook(tmp_path / "a.ipynb", "assert True")
    _write_notebook(tmp_path / "b.ipynb", "assert True")

    hash_calls = 0
    received_digests: list[str | None] = []

    def fake_hash() -> str:
        nonlocal hash_calls
        hash_calls += 1
        return "deadbeef" * 8

    def fake_run(
        notebook_path: Path,
        timeout: int,
        save_outputs: bool = False,
        expected_extension_sha256: str | None = None,
        chart_log: Path | None = None,
    ) -> tuple[bool, str, float]:
        del notebook_path, timeout, save_outputs
        assert chart_log is None
        received_digests.append(expected_extension_sha256)
        return True, "Executed 1 code cells", 0.01

    monkeypatch.setattr(module, "_extension_sha256", fake_hash)
    monkeypatch.setattr(module, "run_notebook", fake_run)
    monkeypatch.setattr("sys.argv", [str(RUNNER_PATH), "--notebook-root", str(tmp_path), "--jobs", "1"])

    assert module.main() == 0
    assert hash_calls == 1
    assert received_digests == ["deadbeef" * 8, "deadbeef" * 8]


@pytest.mark.parametrize(
    ("lesson", "table_label", "chart_cells"),
    [
        ("credit_analysts/borrower_credit", "loan still open", ["juniper", "two-ledgers"]),
        ("financial_analysts/quarterly_borrower", "Draws below zero", ["driver-fans", "q4-table", "miss-waterfall"]),
        ("financial_analysts/forecast_selection", "validation_mse", ["penalty-path", "score-paths"]),
        ("portfolio_managers/selection_and_rotation", "Rank IC", ["rotation-fans", "walk-forward"]),
        ("risk_analysts/changing_exposures", "Predicted at open", ["exposure", "credit-return-fan"]),
        ("quantitative_researchers/empirical_methods", "SE at 2 km", ["empirical-27", "empirical-39"]),
        (
            "macro_strategists/latent_states",
            "filtered variance",
            ["1ab50e1b", "be1ae2dd", "factor-fans", "memory-fans"],
        ),
        ("quantitative_researchers/time_series", "Shared trend", ["state-paths", "a6fba96d", "bootstrap-fan"]),
    ],
)
def test_econ_lesson_displays_results(
    module: ModuleType, tmp_path: Path, lesson: str, table_label: str, chart_cells: list[str]
) -> None:
    """Check a labelled table and rendered charts in lessons across all six roles."""
    source = NOTEBOOKS_DIR / "08_econometrics" / f"{lesson}.ipynb"
    notebook = tmp_path / source.name
    notebook.write_bytes(source.read_bytes())
    ok, message, _elapsed = module.run_notebook(notebook, timeout=90, save_outputs=True)
    assert ok, message

    executed = nbformat.read(notebook, as_version=4)
    displays = {
        cell.id: [output.get("data", {}) for output in cell.outputs]
        for cell in executed.cells
        if cell.cell_type == "code"
    }
    assert any(table_label in data.get("text/html", "") for outputs in displays.values() for data in outputs)
    for cell_id in chart_cells:
        assert any(data.get("image/png") or data.get("image/svg+xml") for data in displays[cell_id]), cell_id
