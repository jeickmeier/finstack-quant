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

`datamodel-code-generator` does the schema-to-`TypedDict` mapping. Two things are added around it:

- before: variants of a tagged union are named by their tag (`CashflowSpecFixed`), so no generated name
  depends on the order of the Rust variants;
- after: a definition whose wire value the bindings also accept as a host object is widened to say so
  (`Money | MoneyDict`, `datetime.date | str`). The host table is `HOST_TYPES_FILE`; a test proves every
  entry against the binding's own JSON hook.
- after: where a binding coerces one key of a dict parameter before serde, so that the parameter accepts more
  than the key's wire type, an input variant `<Type>Input` is emitted with that key widened. The table is
  `COERCED_KEYS_FILE`, written by hand from the binding source; tests run every accepted kind.

    uv run --no-sync python scripts/generate_python_wire_types.py            # write
    uv run --no-sync python scripts/generate_python_wire_types.py --check    # compare byte for byte
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import re
import shlex
import subprocess
import sys
import tempfile
import tomllib

WORKSPACE = Path("finstack-quant")
OUT_DIR = Path("finstack-quant-py/finstack_quant/_wire")
HOST_TYPES_FILE = Path("finstack-quant-py/wire_host_types.toml")
COERCED_KEYS_FILE = Path("finstack-quant-py/wire_coerced_keys.toml")
PACKAGE = "finstack_quant._wire"

# Per-instrument envelopes are the branches of `instrument.schema.json`'s union, and their roots share one
# generic Rust wrapper type (same rule as the TypeScript generator).
SKIPPED_ARTIFACTS = [re.compile(r"^schemas/instruments/1/[^/]+/[^/]+\.schema\.json$")]
# Keywords that annotate without constraining; ignored when comparing duplicate definitions.
ANNOTATIONS = {"$comment", "default", "deprecated", "description", "examples", "readOnly", "title", "writeOnly"}
# Info strings rustdoc treats as Rust code (a bare fence is Rust too).
RUST_FENCE = re.compile(r"^(?:rust|no_run|ignore|should_panic|compile_fail|edition\d+)?$")
# Wire scalars the binding hook also produces from a standard-library object.
SCALAR_OVERLAYS = {
    "Date": ("datetime.date | str", "import datetime"),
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
    "--no-use-closed-typed-dict",
    "--disable-timestamp",
    "--no-allow-remote-refs",
    "--formatters", "builtin",
]  # fmt: skip


# --------------------------------------------------------------------------- descriptions


def strip_rustdoc_examples(description: str) -> str:
    """Remove Rust code examples from a Rustdoc description (port of the TypeScript generator's rule)."""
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


def assertions(value):
    """Return the constraining keywords of a schema, for comparing two definitions of one name."""
    if isinstance(value, list):
        return [assertions(child) for child in value]
    if not isinstance(value, dict):
        return value
    return {key: assertions(child) for key, child in value.items() if key not in ANNOTATIONS}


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


def bundle(crate: dict, owners: dict[str, dict]) -> tuple[dict, list[str]]:
    """Merge one crate's artifacts into a single schema document and list the crate modules it imports."""
    defs: dict[str, dict] = {}
    imports: set[str] = set()

    def define(name: str, schema: dict, origin: str) -> None:
        existing = defs.get(name)
        if existing is None:
            defs[name] = {"schema": schema, "origin": origin}
        elif assertions(existing["schema"]) != assertions(schema):
            raise SystemExit(f"{crate['name']}: '{name}' differs between {existing['origin']} and {origin}")

    def rewrite(value, root_name: str):
        if isinstance(value, list):
            return [rewrite(child, root_name) for child in value]
        if not isinstance(value, dict):
            return value
        result: dict = {}
        for key, child in value.items():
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
                    imports.add(owner["module"])
                    result["customTypePath"] = f"{PACKAGE}.{owner['module']}.{owner['name']}"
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
    return without_rust_examples(document), sorted(imports)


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


