"""Guard the completed Python binding migrations against regression."""

from __future__ import annotations

import ast
from collections.abc import Iterable, Iterator
import functools
import importlib
import importlib.util
import inspect
import json
from pathlib import Path
import re
import subprocess
import sys
import tomllib
from typing import Any

import pytest

ROOT = Path(__file__).resolve().parents[3]
PYTHON = ROOT / "finstack-quant-py"
BINDINGS = PYTHON / "src/bindings"
PACKAGE = PYTHON / "finstack_quant"
VALUATIONS = BINDINGS / "valuations"

_STEP_KINDS = (
    "base_correlation",
    "cap_floor_hull_white",
    "discount",
    "forward",
    "hazard",
    "hull_white",
    "inflation",
    "parametric",
    "student_t",
    "svi_surface",
    "swaption_vol",
    "vol_surface",
    "xccy_basis",
)
_RETIRED_NAMES = {
    "parse_portfolio_spec_json",
    "net_in_currency_by_date_json",
    "collapse_to_base_by_date_kind_json",
    "mappings_json",
    "evaluate_corporate_dcf",
    "dcf_sensitivity",
    "DcfSensitivityResult",
    "ExitMultipleBump",
    "PyDcfSensitivityResult",
    "evaluate_covenants",
    "statements_analytics_forecast_breaches",
    "StatementsAdapter",
    "CreditContextMetrics",
    "PyCreditContextMetrics",
    "add_roll_forward_with_opening",
    "credit_assessment_report_text",
    "evaluate_scenario_set_with_market",
    "evaluate_all_with_market",
    "dict_to_company_metrics",
    "_ForwardCurveOptions",
    "_PriceCurveOptions",
    "cf_kind_parse",
    "set_output_scale",
    "set_ingest_scale",
    "StepWithQuotes",
    "PyStepWithQuotes",
    "calibration_envelope_from_steps",
    "calibration_envelope_with_step",
    "black76_implied_vol",
    "heston_satisfies_feller",
    "almgren_chriss_impact",
    "ArbitrageValidationResult",
    "validate_surface",
    "validate_calendar_spread",
    "validate_butterfly_spread",
    "validate_vol_bounds",
    "csa_spec_with_vm_threshold",
    "csa_spec_with_im",
    "validate_scenario_spec",
    "pretty_instrument_json",
    "validate_typed_instrument_json",
    "validate_instrument_envelope_json",
    "validate_instrument_type_json",
    "wacc_sensitivity_bump",
    "wacc_denominator_epsilon",
    "max_stable_growth_rate",
    "exit_multiple_bump",
    *(f"calibration_step_{kind}" for kind in _STEP_KINDS),
}
_RETIRED_HOST_MEMBERS = {
    ("portfolio", "PortfolioOptimizationSpec"): ("new", "portfolio_spec_json"),
    ("portfolio", "UnmatchedEntry"): ("dependency_json",),
    ("statements_analytics", ""): ("forecast_breaches", "CreditAssessmentReport"),
    ("core.cashflow", "CFKind"): ("parse",),
    ("calibration", "CalibrationStep"): (*_STEP_KINDS, "from_wire_fields"),
    ("calibration", "CalibrationEnvelope"): ("from_steps", "with_step", "append_step"),
    ("margin", "CsaSpec"): ("with_vm_threshold", "with_im"),
    ("models.volatility", "SabrSmile"): ("check_no_arbitrage",),
    ("covenants", "CovenantEngine"): ("from_specs",),
    ("valuations.instruments", ""): ("calculate_var", "VarResult"),
}
_NATIVE_SCOPES = {
    "calibration.CalibrationEnvelope": ("calibration", "CalibrationEnvelope"),
    "calibration.CalibrationStep": ("calibration", "CalibrationStep"),
    "core.CFKind": ("core.cashflow", "CFKind"),
    "covenants.CovenantEngine": ("covenants", "CovenantEngine"),
    "margin.CsaSpec": ("margin", "CsaSpec"),
    "models.volatility.SabrSmile": ("models.volatility", "SabrSmile"),
}
_SOURCE_DIRS = ("finstack-quant", "finstack-quant-py", "finstack-quant-wasm", "finstack-quant-ui", "examples/notebooks")
_SOURCE_TYPES = {".rs", ".py", ".pyi", ".js", ".mjs", ".cjs", ".jsx", ".ts", ".tsx", ".ipynb", ".md", ".mdx"}
_IGNORED_DIRS = {"target", "node_modules", "dist", "pkg", "pkg-node", "coverage", "__pycache__"}
_RUST_NONCODE = re.compile(
    r'\b(?:br|cr|r)(?P<hashes>\#*)".*?"(?P=hashes)'
    r'|"(?:\\.|[^"\\])*"|\x27(?:\\(?:u\{[\da-fA-F_]+\}|x[\da-fA-F]{2}|.)|[^\x27\\\n])\x27'
    r"|//[^\n]*|/\*.*?\*/",
    re.DOTALL,
)
_JS_NONCODE = re.compile(
    r'(?P<quoted>"(?:\\.|[^"\\])*"|\x27(?:\\.|[^\x27\\])*\x27)|(?P<template>\x60(?:\\.|[^\x60\\])*\x60)'
    r"|//[^\n]*|/\*.*?\*/",
    re.DOTALL,
)
_TEMPLATE_EXPR = re.compile(r"\$\{([^}]+)\}")
_PY_NONCODE = re.compile(
    r'#[^\n]*|"""(?:\\.|.)*?"""|\x27\x27\x27(?:\\.|.)*?\x27\x27\x27'
    r'|"(?:\\.|[^"\\\n])*"|\x27(?:\\.|[^\x27\\\n])*\x27',
    re.DOTALL,
)
_FENCED_SOURCE = re.compile(r"(?ms)^```(py(?:thon)?|rust|rs|typescript|ts|javascript|js)[ \t]*\n(.*?)^```")
_MARKDOWN_CODE = re.compile(r"`([^`\n]+)`")
_DOCTEST_LINE = re.compile(r"(?m)^\s*(?:>>>|\.\.\.)[ \t]+([^\n]+)")
_WORD = r"[A-Za-z_][A-Za-z_0-9]*"


