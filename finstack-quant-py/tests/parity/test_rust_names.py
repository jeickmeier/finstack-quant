"""Check Python names against the source of each compiled Rust domain.

AGENTS.md makes Rust the canonical API: a bound function, class or class member
carries the name of the Rust item it binds. The Python <-> WASM ledger in
``test_parity_ledger.py`` cannot see a name both hosts spell the same way but
Rust spells differently, so this test compares the entire compiled Python
surface with Rust declarations from the corresponding binding domains.

The comparison is lexical. It reads non-test source for public declarations,
inherent methods, trait implementation methods, and named fields. A class
that implements a trait inherits that trait's public vocabulary. The
``FinancialBuilder`` derive contributes its builder type, setters and shared
methods, with ``builder(skip)`` respected. Enum
variant names use snake_case for Python factories and constants.

Host-standard members are not Rust items: the wire exits ``to_json`` /
``from_json`` / ``to_dict`` / ``from_dict`` (the result-return contract) and the
ledger's rule-excluded pandas/arrow exits. Every other mismatch is recorded in
``parity_contract.toml`` under ``[parity.rust_names]`` with a reason, and an entry
that no longer mismatches must be removed.
"""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Callable
from dataclasses import dataclass, field
from functools import cache
import importlib.util
import inspect
import json
import keyword
from pathlib import Path
import re
import sys
import tomllib
from types import ClassMethodDescriptorType
from typing import Any

from finstack_quant import finstack_quant as extension

ROOT = Path(__file__).parents[3]
LEDGER: dict[str, Any] = tomllib.loads((Path(__file__).parents[2] / "parity_contract.toml").read_text())["parity"]
RECORDED: dict[str, str] = LEDGER.get("rust_names", {})
PY_RULE_MEMBERS = set(LEDGER["python_rule_excluded_members"])
TS_DIRECT_FIELDS: dict[str, list[str]] = json.loads((ROOT / "finstack-quant-wasm/wire-type-fields.json").read_text())
HOST_REASONS = {"arrow", "numpy", "pandas", "polars", "pure-python"}
assert HOST_REASONS | {"literal"} <= set(LEDGER["exclusion_reasons"])
WIRE_MEMBERS = {"to_json", "from_json", "to_dict", "from_dict"}
RUST_SRC = ROOT / "finstack-quant"
INSTRUMENT_CRATES = (
    "valuations/core",
    "valuations/credit",
    "valuations/equity",
    "valuations/exotics",
    "valuations/fixed-income",
    "valuations/fx",
    "valuations/rates",
    "valuations/structured-credit",
)
CRATES_BY_DOMAIN = {
    "analytics": ("analytics", "core"),
    "attribution": ("attribution",),
    "calibration": ("calibration", "core", "models"),
    "cashflows": ("cashflows", "core"),
    "core": ("core", "arrow-interchange"),
    "covenants": ("covenants",),
    "curve_fit": ("curve_fit",),
    "econ": ("econ",),
    "features": ("features",),
    "margin": ("margin",),
    "models": ("models", "factor", "core"),
    "portfolio": ("portfolio", "attribution", "core", "factor"),
    "scenarios": ("scenarios", "core"),
    "schema": (".",),
    "statements": ("statements",),
    "statements_analytics": ("statements-analytics", "statements", "valuations/equity"),
    "valuations": ("valuations", *INSTRUMENT_CRATES, "calibration", "cashflows", "core", "models", "margin"),
}


def _load_mask_non_code() -> Callable[[str], str]:
    module_name = "_finstack_rust_source"
    spec = importlib.util.spec_from_file_location(module_name, ROOT / "scripts/checks/rust_source.py")
    assert spec is not None
    assert spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    sys.modules[module_name] = module
    try:
        spec.loader.exec_module(module)
    finally:
        sys.modules.pop(module_name, None)
    return module.mask_non_code


_code_only = _load_mask_non_code()
_DELIM_RE = {"{": re.compile(r"[{}]"), "(": re.compile(r"[()]")}
_CFG_TEST = re.compile(r"#\[cfg\(test\)\]")


