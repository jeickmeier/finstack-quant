"""Enforce substantive input documentation on exported Rust callables.

The Rust compiler's ``missing_docs`` lint establishes that public items have a
doc comment, but it cannot prove that callers know how to supply every input.
This checker generates shared rustdoc JSON (``--document-private-items
--document-hidden-items``) in a single workspace ``cargo +nightly doc --no-deps
--lib`` pass inside an isolated target directory (``target/rustdoc-json`` by
default, shared identically with ``scripts/checks/check_single_path.py`` in ``mise run
rust-doc`` while keeping the default ``target/`` warm) and filters to publicly
reachable, non-``#[doc(hidden)]`` callables with non-``self`` inputs. Each must
provide a ``# Arguments`` section containing a non-trivial Markdown-list entry
for every input.

Rustdoc JSON requires a nightly Rust toolchain. ``mise.toml`` provisions
``nightly`` alongside the active 1.97.1 toolchain; install with ``mise install``
or ``rustup toolchain install nightly --profile minimal``.

Run ``python3 scripts/checks/check_public_api_input_docs.py --help`` for focused
package checks. ``mise run rust-doc`` runs the full workspace gate.
"""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
from typing import Any

REPO_ROOT = Path(__file__).resolve().parents[2]
RUSTDOC_JSON_FLAGS = "-Z unstable-options --output-format json --document-private-items --document-hidden-items"
ARGUMENTS_HEADING_RE = re.compile(r"(?mi)^# Arguments\s*$")
GENERIC_DESCRIPTION_RE = re.compile(
    r"^(?:(?:the )?(?:input|parameter|value)(?: (?:value|parameter|to use|for the operation))?"
    r"|.+ supplied by (?:the )?caller for this operation)[.!]?$",
    re.IGNORECASE,
)
QUOTED_STR_RE = re.compile(r'"(?:[^"\\]|\\.)*"')
DOC_ATTR_HEAD_RE = re.compile(r"#\s*(?:!\s*)?\[\s*doc\s*\(")
HIR_DOC_HIDDEN_RE = re.compile(r"\bDocHidden\b|\bDoc\s*\([^)]*\bHidden\b")


class DocumentationError:
    """A missing or insufficient input-documentation entry."""

    def __init__(self, package: str, path: str, line: int, symbol: str, message: str) -> None:
        """Create a diagnostic tied to one exported callable."""
        self.package = package
        self.path = path
        self.line = line
        self.symbol = symbol
        self.message = message

    def format(self) -> str:
        """Render the diagnostic in a compiler-style format."""
        return f"{self.path}:{self.line}: {self.package}::{self.symbol}: {self.message}"


def parse_args(argv: list[str]) -> argparse.Namespace:
    """Parse package-selection and build-control options."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "-p",
        "--package",
        action="append",
        dest="packages",
        help="Check one Cargo package; repeat to check several. Defaults to every workspace library package.",
    )
    parser.add_argument(
        "--skip-build",
        action="store_true",
        help="Reuse existing rustdoc JSON in --doc-dir (or target/rustdoc-json/doc) instead of invoking cargo +nightly doc.",
    )
    parser.add_argument(
        "--doc-dir",
        type=Path,
        default=None,
        help="Directory containing <rustdoc_stem>.json files (defaults to <target>/rustdoc-json/doc).",
    )
    parser.add_argument(
        "--max-errors",
        type=int,
        default=200,
        help="Maximum diagnostics to print before showing a summary (default: 200).",
    )
    return parser.parse_args(argv)


def cargo_metadata() -> dict[str, Any]:
    """Load workspace package metadata from Cargo."""
    completed = subprocess.run(  # noqa: S603 -- fixed Cargo subcommand; no shell is used.
        [cargo_executable(), "metadata", "--no-deps", "--format-version", "1"],
        cwd=REPO_ROOT,
        check=True,
        stdout=subprocess.PIPE,
        text=True,
    )
    return json.loads(completed.stdout)


def cargo_executable() -> str:
    """Resolve Cargo to an absolute executable path for controlled subprocess calls."""
    cargo = shutil.which("cargo")
    if cargo is None:
        raise RuntimeError("cargo is required to check public API documentation")
    return cargo


def resolve_target_dir(metadata: dict[str, Any]) -> Path:
    """Honor caller's CARGO_TARGET_DIR; otherwise isolate nightly docs under <target>/rustdoc-json."""
    if os.environ.get("CARGO_TARGET_DIR"):
        return Path(metadata["target_directory"])
    return Path(metadata["target_directory"]) / "rustdoc-json"


