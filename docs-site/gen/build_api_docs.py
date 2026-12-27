"""Generate unified Rust, Python, and WASM API reference JSON for docs-site."""

from __future__ import annotations

import argparse
import ast
from datetime import UTC, datetime
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tomllib
from typing import Any

from common import BUILD, REPO, write_json

DOMAIN_TITLES: dict[str, str] = {
    "core": "Core",
    "analytics": "Analytics",
    "attribution": "Attribution",
    "calibration": "Calibration",
    "cashflows": "Cashflows",
    "covenants": "Covenants",
    "curve_fit": "Curve Fit",
    "econ": "Econometrics",
    "features": "Features",
    "margin": "Margin",
    "models": "Models",
    "portfolio": "Portfolio",
    "reporting": "Reporting",
    "scenarios": "Scenarios",
    "schema": "Schema",
    "statements": "Statements",
    "statements_analytics": "Statements Analytics",
    "valuations": "Valuations",
}

_DOC_ATTR_HEAD_RE = re.compile(r"#\s*(?:!\s*)?\[\s*doc\s*\(")
_HIR_DOC_HIDDEN_RE = re.compile(r"\bDocHidden\b|\bDoc\s*\([^)]*\bHidden\b")
_QUOTED_STR_RE = re.compile(r'"(?:[^"\\]|\\.)*"')
_CAMEL_BOUNDARY_RE = re.compile(r"(?<=[a-z0-9])([A-Z])")
_RUST_HEADING_RE = re.compile(r"(?m)^#\s+([A-Za-z][A-Za-z0-9 ]*)\s*$")
_NUMPY_SECTION_RE = re.compile(r"(?m)^(Parameters|Returns|Raises|Notes|Examples|Example):?\s*\n-{3,}\s*$")
_ANCHOR_SANITIZE_RE = re.compile(r"[^A-Za-z0-9_-]+")
_LANG_ORDER = ("rust", "python", "wasm")
_RUSTDOC_CODE_LINK_RE = re.compile(r"(`?)\[`([^`]+)`\](?:\([^)]*\)|\[[^\]]*\])?(`?)")
_RUSTDOC_REF_LINK_RE = re.compile(r"(?<!!)\[([^\]]+)\]\[[^\]]*\]")
_RUSTDOC_PATH_LINK_RE = re.compile(r"(?<!!)\[([^\]]+)\]\((?!https?://|mailto:|/)[^)]*\)")
_SPHINX_ROLE_RE = re.compile(r":(?:py:)?(?:class|meth|func|attr|mod|exc|obj|data|const|ref|math):`(~?)([^`]+)`")


def _strip_inline_markup(text: str) -> str:
    """Strip Rustdoc intra-doc links and Sphinx cross-reference roles from prose."""
    if not text:
        return ""
    # A link that touches a code span, as in [`f`]`(x)`, joins it: `f(x)`.
    text = _RUSTDOC_CODE_LINK_RE.sub(lambda m: f"{'' if m[1] else '`'}{m[2]}{'' if m[3] else '`'}", text)
    text = _RUSTDOC_REF_LINK_RE.sub(r"\1", text)
    text = _RUSTDOC_PATH_LINK_RE.sub(r"\1", text)

    def _replace_sphinx(match: re.Match[str]) -> str:
        tilde, target = match.group(1), match.group(2).strip()
        if tilde and "." in target:
            target = target.rsplit(".", 1)[-1]
        return f"`{target}`"

    return _SPHINX_ROLE_RE.sub(_replace_sphinx, text)


def _camel_to_snake(name: str) -> str:
    return _CAMEL_BOUNDARY_RE.sub(r"_\1", name).lower()


def _anchor_id(lang: str, name: str) -> str:
    clean = _ANCHOR_SANITIZE_RE.sub("-", name).strip("-") or "item"
    return f"{lang}-{clean}"


def _clean_doc(text: str | None) -> str:
    return _strip_inline_markup(text.strip()) if text else ""


def _split_summary(text: str) -> tuple[str, str]:
    paragraphs = [p.strip() for p in re.split(r"\n\s*\n", text.strip()) if p.strip()]
    if not paragraphs:
        return "", ""
    return _strip_inline_markup(" ".join(paragraphs[0].split())), _strip_inline_markup("\n\n".join(paragraphs[1:]))


def _empty_doc() -> dict[str, Any]:
    return {
        "summary": "",
        "description": "",
        "params": [],
        "returns": "",
        "errors": "",
        "notes": "",
        "examples": [],
    }


def _parse_numpy_docstring(doc: str | None) -> dict[str, Any]:
    """Parse a NumPy-style Python docstring into structured documentation fields."""
    if not doc:
        return _empty_doc()
    matches = list(_NUMPY_SECTION_RE.finditer(doc))
    prose = doc[: matches[0].start()].strip() if matches else doc.strip()
    summary, description = _split_summary(prose)
    result = {**_empty_doc(), "summary": summary, "description": description}
    for idx, match in enumerate(matches):
        heading = match.group(1)
        end = matches[idx + 1].start() if idx + 1 < len(matches) else len(doc)
        body = doc[match.end() : end].strip()
        if not body:
            continue
        if heading == "Parameters":
            result["params"] = _parse_numpy_params(body)
        elif heading == "Returns":
            result["returns"] = _strip_inline_markup(" ".join(body.split()))
        elif heading == "Raises":
            result["errors"] = _strip_inline_markup(body)
        elif heading == "Notes":
            result["notes"] = _strip_inline_markup(body)
        elif heading in {"Examples", "Example"}:
            result["examples"].append(body)
    return result


def _parse_numpy_params(body: str) -> list[dict[str, str]]:
    params: list[dict[str, str]] = []
    lines = body.splitlines()
    i = 0
    while i < len(lines):
        line = lines[i]
        if line and not line.startswith((" ", "\t")):
            if ":" in line:
                name_part, type_part = line.split(":", 1)
                name, ptype = name_part.strip(), type_part.strip()
            else:
                name, ptype = line.strip(), ""
            desc_lines: list[str] = []
            i += 1
            while i < len(lines) and (not lines[i].strip() or lines[i].startswith((" ", "\t"))):
                if lines[i].strip():
                    desc_lines.append(lines[i].strip())
                i += 1
            entry: dict[str, str] = {"name": name, "description": _strip_inline_markup(" ".join(desc_lines))}
            if ptype:
                entry["type"] = ptype
            params.append(entry)
        else:
            i += 1
    return params


