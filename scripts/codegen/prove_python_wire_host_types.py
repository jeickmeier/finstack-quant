"""Decide which wire types the bindings also accept as a host object, by proof.

A Python dict input reaches Rust through ``json.dumps`` with the bindings' JSON hook, which turns a host
object (a ``Money``, a ``Tenor``, any class with ``to_dict()`` or ``to_json()``) into a wire value. The
generated wire types (``scripts/codegen/generate_python_wire_types.py``) may therefore say ``Money | MoneyDict`` for
a key, but only where the hook's output for that class really is the wire form of that definition.

A schema definition gets a host class when all of these hold:

- a public class of the same name is exported by exactly one public ``finstack_quant`` module chain
  (the shortest module path that exports it is used);
- a real instance exists to test with: ``Class.example()``, an enum-like class attribute, a factory that
  takes no argument, an object the class's own documented examples build, or a
  schema example (the root's own, or a nested value found inside any example) loaded through
  ``Class.from_json``;
- every such instance, encoded by the hook, validates against the definition in every crate that defines it.

The hook is reached through ``FinancialModelSpec.with_meta``, which stores an arbitrary value with the same
``json_default`` hook every dict input uses.

    uv run --no-sync python scripts/codegen/prove_python_wire_host_types.py            # report
    uv run --no-sync python scripts/codegen/prove_python_wire_host_types.py --write    # rewrite the table

The table is ``finstack-quant-py/wire_host_types.toml``; ``tests/test_wire_host_types.py`` fails when it no
longer matches what this script proves.
"""

from __future__ import annotations

import argparse
import ast
import collections
from collections.abc import Callable
import contextlib
import doctest
import functools
import importlib
import inspect
import io
import itertools
import json
from pathlib import Path
import re
import sys
from typing import Any

import jsonschema
from referencing import Registry, Resource

WORKSPACE = Path("finstack-quant")
STUBS = Path("finstack-quant-py/finstack_quant")
TABLE = Path("finstack-quant-py/wire_host_types.toml")
SKIPPED_ARTIFACTS = [re.compile(r"^schemas/instruments/1/[^/]+/[^/]+\.schema\.json$")]
MAX_INSTANCES = 8
_DOCTEST_PARSER = doctest.DocTestParser()
_COMPOSITION_KEYS = (
    "allOf",
    "anyOf",
    "oneOf",
    "$ref",
    "patternProperties",
    "unevaluatedProperties",
    "if",
    "then",
    "else",
    "dependentSchemas",
)


@functools.cache
def _probe_model() -> Any:
    from finstack_quant.statements import ModelBuilder

    builder = ModelBuilder("probe").periods("2025Q1..2025Q2")
    builder.value("x", [("2025Q1", 1.0), ("2025Q2", 2.0)])
    return builder.build()


def hook_encode(obj: object) -> object:
    """Return the wire value the bindings' JSON hook produces for ``obj``."""
    return json.loads(_probe_model().with_meta("probe", obj).to_json())["meta"]["probe"]


def public_exports() -> dict[str, list[str]]:
    """Map each public name to the public modules whose ``__all__`` lists it."""
    exports: dict[str, list[str]] = collections.defaultdict(list)
    stubs_parent = STUBS.parent
    for current, dirs, files in STUBS.walk():
        dirs[:] = sorted(name for name in dirs if not name.startswith("_"))
        for name in sorted(files):
            if not name.endswith(".pyi") or (name.startswith("_") and name != "__init__.pyi"):
                continue
            stub = current / name
            text = stub.read_text(encoding="utf-8")
            if "__all__" not in text:
                continue
            rel = stub.relative_to(stubs_parent).with_suffix("")
            parts = rel.parts[:-1] if rel.name == "__init__" else rel.parts
            if any(part.startswith("_") for part in parts):
                continue
            module_name = ".".join(parts)
            for node in ast.parse(text).body:
                targets = (
                    node.targets
                    if isinstance(node, ast.Assign)
                    else [node.target]
                    if isinstance(node, ast.AnnAssign)
                    else []
                )
                if any(isinstance(target, ast.Name) and target.id == "__all__" for target in targets) and node.value:
                    try:
                        names = ast.literal_eval(node.value)
                    except ValueError:
                        continue
                    for exported in names:
                        exports[exported].append(module_name)
    return exports