def ensure_nightly_toolchain() -> None:
    """Require a nightly rustc toolchain for rustdoc JSON generation."""
    rustup = shutil.which("rustup")
    if rustup is None:
        raise RuntimeError(
            "rustup is required to check public API documentation (rustdoc JSON requires a nightly toolchain)"
        )
    probe = subprocess.run(  # noqa: S603 -- fixed rustup invocation; no shell is used.
        [rustup, "run", "nightly", "rustc", "--version"],
        cwd=REPO_ROOT,
        check=False,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
        text=True,
    )
    if probe.returncode == 0:
        return
    detail = (probe.stderr or "").strip()
    hint = (
        "Install with `rustup toolchain install nightly --profile minimal`, "
        "or run `mise install` (mise.toml provisions nightly for rust-doc)."
    )
    if detail:
        raise RuntimeError(f"nightly Rust toolchain is required for rustdoc JSON: {detail}\n{hint}")
    raise RuntimeError(f"nightly Rust toolchain is required for rustdoc JSON.\n{hint}")


def workspace_libraries(metadata: dict[str, Any], requested: list[str] | None) -> list[tuple[str, str]]:
    """Return package names and rustdoc JSON stems for selected workspace libraries."""
    workspace_members = set(metadata["workspace_members"])
    libraries: list[tuple[str, str]] = []

    for package in metadata["packages"]:
        if package["id"] not in workspace_members:
            continue
        library_targets = [target for target in package["targets"] if "lib" in target["kind"]]
        if not library_targets:
            continue
        if requested is not None and package["name"] not in requested:
            continue
        libraries.append((package["name"], library_targets[0]["name"]))

    missing = set(requested or ()) - {package for package, _ in libraries}
    if missing:
        names = ", ".join(sorted(missing))
        raise ValueError(f"requested package is not a workspace library: {names}")
    return sorted(libraries)


def non_library_workspace_packages(metadata: dict[str, Any]) -> list[str]:
    """Return workspace member package names that do not define a ``[lib]`` target."""
    workspace_members = set(metadata["workspace_members"])
    excluded: list[str] = []
    for package in metadata["packages"]:
        if package["id"] not in workspace_members:
            continue
        if not any("lib" in target["kind"] for target in package["targets"]):
            excluded.append(package["name"])
    return sorted(excluded)


def build_rustdoc_json(
    metadata: dict[str, Any],
    libraries: list[tuple[str, str]],
    requested: list[str] | None,
    target_dir: Path,
) -> None:
    """Generate rustdoc JSON for all selected packages in a single nightly Cargo pass."""
    env = {
        key: value for key, value in os.environ.items() if key not in {"RUSTUP_TOOLCHAIN", "CARGO_ENCODED_RUSTDOCFLAGS"}
    }
    env["CARGO_TARGET_DIR"] = str(target_dir)
    env["RUSTDOCFLAGS"] = RUSTDOC_JSON_FLAGS

    cmd = [cargo_executable(), "+nightly", "doc", "--no-deps", "--lib"]
    if requested is None:
        cmd.append("--workspace")
        for excluded in non_library_workspace_packages(metadata):
            cmd.extend(["--exclude", excluded])
    else:
        for package, _ in libraries:
            cmd.extend(["-p", package])

    subprocess.run(  # noqa: S603 -- package names constrained to Cargo workspace metadata.
        cmd,
        cwd=REPO_ROOT,
        check=True,
        env=env,
    )