def _block_end(code: str, open_brace: int, opening: str = "{", closing: str = "}") -> int:
    """Offset just past the brace that closes the one at ``open_brace``."""
    pattern = _DELIM_RE.get(opening) or re.compile(f"[{re.escape(opening)}{re.escape(closing)}]")
    depth = 0
    for match in pattern.finditer(code, open_brace):
        if match.group() == opening:
            depth += 1
        else:
            depth -= 1
            if depth == 0:
                return match.end()
    return len(code)


def _without_test_items(code: str) -> str:
    """Drop every ``#[cfg(test)]`` item (test modules and test-only functions)."""
    if "#[cfg(test)]" not in code:
        return code
    pieces: list[str] = []
    pos = 0
    for match in _CFG_TEST.finditer(code):
        start = match.start()
        if start < pos:
            continue
        brace = code.find("{", match.end())
        semi = code.find(";", match.end())
        if semi != -1 and (brace == -1 or semi < brace):
            end = semi + 1
        elif brace != -1:
            end = _block_end(code, brace)
        else:
            end = len(code)
        pieces.append(code[pos:start])
        pieces.append(" " * (end - start))
        pos = end
    if not pieces:
        return code
    pieces.append(code[pos:])
    return "".join(pieces)


def _preceding_attrs_start(code: str, start: int) -> int:
    """Return the start offset of consecutive ``#[...]`` attributes immediately preceding ``start``."""
    attr_start = start
    pos = start
    while pos > 0:
        while pos > 0 and code[pos - 1].isspace():
            pos -= 1
        if pos == 0 or code[pos - 1] != "]":
            break
        depth = 0
        j = pos - 1
        while j >= 0:
            ch = code[j]
            if ch == "]":
                depth += 1
            elif ch == "[":
                depth -= 1
                if depth == 0:
                    break
            j -= 1
        if depth != 0 or j == 0 or code[j - 1] != "#":
            break
        attr_start = j - 1
        pos = j - 1
    return attr_start


def _snake(name: str) -> str:
    return re.sub(r"(?<=[a-z0-9])(?=[A-Z])|(?<=[A-Z])(?=[A-Z][a-z])", "_", name).lower()


# Attributes may contain array expressions. Leave one bracket pair inside the
# attribute for patterns such as `#[builder(default = [a, b])]`.
_ATTRIBUTE = r"#\[(?:[^\[\]]|\[[^\[\]]*\])*\]"
_TYPE_HEAD = re.compile(r"\bpub\s+(?P<kind>struct|enum|trait)\s+(?P<name>\w+)[^{;]*\{")
_FIELD = re.compile(
    rf"^\s*(?P<attrs>(?:{_ATTRIBUTE}\s*)*)(?P<visibility>pub(?:[ \t]*\([^)]*\))?[ \t]+)?(?P<name>(?:r#)?\w+)\s*:(?P<type>.*)$",
    re.S,
)
_IMPL = re.compile(
    r"(?m)^[ \t]*impl\b(?:\s*<[^{};]*?>)?\s+"
    r"(?:(?P<trait>[\w:]+)(?:<[^{};]*?>)?\s+for\s+)?"
    r"(?:\w+::)*(?P<name>\w+)[^{};]*\{"
)
_FUNCTION = re.compile(r"\bpub\s+(?:(?:const|unsafe|async)\s+)*fn\s+((?:r#)?\w+)")
_METHOD = re.compile(r"\bfn\s+((?:r#)?\w+)")
_ASSOCIATED_ITEM = re.compile(r"\bpub\s+const\s+((?:r#)?\w+)\s*:")
_ALIAS = re.compile(r"\bpub\s+type\s+(\w+)(?:<[^;=]*>)?\s*=\s*(?:\w+::)*(\w+)")
_UNIT_STRUCT = re.compile(r"\bpub\s+struct\s+(\w+)\s*(?:[;(])")
_DEFINE_FUTURE_OPTION = re.compile(r"\bdefine_future_option!\s*\{(?P<body>[^{}]+)\}")
_IMPL_OP_ENUM = re.compile(r"\bimpl_op_enum!\(\s*(\w+)\s*,")
_EXPORT = re.compile(r"\bpub\s+use\s+([^;]+);")
_RENAME = re.compile(r"\b(\w+)\s+as\s+([A-Za-z]\w*)")