def _parse_rustdoc(doc: str | None) -> dict[str, Any]:
    """Parse Rustdoc markdown into structured documentation fields."""
    if not doc:
        return _empty_doc()
    matches = list(_RUST_HEADING_RE.finditer(doc))
    prose = doc[: matches[0].start()].strip() if matches else doc.strip()
    summary, description = _split_summary(prose)
    result = {**_empty_doc(), "summary": summary, "description": description}
    notes_parts: list[str] = []
    error_parts: list[str] = []
    for idx, match in enumerate(matches):
        heading = match.group(1).strip().lower()
        end = matches[idx + 1].start() if idx + 1 < len(matches) else len(doc)
        body = doc[match.end() : end].strip()
        if not body:
            continue
        if heading == "arguments":
            result["params"] = _parse_rust_arguments(body)
        elif heading == "returns":
            result["returns"] = _strip_inline_markup(" ".join(body.split()))
        elif heading in {"errors", "panics"}:
            label = "Panics: " if heading == "panics" else ""
            error_parts.append(label + _strip_inline_markup(" ".join(body.split())))
        elif heading in {"examples", "example"}:
            code_blocks = re.findall(r"```(?:rust|no_run|ignore)?\n([\s\S]*?)```", body)
            result["examples"].extend(block.strip() for block in code_blocks if block.strip())
            if not code_blocks:
                result["examples"].append(body)
        else:
            notes_parts.append(f"### {match.group(1).strip()}\n\n{_strip_inline_markup(body)}")
    if error_parts:
        result["errors"] = "\n\n".join(error_parts)
    if notes_parts:
        result["notes"] = "\n\n".join(notes_parts)
    return result


def _parse_rust_arguments(body: str) -> list[dict[str, str]]:
    pattern = re.compile(r"(?ms)^\s*[-*]\s+`([^`]+)`\s*(?:[-—:]\s+)(.+?)(?=^\s*[-*]\s+`|\Z)")
    return [
        {"name": m.group(1).strip(), "description": _strip_inline_markup(" ".join(m.group(2).split()))}
        for m in pattern.finditer(body)
    ]


def _extract_rust_lib_doc(lib_path: Path) -> str:
    """Extract crate-level ``//!`` doc comments from a Rust ``src/lib.rs`` file."""
    if not lib_path.is_file():
        return ""
    lines = []
    for raw in lib_path.read_text(encoding="utf-8").splitlines():
        stripped = raw.strip()
        if stripped.startswith("//!"):
            lines.append(stripped[3:].removeprefix(" "))
        elif stripped.startswith("#![") or not stripped:
            if lines and not stripped:
                lines.append("")
        elif lines:
            break
    return "\n".join(lines).strip()


# ---------------------------------------------------------------------------
# Python AST extraction
# ---------------------------------------------------------------------------


def _format_py_annotation(node: ast.expr | None) -> str:
    return ast.unparse(node) if node is not None else ""


def _format_py_signature(node: ast.FunctionDef | ast.AsyncFunctionDef, *, is_method: bool = False) -> str:
    args = node.args
    parts: list[str] = []

    def fmt_arg(arg: ast.arg, default: ast.expr | None) -> str:
        ann = f": {_format_py_annotation(arg.annotation)}" if arg.annotation else ""
        val = f" = {ast.unparse(default)}" if default is not None else ""
        return f"{arg.arg}{ann}{val}"

    pos_all = [*args.posonlyargs, *args.args]
    default_offset = len(pos_all) - len(args.defaults)
    for idx, arg in enumerate(pos_all):
        if is_method and idx == 0 and arg.arg in {"self", "cls"}:
            continue
        default = args.defaults[idx - default_offset] if idx >= default_offset else None
        parts.append(fmt_arg(arg, default))
        if idx + 1 == len(args.posonlyargs) and args.posonlyargs:
            parts.append("/")
    if args.vararg:
        parts.append("*" + fmt_arg(args.vararg, None))
    elif args.kwonlyargs:
        parts.append("*")
    parts.extend(fmt_arg(arg, default) for arg, default in zip(args.kwonlyargs, args.kw_defaults, strict=True))
    if args.kwarg:
        parts.append("**" + fmt_arg(args.kwarg, None))
    prefix = "async def " if isinstance(node, ast.AsyncFunctionDef) else "def "
    ret = f" -> {_format_py_annotation(node.returns)}" if node.returns else ""
    return f"{prefix}{node.name}({', '.join(parts)}){ret}"


def _decorator_names(node: ast.FunctionDef | ast.AsyncFunctionDef) -> set[str]:
    names: set[str] = set()
    for dec in node.decorator_list:
        if isinstance(dec, ast.Name):
            names.add(dec.id)
        elif isinstance(dec, ast.Attribute):
            names.add(dec.attr)
    return names


def _extract_py_all(tree: ast.Module) -> list[str] | None:
    for node in tree.body:
        if not isinstance(node, ast.Assign) or not isinstance(node.value, (ast.List, ast.Tuple)):
            continue
        if any(isinstance(target, ast.Name) and target.id == "__all__" for target in node.targets):
            return [
                elt.value for elt in node.value.elts if isinstance(elt, ast.Constant) and isinstance(elt.value, str)
            ]
    return None


def _parse_py_file(path: Path) -> ast.Module | None:
    try:
        return ast.parse(path.read_text(encoding="utf-8"), filename=str(path))
    except (OSError, SyntaxError):
        return None


def _resolve_import_path(base_dir: Path, package_root: Path, level: int, module: str | None) -> Path | None:
    if level > 0:
        target_dir = base_dir
        for _ in range(level - 1):
            target_dir = target_dir.parent
        candidate_base = target_dir.joinpath(*(module.split(".") if module else []))
    elif module and module.startswith("finstack_quant."):
        candidate_base = package_root.joinpath(*module.removeprefix("finstack_quant.").split("."))
    else:
        return None
    for ext in (".pyi", ".py"):
        for candidate in (candidate_base.with_suffix(ext), candidate_base / f"__init__{ext}"):
            if candidate.is_file():
                return candidate
    return None


def _is_fragment_path(target_file: Path, package_root: Path) -> bool:
    return any(
        part.startswith("_") and part not in {"__init__.pyi", "__init__.py"}
        for part in target_file.relative_to(package_root).parts
    )


def _merge_reexport(
    defs: dict[str, Any],
    node: ast.ImportFrom,
    base_dir: Path,
    package_root: Path,
    cache: dict[Path, dict[str, Any]],
    in_progress: set[Path],
) -> None:
    target_file = _resolve_import_path(base_dir, package_root, node.level, node.module)
    if target_file is None or not _is_fragment_path(target_file, package_root):
        return
    sub_defs, _ = _collect_py_definitions(target_file, package_root, cache, in_progress)
    for alias in node.names:
        if alias.name == "*":
            for key, val in sub_defs.items():
                if not key.startswith("_"):
                    defs.setdefault(key, val)
        elif alias.name in sub_defs:
            defs.setdefault(alias.asname or alias.name, sub_defs[alias.name])


def _collect_py_definitions(
    path: Path,
    package_root: Path,
    cache: dict[Path, dict[str, Any]] | None = None,
    in_progress: set[Path] | None = None,
) -> tuple[dict[str, Any], ast.Module | None]:
    """Collect local and re-exported definitions from one ``.pyi`` or ``.py`` file."""
    cache = {} if cache is None else cache
    in_progress = set() if in_progress is None else in_progress
    resolved = path.resolve()
    if resolved in cache:
        return cache[resolved], None
    if resolved in in_progress:
        return {}, None
    in_progress.add(resolved)
    tree = _parse_py_file(resolved)
    if tree is None:
        in_progress.discard(resolved)
        cache[resolved] = {}
        return {}, None

    defs: dict[str, Any] = {}
    overloads: dict[str, list[ast.FunctionDef | ast.AsyncFunctionDef]] = {}
    for node in tree.body:
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
            if "overload" in _decorator_names(node):
                overloads.setdefault(node.name, []).append(node)
            else:
                defs[node.name] = node
        elif isinstance(node, ast.ClassDef):
            defs[node.name] = node
        elif isinstance(node, ast.AnnAssign) and isinstance(node.target, ast.Name):
            defs[node.target.id] = node
        elif isinstance(node, ast.ImportFrom):
            _merge_reexport(defs, node, resolved.parent, package_root, cache, in_progress)

    for name, fn_nodes in overloads.items():
        defs.setdefault(name, fn_nodes[0])
    in_progress.discard(resolved)
    cache[resolved] = defs
    return defs, tree


