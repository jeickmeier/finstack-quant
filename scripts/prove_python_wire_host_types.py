"""Decide which wire types the bindings also accept as a host object, by proof.

A Python dict input reaches Rust through ``json.dumps`` with the bindings' JSON hook, which turns a host
object (a ``Money``, a ``Tenor``, any class with ``to_dict()`` or ``to_json()``) into a wire value. The
generated wire types (``scripts/generate_python_wire_types.py``) may therefore say ``Money | MoneyDict`` for
a key, but only where the hook's output for that class really is the wire form of that definition.

A schema definition gets a host class when all of these hold:

- a public class of the same name is exported by exactly one public ``finstack_quant`` module chain
  (the shortest module path that exports it is used);
- a real instance exists to test with: ``Class.example()``, an enum-like class attribute, a factory that
  takes no argument, an entry of ``RECIPES``, an object the class's own documented examples build, or a
  schema example (the root's own, or a nested value found inside any example) loaded through
  ``Class.from_json``;
- every such instance, encoded by the hook, validates against the definition in every crate that defines it.

The hook is reached through ``ModelBuilder.with_meta``, which stores an arbitrary value with the same
``json_default`` hook every dict input uses.

    uv run --no-sync python scripts/prove_python_wire_host_types.py            # report
    uv run --no-sync python scripts/prove_python_wire_host_types.py --write    # rewrite the table

The table is ``finstack-quant-py/wire_host_types.toml``; ``tests/test_wire_host_types.py`` fails when it no
longer matches what this script proves.
"""

from __future__ import annotations

import argparse
import ast
import collections
import contextlib
import doctest
import importlib
import inspect
import io
import json
from pathlib import Path
import re
import sys

import jsonschema
from referencing import Registry, Resource

from finstack_quant.core.dates import DayCount, DayCountContext

WORKSPACE = Path("finstack-quant")
STUBS = Path("finstack-quant-py/finstack_quant")
TABLE = Path("finstack-quant-py/wire_host_types.toml")
SKIPPED_ARTIFACTS = [re.compile(r"^schemas/instruments/1/[^/]+/[^/]+\.schema\.json$")]
MAX_INSTANCES = 8


def hook_encode(obj: object) -> object:
    """Return the wire value the bindings' JSON hook produces for ``obj``."""
    from finstack_quant.statements import ModelBuilder

    builder = ModelBuilder("probe").periods("2025Q1..2025Q2")
    builder.value("x", [("2025Q1", 1.0), ("2025Q2", 2.0)])
    builder.with_meta("probe", obj)
    return json.loads(builder.build().to_json())["meta"]["probe"]


def public_exports() -> dict[str, list[str]]:
    """Map each public name to the public modules whose ``__all__`` lists it."""
    exports: dict[str, list[str]] = collections.defaultdict(list)
    for stub in sorted(STUBS.rglob("*.pyi")):
        rel = stub.relative_to(STUBS.parent).with_suffix("")
        parts = rel.parts[:-1] if rel.name == "__init__" else rel.parts
        if any(part.startswith("_") for part in parts):
            continue
        for node in ast.parse(stub.read_text()).body:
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
                for name in names:
                    exports[name].append(".".join(parts))
    return exports


# Classes with no `example()`, no members and no `from_json`: how to build one to test with.
RECIPES: dict[str, list[tuple[str, tuple]]] = {
    "Money": [("__call__", (1000, "USD")), ("__call__", ("12.5", "EUR"))],
    "Tenor": [("parse", ("6M",)), ("parse", ("1Y",)), ("parse", ("2W",))],
    "Currency": [("__call__", ("USD",)), ("__call__", ("JPY",))],
    "CashFlowAccrual": [("__call__", ("2025-01-01", "2025-04-01", DayCount.ACT_360, DayCountContext()))],
}


def recipe_instances(cls: type) -> list[object]:
    """Return the instances the recipe table builds for this class, if it has an entry."""
    found: list[object] = []
    for method, args in RECIPES.get(cls.__name__, []):
        try:
            found.append(cls(*args) if method == "__call__" else getattr(cls, method)(*args))
        except Exception:
            continue
    return found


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
    parser = doctest.DocTestParser()
    found: list[object] = []

    def keep(value: object) -> None:
        if isinstance(value, cls) and not any(value is seen for seen in found):
            found.append(value)

    for doc in docs:
        namespace: dict[str, object] = {}
        # The repository's own documented examples, run as the doctest tier runs them.
        for example in parser.get_examples(doc):
            with contextlib.suppress(Exception), contextlib.redirect_stdout(io.StringIO()):
                exec(compile(example.source, "<documented example>", "single"), namespace)  # noqa: S102
            with contextlib.suppress(SyntaxError):
                for node in ast.walk(ast.parse(example.source)):
                    if isinstance(node, ast.Call):
                        with contextlib.suppress(Exception), contextlib.redirect_stdout(io.StringIO()):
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
    registry = Registry()
    refs: dict[str, list[tuple[str, str]]] = collections.defaultdict(list)
    examples: dict[str, list[object]] = collections.defaultdict(list)
    pool: dict[str, dict] = {}
    seen: set[tuple[str, str]] = set()
    for index in sorted(WORKSPACE.glob("*/schemas/index.json")):
        crate = index.parts[1].replace("-", "_")
        for row in json.loads(index.read_text())["artifacts"]:
            schema = json.loads((index.parent.parent / row["path"]).read_text())
            registry = registry.with_resource(row["$id"], Resource.from_contents(schema))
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
    return registry, refs, examples, list(pool.values())


def factory_instances(cls: type) -> list[object]:
    """Return what the class's public factories that take no argument build (``CurveKind.discount()``)."""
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
    found.extend(recipe_instances(cls))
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
            first = jsonschema.Draft202012Validator({"$ref": refs[name][0][1]}, registry=registry)
            objs = instances(cls, [item for item in pool if first.is_valid(item)][:MAX_INSTANCES])
        if not objs:
            unproven[name] = "no instance to test with"
            continue
        failure = None
        for obj in objs:
            try:
                wire = hook_encode(obj)
            except Exception as error:
                failure = f"hook: {type(error).__name__}: {str(error)[:90]}"
                break
            for crate, ref in refs[name]:
                validator = jsonschema.Draft202012Validator({"$ref": ref}, registry=registry)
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
        "# Written by scripts/prove_python_wire_host_types.py --write; do not edit by hand.",
        "# Read by scripts/generate_python_wire_types.py; re-proved by tests/test_wire_host_types.py.",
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