@dataclass
class _RustNames:
    functions: set[str] = field(default_factory=set)
    types: set[str] = field(default_factory=set)
    members: dict[str, set[str]] = field(default_factory=lambda: defaultdict(set))
    fields: dict[str, set[str]] = field(default_factory=lambda: defaultdict(set))
    flattened: dict[str, set[str]] = field(default_factory=lambda: defaultdict(set))
    variants: dict[str, set[str]] = field(default_factory=lambda: defaultdict(set))
    wire_tags: dict[str, set[str]] = field(default_factory=lambda: defaultdict(set))
    traits: dict[str, set[str]] = field(default_factory=lambda: defaultdict(set))
    implementations: dict[str, set[str]] = field(default_factory=lambda: defaultdict(set))
    deref_targets: set[tuple[str, str]] = field(default_factory=set)
    aliases: set[tuple[str, str]] = field(default_factory=set)
    reexports: set[tuple[str, str]] = field(default_factory=set)


def _split_fields(body: str) -> list[str]:
    fields = []
    open_delimiter = {"(": ")", "[": "]", "{": "}", "<": ">"}
    closing: list[str] = []
    start = 0
    for i, char in enumerate(body):
        if char in open_delimiter:
            closing.append(open_delimiter[char])
        elif closing and char == closing[-1] and not (char == ">" and body[i - 1] == "-"):
            closing.pop()
        elif char == "," and not closing:
            fields.append(body[start:i])
            start = i + 1
    fields.append(body[start:])
    return fields


def _index_struct(index: _RustNames, name: str, attrs: str, body: str) -> None:
    uses_builder = any(re.search(r"\bFinancialBuilder\b", derive) for derive in re.findall(r"derive\(([^)]*)\)", attrs))
    builder = f"{name}Builder"
    if uses_builder:
        index.types.add(builder)
        index.members[name].add("builder")
        index.members[name].add("to_builder")
        index.members[builder].add("build")
    for chunk in _split_fields(body):
        if not (match := _FIELD.match(chunk)):
            continue
        field_name = match["name"].removeprefix("r#")
        if (match["visibility"] or "").strip() == "pub":
            index.members[name].add(field_name)
            index.fields[name].add(field_name)
            if re.search(r"#\[serde\([^)]*\bflatten\b", match["attrs"]):
                flattened_type = re.fullmatch(r"\s*(?:\w+::)*(\w+)\s*", match["type"])
                if flattened_type:
                    index.flattened[name].add(flattened_type[1])
        if uses_builder and not re.search(r"builder\([^)]*\bskip\b", match["attrs"]):
            index.members[builder].add(field_name)
            if re.match(r"\s*(?:::)?(?:\w+::)*Option\s*<", match["type"]):
                index.members[builder].add(f"{field_name}_opt")


def _index_enum(index: _RustNames, name: str, attrs: str, body: str) -> None:
    for serde in re.findall(r"#\[serde\((.*?)\)\]", attrs, re.S):
        if tag := re.search(r'\btag\s*=\s*"([A-Za-z_]\w*)"', serde):
            index.wire_tags[name].add(tag[1])
    for variant in _split_fields(body):
        match = re.match(rf"\s*(?:{_ATTRIBUTE}\s*)*([A-Z]\w*)\s*", variant)
        if not match:
            continue
        rust = match[1]
        index.members[name].update((rust, _snake(rust), rust.upper()))
        index.variants[name].add(rust)


@cache
def _future_option_template() -> tuple[str, str]:
    path = RUST_SRC / "valuations/core/src/instruments/listed/future_option/instrument_impl.rs"
    code = _code_only(path.read_text())
    signature = re.search(rf"(?P<attrs>(?:{_ATTRIBUTE}\s*)+)pub struct \$name\s*\{{", code)
    assert signature, "define_future_option! must declare its instrument and attributes"
    end = _block_end(code, signature.end() - 1)
    return signature["attrs"], code[signature.end() : end - 1]