def _camel(name: str) -> str:
    first, *parts = name.split("_")
    return first + "".join(part.capitalize() for part in parts)


def _word_trie_pattern(words: Iterable[str]) -> str:
    root: dict[str, Any] = {}
    for word in sorted(set(words)):
        node = root
        for ch in word:
            node = node.setdefault(ch, {})
        node[""] = True

    def emit(node: dict[str, Any]) -> str:
        terminal = "" in node
        children = [(ch, child) for ch, child in node.items() if ch != ""]
        if not children:
            return ""
        parts = [re.escape(ch) + emit(child) for ch, child in children]
        body = parts[0] if len(parts) == 1 else f"(?:{'|'.join(parts)})"
        if terminal:
            return f"(?:{body})?"
        return body

    return emit(root)


_RETIRED = _RETIRED_NAMES | {_camel(name) for name in _RETIRED_NAMES if name[0].islower()}
_RETIRED_WORD = re.compile(rf"\b(?:{_word_trie_pattern(_RETIRED)})\b")
_RETIRED_NATIVE_MEMBERS = {
    path: set(_RETIRED_HOST_MEMBERS[host]) | {_camel(name) for name in _RETIRED_HOST_MEMBERS[host]}
    for path, host in _NATIVE_SCOPES.items()
}
_RETIRED_IMPL_MEMBERS = {path.rsplit(".", 1)[-1]: names for path, names in _RETIRED_NATIVE_MEMBERS.items()}
_RETIRED_IMPL = re.compile(
    rf"\bimpl\s+(?:{_WORD}\s*::\s*)*(?:Py|Js)?(?P<owner>{'|'.join(_RETIRED_IMPL_MEMBERS)})\s*\{{"
)
_IMPL_ITEMS = re.compile(rf"[{{}}]|\b(?:fn\s+|js_name\s*=\s*)(?P<name>{_WORD})")
_JS_BRACKET_RECEIVER = re.compile(r"(?<![\w$])(?P<receiver>[\w$]+|[)\]])\s*(?:\?\.\s*)?\[\s*$")
_JS_ARRAY_PREFIXES = {"await", "case", "delete", "in", "of", "return", "throw", "typeof", "void", "yield"}
_JS_BRACKET_END = re.compile(r"\s*\]")
_RETIRED_SCOPED_REFERENCE = re.compile(
    r"\b(?:statements_analytics\s*(?:\.|::)\s*(?:forecast_breaches|forecastBreaches)"
    r"|CalibrationEnvelope\s*(?:\.|::)\s*(?:from_steps|with_step|append_step)"
    r"|PortfolioOptimizationSpec\s*\.\s*(?:new|portfolio_spec_json)"
    r"|valuations\s*(?:\.|::)\s*instruments\s*(?:\.|::)\s*(?:calculate_var|calculateVar|VarResult)"
    r"|CalibrationStep\s*::\s*from_wire_fields|CFKind\s*(?:\.|::)\s*parse"
    r"|OperationSpec\s*(?:\.|::)\s*parallel_bp_many"
    r"|CovenantEngine\s*(?:\.|::)\s*(?:from_specs|fromSpecs)"
    r"|CsaSpec\s*(?:\.|::)\s*(?:with_vm_threshold|with_im)"
    r"|UnmatchedEntry\s*(?:\.|::)\s*dependency_json"
    r"|SabrSmile\s*(?:\.|::)\s*(?:check_no_arbitrage|checkNoArbitrage))\b"
)
_RAW_PREFILTER_TOKENS = _RETIRED | {
    "forecast_breaches",
    "forecastBreaches",
    "CreditAssessmentReport",
    "PyCreditAssessmentReport",
    "from_steps",
    "with_step",
    "append_step",
    "portfolio_spec_json",
    "from_wire_fields",
    "parallel_bp_many",
    "from_specs",
    "fromSpecs",
    "with_vm_threshold",
    "with_im",
    "dependency_json",
    "check_no_arbitrage",
    "checkNoArbitrage",
}
_RAW_TRIE_BYTES = _word_trie_pattern(_RAW_PREFILTER_TOKENS).encode("ascii")
_RAW_RETIRED_WORD = re.compile(rb"\b(?:" + _RAW_TRIE_BYTES + rb")\b")
_RAW_IMPL_CHECKS = tuple(
    (owner.encode("ascii"), tuple(sorted(name.encode("ascii") for name in names)))
    for owner, names in _RETIRED_IMPL_MEMBERS.items()
)
_SELF_PATH = Path(__file__).resolve()
_SOURCE_SUFFIXES = tuple(sorted(_SOURCE_TYPES))
_BRACES = re.compile(r"[{}]")


