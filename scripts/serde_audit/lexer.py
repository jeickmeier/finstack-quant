"""Conservative Rust lexical analysis and declaration parsing."""

from __future__ import annotations

from collections.abc import Iterable
from dataclasses import dataclass, replace
from pathlib import Path
import re

from scripts.checks.rust_source import split_top_level as _split_top_level

from . import registries
from .models import (
    CAPABILITIES,
    CURRENT_TARGET_ARCH,
    CURRENT_TARGET_IS_UNIX,
    CURRENT_TARGET_OS,
    PublicType,
)


@dataclass(frozen=True)
class _ModuleSpan:
    path: str
    parent: str
    public: bool
    start: int
    end: int


@dataclass(frozen=True)
class _SourceUnit:
    path: Path
    crate_path: str
    source: str
    text: str
    base_module: str
    spans: tuple[_ModuleSpan, ...]
    default_features: frozenset[str]


_CFG_ATTR = re.compile(r"\bcfg_attr\s*\((.*)\)\s*\]", flags=re.DOTALL)
_CFG = re.compile(r"\bcfg\s*\((.*)\)\s*\]", flags=re.DOTALL)
_CFG_SELECTOR = re.compile(r'(feature|target_arch|target_os)="([^"]+)"')
_DERIVE = re.compile(r"\bderive\s*\((.*?)\)", flags=re.DOTALL)
_DEFAULT_WORD = re.compile(r"\bdefault\b")
_DECLARATION_BOUNDARY = re.compile(r"[{;]")
_WHITESPACE = re.compile(r"\s+")
_CURLY_BRACES = re.compile(r"[{}]")
_WORD_CHAR = re.compile(r"\w")
_INLINE_MOD_KW = re.compile(r"mod\s+\w+\s*\{")
_INLINE_SPAN_KW = re.compile(r"mod\s+(?P<name>[A-Za-z_]\w*)\s*\{")
_PUB_DECL_KW = re.compile(r"\bpub\s+(?P<kind>struct|enum|type)\s+(?P<name>[A-Za-z_]\w*)")
_MANUAL_IMPL_KW = re.compile(
    r"\bimpl(?:\s*<[^{};]*>)?\s+"
    r"(?P<trait>(?:(?:::)?[A-Za-z_]\w*::)*(?:Serialize|Deserialize|JsonSchema))"
    r"(?:\s*<[^{};]*>)?\s+for\s+"
    r"(?P<target>(?:(?:::)?[A-Za-z_]\w*::)*[A-Za-z_]\w*)",
    flags=re.DOTALL,
)
# Core's `checked_wire!(Type, Mirror, check)` writes both serde impls for `Type`.
_CHECKED_WIRE = re.compile(
    r"\b(?:[A-Za-z_]\w*::)*checked_wire!\s*\(\s*(?P<target>(?:(?:::)?[A-Za-z_]\w*::)*[A-Za-z_]\w*)\s*,"
)
_MARKER_FIELD = re.compile(
    r"(?:(?:pub(?:\([^)]*\))?)\s+)?(?P<name>schema_version|schema|version)\s*:",
    flags=re.IGNORECASE,
)


def _is_word(ch: str) -> bool:
    return (ch == "_" or ch.isalnum()) if ch.isascii() else _WORD_CHAR.match(ch) is not None


def _leading_pub_start(text: str, kw_start: int, *, allow_restricted: bool) -> int | None:
    """Return the start offset of an immediately preceding `pub` modifier, or `None`."""
    cursor = kw_start
    while cursor > 0 and text[cursor - 1].isspace():
        cursor -= 1
    if cursor == kw_start:
        return None
    if allow_restricted and cursor > 0 and text[cursor - 1] == ")":
        open_paren = text.rfind("(", 0, cursor - 1)
        if open_paren < 0 or ")" in text[open_paren + 1 : cursor - 1]:
            return None
        cursor = open_paren
    if cursor >= 3 and text[cursor - 3 : cursor] == "pub":
        pub_start = cursor - 3
        if pub_start == 0 or not _is_word(text[pub_start - 1]):
            return pub_start
    return None


def _matching_open(text: str, close_index: int, opener: str, closer: str) -> int | None:
    depth = 0
    for index in range(close_index, -1, -1):
        if text[index] == closer:
            depth += 1
        elif text[index] == opener:
            depth -= 1
            if depth == 0:
                return index
    return None


