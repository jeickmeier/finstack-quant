"""Reject calibration code that names a recalibration provider outside its definition.

`finstack-quant-calibration` fits curves by pricing instruments, and the
quote-bump risk metrics in the valuations crates re-fit curves through
`RecalibrationProvider`, which calibration implements. Cargo sees only the
first direction; the second is inverted through the trait declared in
`finstack-quant/valuations/core/src/recalibration.rs`. The order that keeps
the two from looping is plain price, then calibration, then quote-bump risk.

A metric that needs a provider fails with `recalibration_provider_missing`
when none is attached, so a fit can only reach quote-bump risk by attaching
one. This check keeps a provider out of the fit path's reach: production Rust
under `finstack-quant/calibration/src` may name the provider type
(`RecalibrationProvider`, `CachedRecalibrationProvider`), the
`recalibration_provider` field with its builder and setter, or call
`pricing_options()` only in `ALLOWED`: `recalibration/provider.rs`, which
defines the provider and the `pricing_options()` helper for the hosts that
price instruments, and its re-export in `recalibration/mod.rs`.

Comments, string literals, test-only items and test files are ignored. The
`rust-recalibration-boundary` pre-commit hook runs it.
"""

from __future__ import annotations

import os
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))

from rust_source import SKIPPED_DIRS, is_test_file, mask_non_code, production_lines

REPO_ROOT = Path(__file__).resolve().parent.parent
CALIBRATION_SRC = "finstack-quant/calibration/src/"
ALLOWED = (
    f"{CALIBRATION_SRC}recalibration/provider.rs",
    f"{CALIBRATION_SRC}recalibration/mod.rs",
)
_PROVIDER = re.compile(r"\w*RecalibrationProvider\w*|\w*recalibration_provider\w*|\bpricing_options\s*\(")
_PROVIDER_TOKENS = ("RecalibrationProvider", "recalibration_provider", "pricing_options")


def _iter_calibration_sources(root: Path) -> list[Path]:
    """Return hand-written, non-test Rust files under `finstack-quant/calibration/src/`, sorted."""
    base = root / CALIBRATION_SRC
    if not base.is_dir():
        return []
    files: list[Path] = []
    for current, dirnames, filenames in os.walk(base):
        dirnames[:] = sorted(d for d in dirnames if d not in SKIPPED_DIRS and not d.startswith("."))
        current_path = Path(current)
        for filename in sorted(filenames):
            path = current_path / filename
            if path.suffix == ".rs" and not is_test_file(path):
                files.append(path)
    return files


def findings(root: Path) -> list[str]:
    """Return `path:line: text` for every provider reference in calibration's fit path."""
    found: list[str] = []
    for path in _iter_calibration_sources(root):
        relative = path.relative_to(root).as_posix()
        if relative in ALLOWED:
            continue
        source = path.read_text(encoding="utf-8")
        if not any(token in source for token in _PROVIDER_TOKENS):
            continue
        code = mask_non_code(source).splitlines()
        found.extend(
            f"{relative}:{number}: {line.strip()}"
            for number, line in production_lines(path)
            if _PROVIDER.search(code[number - 1])
        )
    return found


def main(root: Path = REPO_ROOT) -> int:
    """Print every violation and return a non-zero exit status when any exist."""
    found = findings(root)
    if found:
        print("Calibration's fit path must not name a recalibration provider.")
        print("A fit that holds one can request quote-bump risk, which re-enters calibration.")
        print(f"Only {' and '.join(ALLOWED)} may name it (ARCHITECTURE.md, 'Dependency direction').")
        print("\n".join(found))
        return 1
    print("Recalibration boundary check passed: calibration's fit path names no provider.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