def argument_names(item: dict[str, Any]) -> list[str]:
    """Return caller-supplied argument names from one rustdoc function item."""
    inputs = item["inner"]["function"]["sig"]["inputs"]
    return [name for name, _ in inputs if name and name != "self"]


def argument_section(docs: str) -> str | None:
    """Extract the Arguments section up to the next same-level heading."""
    match = ARGUMENTS_HEADING_RE.search(docs)
    if match is None:
        return None
    remainder = docs[match.end() :]
    next_heading = re.search(r"(?m)^# (?!Arguments\s*$)", remainder)
    return remainder if next_heading is None else remainder[: next_heading.start()]


def parameter_description(section: str, parameter: str) -> str | None:
    """Return the list-item text for one exact parameter name, if present."""
    escaped = re.escape(parameter)
    pattern = re.compile(rf"(?ms)^\s*[-*]\s+`{escaped}`\s*(?:[-—:]\s+)(.+?)(?=^\s*[-*]\s+`|^#|\Z)")
    match = pattern.search(section)
    if match is None:
        return None
    return " ".join(match.group(1).split())


def is_substantive(description: str) -> bool:
    """Reject empty, tautological, and implausibly short parameter descriptions."""
    plain_text = re.sub(r"[`*_\[\]()]", "", description).strip()
    return len(plain_text) >= 16 and GENERIC_DESCRIPTION_RE.fullmatch(plain_text) is None


def _top_level_comma_parts(inner: str) -> list[str]:
    """Split a Rust meta-item list on commas at nesting depth 0."""
    parts: list[str] = []
    depth = 0
    start = 0
    for idx, ch in enumerate(inner):
        if ch in "([{":
            depth += 1
        elif ch in ")]}":
            depth = max(0, depth - 1)
        elif ch == "," and depth == 0:
            parts.append(inner[start:idx].strip())
            start = idx + 1
    parts.append(inner[start:].strip())
    return parts


def _attr_text_is_doc_hidden(text: str) -> bool:
    """Return True if a rendered Rust attribute string represents ``#[doc(hidden)]``."""
    stripped = QUOTED_STR_RE.sub('""', text)
    args = _doc_attr_args(stripped)
    if args is not None:
        return any(part == "hidden" for part in _top_level_comma_parts(args))
    return HIR_DOC_HIDDEN_RE.search(stripped) is not None


def _doc_attr_args(text: str) -> str | None:
    """Return the argument list of a whole ``#[doc(...)]`` attribute, or None for any other text."""
    text = text.strip()
    head = DOC_ATTR_HEAD_RE.match(text)
    if head is None:
        return None
    tail = text[head.end() :]
    if not tail.endswith("]"):
        return None
    tail = tail[:-1].rstrip()
    return tail[:-1] if tail.endswith(")") else None


def is_doc_hidden(item: dict[str, Any]) -> bool:
    """Return True when a rustdoc JSON item carries ``#[doc(hidden)]``."""
    for attr in item.get("attrs") or ():
        if isinstance(attr, str):
            if attr == "doc_hidden" or _attr_text_is_doc_hidden(attr):
                return True
        elif isinstance(attr, dict):
            other = attr.get("other")
            if isinstance(other, str) and _attr_text_is_doc_hidden(other):
                return True
            if "doc" in attr:
                doc_val = attr["doc"]
                if (
                    doc_val == "hidden"
                    or (isinstance(doc_val, list) and "hidden" in doc_val)
                    or (isinstance(doc_val, dict) and doc_val.get("hidden") is True)
                ):
                    return True
    return False


def _is_public_local_ref(ref_obj: object, index: dict[str, Any], module_reachable: set[str]) -> bool:
    """Return True unless ``ref_obj`` names a local crate item outside ``module_reachable``."""
    if not isinstance(ref_obj, dict):
        return True
    ref_id = ref_obj.get("id")
    if ref_id is None:
        return True
    ref_key = str(ref_id)
    target = index.get(ref_key)
    if target is None or target.get("crate_id") != 0:
        return True
    return ref_key in module_reachable


