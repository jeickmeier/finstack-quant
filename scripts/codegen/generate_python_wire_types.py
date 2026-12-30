"""Generate the Python wire types (`TypedDict` stubs) from the Rust JSON schemas.

One mechanism, three outputs: the Rust crates write JSON schemas, `finstack-quant-wasm/scripts/
generate-contract-types.mjs` turns them into TypeScript, and this script turns them into the private stub
modules `finstack-quant-py/finstack_quant/_wire/<crate>.pyi`. A Python parameter that takes the serde form of
a Rust type is annotated with the type of the same name from these modules.

The bundling rules are those of the TypeScript generator: one bundle per crate, built from the artifacts in
`<crate>/schemas/index.json`; every `$defs` entry plus every root under its Rust `type_name`; a name defined
twice with different assertions is an error; a `$ref` to another crate's artifact becomes an import of that
crate's module; the per-instrument envelope artifacts are skipped; Rust code examples are removed from
descriptions.

A name that several crate bundles define is emitted once, in `_wire/_common.pyi`, when every bundle defines it
with the same assertions and everything it references is shared too (its description is taken from the first
such crate in name order). Each crate module imports it from there and re-exports it, so `__all__` of a crate
module still lists every type of that crate's schemas.

A crate module is written only when something reads it: a stub or test under `finstack-quant-py` imports from
it, or another written module does.

`datamodel-code-generator` does the schema-to-`TypedDict` mapping with these adjustments:

- before: variants of a tagged union are named by their tag (`CashflowSpecFixed`), so no generated name
  depends on the order of the Rust variants;
- during generation: reserve each Rust definition's name before naming inline models and aliases.
  An array item inferred from `samples`, for example, must leave `Sample` for the public result type.
- after: a definition whose wire value the bindings also accept as a host object is widened to say so
  (`Money | MoneyDict`, `datetime.date | str`). The host table is `HOST_TYPES_FILE`; a test proves every
  entry against the binding's own JSON hook.
- after: a fixed-length array (a Rust tuple) is emitted as `tuple[A, B]`; a list is added beside it
  (`tuple[A, B] | list[A | B]`), because a JSON array reaches Python as a list (it is what `to_dict()` returns)
  and the bindings take either.
- after: every alias is written `X: TypeAlias = ...`, not `type X = ...`. The project's type checker does not
  match a dict literal against a `TypedDict` behind a `type` alias once that alias sits in a union, and every
  optional key is such a union (`Tenor | None`).

`finstack-quant-py/tests/test_wire_types.py` type-checks every instrument example field under its setter's
annotation; two of those fields are the cases the last two steps exist for.

    uv run --no-sync python scripts/codegen/generate_python_wire_types.py            # write
    uv run --no-sync python scripts/codegen/generate_python_wire_types.py --check    # compare byte for byte
"""

from __future__ import annotations

import argparse
import ast
from concurrent.futures import ProcessPoolExecutor
import json
import os
from pathlib import Path
import re
import shlex
import subprocess
import sys
import tempfile
import tomllib
import warnings

WORKSPACE = Path("finstack-quant")
OUT_DIR = Path("finstack-quant-py/finstack_quant/_wire")
HOST_TYPES_FILE = Path("finstack-quant-py/wire_host_types.toml")
PACKAGE = "finstack_quant._wire"
COMMON = "_common"
# Python sources whose `finstack_quant._wire.<module>` imports decide which crate modules are written.
CONSUMERS = (Path("finstack-quant-py/finstack_quant"), Path("finstack-quant-py/tests"))
WIRE_IMPORT = re.compile(r"\bfinstack_quant\._wire\.(\w+)")