def _index_future_options(index: _RustNames, code: str) -> None:
    if "define_future_option!" not in code:
        return
    for invocation in _DEFINE_FUTURE_OPTION.finditer(code):
        members = re.search(r"\bpub struct (\w+)\s*;\s*builder\s*:\s*(\w+)", invocation["body"])
        assert members, "define_future_option! must specify its instrument and builder names"
        name, builder = members.groups()
        assert builder == f"{name}Builder"
        index.types.add(name)
        attrs, body = _future_option_template()
        _index_struct(index, name, attrs, body)
        index.implementations[name].add("Instrument")


@cache
def _operation_enum_members() -> set[str]:
    """The public members emitted by the canonical feature-operation enum macro."""
    code = _code_only((RUST_SRC / "features/src/types.rs").read_text())
    scope = re.search(r"\bmacro_rules! impl_op_enum\s*\{", code)
    assert scope, "the feature operation enum macro must have a declaration"
    body = code[scope.end() : _block_end(code, scope.end() - 1) - 1]
    return set(_FUNCTION.findall(body)) | set(_ASSOCIATED_ITEM.findall(body))


def _mask_blocks(code: str, spans: list[tuple[int, int]]) -> str:
    pieces = []
    start = 0
    for left, right in sorted(spans):
        if left < start:
            continue
        pieces.append(code[start:left])
        start = right
    pieces.append(code[start:])
    return "\n".join(pieces)


@cache
def _scan_crate(crate: str) -> _RustNames:
    root = RUST_SRC / crate / "src"
    assert root.is_dir(), f"{root} is not a Rust source tree"
    index = _RustNames()
    for path in sorted(root.rglob("*.rs")):
        if path.name in {"test.rs", "tests.rs"} or "tests" in path.relative_to(root).parts[:-1]:
            continue
        source = path.read_text()
        code = _without_test_items(_code_only(source))
        _index_future_options(index, code)
        if crate == "features" and "impl_op_enum!" in code:
            for op in _IMPL_OP_ENUM.findall(code):
                index.members[op].update(_operation_enum_members())
        scoped_blocks: list[tuple[int, int]] = []
        if "impl" in code:
            for impl in _IMPL.finditer(code):
                end = _block_end(code, impl.end() - 1)
                scoped_blocks.append((impl.start(), end))
                name = impl["name"]
                trait = impl["trait"]
                body = code[impl.end() : end - 1]
                if trait:
                    trait_name = trait.rsplit("::", 1)[-1]
                    index.implementations[name].add(trait_name)
                    if trait_name == "Deref":
                        target = re.search(r"\btype\s+Target\s*=\s*(?:\w+::)*(\w+)\s*;", body)
                        if target:
                            index.deref_targets.add((name, target[1]))
                    pattern = _METHOD
                else:
                    pattern = _FUNCTION
                if "fn" in body:
                    index.members[name].update(value.removeprefix("r#") for value in pattern.findall(body))
                if "const" in body:
                    index.members[name].update(_ASSOCIATED_ITEM.findall(body))
        if "pub" in code:
            for item in _TYPE_HEAD.finditer(code):
                end = _block_end(code, item.end() - 1)
                attr_start = _preceding_attrs_start(code, item.start())
                scoped_blocks.append((attr_start, end))
                name = item["name"]
                index.types.add(name)
                body = code[item.end() : end - 1]
                if item["kind"] == "trait":
                    methods = set(_METHOD.findall(body))
                    index.traits[name].update(methods)
                    index.members[name].update(methods)
                elif item["kind"] == "struct":
                    _index_struct(index, name, code[attr_start : item.start()], body)
                else:
                    attrs = source[attr_start : item.start()]
                    _index_enum(index, name, attrs, body)
        loose = _mask_blocks(code, scoped_blocks)
        if "pub" in loose:
            if "struct" in loose:
                index.types.update(_UNIT_STRUCT.findall(loose))
            if "fn" in loose:
                index.functions.update(value.removeprefix("r#") for value in _FUNCTION.findall(loose))
            if "type" in loose:
                for alias, target in _ALIAS.findall(loose):
                    index.types.add(alias)
                    index.aliases.add((target, alias))
            if "use" in loose:
                for export in _EXPORT.findall(loose):
                    index.reexports.update(_RENAME.findall(export))
    return index