def _erase(match: re.Match[str]) -> str:
    text = match[0]
    if "\n" not in text:
        return " " * len(text)
    return "\n".join(" " * len(part) for part in text.split("\n"))


def _keep_javascript_code(match: re.Match[str]) -> str:
    quoted = match["quoted"]
    if quoted and quoted[1:-1] in _RETIRED:
        receiver = _JS_BRACKET_RECEIVER.search(match.string, 0, match.start())
        if (
            receiver
            and receiver["receiver"] not in _JS_ARRAY_PREFIXES
            and _JS_BRACKET_END.match(match.string, match.end())
        ):
            return f" {quoted[1:-1]} "
    if not match["template"]:
        return _erase(match)
    # Preserve line offsets while exposing calls inside template interpolations.
    literal = match[0]
    pieces = list(_erase(match))
    for expr in _TEMPLATE_EXPR.finditer(literal):
        pieces[expr.start(1) : expr.end(1)] = _code(expr[1], ".ts")
    return "".join(pieces)


def _code(text: str, suffix: str) -> str:
    if suffix in {".py", ".pyi"}:
        return _PY_NONCODE.sub(_erase, text)
    if suffix == ".rs":
        return _RUST_NONCODE.sub(_erase, text)
    return _JS_NONCODE.sub(_keep_javascript_code, text)


def _retired_impl_members(source: str) -> Iterator[tuple[int, str]]:
    """Find retired methods declared directly in a known Rust or binding impl."""
    for impl in _RETIRED_IMPL.finditer(source):
        owner = impl["owner"]
        depth = 1
        for item in _IMPL_ITEMS.finditer(source, impl.end()):
            if item[0] == "{":
                depth += 1
            elif item[0] == "}":
                depth -= 1
                if depth == 0:
                    break
            elif depth == 1 and item["name"] in _RETIRED_IMPL_MEMBERS[owner]:
                yield item.start(), f"{owner}::{item['name']}"