def _for_type_is_public_local(for_ty: object, index: dict[str, Any], module_reachable: set[str]) -> bool:
    """Return True unless an ``impl`` target type names an unreachable local item."""
    if not isinstance(for_ty, dict):
        return True
    resolved = for_ty.get("resolved_path")
    if isinstance(resolved, dict):
        return _is_public_local_ref(resolved, index, module_reachable)
    borrowed = for_ty.get("borrowed_ref")
    if isinstance(borrowed, dict):
        return _for_type_is_public_local(borrowed.get("type"), index, module_reachable)
    return True


def _collect_module_reachable(index: dict[str, Any], root_id: str) -> tuple[set[str], set[str]]:
    """Walk public, non-hidden modules and ``pub use`` re-exports from ``root_id``."""
    module_reachable: set[str] = {root_id}
    reachable_uses: set[str] = set()
    walked_modules: set[str] = set()

    def walk_module(mod_id: str) -> None:
        if mod_id in walked_modules:
            return
        walked_modules.add(mod_id)
        mod_item = index.get(mod_id)
        if mod_item is None:
            return
        mod_inner = (mod_item.get("inner") or {}).get("module")
        if not isinstance(mod_inner, dict):
            return
        for raw_child in mod_inner.get("items") or ():
            child_id = str(raw_child)
            child = index.get(child_id)
            if child is None or child.get("visibility") != "public" or is_doc_hidden(child):
                continue
            visit_public_item(child_id, child)

    def visit_use(use_item_id: str, use_inner: dict[str, Any]) -> None:
        reachable_uses.add(use_item_id)
        raw_target = use_inner.get("id")
        if raw_target is None:
            return
        target_id = str(raw_target)
        seen_uses: set[str] = set()
        while target_id in index and "use" in (index[target_id].get("inner") or {}):
            if target_id in seen_uses:
                return
            seen_uses.add(target_id)
            target_use = index[target_id]["inner"]["use"]
            if target_use.get("is_glob"):
                break
            nxt = target_use.get("id")
            if nxt is None:
                return
            target_id = str(nxt)
        target = index.get(target_id)
        if target is None:
            return
        if use_inner.get("is_glob"):
            if "module" in (target.get("inner") or {}):
                walk_module(target_id)
            return
        if target.get("visibility") != "public" or is_doc_hidden(target):
            return
        visit_public_item(target_id, target)

    def visit_public_item(item_id: str, item: dict[str, Any]) -> None:
        inner = item.get("inner") or {}
        if "use" in inner:
            visit_use(item_id, inner["use"])
            return
        if "module" in inner:
            if isinstance(inner["module"], dict) and inner["module"].get("is_stripped"):
                return
            module_reachable.add(item_id)
            walk_module(item_id)
            return
        module_reachable.add(item_id)

    walk_module(root_id)
    return module_reachable, reachable_uses