def overlay(text: str, def_names: set[str], host_types: dict[str, str]) -> tuple[str, list[str]]:
    """Widen a definition to the host object the bindings also accept for it."""
    imports: list[str] = []
    for name in sorted(def_names & set(host_types)):
        path = host_types[name]
        module, _, cls = path.rpartition(".")
        class_re = re.compile(rf"^class {name}\(TypedDict(.*?)\):", re.M)
        functional_re = re.compile(rf"^{name} = TypedDict\(\s*['\"]{name}['\"]", re.M)
        alias_re = re.compile(rf"^type {name} = ", re.M)
        if class_re.search(text):
            text = class_re.sub(rf"class {name}Dict(TypedDict\1):", text, count=1)
            text = text.rstrip("\n") + f"\n\n\ntype {name} = _host_{name} | {name}Dict\n"
        elif functional_re.search(text):
            text = functional_re.sub(f"{name}Dict = TypedDict('{name}Dict'", text, count=1)
            text = text.rstrip("\n") + f"\n\n\ntype {name} = _host_{name} | {name}Dict\n"
        elif alias_re.search(text):
            text = alias_re.sub(f"type {name} = _host_{name} | ", text, count=1)
        else:
            raise SystemExit(f"host type table names {name}, which the generator did not emit as a class or alias")
        imports.append(f"from {module} import {cls} as _host_{name}")
    for name, (annotation, statement) in SCALAR_OVERLAYS.items():
        alias_re = re.compile(rf"^type {name} = str$", re.M)
        if alias_re.search(text):
            text = alias_re.sub(f"type {name} = {annotation}", text, count=1)
            if statement not in imports:
                imports.append(statement)
    return text, imports


def input_variants(text: str, module: str, coerced: list[dict]) -> tuple[str, list[str], list[str]]:
    """Emit `<Type>Input` for each coerced key of this module: the type's keys with that one widened."""
    imports: list[str] = []
    names: list[str] = []
    blocks: dict[str, str] = {}
    for entry in coerced:
        if entry["module"] != module:
            continue
        name, key = entry["type"], entry["key"]
        variant = f"{name}Input"
        if variant not in blocks:
            found = re.search(rf"^class {name}(?:Dict)?\(TypedDict\):\n(?:(?:[ \t].*)?\n)+", text, re.M)
            if found is None:
                raise SystemExit(f"{module}: coerced type {name} is not a TypedDict class in the generated module")
            blocks[variant] = re.sub(r"^class \w+\(", f"class {variant}(", found.group(0).rstrip("\n"), count=1)
            names.append(variant)
        accepted = []
        for path in entry["accepts"]:
            owner, _, leaf = path.rpartition(".")
            if not owner:
                accepted.append(leaf)
            elif owner == "decimal":
                accepted.append(leaf)
                imports.append(f"from {owner} import {leaf}")
            else:
                accepted.append(f"_host_{leaf}")
                imports.append(f"from {owner} import {leaf} as _host_{leaf}")
        field = re.compile(rf"^(    {key}: )(NotRequired\[)?([^\n\]]+?)(\])?$", re.M)
        if field.search(blocks[variant]) is None:
            raise SystemExit(f"{module}: {name} has no key {key} to widen")
        widened = " | ".join(accepted)
        blocks[variant] = field.sub(rf"\g<1>\g<2>{widened}\g<4>", blocks[variant], count=1)
    if blocks:
        text = text.rstrip("\n") + "\n\n\n" + "\n\n\n".join(blocks[name] for name in names) + "\n"
    return text, imports, names