def _retired_facade_members(surface: dict[str, dict[str, str | list[str]]]) -> list[str]:
    """Find retired methods or getters recorded on a WASM facade class."""
    return sorted(
        f"{path}.{name}"
        for path, retired in _RETIRED_NATIVE_MEMBERS.items()
        if (node := surface.get(path)) is not None and node.get("kind") == "class"
        for key in ("statics", "methods", "getters")
        for name in node[key]
        if name in retired
    )


def _might_contain_retired(data: bytes, suffix: str) -> bool:
    """Fast sound raw-bytes prefilter: return False only when no retired pattern can possibly match."""
    if suffix == ".ipynb" or _RAW_RETIRED_WORD.search(data):
        return True
    if b"CFKind" in data and b"parse" in data:
        return True
    if b"PortfolioOptimizationSpec" in data and b"new" in data:
        return True
    if b"instruments" in data and (b"calculate_var" in data or b"calculateVar" in data or b"VarResult" in data):
        return True
    return (
        suffix in {".rs", ".md", ".mdx"}
        and b"impl" in data
        and any(owner in data and any(member in data for member in members) for owner, members in _RAW_IMPL_CHECKS)
    )


def _source_blocks_from_text(text: str, suffix: str) -> list[tuple[str, str]]:
    if suffix == ".ipynb":
        return [
            (f"cell {index}", _code("".join(cell["source"]), ".py"))
            for index, cell in enumerate(json.loads(text)["cells"], 1)
            if cell["cell_type"] == "code"
        ]
    if suffix in {".md", ".mdx"}:
        languages = {"py": ".py", "python": ".py", "rs": ".rs", "rust": ".rs"}
        fenced = [
            (
                f"fence at line {text.count(chr(10), 0, match.start()) + 1}",
                _code(match[2], languages.get(match[1], ".ts")),
            )
            for match in _FENCED_SOURCE.finditer(text)
        ]
        prose = _FENCED_SOURCE.sub(_erase, text)
        return [
            *fenced,
            *(
                (f"inline code at line {prose.count(chr(10), 0, match.start()) + 1}", _code(match[1], ".py"))
                for match in _MARKDOWN_CODE.finditer(prose)
            ),
        ]
    return [
        ("", _code(text, suffix)),
        *(
            (f"doctest at line {text.count(chr(10), 0, match.start()) + 1}", _code(match[1], ".py"))
            for match in _DOCTEST_LINE.finditer(text)
        ),
    ]


def _source_blocks(file: Path) -> list[tuple[str, str]]:
    return _source_blocks_from_text(file.read_text(encoding="utf-8"), file.suffix)


def _source_files() -> Iterator[Path]:
    for directory in _SOURCE_DIRS:
        for current, dirs, files in (ROOT / directory).walk():
            dirs[:] = sorted(name for name in dirs if not name.startswith(".") and name not in _IGNORED_DIRS)
            for name in sorted(files):
                if name.endswith(_SOURCE_SUFFIXES) and "changelog" not in name.lower():
                    file = current / name
                    if file != _SELF_PATH:
                        yield file


@functools.cache
def _rust_files(root: Path) -> tuple[tuple[Path, str], ...]:
    """Read and cache every Rust source file under ``root`` in sorted order."""
    return tuple((file, file.read_text(encoding="utf-8")) for file in sorted(root.rglob("*.rs")))


def _closing_brace(code: str, open_brace: int) -> int:
    depth = 0
    for match in _BRACES.finditer(code, open_brace):
        depth += 1 if match[0] == "{" else -1
        if depth == 0:
            return match.end()
    return -1


def _assigned(file: Path, name: str) -> ast.expr | None:
    for node in ast.parse(file.read_text(encoding="utf-8")).body:
        if isinstance(node, ast.AnnAssign) and isinstance(node.target, ast.Name) and node.target.id == name:
            return node.value
        if isinstance(node, ast.Assign) and any(
            isinstance(target, ast.Name) and target.id == name for target in node.targets
        ):
            return node.value
    return None