def _matching_close(text: str, open_index: int, opener: str = "{", closer: str = "}") -> int | None:
    if opener == "{" and closer == "}":
        depth = 0
        for match in _CURLY_BRACES.finditer(text, open_index):
            depth += 1 if match.group() == "{" else -1
            if depth == 0:
                return match.start()
        return None
    depth = 0
    for index in range(open_index, len(text)):
        if text[index] == opener:
            depth += 1
        elif text[index] == closer:
            depth -= 1
            if depth == 0:
                return index
    return None


def _preceding_attributes(
    text: str,
    declaration_start: int,
    *,
    attribute_source: str | None = None,
) -> tuple[str, ...]:
    ranges: list[tuple[int, int]] = []
    cursor = declaration_start - 1
    while cursor >= 0:
        while cursor >= 0 and text[cursor].isspace():
            cursor -= 1
        if cursor < 0 or text[cursor] != "]":
            break
        open_index = _matching_open(text, cursor, "[", "]")
        if open_index is None:
            break
        hash_index = open_index - 1
        while hash_index >= 0 and text[hash_index].isspace():
            hash_index -= 1
        if hash_index < 0 or text[hash_index] != "#":
            break
        ranges.append((hash_index, cursor + 1))
        cursor = hash_index - 1
    ranges.reverse()
    source = text if attribute_source is None else attribute_source
    return tuple(source[start:end] for start, end in ranges)


def _derived_capabilities(
    attributes: Iterable[str],
    default_features: frozenset[str] = frozenset(),
) -> set[str]:
    capabilities: set[str] = set()
    for attribute in attributes:
        derive_source = attribute
        cfg_attr = _CFG_ATTR.search(attribute)
        if cfg_attr is not None:
            parts = _split_top_level(cfg_attr.group(1))
            if len(parts) < 2 or not _cfg_condition_enabled(
                parts[0],
                default_features,
            ):
                continue
            derive_source = ",".join(parts[1:])
        for derive in _DERIVE.findall(derive_source):
            for item in derive.split(","):
                trait = item.strip().split("::")[-1]
                if trait in CAPABILITIES:
                    capabilities.add(trait)
    return capabilities


def _manual_impls(
    text: str,
    *,
    attribute_source: str | None = None,
    default_features: frozenset[str] = frozenset(),
) -> tuple[tuple[str, str, int], ...]:
    found = [(match, ("Serialize", "Deserialize")) for match in _CHECKED_WIRE.finditer(text)]
    if "impl" in text and "for" in text and ("Serialize" in text or "Deserialize" in text or "JsonSchema" in text):
        found += [(match, (match.group("trait").split("::")[-1],)) for match in _MANUAL_IMPL_KW.finditer(text)]
    implementations = []
    for match, traits in found:
        attributes = _preceding_attributes(
            text,
            match.start(),
            attribute_source=attribute_source,
        )
        if _item_enabled(attributes, default_features):
            implementations.extend((trait, match.group("target"), match.start()) for trait in traits)
    return tuple(implementations)


def _cfg_condition_enabled(
    condition: str,
    default_features: frozenset[str] = frozenset(),
) -> bool:
    condition = _WHITESPACE.sub("", condition)
    host_predicates = {
        "test": False,
        "unix": CURRENT_TARGET_IS_UNIX,
        "windows": not CURRENT_TARGET_IS_UNIX,
    }
    if condition in host_predicates:
        return host_predicates[condition]
    selector = _CFG_SELECTOR.fullmatch(condition)
    if selector is not None:
        name, value = selector.groups()
        selectors = {
            "feature": default_features,
            "target_arch": frozenset({CURRENT_TARGET_ARCH}),
            "target_os": frozenset({CURRENT_TARGET_OS}),
        }
        return value in selectors[name]
    for operator, reducer in (
        ("not", lambda values: not values[0]),
        ("all", all),
        ("any", any),
    ):
        prefix = f"{operator}("
        if condition.startswith(prefix) and condition.endswith(")"):
            values = [
                _cfg_condition_enabled(part, default_features) for part in _split_top_level(condition[len(prefix) : -1])
            ]
            return bool(values) and reducer(values)
    return False


