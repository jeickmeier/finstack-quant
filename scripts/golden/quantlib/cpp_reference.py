"""Build and run the QuantLib C++ reference programs in ``cpp/``.

QuantLib's Python package leaves out some instruments (synthetic CDOs,
variance swaps); their references come from small C++ programs compiled on
demand against the C++ library. ``quantlib-config`` must be on ``PATH``
(``brew install quantlib``); its flags cover QuantLib, and Boost's headers sit
in the ``include`` directory beside the ``bin`` directory that holds it, as in
a Homebrew prefix.
"""

from __future__ import annotations

import json
from pathlib import Path
import shutil
import subprocess
from typing import Any

SOURCES = Path(__file__).resolve().parent / "cpp"
BUILD_DIR = Path(__file__).resolve().parents[3] / "target" / "golden-quantlib-cpp"


def _binary(name: str) -> Path:
    """Compile ``cpp/<name>.cpp`` when its binary is missing or older than the source."""
    source = SOURCES / f"{name}.cpp"
    binary = BUILD_DIR / name
    if binary.exists() and binary.stat().st_mtime >= source.stat().st_mtime:
        return binary
    config = shutil.which("quantlib-config")
    compiler = shutil.which("c++")
    if config is None or compiler is None:
        msg = "quantlib-config and c++ are required; install the QuantLib C++ library (brew install quantlib)"
        raise RuntimeError(msg)
    flags = subprocess.run(  # noqa: S603 -- resolved executable with fixed arguments; no shell.
        [config, "--cflags", "--libs"], check=True, capture_output=True, text=True
    ).stdout.split()
    boost_include = Path(config).parent.parent / "include"
    BUILD_DIR.mkdir(parents=True, exist_ok=True)
    subprocess.run(  # noqa: S603 -- resolved compiler, repository source; no shell.
        [compiler, "-O2", str(source), "-o", str(binary), f"-I{boost_include}", *flags], check=True
    )
    return binary


def run(name: str, args: list[Any], stdin: str = "") -> dict[str, Any]:
    """Run reference program ``name`` with ``args`` and ``stdin``; return its JSON output."""
    output = subprocess.run(  # noqa: S603 -- binary built from repository source; no shell.
        [str(_binary(name)), *(str(arg) for arg in args)], input=stdin, check=True, capture_output=True, text=True
    ).stdout
    return json.loads(output)