def test_no_python_reexport_shims() -> None:
    remaining = sorted(
        file.relative_to(PACKAGE)
        for file in PACKAGE.rglob("*.py")
        if file != PACKAGE / "__init__.py" and not file.is_relative_to(PACKAGE / "reporting")
    )
    assert remaining == []
    assert not (PACKAGE / "features/dataframe.pyi").exists()
    assert not (PYTHON / "tests/test_features_dataframe.py").exists()
    result = subprocess.run(
        [
            sys.executable,
            "-c",
            """
import importlib
import sys

import finstack_quant
import finstack_quant.reporting

assert "finstack_quant.finstack_quant" not in sys.modules
module = importlib.import_module("finstack_quant.models.rates.dtsm")
native = importlib.import_module("finstack_quant.finstack_quant")
assert module is native.models.rates.dtsm
""",
        ],
        cwd=ROOT,
        check=False,
        capture_output=True,
        text=True,
    )
    assert result.returncode == 0, result.stderr


def test_no_legacy_bindings_or_broken_signatures() -> None:
    obsolete = re.compile(
        r"\benum\s+Exposure\b|\bExposure\s*::\s*Python\b|\bconst\s+MODULE_DOC\b"
        r'|\btext_signature\s*=\s*"\(\s*(?:self|cls)\b'
    )
    failures = [
        f"{file.relative_to(ROOT)}:{source.count(chr(10), 0, match.start()) + 1}: {match[0]}"
        for file, source in _rust_files(PYTHON / "src")
        for match in obsolete.finditer(source)
    ]
    assert failures == []


def test_no_legacy_runtime_documentation() -> None:
    assert not (ROOT / "scripts/check_pyo3_doc_placeholders.py").exists()
    assert not (ROOT / "scripts/tests/test_check_pyo3_doc_placeholders.py").exists()
    docs_test = (PYTHON / "tests/test_runtime_docs.py").read_text(encoding="utf-8")
    assert re.search(r"\bCONVERTED\b", docs_test) is None

    macros = (BINDINGS / "macros.rs").read_text(encoding="utf-8")
    for name in ("wire_methods", "tabular_methods", "label_enum"):
        macro = re.search(rf"(?ms)^macro_rules! {name} \{{\n(.*?)^\}}", macros)
        assert macro is not None, name
        arms = re.findall(r"(?ms)^    \((.*?)\)\s*=>\s*\{", macro[1])
        public = [arm for arm in arms if not arm.lstrip().startswith("@")]
        assert public, name
        assert all(re.search(r"\bmodule\s*=\s*\$module:literal", arm) for arm in public), (name, public)
    assert not re.search(
        r"(?m)^\s*\(@(?:json|reduce|arrow_core|pandas_plain|pandas_indexed|from_name)\s+\$py_type:ident"
        r"(?:,\s*\$col:literal)?\s*\)\s*=>",
        macros,
    )

    checker_path = ROOT / "scripts/check_pyo3_no_inline_docs.py"
    module_name = "_finstack_check_pyo3_no_inline_docs"
    spec = importlib.util.spec_from_file_location(module_name, checker_path)
    assert spec is not None
    assert spec.loader is not None
    checker = importlib.util.module_from_spec(spec)
    sys.modules[module_name] = checker
    try:
        spec.loader.exec_module(checker)
    finally:
        sys.modules.pop(module_name, None)
    rust_files = _rust_files(PYTHON / "src")
    assert rust_files
    inline_findings = [
        f"{file.relative_to(ROOT)}:{finding.line}: {finding.owner}"
        for file, _ in rust_files
        for finding in checker.find_inline_docs(file)
    ]
    assert inline_findings == []