def _attach_doc_fields(target: dict[str, Any], doc: dict[str, Any], *, include_returns: bool = True) -> None:
    for key in ("description", "params", "errors", "notes", "examples"):
        if doc.get(key):
            target[key] = doc[key]
    if include_returns and doc.get("returns"):
        target["returns"] = doc["returns"]


def _py_method_kind(name: str, decs: set[str]) -> str:
    if name == "__init__":
        return "constructor"
    for kind in ("property", "classmethod", "staticmethod"):
        if kind in decs:
            return kind
    return "method"


def _extract_py_class_members(cls_node: ast.ClassDef) -> list[dict[str, Any]]:
    members: list[dict[str, Any]] = []
    seen: set[str] = set()
    for child in cls_node.body:
        if isinstance(child, (ast.FunctionDef, ast.AsyncFunctionDef)):
            decs = _decorator_names(child)
            # Users reach the call of a chart helper as `obj.plot(...)`, so it is published as `plot`.
            name = "plot" if child.name == "__call__" else child.name
            if "overload" in decs or (name.startswith("_") and name != "__init__") or name in seen:
                continue
            seen.add(name)
            m_kind = _py_method_kind(name, decs)
            m_doc = _parse_numpy_docstring(ast.get_docstring(child))
            signature = _format_py_signature(child, is_method=m_kind != "staticmethod")
            entry: dict[str, Any] = {
                "name": name,
                "kind": m_kind,
                "signature": signature.replace(f"def {child.name}(", f"def {name}(", 1),
                "summary": m_doc["summary"],
            }
            _attach_doc_fields(entry, m_doc)
            members.append(entry)
        elif isinstance(child, ast.AnnAssign) and isinstance(child.target, ast.Name):
            attr = child.target.id
            if not attr.startswith("_") and attr not in seen:
                seen.add(attr)
                members.append({
                    "name": attr,
                    "kind": "field",
                    "signature": f"{attr}: {_format_py_annotation(child.annotation)}",
                    "summary": "",
                })
    return members


def _build_py_item(name: str, node: Any, *, module_import: str) -> dict[str, Any] | None:
    if isinstance(node, ast.ClassDef):
        doc = _parse_numpy_docstring(ast.get_docstring(node))
        bases = [ast.unparse(b) for b in node.bases]
        kind = "exception" if any(b.endswith(("Error", "Exception")) for b in bases) else "class"
        sig = f"class {name}({', '.join(bases)})" if bases else f"class {name}"
        item: dict[str, Any] = {
            "id": _anchor_id("py", name),
            "name": name,
            "kind": kind,
            "signature": sig,
            "summary": doc["summary"],
        }
        _attach_doc_fields(item, doc, include_returns=False)
        members = _extract_py_class_members(node)
        if members:
            item["members"] = members
        return item
    if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef)):
        doc = _parse_numpy_docstring(ast.get_docstring(node))
        item = {
            "id": _anchor_id("py", name),
            "name": name,
            "kind": "function",
            "signature": _format_py_signature(node, is_method=False),
            "summary": doc["summary"],
        }
        _attach_doc_fields(item, doc)
        return item
    if isinstance(node, ast.AnnAssign):
        return {
            "id": _anchor_id("py", name),
            "name": name,
            "kind": "constant",
            "signature": f"{name}: {_format_py_annotation(node.annotation)}",
            "summary": f"Constant exported from {module_import}.",
        }
    return None


def _item_sort_key(entry: dict[str, Any]) -> tuple[int, str]:
    kind = entry["kind"]
    rank = 0 if kind in {"struct", "enum", "trait", "class", "exception"} else 1 if kind == "function" else 2
    return (rank, entry["name"])


def _extract_py_module(path: Path, package_root: Path, import_path: str) -> dict[str, Any] | None:
    defs, tree = _collect_py_definitions(path, package_root)
    if tree is None:
        return None
    summary, description = _split_summary(ast.get_docstring(tree) or "")
    exported = _extract_py_all(tree)
    names = exported if exported is not None else sorted(k for k in defs if not k.startswith("_"))
    items = [
        item
        for name in names
        if not name.startswith("_")
        and name in defs
        and (item := _build_py_item(name, defs[name], module_import=import_path)) is not None
    ]
    items.sort(key=_item_sort_key)
    return {"import_path": import_path, "summary": summary, "description": description, "items": items}


def _extract_py_domain_dir(domain_dir: Path, package_root: Path, domain: str) -> dict[str, Any]:
    domain_data: dict[str, Any] = {"root": None, "modules": {}}
    for init_name in ("__init__.pyi", "__init__.py"):
        init_path = domain_dir / init_name
        if init_path.is_file():
            domain_data["root"] = _extract_py_module(init_path, package_root, f"finstack_quant.{domain}")
            break
    for sub in sorted(domain_dir.rglob("*")):
        if not sub.is_file() or sub.suffix not in {".pyi", ".py"}:
            continue
        rel = sub.relative_to(domain_dir)
        if any(part.startswith("_") and part not in {"__init__.pyi", "__init__.py"} for part in rel.parts):
            continue
        if rel.parts in {("__init__.pyi",), ("__init__.py",)}:
            continue
        if sub.suffix == ".py" and sub.with_suffix(".pyi").is_file():
            continue
        mod_parts = (
            list(rel.parent.parts) if rel.name in {"__init__.pyi", "__init__.py"} else [*rel.parent.parts, rel.stem]
        )
        mod_key = "/".join(mod_parts)
        if mod_key not in domain_data["modules"]:
            mod = _extract_py_module(sub, package_root, f"finstack_quant.{domain}.{'.'.join(mod_parts)}")
            if mod is not None:
                domain_data["modules"][mod_key] = mod
    return domain_data


def extract_python_api(package_root: Path) -> dict[str, dict[str, Any]]:
    """Extract all public Python modules grouped by top-level domain."""
    package_root = package_root.resolve()
    domains: dict[str, dict[str, Any]] = {}
    if not package_root.is_dir():
        return domains
    for child in sorted(package_root.iterdir()):
        if child.name.startswith("_") or child.name == "__pycache__":
            continue
        if child.is_file() and child.suffix in {".pyi", ".py"} and child.stem != "finstack_quant":
            mod = _extract_py_module(child, package_root, f"finstack_quant.{child.stem}")
            if mod is not None:
                domains[child.stem] = {"root": mod, "modules": {}}
        elif child.is_dir():
            domains[child.name] = _extract_py_domain_dir(child, package_root, child.name)
    return domains


