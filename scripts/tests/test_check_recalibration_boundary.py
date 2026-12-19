"""Tests for the calibration recalibration-provider boundary guard."""

from __future__ import annotations

import importlib.util
from pathlib import Path
import sys

_SCRIPT_PATH = Path(__file__).parents[1] / "checks" / "check_recalibration_boundary.py"
_SPEC = importlib.util.spec_from_file_location("check_recalibration_boundary", _SCRIPT_PATH)
assert _SPEC is not None
assert _SPEC.loader is not None
_MODULE = importlib.util.module_from_spec(_SPEC)
sys.modules[_SPEC.name] = _MODULE
_SPEC.loader.exec_module(_MODULE)

_CALIBRATION = "finstack-quant/calibration/src"


def _write(root: Path, relative: str, text: str) -> None:
    path = root / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


def test_fit_path_may_not_name_a_provider(tmp_path: Path) -> None:
    """The type, the options field and builder, and the host helper all fail in the fit path."""
    _write(
        tmp_path,
        f"{_CALIBRATION}/solver/fit.rs",
        "fn fit(options: PricingOptions) {\n"
        "    let provider = CachedRecalibrationProvider::default();\n"
        "    let options = options.with_recalibration_provider(Arc::new(provider));\n"
        "    let shared = crate::recalibration::pricing_options();\n"
        "    context.set_recalibration_provider(shared.recalibration_provider);\n"
        "}\n",
    )

    found = _MODULE.findings(tmp_path)

    assert [line.split(":", 2)[:2] for line in found] == [
        [f"{_CALIBRATION}/solver/fit.rs", "2"],
        [f"{_CALIBRATION}/solver/fit.rs", "3"],
        [f"{_CALIBRATION}/solver/fit.rs", "4"],
        [f"{_CALIBRATION}/solver/fit.rs", "5"],
    ]
    assert _MODULE.main(tmp_path) == 1


def test_definition_reexport_and_other_crates_are_exempt(tmp_path: Path) -> None:
    """The provider's own module, its re-export and the crates above calibration may name it."""
    _write(
        tmp_path,
        f"{_CALIBRATION}/recalibration/provider.rs",
        "pub fn pricing_options() -> PricingOptions {\n"
        "    PricingOptions::default().with_recalibration_provider(Arc::new(CachedRecalibrationProvider::default()))\n"
        "}\n",
    )
    _write(tmp_path, f"{_CALIBRATION}/recalibration/mod.rs", "pub use provider::CachedRecalibrationProvider;\n")
    _write(
        tmp_path,
        "finstack-quant/attribution/src/waterfall.rs",
        "let provider = CachedRecalibrationProvider::default();\n",
    )

    assert _MODULE.findings(tmp_path) == []
    assert _MODULE.main(tmp_path) == 0


def test_comments_strings_and_test_code_are_ignored(tmp_path: Path) -> None:
    """Prose, literals, `#[cfg(test)]` items, `tests.rs` and `tests/` do not count."""
    _write(
        tmp_path,
        f"{_CALIBRATION}/recalibration/hazard.rs",
        "/// Hosts attach a `RecalibrationProvider` through `pricing_options()`.\n"
        'const LABEL: &str = "recalibration_provider";\n'
        "fn rebuild() {}\n"
        "#[cfg(test)]\n"
        "mod tests {\n"
        "    fn direct() {\n"
        "        let provider = crate::recalibration::CachedRecalibrationProvider::default();\n"
        "    }\n"
        "}\n",
    )
    _write(tmp_path, f"{_CALIBRATION}/solver/tests.rs", "let provider = CachedRecalibrationProvider::default();\n")
    _write(tmp_path, f"{_CALIBRATION}/solver/tests/replay.rs", "let options = pricing_options();\n")

    assert _MODULE.findings(tmp_path) == []