def test_no_legacy_instrument_builder_or_converter() -> None:
    instruments = VALUATIONS / "instruments"
    assert not (VALUATIONS / "typed_macros.rs").exists()
    macros_file = instruments / "macros.rs"
    macros = _code(macros_file.read_text(encoding="utf-8"), ".rs")
    assert re.search(r"(?m)^\s*no_builder\s*,\s*context\s*=", macros), (
        "Builderless instruments must use the shared envelope macro"
    )
    assert not re.search(
        r"\bbuilder\s*=\s*\$?\w+(?::\w+)?\s*\([^)]*,\s*fields\s*\)|\(\s*@\w+\s+fields\b",
        macros,
    )
    assert sorted(file for file in VALUATIONS.rglob("typed_*.rs") if not file.is_relative_to(instruments)) == []
    for converter in (VALUATIONS / "convert.rs", instruments / "convert.rs"):
        if converter.is_file():
            assert not re.search(rf"\bfn\s+{_WORD}_repr\b", _code(converter.read_text(encoding="utf-8"), ".rs"))
    imports = re.compile(
        r"\bcrate\s*::\s*bindings\s*::\s*(?:\{\s*)?valuations\s*::\s*(?:instruments\s*::\s*)?(?:convert\b|\{[^;]*\bconvert\b)"
    )
    remaining = [
        file.relative_to(ROOT)
        for file, source in _rust_files(BINDINGS)
        if not file.is_relative_to(VALUATIONS) and "convert" in source and imports.search(_code(source, ".rs"))
    ]
    assert remaining == []


def test_no_retired_exemptions() -> None:
    assert not (PYTHON / "wire_coerced_keys.toml").exists()
    assert not (PYTHON / "tests/test_wire_coerced_keys.py").exists()
    assert not (ROOT / "scripts/lint_suppressions_backlog.txt").exists()
    lint_check = (ROOT / "scripts/check_lint_suppressions.py").read_text(encoding="utf-8")
    assert re.search(r"\b(?:load_backlog|apply_backlog)\b", lint_check) is None
    repr_exemptions = _assigned(PYTHON / "tests/test_repr.py", "NO_REPR")
    assert repr_exemptions is None or not ast.literal_eval(repr_exemptions)
    parity = PYTHON / "tests/parity/test_parity_ledger.py"
    assert re.search(r"\bPROPERTY_CHECKED_PREFIXES\b", parity.read_text(encoding="utf-8")) is None
    checker = ROOT / "scripts/check_python_input_forms.py"
    assert _assigned(checker, "TEXT_PARAMETERS") is None
    assert _assigned(checker, "_READ_BY_HAND") is None
    named = _assigned(checker, "JSON_NAMED")
    assert isinstance(named, ast.Dict)
    assert all(not isinstance(node, ast.Name) or node.id != "_NO_TYPED_MEMBER" for node in ast.walk(named))
    untyped = _assigned(checker, "UNTYPED_DICTS")
    assert isinstance(untyped, ast.Dict)
    assert len(untyped.keys) == 2
    prover = ROOT / "scripts/prove_python_wire_host_types.py"
    assert _assigned(prover, "RECIPES") is None
    assert re.search(r"\bdef\s+recipe_instances\b", prover.read_text(encoding="utf-8")) is None
    wire_gen = ROOT / "scripts/generate_python_wire_types.py"
    overlays = _assigned(wire_gen, "SCALAR_OVERLAYS")
    assert isinstance(overlays, ast.Dict)
    assert "Date" not in ast.literal_eval(overlays)
    ledger = tomllib.loads((PYTHON / "parity_contract.toml").read_text(encoding="utf-8"))
    assert "backlog_ceiling" not in ledger["parity"]
    assert "[crates.valuations.symbols]" not in (PYTHON / "parity_contract.toml").read_text(encoding="utf-8")


def test_no_verbose_getters_or_noop_repr_pydoc() -> None:
    verbose_getters = re.compile(r"\bpy_getters!\s*[({]\s*\w+\s*\|")
    instrument_getters = re.compile(r"\bpy_instrument_getters\b")
    repr_pydoc = re.compile(r'pydoc!\([^)]*"[^"]*__repr__"\)')
    failures: list[str] = []
    for file, source in _rust_files(BINDINGS):
        if "py_getters!" not in source and "py_instrument_getters" not in source and "__repr__" not in source:
            continue
        code = _code(source, ".rs")
        for label, pattern, target in (
            ("verbose py_getters!", verbose_getters, code),
            ("py_instrument_getters!", instrument_getters, code),
            ("no-op __repr__ pydoc!", repr_pydoc, source),
        ):
            for match in pattern.finditer(target):
                line = source.count("\n", 0, match.start()) + 1
                failures.append(f"{file.relative_to(ROOT)}:{line}: {label}")
    assert failures == []