# ---------------------------------------------------------------------------
# Rustdoc JSON extraction
# ---------------------------------------------------------------------------


def _doc_attr_args(text: str) -> str | None:
    text = text.strip()
    head = _DOC_ATTR_HEAD_RE.match(text)
    if head is None:
        return None
    tail = text[head.end() :]
    if not tail.endswith("]"):
        return None
    tail = tail[:-1].rstrip()
    return tail[:-1] if tail.endswith(")") else None


def _attr_text_is_doc_hidden(text: str) -> bool:
    stripped = _QUOTED_STR_RE.sub('""', text)
    args = _doc_attr_args(stripped)
    if args is not None and "hidden" in [p.strip() for p in args.split(",")]:
        return True
    return _HIR_DOC_HIDDEN_RE.search(stripped) is not None


def _is_doc_hidden(item: dict[str, Any]) -> bool:
    for attr in item.get("attrs") or ():
        if isinstance(attr, str) and (attr == "doc_hidden" or _attr_text_is_doc_hidden(attr)):
            return True
        if isinstance(attr, dict):
            other = attr.get("other")
            if isinstance(other, str) and _attr_text_is_doc_hidden(other):
                return True
            if "doc" in attr:
                val = attr["doc"]
                if (
                    val == "hidden"
                    or (isinstance(val, list) and "hidden" in val)
                    or (isinstance(val, dict) and val.get("hidden") is True)
                ):
                    return True
    return False


def _fmt_rust_resolved_path(rp: dict[str, Any]) -> str:
    name = str(rp.get("path") or rp.get("name") or "").split("::")[-1]
    args = rp.get("args")
    if isinstance(args, dict) and isinstance(args.get("angle_bracketed"), dict):
        ab = args["angle_bracketed"].get("args") or []
        rendered = [r for a in ab if isinstance(a, dict) and "type" in a and (r := _fmt_rust_type(a.get("type")))]
        if rendered:
            return f"{name}<{', '.join(rendered)}>"
    return name


def _fmt_rust_type(ty: object) -> str:
    if ty is None:
        return ""
    if not isinstance(ty, dict):
        return str(ty)
    simple = (
        ("primitive", str),
        ("generic", str),
        ("resolved_path", _fmt_rust_resolved_path),
        ("slice", lambda v: f"[{_fmt_rust_type(v)}]"),
        ("tuple", lambda v: f"({', '.join(_fmt_rust_type(t) for t in v)})"),
        ("array", lambda v: f"[{_fmt_rust_type(v.get('type'))}; {v.get('len', '_')}]"),
        ("borrowed_ref", lambda v: f"&{'mut ' if v.get('is_mutable') else ''}{_fmt_rust_type(v.get('type'))}"),
        ("raw_pointer", lambda v: f"*{'mut ' if v.get('is_mutable') else 'const '}{_fmt_rust_type(v.get('type'))}"),
    )
    for key, formatter in simple:
        if key in ty:
            return formatter(ty[key])
    return "..."


def _fmt_rust_fn_sig(name: str, fn_inner: dict[str, Any]) -> str:
    sig = fn_inner.get("sig") or {}
    inputs = [f"{pname}: {_fmt_rust_type(pty)}" for pname, pty in (sig.get("inputs") or [])]
    output = sig.get("output")
    ret = f" -> {_fmt_rust_type(output)}" if output else ""
    prefix = "pub async fn " if (fn_inner.get("header") or {}).get("is_async") else "pub fn "
    return f"{prefix}{name}({', '.join(inputs)}){ret}"


def _extract_rust_struct_members(struct_inner: dict[str, Any], index: dict[str, Any]) -> list[dict[str, Any]]:
    kind_obj = struct_inner.get("kind") or {}
    field_ids = (
        kind_obj["plain"].get("fields") or []
        if isinstance(kind_obj, dict) and isinstance(kind_obj.get("plain"), dict)
        else []
    )
    members: list[dict[str, Any]] = []
    for fid in field_ids:
        field = index.get(str(fid))
        if not field or field.get("visibility") != "public" or _is_doc_hidden(field):
            continue
        f_ty = _fmt_rust_type((field.get("inner") or {}).get("struct_field"))
        f_doc = _parse_rustdoc(field.get("docs"))
        members.append({
            "name": str(field.get("name") or ""),
            "kind": "field",
            "signature": f"pub {field.get('name')}: {f_ty}",
            "summary": f_doc["summary"],
        })
    return members


def _extract_rust_impl_methods(impl_ids: list[Any], index: dict[str, Any]) -> list[dict[str, Any]]:
    methods: list[dict[str, Any]] = []
    seen: set[str] = set()
    for raw_imp in impl_ids or ():
        imp = index.get(str(raw_imp))
        if not imp or _is_doc_hidden(imp):
            continue
        imp_inner = (imp.get("inner") or {}).get("impl") or {}
        if imp_inner.get("trait") is not None:
            continue
        for raw_member in imp_inner.get("items") or ():
            m_item = index.get(str(raw_member))
            if not m_item or m_item.get("visibility") != "public" or _is_doc_hidden(m_item):
                continue
            m_inner = m_item.get("inner") or {}
            m_name = str(m_item.get("name") or "")
            if "function" not in m_inner or not m_name or m_name in seen:
                continue
            seen.add(m_name)
            m_doc = _parse_rustdoc(m_item.get("docs"))
            entry: dict[str, Any] = {
                "name": m_name,
                "kind": "method",
                "signature": _fmt_rust_fn_sig(m_name, m_inner["function"]),
                "summary": m_doc["summary"],
            }
            _attach_doc_fields(entry, m_doc)
            methods.append(entry)
    return methods


def _rust_item_signature_and_members(
    name: str, inner: dict[str, Any], index: dict[str, Any]
) -> tuple[str, str, list[dict[str, Any]]] | None:
    if "struct" in inner:
        members = _extract_rust_struct_members(inner["struct"], index)
        members.extend(_extract_rust_impl_methods(inner["struct"].get("impls") or [], index))
        return "struct", f"pub struct {name}", members
    if "enum" in inner:
        members = [
            {
                "name": str(var.get("name") or ""),
                "kind": "variant",
                "signature": str(var.get("name") or ""),
                "summary": _parse_rustdoc(var.get("docs"))["summary"],
            }
            for vid in inner["enum"].get("variants") or ()
            if (var := index.get(str(vid))) and not _is_doc_hidden(var)
        ]
        members.extend(_extract_rust_impl_methods(inner["enum"].get("impls") or [], index))
        return "enum", f"pub enum {name}", members
    simple_kinds = {
        "trait": ("trait", f"pub trait {name}"),
        "function": ("function", _fmt_rust_fn_sig(name, inner["function"])) if "function" in inner else None,
        "type_alias": (
            ("type", f"pub type {name} = {_fmt_rust_type(inner['type_alias'].get('type'))}")
            if "type_alias" in inner
            else None
        ),
        "constant": (
            ("constant", f"pub const {name}: {_fmt_rust_type(inner['constant'].get('type'))}")
            if "constant" in inner
            else None
        ),
        "static": (
            ("constant", f"pub static {name}: {_fmt_rust_type(inner['static'].get('type'))}")
            if "static" in inner
            else None
        ),
    }
    for key, spec in simple_kinds.items():
        if key in inner and spec is not None:
            return spec[0], spec[1], []
    return None


