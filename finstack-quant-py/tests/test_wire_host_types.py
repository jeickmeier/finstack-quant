"""The host-type table of the generated wire types is exactly what can be proved against the bindings.

`finstack-quant-py/wire_host_types.toml` lists the schema definitions whose wire type also accepts a host
object (`Money | MoneyDict`). `scripts/codegen/prove_python_wire_host_types.py` derives it by encoding real instances
through the bindings' JSON hook and validating them against the schemas. This test repeats the proof, so a
class that stops encoding to its wire form, or a new class that now does, fails here until the table and the
generated modules are regenerated.
"""

from __future__ import annotations

import importlib.util
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
SCRIPT = REPO / "scripts" / "codegen" / "prove_python_wire_host_types.py"


def test_the_host_type_table_matches_the_proof(monkeypatch: pytest.MonkeyPatch) -> None:
    """Re-run the proof from the repository root and compare with the checked-in table."""
    spec = importlib.util.spec_from_file_location("prove_python_wire_host_types", SCRIPT)
    assert spec is not None
    assert spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    monkeypatch.chdir(REPO)
    proven, _unproven = module.prove()
    assert (REPO / module.TABLE).read_text(encoding="utf-8") == module.render(proven), (
        "run: uv run --no-sync python scripts/codegen/prove_python_wire_host_types.py --write, then mise run gen-write"
    )