def _collect_public_doc_owners_and_inherent_methods(
    index: dict[str, Any],
    module_reachable: set[str],
    reachable_uses: set[str],
) -> tuple[set[str], set[str]]:
    """Collect publicly documented items (for intra-doc links) and reachable inherent methods."""
    doc_owners: set[str] = set(module_reachable) | reachable_uses
    inherent_methods: set[str] = set()
    walked_impls: set[str] = set()

    def collect_fields(field_ids: object, *, require_public: bool) -> None:
        if not isinstance(field_ids, list):
            return
        for fid in field_ids:
            if fid is None:
                continue
            fs = str(fid)
            field = index.get(fs)
            if field is None or is_doc_hidden(field):
                continue
            if require_public and field.get("visibility") != "public":
                continue
            doc_owners.add(fs)

    def collect_struct_kind(kind_obj: object, *, require_public: bool) -> None:
        if not isinstance(kind_obj, dict):
            return
        for key in ("plain", "struct"):
            if key in kind_obj and isinstance(kind_obj[key], dict):
                collect_fields(kind_obj[key].get("fields"), require_public=require_public)
        if "tuple" in kind_obj and isinstance(kind_obj["tuple"], list):
            collect_fields(kind_obj["tuple"], require_public=require_public)

    def walk_impls(impl_ids: object, *, check_for_type: bool = False) -> None:
        if not isinstance(impl_ids, list):
            return
        for imp_raw in impl_ids:
            imp_id = str(imp_raw)
            if imp_id in walked_impls:
                continue
            imp_item = index.get(imp_id)
            if imp_item is None or is_doc_hidden(imp_item):
                continue
            imp_inner = (imp_item.get("inner") or {}).get("impl")
            if not isinstance(imp_inner, dict):
                continue
            trait_ref = imp_inner.get("trait")
            is_trait_impl = trait_ref is not None
            if is_trait_impl and not _is_public_local_ref(trait_ref, index, module_reachable):
                continue
            if check_for_type and not _for_type_is_public_local(imp_inner.get("for"), index, module_reachable):
                continue
            walked_impls.add(imp_id)
            doc_owners.add(imp_id)
            for mid_raw in imp_inner.get("items") or ():
                mid = str(mid_raw)
                member = index.get(mid)
                if member is None or is_doc_hidden(member):
                    continue
                if is_trait_impl:
                    doc_owners.add(mid)
                elif member.get("visibility") == "public":
                    doc_owners.add(mid)
                    if "function" in (member.get("inner") or {}):
                        inherent_methods.add(mid)

    for item_id in list(module_reachable):
        item = index.get(item_id)
        if item is None:
            continue
        inner = item.get("inner") or {}
        if "struct" in inner and isinstance(inner["struct"], dict):
            collect_struct_kind(inner["struct"].get("kind"), require_public=True)
            walk_impls(inner["struct"].get("impls"))
        elif "union" in inner and isinstance(inner["union"], dict):
            collect_fields(inner["union"].get("fields"), require_public=True)
            walk_impls(inner["union"].get("impls"))
        elif "enum" in inner and isinstance(inner["enum"], dict):
            for vid_raw in inner["enum"].get("variants") or ():
                vid = str(vid_raw)
                variant = index.get(vid)
                if variant is None or is_doc_hidden(variant):
                    continue
                doc_owners.add(vid)
                v_inner = (variant.get("inner") or {}).get("variant")
                if isinstance(v_inner, dict):
                    collect_struct_kind(v_inner.get("kind"), require_public=False)
            walk_impls(inner["enum"].get("impls"))
        elif "trait" in inner and isinstance(inner["trait"], dict):
            for mid_raw in inner["trait"].get("items") or ():
                mid = str(mid_raw)
                member = index.get(mid)
                if member is not None and not is_doc_hidden(member):
                    doc_owners.add(mid)
            walk_impls(inner["trait"].get("implementations"), check_for_type=True)

    return doc_owners, inherent_methods


def publicly_reachable_item_ids(document: dict[str, Any]) -> set[str]:
    """Return IDs of publicly reachable, non-hidden callables and items in ``document``."""
    index: dict[str, dict[str, Any]] = document["index"]
    root_id = str(document["root"])
    root_item = index.get(root_id)
    if root_item is None or is_doc_hidden(root_item):
        return set()

    module_reachable, reachable_uses = _collect_module_reachable(index, root_id)
    doc_owners, inherent_methods = _collect_public_doc_owners_and_inherent_methods(
        index, module_reachable, reachable_uses
    )
    all_linked: set[str] = {
        str(target_id) for item in index.values() for target_id in (item.get("links") or {}).values()
    }
    public_linked: set[str] = {
        str(target_id)
        for owner_id in doc_owners
        if owner_id in index
        for target_id in (index[owner_id].get("links") or {}).values()
    }
    reachable_linked_inherent = {mid for mid in inherent_methods if mid in public_linked or mid not in all_linked}
    return module_reachable | reachable_linked_inherent