# Per-instrument envelopes are the branches of `instrument.schema.json`'s union, and their roots share one
# generic Rust wrapper type (same rule as the TypeScript generator).
SKIPPED_ARTIFACTS = [re.compile(r"^schemas/instruments/1/[^/]+/[^/]+\.schema\.json$")]
# Keywords that annotate without constraining; ignored when comparing duplicate definitions.
ANNOTATIONS = {"$comment", "default", "deprecated", "description", "examples", "readOnly", "title", "writeOnly"}
# Info strings rustdoc treats as Rust code (a bare fence is Rust too).
RUST_FENCE = re.compile(r"^(?:rust|no_run|ignore|should_panic|compile_fail|edition\d+)?$")
# Wire scalars the binding hook also produces from a standard-library object.
SCALAR_OVERLAYS = {
    "DateWire": ("datetime.date | str", "import datetime"),
    "DecimalWire": ("Decimal | str", "from decimal import Decimal"),
}
CODEGEN_FLAGS = [
    "--input-file-type", "jsonschema",
    "--output-model-type", "typing.TypedDict",
    "--target-python-version", "3.12",
    "--enum-field-as-literal", "all",
    "--use-union-operator",
    "--use-standard-collections",
    "--use-field-description",
    "--use-schema-description",
    "--use-title-as-name",
    "--naming-strategy", "definitions-first",
    "--no-use-closed-typed-dict",
    "--disable-timestamp",
    "--no-allow-remote-refs",
    "--formatters", "builtin",
]  # fmt: skip


# --------------------------------------------------------------------------- descriptions


def strip_rustdoc_examples(description: str) -> str:
    """Remove Rust code examples from a Rustdoc description (port of the TypeScript generator's rule)."""
    if "```" not in description:
        return re.sub(r"\n{3,}", "\n\n", description).strip()
    sections: list[dict] = [{"heading": None, "lines": [], "dropped": False}]
    fence: dict | None = None
    for line in description.split("\n"):
        section = sections[-1]
        mark = re.match(r"^\s*```(.*)$", line)
        if fence is not None:
            fence["lines"].append(line)
            if not mark:
                continue
            tokens = [token.strip() for token in fence["info"].split(",")]
            rust = all(RUST_FENCE.match(token) for token in tokens) or (
                fence["info"].strip() == "text"
                and any(re.match(r"^\s*use \w+(::[\w{}*, ]+)+;", body) for body in fence["lines"])
            )
            if rust:
                section["dropped"] = True
            else:
                section["lines"].extend(fence["lines"])
            fence = None
        elif mark:
            fence = {"info": mark.group(1), "lines": [line]}
        elif re.match(r"^#+\s", line):
            sections.append({"heading": line, "lines": [], "dropped": False})
        else:
            section["lines"].append(line)
    if fence is not None:
        sections[-1]["lines"].extend(fence["lines"])
    kept: list[str] = []
    for section in sections:
        heading = section["heading"]
        if (
            section["dropped"]
            and re.match(r"^#+\s*Examples?\s*$", heading or "")
            and not any(re.match(r"^\s*```", line) for line in section["lines"])
        ):
            continue
        kept.extend(section["lines"] if heading is None else [heading, *section["lines"]])
    return re.sub(r"\n{3,}", "\n\n", "\n".join(kept)).strip()


def without_rust_examples(value):
    """Return `value` with Rust code examples removed from every schema description."""
    if isinstance(value, list):
        return [without_rust_examples(child) for child in value]
    if not isinstance(value, dict):
        return value
    return {
        key: strip_rustdoc_examples(child)
        if key == "description" and isinstance(child, str)
        else without_rust_examples(child)
        for key, child in value.items()
    }


# --------------------------------------------------------------------------- bundling


def assertions(value, *, fields: bool = False):
    """Return the constraining keywords of a schema, for comparing two definitions of one name."""
    if isinstance(value, list):
        return [assertions(child) for child in value]
    if not isinstance(value, dict):
        return value
    return {
        key: assertions(child, fields=not fields and key == "properties")
        for key, child in value.items()
        if fields or key not in ANNOTATIONS
    }


def load_crates() -> list[dict]:
    """Read every crate that publishes a schema index, with its artifacts and their schemas."""
    crates = []
    for entry in sorted(p for p in WORKSPACE.iterdir() if p.is_dir()):
        index = entry / "schemas" / "index.json"
        if not index.is_file():
            continue
        artifacts = []
        for row in json.loads(index.read_text())["artifacts"]:
            schema = json.loads((entry / row["path"]).read_text())
            skipped = any(pattern.search(row["path"]) for pattern in SKIPPED_ARTIFACTS)
            artifacts.append({**row, "schema": schema, "skipped": skipped})
        crates.append({"name": entry.name, "module": entry.name.replace("-", "_"), "artifacts": artifacts})
    return crates