def documented_instances(cls: type) -> list[object]:
    """Return the objects of this class that its own documented examples build.

    Every public class documents a runnable example. The examples of the class docstring, of its constructor
    and of each public member are run, one docstring to a namespace. The objects of the class are collected
    from the names the examples bind and from each call the examples make (an example often builds its
    instance inside a larger expression), so every call is evaluated once more on its own. An example or a
    call that raises is skipped: it is the doctest tier's to report.
    """
    docs = [cls.__doc__ or ""]
    for name, member in vars(cls).items():
        if name == "__init__" or not name.startswith("_"):
            docs.append(getattr(member, "__doc__", None) or "")
    found: list[object] = []

    def keep(value: object) -> None:
        if isinstance(value, cls) and not any(value is seen for seen in found):
            found.append(value)

    for doc in docs:
        if ">>>" not in doc:
            continue
        namespace: dict[str, object] = {}
        sink = io.StringIO()
        # The repository's own documented examples, run as the doctest tier runs them.
        with contextlib.redirect_stdout(sink):
            for example in _DOCTEST_PARSER.get_examples(doc):
                with contextlib.suppress(Exception):
                    exec(compile(example.source, "<documented example>", "single"), namespace)  # noqa: S102
                if "(" in example.source:
                    with contextlib.suppress(SyntaxError):
                        for node in ast.walk(ast.parse(example.source)):
                            if isinstance(node, ast.Call):
                                with contextlib.suppress(Exception):
                                    code = compile(ast.Expression(node), "<documented example>", "eval")
                                    keep(eval(code, namespace))  # noqa: S307
        for value in list(namespace.values()):
            keep(value)
    return found


def nested_objects(value: object) -> list[dict]:
    """Return every JSON object found anywhere inside ``value``."""
    found: list[dict] = []
    stack = [value]
    while stack:
        item = stack.pop()
        if isinstance(item, dict):
            found.append(item)
            stack.extend(item.values())
        elif isinstance(item, list):
            stack.extend(item)
    return found


def load_definitions() -> tuple[Registry, dict[str, list[tuple[str, str]]], dict[str, list[object]], list[dict]]:
    """Read every schema: a registry, each definition's references, each root's examples, every example object."""
    resources: list[tuple[str, Resource[object]]] = []
    refs: dict[str, list[tuple[str, str]]] = collections.defaultdict(list)
    examples: dict[str, list[object]] = collections.defaultdict(list)
    pool: dict[str, dict] = {}
    seen: set[tuple[str, str]] = set()
    for index in sorted(WORKSPACE.glob("*/schemas/index.json")):
        crate = index.parts[1].replace("-", "_")
        for row in json.loads(index.read_text())["artifacts"]:
            schema = json.loads((index.parent.parent / row["path"]).read_text())
            resources.append((row["$id"], Resource.from_contents(schema)))
            for payload in schema.get("examples", []):
                for item in nested_objects(payload):
                    pool.setdefault(json.dumps(item, sort_keys=True), item)
            if any(pattern.search(row["path"]) for pattern in SKIPPED_ARTIFACTS):
                continue
            names = {
                row["type_name"]: row["$id"],
                **{name: f"{row['$id']}#/$defs/{name}" for name in schema.get("$defs", {})},
            }
            for name, ref in names.items():
                if (crate, name) not in seen:
                    seen.add((crate, name))
                    refs[name].append((crate, ref))
            examples[row["type_name"]].extend(schema.get("examples", []))
    registry = Registry().with_resources(resources).crawl()
    return registry, refs, examples, list(pool.values())


def _never_matches(_item: dict[str, Any]) -> bool:
    return False


def _is_non_object_schema(schema: dict[str, Any]) -> bool:
    schema_type = schema.get("type")
    return (
        (isinstance(schema_type, str) and schema_type != "object")
        or (isinstance(schema_type, list) and "object" not in schema_type)
        or ("const" in schema and not isinstance(schema["const"], dict))
        or (isinstance(schema.get("enum"), list) and not any(isinstance(value, dict) for value in schema["enum"]))
    )


