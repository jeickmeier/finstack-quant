"""Normalize the pinned SIX ISO 4217 lists into ``fixtures/iso_4217_six.csv``.

Run from the repository root::

    uv run --no-sync python finstack-quant/core/tests/money/normalize_iso_4217.py [--fetch] <download_dir>

``<download_dir>`` holds ``list-one.xml`` and ``list-three.xml`` as published by
the ISO 4217 Maintenance Agency (SIX). ``--fetch`` downloads them first. Each
file's SHA-256 must equal the pin in ``finstack-quant/core/data/iso_4217.provenance.json``,
so the fixture is always built from the edition the currency data cites.

The fixture has one row per distinct entry: ``list`` (``one`` or ``three``),
alphabetic ``code``, ``numeric`` code, ``minor_units`` (List One only; empty
when SIX gives none or ``N.A.``) and the List Three ``withdrawn`` month. Rows
are sorted by list, code, numeric and withdrawal.
"""

import argparse
import csv
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import xml.etree.ElementTree as ET

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
PROVENANCE = ROOT / "finstack-quant/core/data/iso_4217.provenance.json"
FIXTURE = HERE / "fixtures" / "iso_4217_six.csv"
FILES = {"one": "list-one.xml", "three": "list-three.xml"}


def pinned_sources() -> dict[str, dict[str, str]]:
    """The pinned List One and List Three sources, keyed by file name."""
    sources = json.loads(PROVENANCE.read_text(encoding="utf-8"))["sources"]
    return {source["url"].rsplit("/", 1)[1]: source for source in sources if source["url"].endswith(".xml")}


def fetch(directory: Path, sources: dict[str, dict[str, str]]) -> None:
    """Download each pinned list into ``directory``."""
    curl = shutil.which("curl")
    if curl is None:
        raise SystemExit("curl is required for --fetch")
    directory.mkdir(parents=True, exist_ok=True)
    for name, source in sources.items():
        subprocess.run([curl, "-sSf", "-o", str(directory / name), source["url"]], check=True)  # noqa: S603


def verified(path: Path, source: dict[str, str]) -> bytes:
    """The file's bytes after checking its SHA-256 against the pin."""
    data = path.read_bytes()
    digest = hashlib.sha256(data).hexdigest()
    if digest != source["sha256"]:
        raise SystemExit(f"{path.name}: sha256 {digest} does not match the pinned {source['sha256']}")
    return data


def entries(list_name: str, data: bytes) -> set[tuple[str, str, str, str, str]]:
    """Distinct ``(list, code, numeric, minor_units, withdrawn)`` rows of one list."""
    root = ET.fromstring(data)  # noqa: S314 - pinned SIX file, hash-checked above
    tag = "CcyNtry" if list_name == "one" else "HstrcCcyNtry"
    rows = set()
    for entry in root.iter(tag):
        code = entry.findtext("Ccy")
        if not code:
            continue
        numeric = str(int(entry.findtext("CcyNbr") or "0"))
        minor = (entry.findtext("CcyMnrUnts") or "").strip()
        minor = "" if minor == "N.A." else minor
        withdrawn = (entry.findtext("WthdrwlDt") or "").strip()
        rows.add((list_name, code.strip(), numeric, minor, withdrawn))
    return rows


def main() -> None:
    """Verify the pinned lists and rewrite the fixture."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fetch", action="store_true", help="download the pinned lists first")
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    sources = pinned_sources()
    if args.fetch:
        fetch(args.directory, sources)
    rows: set[tuple[str, str, str, str, str]] = set()
    for list_name, name in FILES.items():
        rows |= entries(list_name, verified(args.directory / name, sources[name]))
    with FIXTURE.open("w", encoding="utf-8", newline="") as handle:
        writer = csv.writer(handle, lineterminator="\n")
        writer.writerow(["list", "code", "numeric", "minor_units", "withdrawn"])
        writer.writerows(sorted(rows, key=lambda row: (row[0], row[1], int(row[2]), row[4])))


if __name__ == "__main__":
    main()