def distribute(node: dict) -> dict:
    """A struct that flattens a tagged enum: emit a union of complete objects (TypeScript generator's rule)."""
    if "properties" not in node or not isinstance(node.get("oneOf"), list) or "anyOf" in node or "allOf" in node:
        return node
    rest = {
        k: v for k, v in node.items() if k not in ("properties", "required", "oneOf", "unevaluatedProperties", "type")
    }
    closed = {"additionalProperties": False} if node.get("unevaluatedProperties") is False else {}
    required = node.get("required", [])
    return {
        **rest,
        "oneOf": [
            {
                **variant,
                **closed,
                "type": "object",
                "properties": {**node["properties"], **variant.get("properties", {})},
                "required": list(dict.fromkeys([*required, *variant.get("required", [])])),
            }
            for variant in node["oneOf"]
        ],
    }


def pascal(label: str) -> str:
    """Return `label` in PascalCase (`step_up` gives `StepUp`)."""
    return "".join(part[:1].upper() + part[1:] for part in re.split(r"[^0-9A-Za-z]+", str(label)) if part)


DISCRIMINATORS = ("type", "kind", "model", "method", "mode")


def name_branches(name: str, schema: dict) -> dict:
    """Name the object variants of a tagged union by their tag, so no name depends on variant order.

    An internally tagged variant carries a constant under a key every sibling variant also holds constant
    (``{"kind": "spec", ...}``); an externally tagged one is a single-key object (``{"fixed": {...}}``). A
    variant that is itself a group of variants is named the same way under the same parent name.
    """
    for keyword in ("oneOf", "anyOf"):
        branches = schema.get(keyword)
        if not isinstance(branches, list):
            continue
        objects = [b for b in branches if isinstance(b, dict) and b.get("type") == "object" and "$ref" not in b]
        const_keys: list[set[str]] = [
            {
                key
                for key, prop in b.get("properties", {}).items()
                if isinstance(prop, dict) and isinstance(prop.get("const"), str)
            }
            for b in objects
        ]
        shared = set.intersection(*const_keys) if const_keys else set()
        discriminator = next((key for key in DISCRIMINATORS if key in shared), min(shared) if shared else None)
        named = []
        for branch in branches:
            titled = branch
            if isinstance(branch, dict) and ("oneOf" in branch or "anyOf" in branch) and "$ref" not in branch:
                titled = name_branches(name, branch)
            elif isinstance(branch, dict) and branch.get("type") == "object" and "$ref" not in branch:
                properties = branch.get("properties", {})
                tag = None
                if discriminator is not None:
                    tag = properties[discriminator]["const"]
                elif len(properties) == 1 and branch.get("required", []) == list(properties):
                    tag = next(iter(properties))
                if tag is not None:
                    titled = {**branch, "title": f"{name}{pascal(tag)}"}
            named.append(titled)
        schema = {**schema, keyword: named}
    return schema


def bundle(crate: dict, owners: dict[str, dict]) -> dict:
    """Merge one crate's artifacts into a single schema document."""
    defs: dict[str, dict] = {}

    def define(name: str, schema: dict, origin: str) -> None:
        existing = defs.get(name)
        if existing is None:
            defs[name] = {"schema": schema, "origin": origin, "assertions": None}
        else:
            existing_assertions = existing["assertions"]
            if existing_assertions is None:
                existing_assertions = assertions(existing["schema"])
                existing["assertions"] = existing_assertions
            if existing_assertions != assertions(schema):
                raise SystemExit(f"{crate['name']}: '{name}' differs between {existing['origin']} and {origin}")

    def rewrite(value, root_name: str):
        if isinstance(value, list):
            return [rewrite(child, root_name) for child in value]
        if not isinstance(value, dict):
            return value
        result: dict = {}
        for key, child in value.items():
            # Property names such as HankShock.default are data, not schema annotations.
            if key == "properties":
                result[key] = {name: rewrite(node, root_name) for name, node in child.items()}
                continue
            if key in ("title", "examples", "default"):
                continue
            if key != "$ref":
                result[key] = rewrite(child, root_name)
            elif child == "#":
                result["$ref"] = f"#/$defs/{root_name}"
            elif re.fullmatch(r"#/\$defs/[^/]+", child):
                result["$ref"] = child
            else:
                owner = owners.get(child)
                if owner is None:
                    raise SystemExit(f"{crate['name']}: unresolved $ref {child}")
                if owner["module"] == crate["module"]:
                    result["$ref"] = f"#/$defs/{owner['name']}"
                else:
                    result["customTypePath"] = f"{PACKAGE}.{owner['module']}.{owner['name']}"
        if (
            isinstance(result.get("type"), list)
            and set(result["type"]) == {"object", "null"}
            and isinstance(result.get("additionalProperties"), dict)
            and "properties" not in result
        ):
            obj = {k: v for k, v in result.items() if k not in ("type", "description")}
            obj["type"] = "object"
            normalized: dict = {"anyOf": [obj, {"type": "null"}]}
            if "description" in result:
                normalized["description"] = result["description"]
            result = normalized
        return distribute(result)

    for artifact in crate["artifacts"]:
        if artifact["skipped"]:
            continue
        schema = dict(artifact["schema"])
        local_defs = schema.pop("$defs", {})
        schema.pop("$id", None)
        schema.pop("$schema", None)
        for name, node in local_defs.items():
            define(name, rewrite(node, artifact["type_name"]), artifact["path"])
        define(artifact["type_name"], rewrite(schema, artifact["type_name"]), artifact["path"])
    names = sorted(defs)
    document = {"$defs": {name: name_branches(name, defs[name]["schema"]) for name in names}}
    return without_rust_examples(document)