def test_every_non_frozen_pyclass_mutates() -> None:
    pyclass_re = re.compile(
        r"#\[(?:::pyo3::|pyo3::)?pyclass\((?P<args>[^)]*)\)\]"
        r"(?:\s*#\[[^\]]*\])*\s*pub(?:\([^)]*\))?\s+(?:struct|enum)\s+(?P<name>\w+)",
        re.DOTALL,
    )
    sources = {file: _code(source, ".rs") for file, source in _rust_files(BINDINGS)}
    non_mutating: list[str] = []
    for file, code in sources.items():
        if "pyclass" not in code:
            continue
        for match in pyclass_re.finditer(code):
            if re.search(r"\bfrozen\b", match["args"]):
                continue
            name = match["name"]
            brace = code.find("{", match.end())
            semi = code.find(";", match.end())
            mutates = False
            if brace != -1 and (semi == -1 or brace < semi):
                end = _closing_brace(code, brace)
                if end != -1:
                    mutates = bool(re.search(r"#\[pyo3\([^)]*\bset\b", code[brace:end]))
            if not mutates:
                builder_re = re.compile(rf"\b(?:py_builder_setters!\s*\(\s*{name}\b|builder\s*=\s*{name}\b)")
                impl_re = re.compile(rf"#\[(?:::pyo3::|pyo3::)?pymethods\]\s*impl\s+{name}\s*\{{")
                for other_code in sources.values():
                    if name not in other_code:
                        continue
                    if builder_re.search(other_code):
                        mutates = True
                        break
                    for impl in impl_re.finditer(other_code):
                        start = impl.end() - 1
                        end = _closing_brace(other_code, start)
                        if end != -1 and re.search(r"&mut\s+self\b|\bPyRefMut\b|#\[setter\b", other_code[start:end]):
                            mutates = True
                            break
                    if mutates:
                        break
            if not mutates:
                line = code.count("\n", 0, match.start()) + 1
                non_mutating.append(f"{file.relative_to(ROOT)}:{line}: {name}")
    assert non_mutating == []


def test_no_python_table_builder_remains() -> None:
    pattern = re.compile(r"\bTableBuilder\b")
    failures = [
        f"{file.relative_to(ROOT)}:{source.count(chr(10), 0, match.start()) + 1}: {match[0]}"
        for file, source in _rust_files(PYTHON / "src")
        if "TableBuilder" in source
        for match in pattern.finditer(_code(source, ".rs"))
    ]
    assert failures == []


@pytest.mark.parametrize(("module", "owner"), sorted(_RETIRED_HOST_MEMBERS))
def test_retired_python_members_are_gone(module: str, owner: str) -> None:
    namespace = importlib.import_module(f"finstack_quant.{module}")
    target = getattr(namespace, owner) if owner else namespace
    assert [name for name in _RETIRED_HOST_MEMBERS[module, owner] if hasattr(target, name)] == []


def test_canonical_dcf_and_var_public_locations() -> None:
    statements = importlib.import_module("finstack_quant.statements_analytics")
    covenants = importlib.import_module("finstack_quant.covenants")
    valuations = importlib.import_module("finstack_quant.valuations")
    assert tuple(inspect.signature(statements.evaluate_dcf).parameters) == ("model", "request", "market")
    assert callable(covenants.forecast_breaches)
    assert callable(valuations.calculate_var)
    assert valuations.VarResult.__module__ == "finstack_quant.valuations"

    facade = json.loads((ROOT / "finstack-quant-wasm/facade-surface.json").read_text(encoding="utf-8"))
    assert "valuations.calculateVar" in facade
    assert "valuations.instruments.calculateVar" not in facade
    assert "valuations.instruments.VarResult" not in facade
    assert "statements_analytics.forecastBreaches" not in facade
    assert facade["statements_analytics.evaluateDcf"]["kind"] == "function"