@cache
def _rust_index(crates: tuple[str, ...]) -> _RustNames:
    index = _RustNames()
    for crate in crates:
        children = _scan_crate(crate)
        index.functions.update(children.functions)
        index.types.update(children.types)
        index.aliases.update(children.aliases)
        index.deref_targets.update(children.deref_targets)
        index.reexports.update(children.reexports)
        for table in ("members", "fields", "flattened", "variants", "wire_tags", "traits", "implementations"):
            for name, values in getattr(children, table).items():
                getattr(index, table)[name].update(values)
    for name, traits in index.implementations.items():
        for trait in traits:
            index.members[name].update(index.traits.get(trait, ()))
    for target, alias in index.reexports:
        if target in index.types:
            index.types.add(alias)
            index.aliases.add((target, alias))
        if target in index.functions:
            index.functions.add(alias)
    alias_tables = (index.members, index.fields, index.flattened, index.variants, index.wire_tags)
    while True:
        count = sum(len(values) for table in alias_tables for values in table.values())
        # Rust auto-dereferences field access. Only public fields of a
        # concrete Target qualify, never its constructors or associated items.
        for owner, target in index.deref_targets:
            index.fields[owner].update(index.fields.get(target, ()))
            index.members[owner].update(index.fields[owner])
        for target, alias in index.aliases:
            for table in alias_tables:
                table[alias].update(table.get(target, ()))
        if sum(len(values) for table in alias_tables for values in table.values()) == count:
            break
    return index


@cache
def _python_modules() -> dict[str, Any]:
    modules: dict[str, Any] = {}

    def walk(module: Any) -> None:
        if module.__name__ in modules:
            return
        modules[module.__name__] = module
        for name in module.__all__:
            value = getattr(module, name)
            if inspect.ismodule(value):
                walk(value)

    for domain in extension.__all__:
        walk(getattr(extension, domain))
    return modules


def _python_surface(domain: str) -> dict[str, Any]:
    """Read the native tree. Collapse re-exports only when name and value agree."""
    modules = _python_modules()
    root = f"finstack_quant.{domain}"
    found = {}
    for path, module in modules.items():
        if path != root and not path.startswith(root + "."):
            continue
        for name in module.__all__:
            value = getattr(module, name)
            if not (inspect.isclass(value) or inspect.isroutine(value)):
                continue
            owner = modules.get(getattr(value, "__module__", ""))
            if (
                owner is not None
                and owner is not module
                and name == value.__name__
                and name in owner.__all__
                and getattr(owner, name) is value
            ):
                continue
            found[f"{path}.{name}"] = value
    return found


_LABEL_ENUM = re.compile(
    r"(?m)^[ 	]*(?:\w+::)*label_enum!\s*\(\s*Py\w+\s*,\s*(?:\w+::)*(?P<rust>\w+)\s*,"
    r'\s*"(?P<host>\w+)"\s*,\s*module\s*=\s*"(?P<stub>finstack_quant[.\w]+)"'
)
_LABEL_VARIANT = re.compile(r'(?m)^[ 	]*(?P<name>\w+)(?:\s+as\s+"(?P<alias>\w+)")?\s*=>\s*(?P<variant>\w+)\s*,?\s*$')


@cache
def _bound_enum_variants() -> dict[str, dict[str, tuple[str, str]]]:
    """Read class labels explicitly generated by the binding's label_enum! macro."""
    bindings = ROOT / "finstack-quant-py/src/bindings"
    entries: dict[str, dict[str, tuple[str, str]]] = defaultdict(dict)
    for path in bindings.rglob("*.rs"):
        source = path.read_text()
        if "label_enum!(" not in source:
            continue
        code = _code_only(source)
        for invocation in _LABEL_ENUM.finditer(source):
            if code[invocation.start() : invocation.end()].isspace():
                continue
            opening = code.index("(", invocation.start())
            end = _block_end(code, opening, "(", ")")
            module = invocation["stub"].split("._", 1)[0]
            owner = entries[f"{module}.{invocation['host']}"]
            for match in _LABEL_VARIANT.finditer(source, invocation.end(), end):
                owner[match["alias"] or match["name"]] = (invocation["rust"], match["variant"])
    return entries