def references(value, found: set[str] | None = None) -> set[str]:
    """Return the name of every definition a bundled schema refers to, local or imported."""
    found = set() if found is None else found
    if isinstance(value, list):
        for child in value:
            references(child, found)
    elif isinstance(value, dict):
        for key, child in value.items():
            if key in ("$ref", "customTypePath"):
                found.add(re.split(r"[/.]", child)[-1])
            else:
                references(child, found)
    return found


def retarget(value, shared: set[str], in_common: bool):
    """Point every reference to a shared name at the shared module (or, inside it, at its local definition)."""
    if isinstance(value, list):
        return [retarget(child, shared, in_common) for child in value]
    if not isinstance(value, dict):
        return value
    result: dict = {}
    for key, child in value.items():
        name = re.split(r"[/.]", child)[-1] if key in ("$ref", "customTypePath") else None
        if name is None or name not in shared:
            result[key] = retarget(child, shared, in_common)
        elif in_common:
            result["$ref"] = f"#/$defs/{name}"
        else:
            result["customTypePath"] = f"{PACKAGE}.{COMMON}.{name}"
    return result


def shared_names(documents: dict[str, dict]) -> set[str]:
    """Return the names to emit once in the shared module.

    A name qualifies when more than one crate bundle defines it, every bundle defines it with the same
    assertions, and every name it refers to qualifies too (so the shared module imports no crate module).
    """
    homes: dict[str, list[str]] = {}
    for module in sorted(documents):
        for name in documents[module]["$defs"]:
            homes.setdefault(name, []).append(module)
    shared = {name for name, modules in homes.items() if len(modules) > 1}
    while True:
        kept = set()
        for name in shared:
            nodes = [documents[module]["$defs"][name] for module in homes[name]]
            if any(not references(node) <= shared for node in nodes):
                continue
            forms = [assertions(retarget(node, shared, in_common=True)) for node in nodes]
            if all(form == forms[0] for form in forms[1:]):
                kept.add(name)
        if kept == shared:
            return shared
        shared = kept


def split_shared(documents: dict[str, dict]) -> tuple[dict, dict[str, dict], dict[str, list[str]]]:
    """Move the shared definitions into one document.

    Returns the shared document, each crate document reduced to its own definitions, and each crate's full
    name list (its own definitions plus the shared ones it re-exports).
    """
    shared = shared_names(documents)
    common: dict[str, dict] = {}
    for name in sorted(shared):
        owner = min(module for module in documents if name in documents[module]["$defs"])
        common[name] = retarget(documents[owner]["$defs"][name], shared, in_common=True)
    local = {
        module: {
            "$defs": {
                name: retarget(node, shared, in_common=False)
                for name, node in document["$defs"].items()
                if name not in shared
            }
        }
        for module, document in documents.items()
    }
    exported = {module: sorted(document["$defs"]) for module, document in documents.items()}
    return {"$defs": common}, local, exported


