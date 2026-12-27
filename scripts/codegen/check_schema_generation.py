"""Run the schema generators: verify the checked-in tree, or regenerate it.

Without ``--write`` this checks that the registries own exactly the generated
files on disk, that the schema ``$ref`` graph resolves, and that two clean-room
generations are byte-identical to each other and to the checked-in files. With
``--write`` it regenerates every registry in place.

The generators are executed from ``--bin-dir`` (default: ``target/debug`` of the
cargo target directory) instead of through ``cargo run``, which re-resolves
features and rebuilds per package. ``mise run gen-check`` and
``mise run gen-write`` build them first.
"""

from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
import difflib
import hashlib
import json
import os
from pathlib import Path
import stat
import subprocess
import tempfile
import tomllib
from urllib.parse import urldefrag, urljoin

ROOT = Path(__file__).resolve().parents[2]


@dataclass(frozen=True)
class Generator:
    """One registry-driven generator binary and its crate-relative output root."""

    crate: Path
    binary: str


# Written by `run_schema_generator` once per crate, alongside the schemas.
SCHEMA_INDEX_RELATIVE_PATH = Path("schemas/index.json")

GENERATORS = (
    Generator(Path("finstack-quant/core"), "gen_core_schemas"),
    Generator(Path("finstack-quant/analytics"), "gen_analytics_schemas"),
    Generator(Path("finstack-quant/statements-analytics"), "gen_statements_analytics_schemas"),
    Generator(Path("finstack-quant/covenants"), "gen_covenants_schemas"),
    Generator(Path("finstack-quant/features"), "gen_features_schemas"),
    Generator(Path("finstack-quant/curve_fit"), "gen_curve_fit_schemas"),
    Generator(Path("finstack-quant/econ"), "gen_econ_schemas"),
    Generator(Path("finstack-quant/attribution"), "gen_attribution_schemas"),
    Generator(Path("finstack-quant/calibration"), "gen_calibration_schemas"),
    Generator(Path("finstack-quant/cashflows"), "gen_cashflow_schemas"),
    Generator(Path("finstack-quant/factor"), "gen_factor_schemas"),
    Generator(Path("finstack-quant/models"), "gen_models_schemas"),
    Generator(Path("finstack-quant/margin"), "gen_margin_schema"),
    Generator(Path("finstack-quant/scenarios"), "gen_scenario_schemas"),
    Generator(Path("finstack-quant/statements"), "gen_statement_schemas"),
    Generator(Path("finstack-quant/valuations"), "gen_schemas"),
    Generator(Path("finstack-quant/portfolio"), "gen_portfolio_schemas"),
)

# Globs for generator-owned files. Every match must be a listed artifact: this
# is how an orphaned schema or instrument fixture is caught. It mirrors the
# generators' own `--check`, which reports `*.schema.json` extras below each
# schema root and `*.json` extras below the valuations fixture root.
OWNED_FILES = (
    "finstack-quant/*/schemas/**/*.schema.json",
    "finstack-quant/valuations/tests/instruments/json_examples/**/*.json",
)


def _max_workers(count: int) -> int:
    """Bound concurrent generator processes to the available CPU count."""
    return max(1, min(count, os.cpu_count() or 1))


def _resolve_cargo_home(root: Path) -> Path | None:
    """Resolve Cargo's home directory against ``root``, or return ``None`` if ambiguous."""
    env_cargo_home = os.environ.get("CARGO_HOME")
    if env_cargo_home:
        cargo_home_path = Path(env_cargo_home)
    else:
        if os.environ.get("HOME") == "":
            return None
        try:
            cargo_home_path = Path.home() / ".cargo"
        except RuntimeError:
            return None
    try:
        return (cargo_home_path if cargo_home_path.is_absolute() else root / cargo_home_path).resolve()
    except OSError:
        return None


def _has_cargo_config_target_dir(root: Path = ROOT) -> bool:
    """Return whether any Cargo config file in scope may override ``build.target-dir``."""
    root = root.resolve()
    cargo_home = _resolve_cargo_home(root)
    if cargo_home is None:
        return True
    candidates: list[Path] = []
    for directory in (root, *root.parents):
        candidates.append(directory / ".cargo" / "config.toml")
        candidates.append(directory / ".cargo" / "config")
    candidates.append(cargo_home / "config.toml")
    candidates.append(cargo_home / "config")
    seen: set[Path] = set()
    for config_path in candidates:
        if config_path in seen:
            continue
        seen.add(config_path)
        try:
            if not stat.S_ISREG(config_path.stat().st_mode):
                return True
            data = tomllib.loads(config_path.read_text(encoding="utf-8"))
        except FileNotFoundError:
            continue
        except (OSError, UnicodeDecodeError, tomllib.TOMLDecodeError):
            return True
        build = data.get("build")
        if data.get("include") not in (None, []) or (
            build is not None and (not isinstance(build, dict) or "target-dir" in build)
        ):
            return True
    return False


