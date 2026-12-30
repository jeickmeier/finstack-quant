"""Replay fifteen record families across the native, Python and Node packages."""

import json
from pathlib import Path
import subprocess
import sys
from typing import Any

from host_check import _compare

from finstack_quant import econ


def _example(stem: str) -> dict[str, Any]:
    return json.loads(econ.schema.get(f"{stem}_spec.schema.json"))["examples"][0]


def _request(compress: bool) -> dict[str, Any]:
    regression = _example("study_archive")["pack"]["entries"][0]
    series = {
        "spec": _example("var"),
        "x": [
            4.0,
            1.0,
            6.0,
            3.0,
            5.0,
            2.0,
            3.0,
            0.0,
            7.0,
            3.0,
            5.0,
            4.0,
            1.0,
            2.0,
            8.0,
            2.0,
            3.0,
            1.0,
            9.0,
            4.0,
            5.0,
            0.0,
            6.0,
            2.0,
        ],
    }
    entries = [
        regression,
        {"key": "calendar", "input": {"data": _example("preparation")}},
        {"key": "forecast", "input": {"series": series}},
        {"key": "draws", "input": {"posterior": {**_example("bvar"), "retain_draws": True}}},
        {"key": "policy", "input": {"structural": _example("dynamics")}},
        {"key": "simulation", "input": {"generator": _example("generator")}},
        {"key": "summary", "input": {"report": _example("report")}},
        *json.loads((Path(__file__).parents[1] / "data/archive_inputs.json").read_text(encoding="utf-8")),
    ]
    return {"pack": {"name": "shared", "entries": entries, "compress": compress}}


def _external(command: list[str], request: dict[str, Any]) -> dict[str, Any]:
    return json.loads(
        subprocess.run(  # noqa: S603 - fixed example entry points, no shell
            command, input=json.dumps(request, allow_nan=False).encode(), stdout=subprocess.PIPE, check=True
        ).stdout
    )


def main() -> None:
    """Compare each directed host pair and both compression settings."""
    native = str(Path("target/debug/examples/study").resolve())
    hosts = {
        "rust": lambda spec: _external([native], spec),
        "python": econ.study_archive,
        "wasm": lambda spec: _external(["node", "finstack-quant-wasm/examples/study.mjs"], spec),
    }
    keys = [
        "ols",
        "calendar",
        "forecast",
        "draws",
        "policy",
        "simulation",
        "summary",
        "choice",
        "location",
        "quartiles",
        "factors",
        "levels",
        "orders",
        "states",
        "variance",
    ]
    for compressed in (False, True):
        request = _request(compressed)
        archives = {name: operation(request) for name, operation in hosts.items()}
        for writer, archive in archives.items():
            _compare(archive["keys"], keys, writer)
            read = {"read": {"bytes": archive["bytes"]}}
            original = hosts[writer](read)
            records = original["records"]
            _compare([r["entry"]["key"] for r in records], keys, writer)
            _compare(records[0]["result"]["regression"]["prediction"]["mean"], [5.9], "five-row OLS")
            _compare(records[7]["result"]["logit"]["prediction"], [0.25, 0.75], "binary risk")
            _compare(records[12]["result"]["ardl"]["prediction"]["mean"], [3.7221801294559453], "driver scenario")
            _compare(records[13]["result"]["kalman"]["forecast_covariance"], [3.5], "missing-date variance")
            for reader, operation in hosts.items():
                if reader == writer:
                    continue
                path = f"{writer} to {reader} (compressed={compressed})"
                received = operation(read)
                if (
                    received["records"][3]["result"]["posterior"]["draws"]
                    != original["records"][3]["result"]["posterior"]["draws"]
                ):
                    raise ValueError(f"{path} changed the saved draws")
                # The typed host goes first, as in host_check. JS writes
                # whole-valued binary64 fields as integer JSON tokens.
                peak = _compare(original, received, path) if reader == "wasm" else _compare(received, original, path)
                sys.stdout.write(f"{path} {len(records)} records max_abs={peak:g}\n")


if __name__ == "__main__":
    main()