def consumed_modules(documents: dict[str, dict]) -> set[str]:
    """Return the crate modules a Python stub or test reads, closed over the imports between modules."""
    wanted: set[str] = set()
    for root in CONSUMERS:
        for path in sorted([*root.rglob("*.py"), *root.rglob("*.pyi")]):
            if OUT_DIR not in path.parents:
                wanted.update(WIRE_IMPORT.findall(path.read_text(encoding="utf-8")))
    pending = sorted(wanted & set(documents))
    needed: set[str] = set()
    while pending:
        module = pending.pop()
        if module in needed:
            continue
        needed.add(module)
        paths: set[str] = set()
        _type_paths(documents[module], paths)
        pending.extend(sorted({path.split(".")[-2] for path in paths} & set(documents) - needed))
    return needed


def _type_paths(value, found: set[str]) -> None:
    """Collect every `customTypePath` of a bundled schema."""
    if isinstance(value, list):
        for child in value:
            _type_paths(child, found)
    elif isinstance(value, dict):
        for key, child in value.items():
            if key == "customTypePath":
                found.add(child)
            else:
                _type_paths(child, found)


# --------------------------------------------------------------------------- generation


def run_codegen(codegen: list[str], document: dict, workdir: Path, module: str) -> str:
    """Run datamodel-codegen over one crate bundle and return the generated source."""
    source = workdir / f"{module}.json"
    target = workdir / f"{module}.py"
    root = {
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "FinstackWireBundle",
        "type": "object",
        "$defs": document["$defs"],
    }
    source.write_text(json.dumps(root, indent=1))
    done = subprocess.run(  # noqa: S603 - fixed argv, no shell
        [*codegen, "--input", str(source), "--output", str(target), *CODEGEN_FLAGS],
        capture_output=True,
        text=True,
        check=False,
    )
    if done.returncode != 0:
        raise SystemExit(f"{module}: datamodel-codegen failed\n{done.stderr[-4000:]}")
    return target.read_text()


def run_codegen_in_process(document: dict, settings_dir: Path, module: str) -> str:
    """Run datamodel-code-generator in-process over one crate bundle."""
    from datamodel_code_generator import (
        DataModelType,
        GenerateConfig,
        InputFileType,
        LiteralType,
        NamingStrategy,
        PythonVersion,
        generate,
    )
    from datamodel_code_generator.format import Formatter

    root = {
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "FinstackWireBundle",
        "type": "object",
        "$defs": document["$defs"],
    }
    config = GenerateConfig(
        input_file_type=InputFileType.JsonSchema,
        output_model_type=DataModelType.TypingTypedDict,
        target_python_version=PythonVersion.PY_312,
        enum_field_as_literal=LiteralType.All,
        use_union_operator=True,
        use_standard_collections=True,
        use_field_description=True,
        use_schema_description=True,
        use_title_as_name=True,
        naming_strategy=NamingStrategy.DefinitionsFirst,
        use_closed_typed_dict=False,
        disable_timestamp=True,
        allow_remote_refs=False,
        formatters=[Formatter.BUILTIN],
        settings_path=settings_dir,
    )
    try:
        with warnings.catch_warnings():
            warnings.filterwarnings("ignore", message="format of '.*' not understood", category=UserWarning)
            result = generate(root, config=config)
    except Exception as exc:
        raise SystemExit(f"{module}: datamodel-codegen failed\n{exc}") from exc
    if not isinstance(result, str):
        raise SystemExit(f"{module}: datamodel-codegen returned unexpected output type {type(result).__name__}")
    return result