def default_bin_dir(root: Path = ROOT) -> Path:
    """Return ``debug/`` below the cargo target directory.

    Honors ``CARGO_TARGET_DIR`` / ``CARGO_BUILD_TARGET_DIR`` and falls back to
    ``cargo metadata`` only when a Cargo config file may override
    ``build.target-dir`` (via ``build.target-dir``, ``include``, or an
    unreadable or invalid config).
    """
    root = root.resolve()
    env_target = os.environ.get("CARGO_TARGET_DIR")
    if env_target is None:
        env_target = os.environ.get("CARGO_BUILD_TARGET_DIR")
    if env_target:
        target_dir = Path(env_target)
        if not target_dir.is_absolute():
            target_dir = root / target_dir
        return target_dir / "debug"
    if env_target is None and not _has_cargo_config_target_dir(root):
        return root / "target" / "debug"
    metadata = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--no-deps"],  # noqa: S607
        cwd=root,
        check=True,
        capture_output=True,
        text=True,
    )
    return Path(json.loads(metadata.stdout)["target_directory"]) / "debug"


def command(generator: Generator, bin_dir: Path, *arguments: str) -> list[str]:
    """Build one generator command without invoking a shell."""
    binary = bin_dir / generator.binary
    if not binary.is_file():
        raise FileNotFoundError(
            f"schema generator {binary} is not built; run `mise run gen-check` or `mise run gen-write`"
        )
    return [str(binary), *arguments]


def run(generator: Generator, bin_dir: Path, *arguments: str) -> str:
    """Run one generator and return its standard output; its diagnostics go to stderr."""
    return subprocess.run(  # noqa: S603
        command(generator, bin_dir, *arguments),
        cwd=ROOT,
        check=True,
        stdout=subprocess.PIPE,
        text=True,
    ).stdout


def run_all(bin_dir: Path, *arguments: str) -> list[str]:
    """Run every generator concurrently and return their outputs in table order.

    Generators write disjoint crate trees, so running them in parallel cannot
    change what any one of them produces.
    """
    with ThreadPoolExecutor(max_workers=_max_workers(len(GENERATORS))) as pool:
        return list(pool.map(lambda generator: run(generator, bin_dir, *arguments), GENERATORS))


def parse_registry(generator: Generator, listing: str) -> tuple[Path, ...]:
    """Validate one generator's deterministic ``--list`` path inventory."""
    paths = tuple(Path(line) for line in listing.splitlines() if line)
    if not paths:
        raise ValueError(f"{generator.binary} returned an empty registry")
    if len(paths) != len(set(paths)):
        raise ValueError(f"{generator.binary} returned duplicate registry paths")
    invalid = [path for path in paths if path.is_absolute() or ".." in path.parts]
    if invalid:
        raise ValueError(f"{generator.binary} returned unsafe paths: {invalid}")
    if tuple(sorted(paths, key=lambda path: path.as_posix())) != paths:
        raise ValueError(f"{generator.binary} registry paths are not sorted")
    return paths


def _generate_one(destination: Path, generator: Generator, bin_dir: Path) -> None:
    """Generate one crate's registry into an isolated output root."""
    output_root = destination / generator.crate
    output_root.mkdir(parents=True, exist_ok=True)
    run(generator, bin_dir, "--write", "--output-root", str(output_root))


def generate_tree(destination: Path, bin_dir: Path) -> None:
    """Generate every registry into an isolated workspace-shaped tree."""
    with ThreadPoolExecutor(max_workers=_max_workers(len(GENERATORS))) as pool:
        list(pool.map(lambda generator: _generate_one(destination, generator, bin_dir), GENERATORS))


def ownership_mismatch(listed: set[Path], root: Path) -> str | None:
    """Describe listed artifacts missing below ``root`` and owned files nobody lists."""
    owned = {path.relative_to(root) for pattern in OWNED_FILES for path in root.glob(pattern) if path.is_file()}
    missing = sorted(path for path in listed if not (root / path).is_file())
    extra = sorted(owned - listed)
    if not missing and not extra:
        return None
    return f"generated artifact registry mismatch: missing={missing or 'none'} extra={extra or 'none'}"


def files_by_relative_path(directory: Path) -> dict[Path, bytes]:
    """Read every file below ``directory`` in deterministic path order."""
    return {path.relative_to(directory): path.read_bytes() for path in sorted(directory.rglob("*")) if path.is_file()}


def pointer_target(document: object, fragment: str) -> object:
    """Resolve one RFC 6901 JSON pointer fragment."""
    current = document
    if not fragment:
        return current
    if not fragment.startswith("/"):
        raise ValueError(f"unsupported non-pointer JSON Schema fragment #{fragment}")
    for encoded in fragment[1:].split("/"):
        token = encoded.replace("~1", "/").replace("~0", "~")
        if isinstance(current, dict) and token in current:
            current = current[token]
        elif isinstance(current, list) and token.isdigit() and int(token) < len(current):
            current = current[int(token)]
        else:
            raise ValueError(f"unresolved JSON Schema pointer #{fragment}")
    return current