def _rust_item_to_api(
    item: dict[str, Any], index: dict[str, Any], override_name: str | None = None
) -> dict[str, Any] | None:
    name = override_name or str(item.get("name") or "")
    if not name:
        return None
    spec = _rust_item_signature_and_members(name, item.get("inner") or {}, index)
    if spec is None:
        return None
    kind, sig, members = spec
    doc = _parse_rustdoc(item.get("docs"))
    api_item: dict[str, Any] = {
        "id": _anchor_id("rust", name),
        "name": name,
        "kind": kind,
        "signature": sig,
        "summary": doc["summary"],
    }
    _attach_doc_fields(api_item, doc)
    if members:
        api_item["members"] = members
    return api_item


class _RustdocWorkspace:
    """Lazy loader and cross-crate path resolver for nightly rustdoc JSON files."""

    def __init__(self, rustdoc_dir: Path) -> None:
        self.rustdoc_dir = rustdoc_dir
        self._crates: dict[str, tuple[dict[str, Any], dict[str, Any], dict[tuple[str, ...], str]] | None] = {}

    def load(self, crate_name: str) -> tuple[dict[str, Any], dict[str, Any], dict[tuple[str, ...], str]] | None:
        """Load one crate's ``(index, paths, path_to_id)`` tuple, cached by crate name."""
        key = crate_name.replace("-", "_")
        if key in self._crates:
            return self._crates[key]
        json_path = self.rustdoc_dir / f"{key}.json"
        if not json_path.is_file():
            self._crates[key] = None
            return None
        data = json.loads(json_path.read_text(encoding="utf-8"))
        index: dict[str, Any] = data.get("index") or {}
        paths: dict[str, Any] = data.get("paths") or {}
        path_to_id: dict[tuple[str, ...], str] = {}
        for item_id, entry in paths.items():
            if not isinstance(entry, dict) or entry.get("crate_id") != 0:
                continue
            item_path = entry.get("path")
            if isinstance(item_path, list) and item_path and str(item_id) in index:
                path_to_id[tuple(str(part) for part in item_path)] = str(item_id)
        root_id = str(data.get("root"))
        path_to_id.setdefault((key,), root_id)
        loaded = (index, paths, path_to_id)
        self._crates[key] = loaded
        return loaded

    def resolve(
        self,
        ext_crate_name: str,
        path_tuple: tuple[str, ...],
        _seen: set[tuple[str, tuple[str, ...]]] | None = None,
    ) -> tuple[str, dict[str, Any], dict[str, Any], str, dict[str, Any]] | None:
        """Resolve a cross-crate path tuple to ``(crate, index, paths, item_id, item)``."""
        seen = set() if _seen is None else _seen
        key = ext_crate_name.replace("-", "_")
        if (key, path_tuple) in seen:
            return None
        seen.add((key, path_tuple))
        loaded = self.load(key)
        if loaded is None:
            return None
        index, paths, path_to_id = loaded
        local_id = path_to_id.get(path_tuple)
        if local_id is not None and (item := index.get(local_id)) is not None:
            return key, index, paths, local_id, item
        for candidate_id, entry in paths.items():
            if not isinstance(entry, dict):
                continue
            c_path = tuple(str(part) for part in (entry.get("path") or ()))
            if c_path != path_tuple:
                continue
            if candidate_id in index:
                return key, index, paths, candidate_id, index[candidate_id]
            if c_path and c_path[0] != key:
                return self.resolve(c_path[0], c_path, seen)
        return None


def _merge_rust_module(target: dict[str, Any], incoming: dict[str, Any]) -> None:
    """Merge items from a re-exported module into an existing module entry without duplicates."""
    seen = {item["name"] for item in target.get("items", [])}
    for entry in incoming.get("items", []):
        if entry["name"] not in seen:
            seen.add(entry["name"])
            target.setdefault("items", []).append(entry)
    target["items"].sort(key=_item_sort_key)
    if not target.get("summary") and incoming.get("summary"):
        target["summary"] = incoming["summary"]
    if not target.get("description") and incoming.get("description"):
        target["description"] = incoming["description"]


class _RustdocWalker:
    """Walk public, non-hidden rustdoc modules and ``pub use`` re-exports."""

    def __init__(
        self,
        index: dict[str, Any],
        import_root: str,
        *,
        crate_name: str = "",
        paths: dict[str, Any] | None = None,
        workspace: _RustdocWorkspace | None = None,
    ) -> None:
        self.index = index
        self.import_root = import_root
        self.crate_name = crate_name.replace("-", "_")
        self.paths = paths or {}
        self.workspace = workspace
        self.modules: dict[str, dict[str, Any]] = {}
        self.visited: set[tuple[str, str]] = set()

    def _resolve_target(
        self,
        target_id: Any,
        crate_name: str,
        index: dict[str, Any],
        paths: dict[str, Any],
    ) -> tuple[str, dict[str, Any], dict[str, Any], str, dict[str, Any]] | None:
        if target_id is None:
            return None
        tid = str(target_id)
        local = index.get(tid)
        if local is not None:
            return crate_name, index, paths, tid, local
        if self.workspace is None:
            return None
        path_entry = paths.get(tid)
        if not isinstance(path_entry, dict):
            return None
        path_parts = tuple(str(part) for part in (path_entry.get("path") or ()))
        if not path_parts:
            return None
        return self.workspace.resolve(path_parts[0], path_parts)

    def _store_submodule(self, mod_key: str, data: dict[str, Any]) -> None:
        existing = self.modules.get(mod_key)
        if existing is None:
            self.modules[mod_key] = data
        else:
            _merge_rust_module(existing, data)

    def _visit_use(
        self,
        use_inner: dict[str, Any],
        path_parts: list[str],
        items: list[dict[str, Any]],
        seen: set[str],
        *,
        crate_name: str,
        index: dict[str, Any],
        paths: dict[str, Any],
    ) -> None:
        resolved = self._resolve_target(use_inner.get("id"), crate_name, index, paths)
        if resolved is None:
            return
        t_crate, t_index, t_paths, t_id, target = resolved
        if target.get("visibility") != "public" or _is_doc_hidden(target):
            return
        t_inner = target.get("inner") or {}
        if use_inner.get("is_glob") and "module" in t_inner:
            glob_mod = self.walk_mod(
                t_id,
                path_parts,
                crate_name=t_crate,
                index=t_index,
                paths=t_paths,
            )
            for entry in glob_mod.get("items", []):
                if entry["name"] not in seen:
                    seen.add(entry["name"])
                    items.append(entry)
            return
        if "module" in t_inner:
            sub_name = str(use_inner.get("name") or target.get("name") or "")
            if sub_name and not t_inner["module"].get("is_stripped"):
                sub_parts = [*path_parts, sub_name]
                self._store_submodule(
                    "/".join(sub_parts),
                    self.walk_mod(t_id, sub_parts, crate_name=t_crate, index=t_index, paths=t_paths),
                )
            return
        alias = str(use_inner.get("name") or target.get("name") or "")
        if alias and alias not in seen and (api := _rust_item_to_api(target, t_index, override_name=alias)) is not None:
            seen.add(alias)
            items.append(api)

    def walk_mod(
        self,
        mod_id: str,
        path_parts: list[str],
        *,
        crate_name: str | None = None,
        index: dict[str, Any] | None = None,
        paths: dict[str, Any] | None = None,
    ) -> dict[str, Any]:
        c_name = self.crate_name if crate_name is None else crate_name
        c_index = self.index if index is None else index
        c_paths = self.paths if paths is None else paths
        key = "/".join(path_parts)
        visit_key = (c_name, mod_id)
        if visit_key in self.visited:
            return self.modules.get(
                key, {"import_path": self.import_root, "summary": "", "description": "", "items": []}
            )
        self.visited.add(visit_key)
        mod_item = c_index.get(mod_id) or {}
        m_summary, m_desc = _split_summary(_clean_doc(mod_item.get("docs")))
        items: list[dict[str, Any]] = []
        seen_items: set[str] = set()
        for raw_child in ((mod_item.get("inner") or {}).get("module") or {}).get("items") or ():
            child = c_index.get(str(raw_child))
            if not child or child.get("visibility") != "public" or _is_doc_hidden(child):
                continue
            c_inner = child.get("inner") or {}
            if "use" in c_inner:
                self._visit_use(
                    c_inner["use"],
                    path_parts,
                    items,
                    seen_items,
                    crate_name=c_name,
                    index=c_index,
                    paths=c_paths,
                )
            elif "module" in c_inner:
                sub_name = str(child.get("name") or "")
                if sub_name and not c_inner["module"].get("is_stripped"):
                    sub_parts = [*path_parts, sub_name]
                    self._store_submodule(
                        "/".join(sub_parts),
                        self.walk_mod(str(raw_child), sub_parts, crate_name=c_name, index=c_index, paths=c_paths),
                    )
            elif (api := _rust_item_to_api(child, c_index)) is not None and api["name"] not in seen_items:
                seen_items.add(api["name"])
                items.append(api)
        items.sort(key=_item_sort_key)
        return {
            "import_path": self.import_root + ("::" + "::".join(path_parts) if path_parts else ""),
            "summary": m_summary,
            "description": m_desc,
            "items": items,
        }