def _item_enabled(
    attributes: Iterable[str],
    default_features: frozenset[str] = frozenset(),
) -> bool:
    for attribute in attributes:
        cfg = _CFG.search(attribute)
        if cfg is not None and not _cfg_condition_enabled(
            cfg.group(1),
            default_features,
        ):
            return False
    return True


def _mask_disabled_inline_modules(
    text: str,
    source: str,
    default_features: frozenset[str],
) -> str:
    if "mod" not in text or "{" not in text or "cfg" not in source:
        return text
    disabled: list[tuple[int, int]] = []
    last_end = 0
    for match in _INLINE_MOD_KW.finditer(text):
        kw_start = match.start()
        if kw_start < last_end or (kw_start > 0 and _is_word(text[kw_start - 1])):
            continue
        pub_start = _leading_pub_start(text, kw_start, allow_restricted=True)
        decl_start = kw_start if pub_start is None else pub_start
        attributes = _preceding_attributes(
            text,
            decl_start,
            attribute_source=source,
        )
        if _item_enabled(attributes, default_features):
            continue
        open_index = match.end() - 1
        close_index = _matching_close(text, open_index)
        if close_index is None:
            continue
        end = close_index + 1
        disabled.append((decl_start, end))
        last_end = end
    if not disabled:
        return text
    pieces: list[str] = []
    cursor = 0
    for start, end in disabled:
        clamped_start = max(start, cursor)
        pieces.append(text[cursor:clamped_start])
        chunk = text[clamped_start:end]
        pieces.append(
            " " * len(chunk) if "\n" not in chunk else "\n".join(" " * len(part) for part in chunk.split("\n"))
        )
        cursor = end
    pieces.append(text[cursor:])
    return "".join(pieces)


def _module_for_file(crate_root: Path, path: Path) -> str:
    relative = path.relative_to(crate_root / "src")
    if relative.name == "lib.rs":
        return ""
    parts = relative.parent.parts if relative.name == "mod.rs" else (*relative.parent.parts, relative.stem)
    return "::".join(parts)


def _module_at(unit: _SourceUnit, position: int) -> str:
    containing = [span for span in unit.spans if span.start < position < span.end]
    return max(containing, key=lambda span: span.start).path if containing else unit.base_module


def _inline_module_spans(text: str, base_module: str) -> tuple[_ModuleSpan, ...]:
    if "mod" not in text or "{" not in text:
        return ()
    spans: list[_ModuleSpan] = []
    for match in _INLINE_SPAN_KW.finditer(text):
        kw_start = match.start()
        if kw_start > 0 and _is_word(text[kw_start - 1]):
            continue
        pub_start = _leading_pub_start(text, kw_start, allow_restricted=False)
        decl_start = kw_start if pub_start is None else pub_start
        parent = base_module
        containing = [span for span in spans if span.start < decl_start < span.end]
        if containing:
            parent = max(containing, key=lambda span: span.start).path
        open_index = match.end() - 1
        close_index = _matching_close(text, open_index)
        if close_index is None:
            continue
        path = "::".join(filter(None, (parent, match.group("name"))))
        spans.append(
            _ModuleSpan(
                path=path,
                parent=parent,
                public=pub_start is not None,
                start=open_index,
                end=close_index,
            )
        )
    return tuple(spans)


def crate_directory(source_root: Path, crate: str) -> Path:
    """Return the crate directory (relative to ``source_root``) for an audit crate key.

    A nested crate such as ``valuations-core`` lives at
    ``finstack-quant/valuations/core``; every other key is a direct child of
    ``finstack-quant/``.
    """
    direct = Path("finstack-quant") / crate
    if (source_root / direct).is_dir():
        return direct
    # The parent crate name may itself be hyphenated and so may the child
    # (``valuations-fixed-income``): try every split, longest parent first.
    parts = crate.split("-")
    for cut in range(len(parts) - 1, 0, -1):
        candidate = Path("finstack-quant") / "-".join(parts[:cut]) / "-".join(parts[cut:])
        if (source_root / candidate).is_dir():
            return candidate
    parent, _, child = crate.rpartition("-")
    return Path("finstack-quant") / parent / child


def _crate_relative(
    path: Path,
    source_root: Path,
    crate: str,
    *,
    crate_prefix: Path | None = None,
) -> tuple[Path, str]:
    relative_path = path.relative_to(source_root)
    prefix = crate_directory(source_root, crate) if crate_prefix is None else crate_prefix
    try:
        crate_path = relative_path.relative_to(prefix).as_posix()
    except ValueError:
        crate_path = path.relative_to(path.parents[1]).as_posix()
    return relative_path, crate_path