def references(value: object) -> list[str]:
    """Collect every JSON Schema reference recursively."""
    found: list[str] = []
    if isinstance(value, dict):
        reference = value.get("$ref")
        if isinstance(reference, str):
            found.append(reference)
        for child in value.values():
            found.extend(references(child))
    elif isinstance(value, list):
        for child in value:
            found.extend(references(child))
    return found


def validate_schema_graph(schema_paths: set[Path]) -> None:
    """Require unique IDs, v1 paths, and fully resolvable references."""
    documents: dict[Path, object] = {}
    ids: dict[str, tuple[Path, object]] = {}
    for path in sorted(schema_paths):
        schema_index = path.parts.index("schemas")
        if len(path.parts) <= schema_index + 2 or path.parts[schema_index + 2] != "1":
            raise ValueError(f"schema path is not v1: {path}")
        document = json.loads((ROOT / path).read_text(encoding="utf-8"))
        schema_id = document.get("$id") if isinstance(document, dict) else None
        if not isinstance(schema_id, str) or not schema_id:
            raise ValueError(f"schema has no root $id: {path}")
        if schema_id in ids:
            raise ValueError(f"duplicate schema $id {schema_id}: {ids[schema_id][0]} and {path}")
        documents[path] = document
        ids[schema_id] = (path, document)

    for path, document in documents.items():
        schema_id = document["$id"]
        for reference in references(document):
            absolute = urljoin(schema_id, reference)
            target_id, fragment = urldefrag(absolute)
            if target_id not in ids:
                raise ValueError(f"unresolved schema reference {reference!r} in {path}")
            try:
                pointer_target(ids[target_id][1], fragment)
            except ValueError as error:
                raise ValueError(f"{error} referenced by {path}") from error


def digest(files: dict[Path, bytes]) -> str:
    """Hash paths and bytes with length-delimited framing."""
    result = hashlib.sha256()
    for path, contents in sorted(files.items()):
        encoded_path = path.as_posix().encode()
        result.update(len(encoded_path).to_bytes(8, "big"))
        result.update(encoded_path)
        result.update(len(contents).to_bytes(8, "big"))
        result.update(contents)
    return result.hexdigest()


def check(bin_dir: Path) -> int:
    """Check registry ownership and two independent generated trees."""
    listed: set[Path] = set()
    for generator, listing in zip(GENERATORS, run_all(bin_dir, "--list"), strict=True):
        for relative_path in parse_registry(generator, listing):
            workspace_path = generator.crate / relative_path
            if workspace_path in listed:
                raise ValueError(f"artifact has multiple registry entries: {workspace_path}")
            listed.add(workspace_path)
        # Every generator also emits one schema index per crate. It is excluded
        # from `--list`, whose output must stay sorted and cannot place a single
        # per-crate file correctly against every crate's root directory name.
        listed.add(generator.crate / SCHEMA_INDEX_RELATIVE_PATH)

    mismatch = ownership_mismatch(listed, ROOT)
    if mismatch is not None:
        raise ValueError(mismatch)

    schemas = {path for path in listed if path.name.endswith(".schema.json")}
    validate_schema_graph(schemas)

    with (
        tempfile.TemporaryDirectory(prefix="finstack-schema-a-") as first_dir,
        tempfile.TemporaryDirectory(prefix="finstack-schema-b-") as second_dir,
    ):
        first_root = Path(first_dir)
        second_root = Path(second_dir)
        tasks = [(root, generator) for root in (first_root, second_root) for generator in GENERATORS]
        with ThreadPoolExecutor(max_workers=_max_workers(len(tasks))) as pool:
            list(pool.map(lambda item: _generate_one(item[0], item[1], bin_dir), tasks))
        first = files_by_relative_path(first_root)
        second = files_by_relative_path(second_root)
        if first != second:
            raise ValueError("independent schema generation trees differ")
        if set(first) != listed:
            missing = sorted(listed - set(first))
            extra = sorted(set(first) - listed)
            raise ValueError(f"generated registry mismatch: missing={missing or 'none'} extra={extra or 'none'}")
        workspace = {path: (ROOT / path).read_bytes() for path in listed}
        if first != workspace:
            changed = sorted(path for path in listed if first.get(path) != workspace.get(path))
            for path in changed:
                print(
                    *difflib.unified_diff(
                        workspace[path].decode().splitlines(),
                        first[path].decode().splitlines(),
                        f"checked-in/{path}",
                        f"generated/{path}",
                        lineterm="",
                    ),
                    sep="\n",
                )
            raise ValueError(f"checked-in generated artifacts differ: {changed}")

    print(f"Schema registries are complete and byte-reproducible: {len(schemas)} schemas, sha256:{digest(first)}")
    return 0


def main(arguments: list[str] | None = None) -> int:
    """Verify the generated tree, or regenerate it with ``--write``."""
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--bin-dir", type=Path, help="directory holding the built gen_* binaries")
    parser.add_argument("--write", action="store_true", help="regenerate every registry in the workspace")
    options = parser.parse_args(arguments)
    bin_dir = options.bin_dir or default_bin_dir()
    if options.write:
        run_all(bin_dir, "--write")
        return 0
    return check(bin_dir)


if __name__ == "__main__":
    raise SystemExit(main())