def _extract_rustdoc_crate(
    json_path: Path,
    import_root: str,
    *,
    workspace: _RustdocWorkspace | None = None,
) -> dict[str, Any] | None:
    """Extract public modules and items from one nightly rustdoc JSON file."""
    if not json_path.is_file():
        return None
    data = json.loads(json_path.read_text(encoding="utf-8"))
    index = data.get("index") or {}
    paths = data.get("paths") or {}
    root_id = str(data.get("root"))
    root_item = index.get(root_id)
    if not isinstance(root_item, dict):
        return None
    crate_name = json_path.stem
    ws = _RustdocWorkspace(json_path.parent) if workspace is None else workspace
    walker = _RustdocWalker(index, import_root, crate_name=crate_name, paths=paths, workspace=ws)
    root_data = walker.walk_mod(root_id, [])
    root_summary, root_desc = _split_summary(_clean_doc(root_item.get("docs")))
    root_data["summary"] = root_summary or root_data["summary"]
    root_data["description"] = root_desc or root_data["description"]
    return {"root": root_data, "modules": walker.modules}


# ---------------------------------------------------------------------------
# WASM extractor bridge & parity assembly
# ---------------------------------------------------------------------------


def extract_wasm_api(wasm_dir: Path) -> dict[str, Any]:
    """Run ``extract_wasm_api.mjs`` using Node (zero npm dependencies)."""
    node = shutil.which("node")
    script = Path(__file__).resolve().parent / "extract_wasm_api.mjs"
    if not node or not script.is_file():
        return {"wasm_complete": False, "namespaces": {}, "wire_types": {}}
    completed = subprocess.run(
        [node, str(script), "--wasm-dir", str(wasm_dir)],
        capture_output=True,
        text=True,
        check=True,
    )
    return json.loads(completed.stdout)


def _normalize_wasm_module_path(ns_key: str, domain: str) -> str:
    if ns_key == domain:
        return ""
    rest = ns_key.removeprefix(f"{domain}.") if ns_key.startswith(f"{domain}.") else ns_key
    return "/".join(_camel_to_snake(part) for part in rest.split("."))


def _link_twins(rust_mod: dict | None, py_mod: dict | None, wasm_mod: dict | None) -> None:
    rust_map = {item["name"]: item for item in (rust_mod or {}).get("items", [])}
    py_map = {item["name"]: item for item in (py_mod or {}).get("items", [])}
    wasm_exact = {item["name"]: item for item in (wasm_mod or {}).get("items", [])}
    wasm_snake = {_camel_to_snake(item["name"]): item for item in (wasm_mod or {}).get("items", [])}

    for source_map, others in ((py_map, (("rust", rust_map),)), (rust_map, (("python", py_map),))):
        for name, item in source_map.items():
            twins = {lang: name for lang, omap in others if name in omap}
            if name in wasm_exact:
                twins["wasm"] = name
            elif name in wasm_snake:
                twins["wasm"] = wasm_snake[name]["name"]
            if twins:
                item["twins"] = twins

    for name, item in wasm_exact.items():
        snake = _camel_to_snake(name)
        twins = {}
        if name in rust_map or snake in rust_map:
            twins["rust"] = name if name in rust_map else snake
        if name in py_map or snake in py_map:
            twins["python"] = name if name in py_map else snake
        if twins:
            item["twins"] = twins


def _record_routes(
    routes: dict[str, str],
    url: str,
    rust_mod: dict | None,
    py_mod: dict | None,
    wasm_mod: dict | None,
) -> None:
    for lang, mod in (("rust", rust_mod), ("python", py_mod), ("wasm", wasm_mod)):
        if not mod:
            continue
        imp = mod.get("import_path", "")
        sep = "::" if lang == "rust" else "."
        for item in mod.get("items", []):
            routes.setdefault(f"{imp}{sep}{item['name']}", f"{url}#{item['id']}")


def _project_wasm_module(
    r_mod: dict[str, Any] | None,
    p_mod: dict[str, Any] | None,
    parity: dict[str, Any] | None,
    wasm_namespaces: dict[str, dict[str, Any]],
) -> dict[str, Any] | None:
    """Project matching items from a flattened parent WASM namespace onto a submodule."""
    if not parity:
        return None
    parent_ns = parity.get("js")
    if not isinstance(parent_ns, str) or parent_ns not in wasm_namespaces:
        return None
    candidate_names: set[str] = set()
    for mod in (r_mod, p_mod):
        for item in (mod or {}).get("items", []):
            name = item.get("name", "")
            if name:
                candidate_names.add(name)
                candidate_names.add(_camel_to_snake(name))
    if not candidate_names:
        return None
    matched = [
        item
        for item in wasm_namespaces[parent_ns].get("items", [])
        if item["name"] in candidate_names or _camel_to_snake(item["name"]) in candidate_names
    ]
    if not matched:
        return None
    return {
        "import_path": parent_ns,
        "summary": "",
        "description": "",
        "items": matched,
        "projected": True,
    }