def _flattened_field(index: _RustNames, owner: str, member: str) -> bool:
    """Check one explicitly Serde-flattened public field for a member or tag."""
    return any(
        member in index.fields.get(child, ()) or member in index.wire_tags.get(child, ())
        for child in index.flattened.get(owner, ())
    )


def _mismatches(domain: str) -> set[str]:
    index = _rust_index(CRATES_BY_DOMAIN[domain])
    missing: set[str] = set()
    for qualified, value in _python_surface(domain).items():
        name = qualified.rsplit(".", 1)[1]
        if not inspect.isclass(value):
            in_date_trait = qualified.startswith("finstack_quant.core.dates.") and name in index.traits.get(
                "DateExt", ()
            )
            if name not in index.functions and not in_date_trait:
                missing.add(qualified)
            continue
        if name not in index.types:
            missing.add(qualified)
        rust_members = index.members.get(name, set())
        labels = _bound_enum_variants().get(qualified, {})
        for member, descriptor in vars(value).items():
            if member.startswith("_") or member in WIRE_MEMBERS or member in PY_RULE_MEMBERS:
                continue
            rust = member[:-1] if member.endswith("_") and keyword.iskeyword(member[:-1]) else member
            if rust in rust_members or (member.isupper() and rust.lower() in rust_members):
                continue
            if inspect.isdatadescriptor(descriptor) and (
                f"get_{rust}" in rust_members
                or rust in index.wire_tags.get(name, ())
                or _flattened_field(index, name, rust)
            ):
                continue
            if (
                rust == "from_name"
                and isinstance(descriptor, ClassMethodDescriptorType)
                and "FromStr" in index.implementations.get(name, ())
            ):
                continue
            if member in labels:
                rust_type, variant = labels[member]
                if variant in index.variants.get(rust_type, ()) and (
                    isinstance(descriptor, (value, ClassMethodDescriptorType, staticmethod))
                    or inspect.isroutine(descriptor)
                ):
                    continue
            missing.add(f"{qualified}.{member}")
    return missing


@cache
def _schema_host_names() -> set[str]:
    # The public schema namespace is a deliberate host view over the
    # umbrella's artifact registry. Authoring sites name each scope literally.
    bindings = ROOT / "finstack-quant-py/src/bindings"
    invocation = re.compile(
        r'(?:domain_schema|schema_registry_functions)!\(\s*"[^"]+",\s*"(finstack_quant\.[\w.]+\.schema)"\s*,?\s*\)'
    )
    scopes = {scope for file in bindings.rglob("schema.rs") for scope in invocation.findall(file.read_text())}
    schema_source = _code_only((RUST_SRC / "src/schema.rs").read_text())
    rust_names = set(_FUNCTION.findall(schema_source))
    host_to_rust = {"index": "index_for_domain", "get": "find", "validate": "validate"}
    documented = {f"{scope}.{host}" for scope in scopes for host, rust in host_to_rust.items() if rust in rust_names}
    if "find" in rust_names:
        documented.add("finstack_quant.schema.get")
    return documented


@cache
def _binding_exceptions() -> set[str]:
    """Find nominal host exception classes declared with the PyO3 exception macro."""
    sources = ROOT / "finstack-quant-py/src"
    declaration = re.compile(
        r"(?m)^[ 	]*(?:pyo3::)?create_exception!\(\s*(finstack_quant[.\w]+)\s*,\s*(\w+)\s*,\s*\w+\s*,"
    )
    return {
        f"{module}.{name}" for path in sources.rglob("*.rs") for module, name in declaration.findall(path.read_text())
    }


@cache
def _host_symbols() -> dict[str, Any]:
    return {qualified: value for domain in CRATES_BY_DOMAIN for qualified, value in _python_surface(domain).items()}