def overlay(text: str, def_names: set[str], host_types: dict[str, str]) -> tuple[str, list[str]]:
    """Widen a definition to the host object the bindings also accept for it."""
    imports: list[str] = []
    targets = sorted(def_names & set(host_types))
    if targets:
        alternation = "|".join(re.escape(name) for name in sorted(targets, key=len, reverse=True))
        pattern = re.compile(
            rf"^(?:class (?P<cls>{alternation})\(TypedDict(?P<bases>.*?)\):"
            rf"|(?P<fn>{alternation}) = TypedDict\(\s*['\"](?P=fn)['\"]"
            rf"|type (?P<alias>{alternation}) = )",
            re.M,
        )
        matched_kind: dict[str, str] = {}

        def _replace(match: re.Match[str]) -> str:
            cls_name = match.group("cls")
            if cls_name is not None:
                if cls_name in matched_kind:
                    return match.group(0)
                matched_kind[cls_name] = "dict"
                return f"class {cls_name}Dict(TypedDict{match.group('bases')}):"
            fn_name = match.group("fn")
            if fn_name is not None:
                if fn_name in matched_kind:
                    return match.group(0)
                matched_kind[fn_name] = "dict"
                return f"{fn_name}Dict = TypedDict('{fn_name}Dict'"
            alias_name = match.group("alias")
            if alias_name in matched_kind:
                return match.group(0)
            matched_kind[alias_name] = "alias"
            return f"type {alias_name} = _host_{alias_name} | "

        text = pattern.sub(_replace, text)
        appended: list[str] = []
        for name in targets:
            kind = matched_kind.get(name)
            if kind is None:
                raise SystemExit(f"host type table names {name}, which the generator did not emit as a class or alias")
            if kind == "dict":
                appended.append(f"\n\n\ntype {name} = _host_{name} | {name}Dict")
            path = host_types[name]
            module, _, cls = path.rpartition(".")
            imports.append(f"from {module} import {cls} as _host_{name}")
        if appended:
            text = text.rstrip("\n") + "".join(appended) + "\n"
    for name, (annotation, statement) in SCALAR_OVERLAYS.items():
        alias_re = re.compile(rf"^type {name} = str$", re.M)
        if alias_re.search(text):
            text = alias_re.sub(f"type {name} = {annotation}", text, count=1)
            if statement not in imports:
                imports.append(statement)
    return text, imports


def widen_fixed_arrays(text: str) -> str:
    """Add the list form beside every fixed-length `tuple[A, B]`: `tuple[A, B] | list[A | B]`."""
    data = text.encode()
    starts = [0]
    for line in data.split(b"\n"):
        starts.append(starts[-1] + len(line) + 1)

    def begin(node: ast.expr) -> int:
        return starts[node.lineno - 1] + node.col_offset

    def end(node: ast.expr) -> int:
        return starts[node.end_lineno - 1] + node.end_col_offset

    def fixed(node: ast.AST) -> bool:
        return (
            isinstance(node, ast.Subscript)
            and isinstance(node.value, ast.Name)
            and node.value.id == "tuple"
            and isinstance(node.slice, ast.Tuple)
            and bool(node.slice.elts)
            and not any(isinstance(item, ast.Constant) and item.value is Ellipsis for item in node.slice.elts)
        )

    def outermost(node: ast.AST):
        for child in ast.iter_child_nodes(node):
            if fixed(child):
                yield child
            else:
                yield from outermost(child)

    def spliced(node: ast.AST, first: int, last: int) -> bytes:
        pieces, cursor = [], first
        for child in outermost(node):
            pieces.append(data[cursor : begin(child)])
            pieces.append(widened(child))
            cursor = end(child)
        pieces.append(data[cursor:last])
        return b"".join(pieces)

    def member(node: ast.expr) -> bytes:
        return widened(node) if fixed(node) else spliced(node, begin(node), end(node))

    def widened(node: ast.Subscript) -> bytes:
        members = [member(item) for item in node.slice.elts]
        return b"tuple[" + b", ".join(members) + b"] | list[" + b" | ".join(dict.fromkeys(members)) + b"]"

    return spliced(ast.parse(text), 0, len(data)).decode()


def qualify_builtins(text: str) -> tuple[str, bool]:
    """Keep a wire key such as float from shadowing the type in its TypedDict."""
    scalars = {"bool", "bytes", "dict", "float", "int", "list", "str", "tuple"}
    lines = text.splitlines(keepends=True)
    replacements = []
    for cls in ast.parse(text).body:
        if not isinstance(cls, ast.ClassDef):
            continue
        fields = [f for f in cls.body if isinstance(f, ast.AnnAssign) and isinstance(f.target, ast.Name)]
        shadowed = scalars.intersection(f.target.id for f in fields)
        if not shadowed:
            continue
        for field in fields:
            for node in ast.walk(field.annotation):
                if isinstance(node, ast.Name) and node.id in shadowed:
                    replacements.append((node.lineno - 1, node.col_offset))
    for row, offset in sorted(replacements, reverse=True):
        line = lines[row].encode()
        lines[row] = (line[:offset] + b"_builtins." + line[offset:]).decode()
    return "".join(lines), bool(replacements)