def _placeholder_rust_data(crate_meta: dict[str, Any], rust_import: str) -> dict[str, Any]:
    rust_lib = crate_meta.get("rust_lib")
    summary, desc = _split_summary(_extract_rust_lib_doc(REPO / rust_lib) if rust_lib else "")
    modules = {
        mod_name: {
            "import_path": f"{rust_import}::{mod_name}",
            "summary": str(mod_meta.get("note") or ""),
            "description": "",
            "items": [],
        }
        for mod_name, mod_meta in (crate_meta.get("modules") or {}).items()
        if isinstance(mod_meta, dict) and mod_meta.get("status") == "exists"
    }
    return {
        "root": {"import_path": rust_import, "summary": summary, "description": desc, "items": []},
        "modules": modules,
    }


def _build_domain_record(
    domain: str,
    crate_meta: dict[str, Any],
    py_data: dict[str, Any] | None,
    rust_data: dict[str, Any] | None,
    wasm_namespaces: dict[str, dict[str, Any]],
    parity_modules: dict[str, dict[str, Any]],
    extra_rust_modules: dict[str, dict[str, Any]] | None = None,
) -> tuple[dict[str, Any], dict[str, str]]:
    rust_crate = crate_meta.get("rust_crate")
    python_package = crate_meta.get("python_package") or f"finstack_quant.{domain}"
    rust_import = f"finstack_quant::{domain}" if (rust_crate or rust_data is not None) else None
    if rust_data is None and rust_import:
        rust_data = _placeholder_rust_data(crate_meta, rust_import)
    if rust_data and extra_rust_modules:
        for mod_path, mod_val in extra_rust_modules.items():
            rust_data["modules"].setdefault(mod_path, mod_val)

    wasm_by_mod = {
        _normalize_wasm_module_path(ns_key, domain): {
            "import_path": ns_key,
            "summary": ns_val.get("summary", ""),
            "description": ns_val.get("description", ""),
            "items": ns_val.get("items", []),
        }
        for ns_key, ns_val in wasm_namespaces.items()
        if ns_key == domain or ns_key.startswith(f"{domain}.")
    }
    py_root, rust_root, wasm_root = (py_data or {}).get("root"), (rust_data or {}).get("root"), wasm_by_mod.get("")
    _link_twins(rust_root, py_root, wasm_root)
    symbol_routes: dict[str, str] = {}
    _record_routes(symbol_routes, f"/reference/{domain}", rust_root, py_root, wasm_root)

    all_mod_paths = sorted(
        set((py_data or {}).get("modules", {}))
        | set((rust_data or {}).get("modules", {}))
        | {k for k in wasm_by_mod if k}
    )
    modules_out: list[dict[str, Any]] = []
    for mod_path in all_mod_paths:
        r_mod = (rust_data or {}).get("modules", {}).get(mod_path)
        p_mod = (py_data or {}).get("modules", {}).get(mod_path)
        parity = parity_modules.get(f"{python_package}.{mod_path.replace('/', '.')}")
        w_mod = wasm_by_mod.get(mod_path)
        if w_mod is None:
            w_mod = _project_wasm_module(r_mod, p_mod, parity, wasm_namespaces)
        _link_twins(r_mod, p_mod, w_mod)
        _record_routes(symbol_routes, f"/reference/{domain}/{mod_path}", r_mod, p_mod, w_mod)
        entry: dict[str, Any] = {
            "path": mod_path,
            "title": mod_path.replace("/", "."),
            "summary": (p_mod or {}).get("summary")
            or (w_mod or {}).get("summary")
            or (r_mod or {}).get("summary")
            or "",
            "languages": [
                lang for lang, mod in (("rust", r_mod), ("python", p_mod), ("wasm", w_mod)) if mod is not None
            ],
            "rust": r_mod,
            "python": p_mod,
            "wasm": w_mod,
        }
        if parity:
            entry["parity"] = {k: parity[k] for k in ("js", "types", "constructors", "excluded") if k in parity}
        modules_out.append(entry)

    domain_langs = sorted(
        {
            *(["rust"] if (rust_crate or rust_data is not None) else []),
            *(["python"] if py_data is not None else []),
            *(["wasm"] if wasm_by_mod else []),
        },
        key=_LANG_ORDER.index,
    )
    domain_doc: dict[str, Any] = {
        "id": domain,
        "title": DOMAIN_TITLES.get(domain, domain.replace("_", " ").title()),
        "summary": (py_root or {}).get("summary")
        or (wasm_root or {}).get("summary")
        or (rust_root or {}).get("summary")
        or f"API reference for the {domain} domain.",
        "description": (rust_root or {}).get("description")
        or (py_root or {}).get("description")
        or (wasm_root or {}).get("description")
        or "",
        "rust_crate": rust_crate,
        "rust_import": rust_import,
        "python_package": python_package,
        "wasm_namespace": domain if domain in wasm_namespaces else None,
        "languages": domain_langs,
        "root": {"rust": rust_root, "python": py_root, "wasm": wasm_root},
        "modules": modules_out,
    }
    return domain_doc, symbol_routes


def _extract_rust_umbrella_domains(
    rustdoc_dir: Path,
    workspace: _RustdocWorkspace,
) -> dict[str, dict[str, Any]] | None:
    """Auto-discover every public Rust domain and submodule from ``finstack_quant.json``."""
    umbrella_path = rustdoc_dir / "finstack_quant.json"
    if not umbrella_path.is_file():
        return None
    data = json.loads(umbrella_path.read_text(encoding="utf-8"))
    index = data.get("index") or {}
    paths = data.get("paths") or {}
    root_id = str(data.get("root"))
    if not isinstance(index.get(root_id), dict):
        return None
    walker = _RustdocWalker(index, "finstack_quant", crate_name="finstack_quant", paths=paths, workspace=workspace)
    walker.walk_mod(root_id, [])
    domains: dict[str, dict[str, Any]] = {}
    top_keys = sorted(key for key in walker.modules if "/" not in key)
    for domain in top_keys:
        prefix = f"{domain}/"
        submodules = {key.removeprefix(prefix): val for key, val in walker.modules.items() if key.startswith(prefix)}
        domains[domain] = {"root": walker.modules[domain], "modules": submodules}
    return domains