@cache
def _host_error_defaults() -> set[tuple[str, str]]:
    """Read defaults attached to the exact PyO3 type during module registration."""
    sources = ROOT / "finstack-quant-py/src/bindings"
    registration = re.compile(
        r"let\s+(\w+)\s*=\s*py\.get_type::<(?:\w+::)*(\w+)>\(\);\s*"
        r'\1\.setattr\("(\w+)",\s*py\.None\(\)\)\?;\s*m\.add\("\2",\s*\1\)\?;'
    )
    return {
        (f"finstack_quant.{path.relative_to(sources).parts[0]}.{owner}", field)
        for path in sources.rglob("mod.rs")
        for _, owner, field in registration.findall(path.read_text())
    }


def _registered_exception(qualified: str, cls: Any, ts_type: str | None) -> bool:
    return (
        inspect.isclass(cls)
        and issubclass(cls, BaseException)
        and f"{cls.__module__}.{cls.__name__}" == qualified
        and qualified in _binding_exceptions()
        and ts_type is not None
        and ts_type.endswith("Error")
        and ts_type in TS_DIRECT_FIELDS
    )


def _declared_host_exclusion(qualified: str) -> str | None:
    """Find an individual host-API exclusion with evidence in the binding contract."""
    module, _, name = qualified.rpartition(".")
    module_entry = LEDGER["modules"].get(module, {})
    reason = module_entry.get("excluded", {}).get(name)
    if reason in HOST_REASONS:
        return reason
    symbols = _host_symbols()
    value = symbols.get(qualified)
    if _registered_exception(qualified, value, module_entry.get("types", {}).get(name)):
        # The nominal exception is a Python class supplied by PyO3.
        return "pure-python"

    entry = LEDGER["members"].get(module, {})
    reason = entry.get("excluded", {}).get(name)
    parent, _, cls = module.rpartition(".")
    parent_entry = LEDGER["modules"].get(parent, {})
    owner_reason = parent_entry.get("excluded", {}).get(cls)
    if owner_reason in HOST_REASONS:
        return owner_reason
    if reason in HOST_REASONS:
        return reason
    owner = symbols.get(module)
    ts_type = parent_entry.get("types", {}).get(cls)
    return _wire_member_exclusion(module, name, owner, ts_type, reason)


def _wire_member_exclusion(
    owner_name: str, member: str, owner: Any, ts_type: str | None, reason: str | None
) -> str | None:
    if owner is None or ts_type not in TS_DIRECT_FIELDS:
        return None
    descriptor = inspect.getattr_static(owner, member, None)
    direct_field = member in TS_DIRECT_FIELDS[ts_type]
    if (
        direct_field
        and member in vars(owner)
        and descriptor is None
        and _registered_exception(owner_name, owner, ts_type)
        and (owner_name, member) in _host_error_defaults()
    ):
        return "pure-python"
    if direct_field and inspect.isdatadescriptor(descriptor):
        return "literal"
    # Tagged projections and literal factories without a shared outer field
    # require an individual membership record from the cross-host ledger.
    if reason == "literal" and (
        inspect.isdatadescriptor(descriptor)
        or inspect.isroutine(descriptor)
        or isinstance(descriptor, (classmethod, staticmethod))
    ):
        return reason
    return None


def _declared_host_name(qualified: str) -> bool:
    return qualified in _schema_host_names() or _declared_host_exclusion(qualified) is not None


def test_all_domain_host_names_are_rust_names() -> None:
    """Check every compiled domain against Rust or an individual documented exception."""
    assert set(CRATES_BY_DOMAIN) == set(extension.__all__)
    missing = set().union(*(_mismatches(domain) for domain in CRATES_BY_DOMAIN))
    recorded = RECORDED
    unrecorded = sorted(name for name in missing - set(recorded) if not _declared_host_name(name))
    stale = sorted(set(recorded) - missing)
    reasonless = sorted(name for name, reason in recorded.items() if not reason.strip())
    assert (unrecorded, stale, reasonless) == ([], [], []), (
        "Python host names diverged from Rust.\n"
        f"  unrecorded: {unrecorded}\n"
        f"  stale ledger entries: {stale}\n"
        f"  entries without a reason: {reasonless}"
    )