def plain_aliases(text: str) -> tuple[str, bool]:
    """Write every `type X = ...` as `X: TypeAlias = ...` (see the module docstring for why)."""
    text, count = re.subn(r"^type (\w+) = ", r"\1: TypeAlias = ", text, flags=re.M)
    if re.search(r"^type \w+\[", text, re.M):
        raise SystemExit("a generic `type` alias reached the output; `plain_aliases` does not handle one")
    return text, count > 0


def drop_common_import(text: str) -> tuple[str, set[str]]:
    """Remove the generator's import from the shared module; return the names it imported."""
    lines = text.split("\n")
    names: set[str] = set()
    for node in reversed(ast.parse(text).body):
        if isinstance(node, ast.ImportFrom) and node.module == f"{PACKAGE}.{COMMON}":
            names.update(alias.name for alias in node.names)
            del lines[node.lineno - 1 : node.end_lineno]
    return "\n".join(lines), names


def finish(unit: dict, text: str, host_types: dict[str, str]) -> str:
    """Apply the overlays, drop the generator scaffolding and add the module header, imports and `__all__`."""
    title = unit["module"]
    def_names = set(unit["document"]["$defs"])
    text, imported = drop_common_import(text)
    text, extra_imports = overlay(text, def_names, host_types)
    text = widen_fixed_arrays(text)
    text, shadowed = qualify_builtins(text)
    if shadowed:
        extra_imports.append("import builtins as _builtins")
    text, aliased = plain_aliases(text)
    if aliased:
        extra_imports.append("from typing import TypeAlias")
    # The bundle root is scaffolding for the generator.
    text = re.sub(r"\n\nclass FinstackWireBundle\(TypedDict\):\n    pass\n", "\n", text)
    if "FinstackWireBundle" in text:
        raise SystemExit(f"{title}: bundle root leaked into the output")
    if re.search(r"^\s*```rust\b", text, re.M):
        raise SystemExit(f"{title}: a Rust code example reached the Python stubs")
    header = (
        f'"""{unit["summary"]}\n\n'
        "Generated by scripts/codegen/generate_python_wire_types.py from the Rust schemas. Do not edit.\n"
        'Names listed in ``__all__`` are Rust type names.\n"""\n'
    )
    text = re.sub(r"\A(?:#[^\n]*\n)+\n?", "", text)
    marker = "from __future__ import annotations\n"
    if marker not in text:
        raise SystemExit(f"{title}: unexpected generator output (no __future__ import)")
    extra = ("\n" + "\n".join(sorted(extra_imports)) + "\n") if extra_imports else ""
    shared = sorted(imported | set(unit["reexport"]))
    if shared:
        listed = "".join(f"    {name} as {name},\n" for name in shared)
        extra += f"\nfrom {PACKAGE}.{COMMON} import (\n{listed})\n"
    text = text.replace(marker, marker + extra, 1)
    exported = ",\n".join(f'    "{name}"' for name in unit["exported"])
    return f"{header}\n{text.rstrip()}\n\n__all__ = [\n{exported},\n]\n"


def _ruff_command() -> list[str]:
    """Locate the pinned ruff binary beside the active Python interpreter."""
    binary = Path(sys.executable).parent / ("ruff.exe" if sys.platform == "win32" else "ruff")
    if binary.is_file():
        return [str(binary)]
    return [sys.executable, "-m", "ruff"]


def ruff_format(text: str, path: Path, ruff_cmd: list[str] | None = None) -> str:
    """Format with the project's ruff, so `ruff format --check` over the package agrees with the generator."""
    command = ruff_cmd if ruff_cmd is not None else _ruff_command()
    done = subprocess.run(  # noqa: S603 - fixed argv, no shell
        [*command, "format", "--stdin-filename", str(path), "-"],
        input=text,
        capture_output=True,
        text=True,
        check=False,
    )
    if done.returncode != 0:
        raise SystemExit(f"{path}: ruff format failed\n{done.stderr[-2000:]}")
    return done.stdout