def _load_rust_domains(
    ordered_domains: list[str],
    crates_meta: dict[str, dict[str, Any]],
    rustdoc_dir: Path,
    umbrella_domains: dict[str, dict[str, Any]] | None = None,
) -> tuple[dict[str, dict[str, Any] | None], dict[str, dict[str, Any]], bool]:
    workspace = _RustdocWorkspace(rustdoc_dir)
    if umbrella_domains is not None:
        expected_rust = {k.split(".")[0] for k, v in crates_meta.items() if isinstance(v, dict) and v.get("rust_crate")}
        covered = expected_rust.issubset(umbrella_domains.keys())
        return dict(umbrella_domains), {}, bool(umbrella_domains) and covered

    rust_expected = 0
    rust_present = 0
    rust_by_domain: dict[str, dict[str, Any] | None] = {}
    for domain in ordered_domains:
        rust_crate = crates_meta.get(domain, {}).get("rust_crate")
        if not rust_crate:
            rust_by_domain[domain] = None
            continue
        rust_expected += 1
        extracted = _extract_rustdoc_crate(
            rustdoc_dir / f"{rust_crate.replace('-', '_')}.json",
            f"finstack_quant::{domain}",
            workspace=workspace,
        )
        rust_present += int(extracted is not None)
        rust_by_domain[domain] = extracted

    factor_extra: dict[str, dict[str, Any]] = {}
    factor_crate = crates_meta.get("models.factor", {}).get("rust_crate")
    if factor_crate:
        rust_expected += 1
        factor_extracted = _extract_rustdoc_crate(
            rustdoc_dir / f"{factor_crate.replace('-', '_')}.json",
            "finstack_quant::models::factor",
            workspace=workspace,
        )
        if factor_extracted is not None:
            rust_present += 1
            factor_extra["factor"] = factor_extracted["root"]
            factor_extra.update({f"factor/{sub}": val for sub, val in factor_extracted["modules"].items()})

    return rust_by_domain, factor_extra, (rust_expected > 0 and rust_present == rust_expected)


def _domain_summary(domain_doc: dict[str, Any]) -> dict[str, Any]:
    counts = {
        lang: len(((domain_doc["root"][lang] or {}).get("items")) or [])
        + sum(
            len(((m[lang] or {}).get("items")) or [])
            for m in domain_doc["modules"]
            if not (m[lang] or {}).get("projected")
        )
        for lang in _LANG_ORDER
    }
    return {
        "id": domain_doc["id"],
        "title": domain_doc["title"],
        "summary": domain_doc["summary"],
        "rust_crate": domain_doc["rust_crate"],
        "rust_import": domain_doc["rust_import"],
        "python_package": domain_doc["python_package"],
        "wasm_namespace": domain_doc["wasm_namespace"],
        "languages": domain_doc["languages"],
        "counts": counts,
        "modules": [
            {
                "path": m["path"],
                "title": m["title"],
                "summary": m["summary"],
                "languages": m["languages"],
                "counts": {lang: len(((m[lang] or {}).get("items")) or []) for lang in _LANG_ORDER},
            }
            for m in domain_doc["modules"]
        ],
    }


def build_api_docs(
    *,
    rustdoc_dir: Path | None = None,
    wasm_dir: Path | None = None,
    output_dir: Path | None = None,
    require_complete: bool = False,
) -> dict[str, Any]:
    """Build unified API docs JSON files and return the generated index payload."""
    rustdoc_dir = REPO / "target" / "rustdoc-json" / "doc" if rustdoc_dir is None else rustdoc_dir
    wasm_dir = REPO / "finstack-quant-wasm" if wasm_dir is None else wasm_dir
    output_dir = BUILD / "api" if output_dir is None else output_dir

    contract = tomllib.loads((REPO / "finstack-quant-py" / "parity_contract.toml").read_text(encoding="utf-8"))
    crates_meta: dict[str, dict[str, Any]] = contract.get("crates", {})
    parity_modules: dict[str, dict[str, Any]] = contract.get("parity", {}).get("modules", {})
    py_domains = extract_python_api(REPO / "finstack-quant-py" / "finstack_quant")
    wasm_payload = extract_wasm_api(wasm_dir)
    wasm_namespaces: dict[str, dict[str, Any]] = wasm_payload.get("namespaces", {})
    wasm_complete = bool(wasm_payload.get("wasm_complete"))

    workspace = _RustdocWorkspace(rustdoc_dir)
    umbrella_domains = _extract_rust_umbrella_domains(rustdoc_dir, workspace)
    ordered_domains = sorted({
        *(umbrella_domains or {}),
        *py_domains.keys(),
        *(ns.split(".")[0] for ns in wasm_namespaces),
        *(k for k in crates_meta if "." not in k),
    })
    rust_by_domain, factor_extra, rust_complete = _load_rust_domains(
        ordered_domains, crates_meta, rustdoc_dir, umbrella_domains=umbrella_domains
    )
    python_complete = bool(py_domains)

    if require_complete and not (rust_complete and python_complete and wasm_complete):
        missing = [
            msg
            for ok, msg in (
                (rust_complete, f"rustdoc JSON under {rustdoc_dir}"),
                (python_complete, "Python .pyi stubs"),
                (wasm_complete, f"WASM declarations ({wasm_dir / 'pkg' / 'finstack_quant_wasm.d.ts'})"),
            )
            if not ok
        ]
        raise RuntimeError("Incomplete API documentation sources: " + ", ".join(missing))

    domains_dir = output_dir / "domains"
    domains_dir.mkdir(parents=True, exist_ok=True)
    index_domains: list[dict[str, Any]] = []
    symbol_routes: dict[str, str] = {}
    written_files: set[str] = set()
    for domain in ordered_domains:
        meta = crates_meta.get(domain, {})
        domain_doc, routes = _build_domain_record(
            domain,
            meta,
            py_domains.get(domain),
            rust_by_domain.get(domain),
            wasm_namespaces,
            parity_modules,
            extra_rust_modules=factor_extra if domain == "models" else None,
        )
        symbol_routes.update(routes)
        out_file = domains_dir / f"{domain}.json"
        write_json(out_file, domain_doc)
        written_files.add(out_file.name)
        index_domains.append(_domain_summary(domain_doc))

    for stale in domains_dir.glob("*.json"):
        if stale.name not in written_files:
            stale.unlink()

    index_payload = {
        "generated_utc": datetime.now(UTC).isoformat(),
        "rust_complete": rust_complete,
        "python_complete": python_complete,
        "wasm_complete": wasm_complete,
        "domains": index_domains,
        "symbol_routes": dict(sorted(symbol_routes.items())),
    }
    write_json(output_dir / "index.json", index_payload)
    return index_payload


def main() -> int:
    """Build docs-site/.build/api JSON files for Rust, Python, and WASM."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--rustdoc-dir",
        type=Path,
        default=REPO / "target" / "rustdoc-json" / "doc",
        help="Directory containing nightly rustdoc JSON files",
    )
    parser.add_argument(
        "--wasm-dir",
        type=Path,
        default=REPO / "finstack-quant-wasm",
        help="Path to the finstack-quant-wasm package directory",
    )
    parser.add_argument(
        "--require-complete",
        action="store_true",
        help="Fail unless full Rust, Python, and WASM declaration sources are present",
    )
    args = parser.parse_args()
    try:
        payload = build_api_docs(
            rustdoc_dir=args.rustdoc_dir, wasm_dir=args.wasm_dir, require_complete=args.require_complete
        )
    except (RuntimeError, OSError, subprocess.CalledProcessError, ValueError) as error:
        print(error, file=sys.stderr)
        return 1
    print(
        f"API docs built: {len(payload['domains'])} domains, {len(payload['symbol_routes'])} symbol routes "
        f"(rust_complete={payload['rust_complete']}, python_complete={payload['python_complete']}, wasm_complete={payload['wasm_complete']})"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