def _is_valid_rustdoc_document(document: object) -> bool:
    """Return True when ``document`` is a rustdoc JSON object with ``index`` and ``paths`` mappings."""
    return (
        isinstance(document, dict)
        and isinstance(document.get("index"), dict)
        and isinstance(document.get("paths"), dict)
    )


def public_callable_errors(package: str, rustdoc_path: Path) -> list[DocumentationError]:
    """Find missing input documentation in one package's generated rustdoc JSON."""
    document = json.loads(rustdoc_path.read_text())
    if not _is_valid_rustdoc_document(document):
        raise ValueError(f"{rustdoc_path} is not a valid rustdoc JSON document")

    index: dict[str, dict[str, Any]] = document["index"]
    root_raw = document.get("root")
    root_id = None if root_raw is None else str(root_raw)
    if root_id is not None and root_id in index:
        reachable = publicly_reachable_item_ids(document)
    elif document.get("includes_private"):
        raise ValueError(f"{rustdoc_path} is missing root module {root_id!r} in rustdoc index")
    else:
        reachable = set(index)

    public_paths = set(document["paths"])
    errors: list[DocumentationError] = []

    for item_id, item in index.items():
        if (
            item_id not in reachable
            or item_id not in public_paths
            or item.get("crate_id") != 0
            or item.get("visibility") != "public"
            or is_doc_hidden(item)
        ):
            continue
        if "function" not in (item.get("inner") or {}):
            continue
        parameters = argument_names(item)
        if not parameters:
            continue

        span = item.get("span") or {}
        path = span.get("filename", "<generated>")
        line = span.get("begin", [0])[0]
        symbol = "::".join(document["paths"][item_id]["path"])
        docs = item.get("docs") or ""
        section = argument_section(docs)
        if section is None:
            errors.append(DocumentationError(package, path, line, symbol, "missing # Arguments section"))
            continue

        for parameter in parameters:
            description = parameter_description(section, parameter)
            if description is None:
                errors.append(
                    DocumentationError(package, path, line, symbol, f"missing documentation for `{parameter}`")
                )
            elif not is_substantive(description):
                errors.append(
                    DocumentationError(
                        package,
                        path,
                        line,
                        symbol,
                        f"documentation for `{parameter}` is not substantive",
                    )
                )
    return errors


def main(argv: list[str]) -> int:
    """Build selected public rustdoc metadata, then report every input-doc contract violation."""
    args = parse_args(argv)
    try:
        metadata = cargo_metadata()
        libraries = workspace_libraries(metadata, args.packages)
    except ValueError as error:
        print(f"error: {error}", file=sys.stderr)
        return 2

    target_dir = resolve_target_dir(metadata)
    target_doc_dir = args.doc_dir if args.doc_dir is not None else target_dir / "doc"

    if not args.skip_build:
        try:
            ensure_nightly_toolchain()
        except RuntimeError as error:
            print(f"error: {error}", file=sys.stderr)
            return 2
        build_rustdoc_json(metadata, libraries, args.packages, target_dir)

    errors: list[DocumentationError] = []
    for package, rustdoc_stem in libraries:
        rustdoc_path = target_doc_dir / f"{rustdoc_stem}.json"
        if not rustdoc_path.exists():
            print(f"error: missing rustdoc JSON for {package}: {rustdoc_path}", file=sys.stderr)
            return 2
        try:
            errors.extend(public_callable_errors(package, rustdoc_path))
        except ValueError as error:
            print(f"error: {error}", file=sys.stderr)
            return 2

    if not errors:
        print(f"public input documentation: clean ({len(libraries)} packages)")
        return 0

    for error in errors[: args.max_errors]:
        print(error.format(), file=sys.stderr)
    if len(errors) > args.max_errors:
        print(f"... {len(errors) - args.max_errors} additional documentation errors omitted", file=sys.stderr)
    print(f"public input documentation: {len(errors)} error(s) in {len(libraries)} packages", file=sys.stderr)
    return 1


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