def _generate_module(job: tuple[dict, dict[str, str], Path, Path, list[str] | None, list[str]]) -> tuple[Path, str]:
    """Generate and format one wire stub module inside a worker process."""
    unit, host_types, settings_dir, target, codegen_cmd, ruff_cmd = job
    document, module = unit["document"], unit["module"]
    if not document["$defs"]:
        raw = "from __future__ import annotations\n"
    elif codegen_cmd is None:
        raw = run_codegen_in_process(document, settings_dir, module)
    else:
        raw = run_codegen(codegen_cmd, document, settings_dir, module)
    return target, ruff_format(finish(unit, raw, host_types), target, ruff_cmd)


def main() -> int:
    """Generate every crate module, or compare with the checked-in files under `--check`."""
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--check", action="store_true", help="compare with the checked-in files instead of writing")
    parser.add_argument("--out", type=Path, default=OUT_DIR, help="output directory")
    parser.add_argument("--only", action="append", default=[], help="crate module to generate (repeatable)")
    parser.add_argument(
        "--codegen",
        default=None,
        help="override command that runs datamodel-codegen (default: in-process)",
    )
    parser.add_argument("--host-types", type=Path, default=HOST_TYPES_FILE)
    parser.add_argument("--keep-bundles", type=Path, help="also write each crate's bundled schema here")
    args = parser.parse_args()

    host_types: dict[str, str] = {}
    if args.host_types.is_file():
        host_types = tomllib.loads(args.host_types.read_text()).get("host_types", {})
    crates = load_crates()
    owners = {
        artifact["$id"]: {"module": crate["module"], "name": artifact["type_name"]}
        for crate in crates
        for artifact in crate["artifacts"]
        if not artifact["skipped"]
    }
    codegen_cmd = shlex.split(args.codegen) if args.codegen is not None else None
    ruff_cmd = _ruff_command()
    documents = {crate["module"]: bundle(crate, owners) for crate in crates}
    common, local, exported = split_shared(documents)
    titles = {crate["module"]: f"finstack-quant-{crate['name']}" for crate in crates}
    units = [
        {
            "module": COMMON,
            "summary": "Wire types that the JSON schemas of several finstack-quant crates share.",
            "document": common,
            "exported": sorted(common["$defs"]),
            "reexport": [],
        }
    ] + [
        {
            "module": module,
            "summary": f"Wire types of the {titles[module]} JSON schemas.",
            "document": local[module],
            "exported": exported[module],
            "reexport": sorted(set(exported[module]) & set(common["$defs"])),
        }
        for module in sorted(consumed_modules(local))
    ]
    outputs: dict[Path, str] = {
        args.out / "__init__.pyi": (
            '"""Wire types generated from the Rust JSON schemas: one module per crate, plus `_common` for the '
            'types several crates share. Do not edit."""\n'
        )
    }
    with tempfile.TemporaryDirectory() as tmp:
        settings_dir = Path(tmp)
        jobs = []
        for unit in units:
            if args.only and unit["module"] not in args.only:
                continue
            if args.keep_bundles:
                args.keep_bundles.mkdir(parents=True, exist_ok=True)
                path = args.keep_bundles / f"{unit['module']}.json"
                path.write_text(json.dumps(unit["document"], indent=1) + "\n")
            target = args.out / f"{unit['module']}.pyi"
            jobs.append((unit, host_types, settings_dir, target, codegen_cmd, ruff_cmd))
            print(f"{unit['module']}: {len(unit['document']['$defs'])} definitions", file=sys.stderr)
        # Schedule the largest modules first so multi-core runs finish with minimal tail idle time.
        jobs.sort(key=lambda job: (-len(job[0]["document"]["$defs"]), job[0]["module"]))
        if len(jobs) <= 1:
            results = [_generate_module(job) for job in jobs]
        else:
            workers = min(len(jobs), max(1, os.cpu_count() or 1))
            with ProcessPoolExecutor(max_workers=workers) as pool:
                results = list(pool.map(_generate_module, jobs))
        outputs.update(results)

    stale: list[str] = []
    for path, text in outputs.items():
        encoded = text.encode("utf-8")
        if path.is_file() and path.read_bytes() == encoded:
            continue
        if args.check:
            stale.append(str(path))
        else:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(encoded)
    if not args.only and args.out.is_dir():
        for present in sorted(args.out.glob("*.pyi")):
            if present not in outputs:
                if args.check:
                    stale.append(str(present))
                else:
                    present.unlink()
    if stale:
        print("Generated Python wire types drift; run mise run gen-write:\n" + "\n".join(stale), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