def _required_property_checks(schema: dict[str, Any]) -> list[Callable[[dict[str, Any]], bool]]:
    checks: list[Callable[[dict[str, Any]], bool]] = []
    required = schema.get("required")
    if not (isinstance(required, list) and required and all(isinstance(key, str) for key in required)):
        return checks
    req_keys = frozenset(required)
    checks.append(lambda item, keys=req_keys: keys <= item.keys())
    properties = schema.get("properties")
    if not isinstance(properties, dict):
        return checks
    for key in req_keys:
        prop = properties.get(key)
        if not isinstance(prop, dict):
            continue
        if "const" in prop and isinstance(prop["const"], str):
            expected_str = prop["const"]
            checks.append(
                lambda item, field=key, value=expected_str: (
                    isinstance(item.get(field), str) and item.get(field) == value
                )
            )
        elif (
            isinstance(prop.get("enum"), list)
            and prop["enum"]
            and all(isinstance(value, str) for value in prop["enum"])
        ):
            allowed_strs = frozenset(prop["enum"])
            checks.append(
                lambda item, field=key, values=allowed_strs: (
                    isinstance(item.get(field), str) and item.get(field) in values
                )
            )
    return checks


def _schema_dict_filter(schema: object, resolver: Any, depth: int = 0) -> Callable[[dict[str, Any]], bool] | None:
    """Build a sound necessary-condition prefilter for dict items matching ``schema``."""
    if depth > 8 or not isinstance(schema, dict) or (depth > 0 and "$id" in schema):
        return None
    if _is_non_object_schema(schema):
        return _never_matches

    checks: list[Callable[[dict[str, Any]], bool]] = []
    impossible = False
    ref = schema.get("$ref")
    if isinstance(ref, str):
        try:
            resolved = resolver.lookup(ref)
        except Exception:
            return None
        ref_check = _schema_dict_filter(resolved.contents, resolved.resolver, depth + 1)
        if ref_check is _never_matches:
            impossible = True
        elif ref_check is not None:
            checks.append(ref_check)

    for union_key in ("oneOf", "anyOf"):
        branches = schema.get(union_key)
        if not impossible and isinstance(branches, list) and branches:
            branch_checks = [_schema_dict_filter(branch, resolver, depth + 1) for branch in branches]
            if all(check is not None for check in branch_checks):
                active = tuple(check for check in branch_checks if check is not None and check is not _never_matches)
                if not active:
                    impossible = True
                else:
                    checks.append(lambda item, preds=active: any(pred(item) for pred in preds))

    all_of = schema.get("allOf")
    if not impossible and isinstance(all_of, list):
        for branch in all_of:
            branch_check = _schema_dict_filter(branch, resolver, depth + 1)
            if branch_check is _never_matches:
                impossible = True
                break
            if branch_check is not None:
                checks.append(branch_check)

    if impossible:
        return _never_matches

    checks.extend(_required_property_checks(schema))
    if (
        schema.get("additionalProperties") is False
        and isinstance(schema.get("properties"), dict)
        and not any(key in schema for key in _COMPOSITION_KEYS)
    ):
        allowed_keys = frozenset(schema["properties"].keys())
        checks.append(lambda item, keys=allowed_keys: item.keys() <= keys)

    if not checks:
        return None
    compiled = tuple(checks)
    return compiled[0] if len(compiled) == 1 else (lambda item, preds=compiled: all(pred(item) for pred in preds))


def _dict_filter_for_ref(ref: str, resolver: Any) -> Callable[[dict[str, Any]], bool] | None:
    """Resolve ``ref`` and return a sound dict prefilter, or ``None`` if unconstrained."""
    try:
        resolved = resolver.lookup(ref)
    except Exception:
        return None
    return _schema_dict_filter(resolved.contents, resolved.resolver)


def factory_instances(cls: type) -> list[object]:
    """Return what the class's public factories that take no argument build (``CovenantTemplate.lbo_standard()``)."""
    found: list[object] = []
    for attr in dir(cls):
        if attr.startswith("_") or attr in ("example", "from_json", "builder"):
            continue
        raw = inspect.getattr_static(cls, attr, None)
        if not isinstance(raw, (classmethod, staticmethod)) and type(raw).__name__ not in (
            "classmethod_descriptor",
            "builtin_function_or_method",
        ):
            continue
        try:
            value = getattr(cls, attr)()
        except Exception:
            continue
        if isinstance(value, cls):
            found.append(value)
    return found


