"""Exercise Julia study discovery without requiring the external runtimes."""

from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[2]
PROJECT = Path("finstack-quant/econ/tests/golden/julia")


def _list(*stage: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(  # noqa: S603 -- repository runner in listing mode, no shell interpolation
        ["/bin/bash", str(PROJECT / "run.sh"), *stage, "true"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        check=False,
    )


def test_econ_julia_suite_covers_each_study_once() -> None:
    """Every study, including earlier stages and inventory, runs exactly once."""
    result = _list("all")
    assert result.returncode == 0, result.stderr
    paths = result.stdout.splitlines()
    assert sorted(paths) == sorted(str(path.relative_to(ROOT)) for path in (ROOT / PROJECT).glob("*_check.jl"))
    assert paths[0] == str(PROJECT / "inventory_check.jl")


def test_econ_julia_stage_selection() -> None:
    """Stage-specific runs share only the pin and API inventory check."""
    seen: set[str] = set()
    for stage, required in (
        ("8", "empirical"),
        ("9", "series"),
        ("10", "latent_extended"),
        ("11", "io"),
        ("12", "structural"),
        ("13", "shared"),
    ):
        result = _list(stage)
        assert result.returncode == 0, result.stderr
        first, *studies = result.stdout.splitlines()
        assert first == str(PROJECT / "inventory_check.jl")
        assert str(PROJECT / f"{required}_check.jl") in studies
        if stage == "12":
            assert str(PROJECT / "bellman_check.jl") in studies
            assert str(PROJECT / "structural_presets_check.jl") in studies
        if stage == "13":
            assert str(PROJECT / "coverage_check.jl") in studies
        assert not seen.intersection(studies)
        seen.update(studies)
    assert seen == set(_list("all").stdout.splitlines()) - {str(PROJECT / "inventory_check.jl")}


def test_econ_julia_rejects_unknown_stage() -> None:
    """Invalid selection must fail before installation or a study is started."""
    result = _list("99")
    assert result.returncode == 2
    assert "Unknown Econ stage" in result.stderr
    assert not result.stdout