def test_retired_pathways_detect_native_and_facade_member_declarations() -> None:
    """Reject retired exports on their owners while allowing unrelated methods."""
    source = """
impl CovenantEngine { pub fn from_specs() {} }
impl JsCovenantEngine {
    #[wasm_bindgen(js_name = fromSpecs)]
    pub fn another_name() {}
    fn live() { fn from_specs() {} }
}
impl OtherEngine { pub fn from_specs() {} }
"""
    assert [name for _, name in _retired_impl_members(_code(source, ".rs"))] == [
        "CovenantEngine::from_specs",
        "CovenantEngine::fromSpecs",
    ]
    assert _RETIRED_SCOPED_REFERENCE.findall(_code("CFKind::parse(input)", ".rs")) == ["CFKind::parse"]
    assert _RETIRED_SCOPED_REFERENCE.findall("Use valuations.instruments.calculateVar.") == [
        "valuations.instruments.calculateVar"
    ]
    surface = {
        "covenants.CovenantEngine": {"kind": "class", "statics": ["fromSpecs"], "methods": [], "getters": []},
        "covenants.OtherEngine": {"kind": "class", "statics": ["fromSpecs"], "methods": [], "getters": []},
    }
    assert _retired_facade_members(surface) == ["covenants.CovenantEngine.fromSpecs"]


def test_retired_pathways_detect_quoted_javascript_member_access() -> None:
    """Keep executable retired member names while ignoring standalone strings."""
    source = """
const options = ["validateSurface"];
function labels() { return ["validateSurface"]; }
const retired = wasm["validateSurface"];
const optional = wasm?.['prettyInstrumentJson'];
// wasm["prettyInstrumentJson"];
"""
    assert _RETIRED_WORD.findall(_code(source, ".ts")) == ["validateSurface", "prettyInstrumentJson"]


def test_retired_pathways_are_absent_from_source_and_facade() -> None:
    failures = []
    imports = re.compile(
        r"(?m)^[ \t]*from[ \t]+finstack_quant\.statements_analytics[ \t]+import[ \t]+(?:\([^)]*\bforecast_breaches\b|forecast_breaches\b)"
    )
    bridge = re.compile(r"\b(?:fn\s+forecast_breaches|(?:Py)?CreditAssessmentReport)\b")
    directions = (
        "finstack-quant/statements-analytics/",
        "finstack-quant-py/src/bindings/statements_analytics/",
        "finstack-quant-wasm/src/api/statements_analytics/",
    )
    for file in _source_files():
        data = file.read_bytes()
        if not _might_contain_retired(data, file.suffix):
            continue
        relative = file.relative_to(ROOT).as_posix()
        for locator, source in _source_blocks_from_text(data.decode("utf-8"), file.suffix):
            patterns = (
                (_RETIRED_WORD, _RETIRED_SCOPED_REFERENCE, imports, bridge)
                if relative.startswith(directions)
                else (_RETIRED_WORD, _RETIRED_SCOPED_REFERENCE, imports)
            )
            for pattern in patterns:
                for match in pattern.finditer(source):
                    line = source.count("\n", 0, match.start()) + 1
                    failures.append(f"{relative}:{locator + ':' if locator else ''}{line}: {match[0].strip()}")
            if file.suffix == ".rs" or locator.startswith("fence"):
                for offset, name in _retired_impl_members(source):
                    line = source.count("\n", 0, offset) + 1
                    failures.append(f"{relative}:{locator + ':' if locator else ''}{line}: {name}")

    facade = ROOT / "finstack-quant-wasm/facade-surface.json"
    for manifest in (
        facade,
        PYTHON / "wire_host_types.toml",
        PYTHON / "parity_contract.toml",
        ROOT / "finstack-quant-ui/tests/models/options/cases.json",
    ):
        source = manifest.read_text(encoding="utf-8")
        for pattern in (_RETIRED_WORD, _RETIRED_SCOPED_REFERENCE):
            failures.extend(f"{manifest.relative_to(ROOT)}: {match[0]}" for match in pattern.finditer(source))
    gallery = ROOT / "finstack-quant-ui/site/src/components/registry-gallery/data.json"
    option_cases = json.loads(gallery.read_text(encoding="utf-8"))["options"]
    failures.extend(f"{gallery.relative_to(ROOT)}: options.{name}" for name in sorted(_RETIRED & option_cases.keys()))
    failures.extend(
        f"{facade.relative_to(ROOT)}: {name}"
        for name in _retired_facade_members(json.loads(facade.read_text(encoding="utf-8")))
    )
    assert not failures, "\n" + "\n".join(failures)