def finish(crate: dict, text: str, def_names: set[str], host_types: dict[str, str], coerced: list[dict]) -> str:
    """Apply the overlays, drop the generator scaffolding and add the module header and `__all__`."""
    text, extra_imports = overlay(text, def_names, host_types)
    text, variant_imports, variants = input_variants(text, crate["module"], coerced)
    extra_imports = [*extra_imports, *(imp for imp in variant_imports if imp not in extra_imports)]
    # The bundle root is scaffolding for the generator.
    text = re.sub(r"\n\nclass FinstackWireBundle\(TypedDict\):\n    pass\n", "\n", text)
    if "FinstackWireBundle" in text:
        raise SystemExit(f"{crate['name']}: bundle root leaked into the output")
    if re.search(r"^\s*```rust\b", text, re.M):
        raise SystemExit(f"{crate['name']}: a Rust code example reached the Python stubs")
    header = (
        f'"""Wire types of the finstack-quant-{crate["name"]} JSON schemas.\n\n'
        "Generated by scripts/generate_python_wire_types.py from the Rust schemas. Do not edit.\n"
        "Names listed in ``__all__`` are Rust type names, plus ``<Type>Input`` for a parameter whose binding\n"
        'coerces a key before serde. Every other name is internal to this module.\n"""\n'
    )
    text = re.sub(r"\A(?:#[^\n]*\n)+\n?", "", text)
    marker = "from __future__ import annotations\n"
    if marker not in text:
        raise SystemExit(f"{crate['name']}: unexpected generator output (no __future__ import)")
    extra = ("\n" + "\n".join(sorted(extra_imports)) + "\n") if extra_imports else ""
    text = text.replace(marker, marker + extra, 1)
    exported = ",\n".join(f'    "{name}"' for name in sorted({*def_names, *variants}))
    return f"{header}\n{text.rstrip()}\n\n__all__ = [\n{exported},\n]\n"


def ruff_format(text: str, path: Path) -> str:
    """Format with the project's ruff, so `ruff format --check` over the package agrees with the generator."""
    done = subprocess.run(  # noqa: S603 - fixed argv, no shell
        [sys.executable, "-m", "ruff", "format", "--stdin-filename", str(path), "-"],
        input=text,
        capture_output=True,
        text=True,
        check=False,
    )
    if done.returncode != 0:
        raise SystemExit(f"{path}: ruff format failed\n{done.stderr[-2000:]}")
    return done.stdout


def main() -> int:
    """Generate every crate module, or compare with the checked-in files under `--check`."""
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--check", action="store_true", help="compare with the checked-in files instead of writing")
    parser.add_argument("--out", type=Path, default=OUT_DIR, help="output directory")
    parser.add_argument("--only", action="append", default=[], help="crate module to generate (repeatable)")
    parser.add_argument(
        "--codegen",
        default=f"{shlex.quote(sys.executable)} -m datamodel_code_generator",
        help="command that runs datamodel-codegen",
    )
    parser.add_argument("--host-types", type=Path, default=HOST_TYPES_FILE)
    parser.add_argument("--coerced-keys", type=Path, default=COERCED_KEYS_FILE)
    parser.add_argument("--keep-bundles", type=Path, help="also write each crate's bundled schema here")
    args = parser.parse_args()

    host_types: dict[str, str] = {}
    if args.host_types.is_file():
        host_types = tomllib.loads(args.host_types.read_text()).get("host_types", {})
    coerced: list[dict] = []
    if args.coerced_keys.is_file():
        coerced = tomllib.loads(args.coerced_keys.read_text()).get("coerced", [])
    crates = load_crates()
    unknown = {entry["module"] for entry in coerced} - {crate["module"] for crate in crates}
    if unknown:
        raise SystemExit(f"{args.coerced_keys}: no crate module named {sorted(unknown)}")
    owners = {
        artifact["$id"]: {"module": crate["module"], "name": artifact["type_name"]}
        for crate in crates
        for artifact in crate["artifacts"]
        if not artifact["skipped"]
    }
    codegen = shlex.split(args.codegen)
    outputs: dict[Path, str] = {
        args.out
        / "__init__.pyi": '"""Wire types generated from the Rust JSON schemas, one module per crate. Do not edit."""\n'
    }
    with tempfile.TemporaryDirectory() as tmp:
        for crate in crates:
            if args.only and crate["module"] not in args.only:
                continue
            document, _imports = bundle(crate, owners)
            if args.keep_bundles:
                args.keep_bundles.mkdir(parents=True, exist_ok=True)
                (args.keep_bundles / f"{crate['module']}.json").write_text(json.dumps(document, indent=1) + "\n")
            raw = run_codegen(codegen, document, Path(tmp), crate["module"])
            target = args.out / f"{crate['module']}.pyi"
            outputs[target] = ruff_format(finish(crate, raw, set(document["$defs"]), host_types, coerced), target)
            print(f"{crate['module']}: {len(document['$defs'])} definitions", file=sys.stderr)

    stale: list[str] = []
    for path, text in outputs.items():
        if args.check:
            if not path.is_file() or path.read_text() != text:
                stale.append(str(path))
        else:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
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
