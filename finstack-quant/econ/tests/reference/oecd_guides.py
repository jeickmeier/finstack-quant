"""Inspect pinned OECD layout dictionaries offline, outside the test suite."""

import argparse
from collections import Counter
from collections.abc import Iterable
import csv
from hashlib import sha256
import json
from pathlib import Path
import sys

from openpyxl import load_workbook

GUIDES = {
    "ICIO2018_ReadMe_csv.xlsx": "26f6c92a832febbcc724cda13a5e3a6b6b65d5216c769259efa4535cee735ea3",
    "ICIO2021_ReadMe_csv.xlsx": "7b314dc82698b05fc977fe4317556cebd2a483a8bb9a3fade4d13238d86f2730",
    "ReadMe_ICIO_small.xlsx": "04a5632604d4f4349d4d15547034cef9c1bfcddc4ff58af84ebb176044b50d7c",
    "ReadMe_ICIO_extended.xlsx": "8626bf564d9dfc50a3ca46cb69fe7e63e1ec3f68856f4ede48c48c33df70f616",
}
CASES = {
    "ICIO2018_ReadMe_csv.xlsx": ("2015", 2018, 2015, "01T03"),
    "ICIO2021_ReadMe_csv.xlsx": ("2018", 2021, 2018, "D01T02"),
    "ReadMe_ICIO_small.xlsx": ("2020_SML", 2023, 2020, None),
    "ReadMe_ICIO_extended.xlsx": ("2020_EXT", 2023, 2020, "A01_02"),
}


def _labels(values: Iterable[tuple[object, ...]]) -> list[str]:
    # Column B holds numeric item IDs. Column C is the actual CSV heading.
    labels = [str(row[2] or "") for row in values if isinstance(row[1], int)]
    if len(set(labels)) != len(labels) or not all(labels):
        raise ValueError("Blank or repeated item labels")
    return labels


def _split(rows: list[str], cols: list[str], code: str) -> Iterable[list[int]]:
    """Place the four-producer control from reference/providers.md on the complete workbook axes."""
    sectors = [f"{region}_{code}" for region in ("CN1", "CN2", "MX1", "MX2")]
    indices = [cols.index(name) for name in [*sectors, "CHN_HFCE", "MEX_HFCE", cols[-1]]]
    entries = {
        sectors[0]: [5, 5, 2, 1, 40, 3, 56],
        sectors[1]: [5, 5, 1, 1, 30, 2, 44],
        sectors[2]: [5, 5, 0, 0, 5, 10, 25],
        sectors[3]: [5, 5, 0, 0, 5, 10, 25],
        rows[-2]: [35, 24, 21, 23, 0, 0, 103],
        rows[-1]: [56, 44, 25, 25, 80, 25, 150],
    }
    if rows[-3] == "TLS":
        entries["TLS"] = [1, 0, 1, 0, 0, 0, 2]
    else:
        entries["CHN_TAXSUB"] = [1, 0, 0, 0, 0, 0, 1]
        entries["MEX_TAXSUB"] = [0, 0, 1, 0, 0, 0, 1]
    for label in rows:
        data = [0] * len(cols)
        if label in entries:
            for index, value in zip(indices, entries[label], strict=True):
                data[index] = value
        yield data