def instances(cls: type, schema_examples: list[object]) -> list[object]:
    """Return real instances of a host class from the sources named in the module docstring."""
    found: list[object] = []
    example = getattr(cls, "example", None)
    if callable(example):
        # A class whose example fails simply has no instance from it.
        with contextlib.suppress(Exception):
            found.append(example())
    for attr in dir(cls):
        if attr.startswith("_"):
            continue
        try:
            value = getattr(cls, attr)
        except Exception:
            continue
        if isinstance(value, cls):
            found.append(value)
    found.extend(factory_instances(cls))
    found.extend(documented_instances(cls))
    from_json = getattr(cls, "from_json", None)
    if callable(from_json):
        for payload in schema_examples:
            try:
                found.append(from_json(json.dumps(payload)))
            except Exception:
                continue
    return found[:MAX_INSTANCES]


def prove() -> tuple[dict[str, str], dict[str, str]]:
    """Return the proven table (definition name to class path) and the reason for each unproven candidate."""
    exports = public_exports()
    registry, refs, examples, pool = load_definitions()
    crawled_registry = registry.crawl()
    base_validator = jsonschema.Draft202012Validator({}, registry=crawled_registry)
    resolver = crawled_registry.resolver()
    validators: dict[str, jsonschema.Draft202012Validator] = {}

    def validator_for(ref: str) -> jsonschema.Draft202012Validator:
        validator = validators.get(ref)
        if validator is None:
            validator = base_validator.evolve(schema={"$ref": ref})
            validators[ref] = validator
        return validator

    proven: dict[str, str] = {}
    unproven: dict[str, str] = {}
    for name in sorted(set(refs) & set(exports)):
        module = min(exports[name], key=lambda path: (path.count("."), path))
        try:
            cls = getattr(importlib.import_module(module), name)
        except Exception as error:
            unproven[name] = f"cannot import from {module}: {error}"
            continue
        if not inspect.isclass(cls):
            unproven[name] = "not a class"
            continue
        objs = instances(cls, examples.get(name, []))
        if not objs and callable(getattr(cls, "from_json", None)):
            # No direct source: look for this definition's values inside the examples of other schemas.
            first_ref = refs[name][0][1]
            first = validator_for(first_ref)
            pred = _dict_filter_for_ref(first_ref, resolver)
            matching = (
                (item for item in pool if first.is_valid(item))
                if pred is None
                else (item for item in pool if pred(item) and first.is_valid(item))
            )
            objs = instances(cls, list(itertools.islice(matching, MAX_INSTANCES)))
        if not objs:
            unproven[name] = "no instance to test with"
            continue
        failure = None
        seen_wires: set[str] = set()
        for obj in objs:
            try:
                wire = hook_encode(obj)
            except Exception as error:
                failure = f"hook: {type(error).__name__}: {str(error)[:90]}"
                break
            wire_key = json.dumps(wire, sort_keys=True)
            if wire_key in seen_wires:
                continue
            seen_wires.add(wire_key)
            for crate, ref in refs[name]:
                validator = validator_for(ref)
                error = next(iter(validator.iter_errors(wire)), None)
                if error is not None:
                    failure = f"{crate}: {error.message[:110]}"
                    break
            if failure:
                break
        if failure:
            unproven[name] = failure
        else:
            proven[name] = f"{module}.{name}"
    return proven, unproven


def render(proven: dict[str, str]) -> str:
    """Return the table file's text for a proven mapping."""
    lines = [
        "# Wire types that the bindings also accept as a host object.",
        "# Written by scripts/codegen/prove_python_wire_host_types.py --write; do not edit by hand.",
        "# Read by scripts/codegen/generate_python_wire_types.py; re-proved by tests/test_wire_host_types.py.",
        "",
        "[host_types]",
    ]
    lines += [f'{name} = "{path}"' for name, path in sorted(proven.items())]
    return "\n".join(lines) + "\n"


def main() -> int:
    """Report what can be proved, and rewrite the table under ``--write``."""
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--write", action="store_true", help="rewrite the table file")
    parser.add_argument("--verbose", action="store_true", help="list every unproven candidate with its reason")
    args = parser.parse_args()
    proven, unproven = prove()
    reasons = collections.Counter(reason.split(":")[0] for reason in unproven.values())
    print(f"candidates (schema definition with a public class of the same name): {len(proven) + len(unproven)}")
    print(f"proven: {len(proven)}")
    for reason, count in reasons.most_common():
        print(f"unproven, {reason}: {count}")
    if args.verbose:
        for name, reason in sorted(unproven.items()):
            print(f"  {name}: {reason}")
    if args.write:
        TABLE.write_text(render(proven))
        print(f"wrote {TABLE}")
    elif not TABLE.is_file() or TABLE.read_text() != render(proven):
        print(f"{TABLE} is out of date; run with --write", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