def _marker_metadata(body: str) -> tuple[frozenset[str], frozenset[str]]:
    if not body:
        return frozenset(), frozenset()
    lower = body.lower()
    if "schema" not in lower and "version" not in lower:
        return frozenset(), frozenset()
    names: set[str] = set()
    defaults: set[str] = set()
    for field in _MARKER_FIELD.finditer(body):
        marker_name = field.group("name").lower()
        names.add(marker_name)
        field_attributes = _preceding_attributes(body, field.start())
        has_default = any("serde" in item and _DEFAULT_WORD.search(item) for item in field_attributes)
        if has_default:
            defaults.add(marker_name)
    return frozenset(names), frozenset(defaults)


def _marker_is_contract(
    declaration: PublicType,
    capabilities: frozenset[str] | None = None,
    *,
    maintained_contracts: frozenset[tuple[str, str, str]] | None = None,
) -> bool:
    contracts = registries.MAINTAINED_CONTRACTS if maintained_contracts is None else maintained_contracts
    if (declaration.crate, declaration.crate_path, declaration.name) in contracts:
        return True
    effective = declaration.capabilities if capabilities is None else capabilities
    recognized = declaration.marker_names & {"schema", "schema_version"}
    return bool(recognized and effective & {"Serialize", "Deserialize"})


def _parse_unit_declarations(
    unit: _SourceUnit,
    *,
    crate: str,
    source_root: Path,
    default_features: frozenset[str] = frozenset(),
    lib_name: str = "",
    crate_prefix: Path | None = None,
    maintained_contracts: frozenset[tuple[str, str, str]] | None = None,
) -> list[PublicType]:
    if "pub" not in unit.text:
        return []
    declarations: list[PublicType] = []
    relative_path, crate_path = _crate_relative(unit.path, source_root, crate, crate_prefix=crate_prefix)
    for match in _PUB_DECL_KW.finditer(unit.text):
        attributes = _preceding_attributes(
            unit.text,
            match.start(),
            attribute_source=unit.source,
        )
        if not _item_enabled(attributes, default_features):
            continue
        kind = match.group("kind")
        name = match.group("name")
        body = ""
        target_name = None
        if kind == "type":
            semicolon = unit.text.find(";", match.end())
            equals = unit.text.find("=", match.end(), semicolon)
            if equals >= 0 and semicolon >= 0:
                target_name = unit.text[equals + 1 : semicolon].strip()
        else:
            boundary_match = _DECLARATION_BOUNDARY.search(unit.text, match.end())
            if boundary_match is not None:
                boundary = boundary_match.start()
                if unit.text[boundary] == "{":
                    close_index = _matching_close(unit.text, boundary)
                    if close_index is not None:
                        body = unit.text[boundary + 1 : close_index]
        marker_names, marker_defaults = _marker_metadata(body)
        capabilities = frozenset(_derived_capabilities(attributes, default_features))
        declarations.append(
            PublicType(
                crate=crate,
                path=relative_path,
                crate_path=crate_path,
                line=unit.source.count("\n", 0, match.start()) + 1,
                name=name,
                kind="alias" if kind == "type" else kind,
                capabilities=capabilities,
                has_marker=False,
                module_path=_module_at(unit, match.start()),
                target_name=target_name,
                marker_names=marker_names,
                marker_defaults=marker_defaults,
                lib_name=lib_name,
            )
        )
        declarations[-1] = replace(
            declarations[-1],
            has_marker=_marker_is_contract(
                declarations[-1],
                capabilities,
                maintained_contracts=maintained_contracts,
            ),
        )
    return declarations


def _expand_use_tree(value: str) -> tuple[str, ...]:
    value = _WHITESPACE.sub(" ", value.strip()).replace(" as ", "@AS@").replace(" ", "")
    open_index = value.find("{")
    if open_index < 0:
        return (value,)
    close_index = _matching_close(value, open_index, "{", "}")
    if close_index is None:
        return (value,)
    prefix = value[:open_index]
    suffix = value[close_index + 1 :]
    expanded = []
    for part in _split_top_level(value[open_index + 1 : close_index]):
        expanded.extend(_expand_use_tree(f"{prefix}{part}{suffix}"))
    return tuple(expanded)