def _synthetic(directory: Path, name: str, rows: list[str], cols: list[str]) -> None:
    """Write explicit synthetic inputs at full published size."""
    stem, release, year, code = CASES[name]
    path = directory / f"synthetic_{stem}.csv"
    with path.open("x", encoding="utf-8", newline="") as file:
        writer = csv.writer(file, lineterminator="\n")
        writer.writerow(["", *cols])
        if code is None:
            for label in rows[:3465]:
                writer.writerow([label, *([1] * 3927), 3927])
            writer.writerow([rows[-3], *([1] * 3465), *([0] * 462), 3465])
            writer.writerow([rows[-2], *([461] * 3465), *([0] * 462), 1597365])
            writer.writerow([rows[-1], *([3927] * 3465), *([3465] * 462), 13607055])
        else:
            for label, data in zip(rows, _split(rows, cols, code), strict=True):
                writer.writerow([label, *data])
    options = {"release": release, "merge_subdivisions": False}
    request = {
        "bytes": [],
        "sha256": sha256(path.read_bytes()).hexdigest(),
        "format": "csv",
        "layout": {"oecd_icio": options},
        "metadata": {
            "region": "World",
            "year": year,
            "unit": "million USD",
            "valuation": "basic prices",
            "source": f"Synthetic amounts on OECD ICIO {release} headings (https://oe.cd/icio)",
            "final_demand_label": "Final sales",
            "primary_input_label": "Primary inputs",
        },
    }
    with path.with_suffix(".json").open("x", encoding="utf-8") as file:
        json.dump(request, file, indent=2)
    if code is not None:
        options["merge_subdivisions"] = True
        with path.with_suffix(".merged.json").open("x", encoding="utf-8") as file:
            json.dump(request, file, indent=2)


def _check_annual(annual: Path, rows: list[str], cols: list[str]) -> None:
    if sha256(annual.read_bytes()).hexdigest() != "c08fc43938304a495bf35fa3c49dbe373b936762290162396828588efe284582":
        raise ValueError("The annual file differs from the reviewed 2020 replication copy")
    with annual.open(encoding="utf-8", newline="") as file:
        records = csv.reader(file)
        if next(records)[1:] != cols or [record[0] for record in records] != rows:
            raise ValueError("Annual headings differ from the regular 2023 workbook")


def _describe(path: Path, pin: str, synthetic: Path | None, annual: Path | None) -> dict[str, object]:
    digest = sha256(path.read_bytes()).hexdigest()
    if digest != pin:
        raise ValueError(f"{path.name} differs from the reviewed workbook ({digest})")
    book = load_workbook(path, data_only=True, read_only=True)
    try:
        rows = _labels(book["RowItems"].values)
        cols = _labels(book["ColItems"].values)
        unit = next(cell.value for cell in book["Structure"][2] if cell.value)
    finally:
        book.close()
    if annual is not None and path.name == "ReadMe_ICIO_small.xlsx":
        _check_annual(annual, rows, cols)
    if synthetic is not None:
        _synthetic(synthetic, path.name, rows, cols)
    # Production labels form a common ordered prefix on the two published axes.
    n = next(i for i, (r, c) in enumerate(zip(rows, cols, strict=False)) if r != c)
    production = Counter(code.split("_", 1)[0] for code in rows[:n])
    uses = Counter(code.split("_", 1)[1] for code in cols[n:-1])
    destinations = {code.split("_", 1)[0] for code in cols[n:-1]}
    return {
        "bytes": path.stat().st_size,
        "sha256": digest,
        "unit": unit,
        "shape": [len(rows), len(cols)],
        "producers": n,
        "first": rows[0],
        "last": rows[n - 1],
        "regions_by_sector_count": Counter(production.values()),
        "final_uses": uses,
        "producers_without_destinations": sorted(production.keys() - destinations),
        "tax_rows": len(rows[n:-2]),
        "first_tax": rows[n],
        "last_tax": rows[-3],
        "last_rows": rows[-2:],
        "last_column": cols[-1],
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("guides", type=Path, help="Directory containing the four reviewed OECD workbooks")
    parser.add_argument("--synthetic", type=Path, help="Write the full-scale controls to this existing local directory")
    parser.add_argument("--annual", type=Path, help="Verify all headings in the reviewed 2020_SML.csv replication copy")
    args = parser.parse_args()
    report = {name: _describe(args.guides / name, pin, args.synthetic, args.annual) for name, pin in GUIDES.items()}
    json.dump(report, sys.stdout, indent=2)
    sys.stdout.write("\n")
