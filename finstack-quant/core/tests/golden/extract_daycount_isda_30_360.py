"""Regenerate ``data/daycount_isda_30_360.json`` from ISDA's published 30/360 workbook.

Run from the repository root::

    uv run --no-sync --with xlrd==2.0.1 python finstack-quant/core/tests/golden/extract_daycount_isda_30_360.py

The script downloads ISDA's "Sample calculations under alternative versions of
30/360 and 30E/360 found in 2006 ISDA Definitions" workbook, refuses any file
whose SHA-256 differs from the pinned edition, and transcribes every worked
row: the four columns of the "Comparison" sheet (30/360 Bond Basis, 30E/360
Eurobond, 30E/360 ISDA and Actual/360) and the three examples of each
per-convention sheet. Day counts and dates are copied from the workbook cells.
A "Comparison" row keeps the workbook's own year fraction; a per-convention row
gives only the day count, and its year fraction is that count over 360, the
"Day Count Fraction = Day count/360" stated on the sheet. A 30E/360 ISDA row
records ``end_is_termination_date`` as whether its end date equals the
"Termination Date" printed under its table.
"""

from __future__ import annotations

import hashlib
import json
from pathlib import Path
import urllib.request

import xlrd

URL = "https://www.isda.org/a/mIJEE/30-360-2006ISDADefs.xls"
SHA256 = "31be32a68831fede202f5e1c6f3510f833edd3046d2acd325746c8d229967ee2"
RETRIEVED = "2026-12-28"
OUT = Path(__file__).resolve().parent / "data" / "daycount_isda_30_360.json"

# Comparison sheet columns: (day-count column, year-fraction column, convention).
COMPARISON_COLUMNS = [
    (2, 7, "30_360_isda"),
    (3, 8, "30e_360"),
    (4, 9, "30e_360_isda"),
    (5, 10, "act_360"),
]
SHEETS = {
    "30-360 Bond Basis": "30_360_isda",
    "30E-360 Eurobond": "30e_360",
    "30E-360 ISDA": "30e_360_isda",
}
SLUG = {"30_360_isda": "bond_basis", "30e_360": "eurobond", "30e_360_isda": "isda", "act_360": "act360"}


def fetch() -> bytes:
    """Download the workbook and check it is the pinned edition."""
    request = urllib.request.Request(URL, headers={"User-Agent": "Mozilla/5.0"})
    with urllib.request.urlopen(request, timeout=60) as response:  # noqa: S310 -- fixed https URL constant
        payload = response.read()
    digest = hashlib.sha256(payload).hexdigest()
    if digest != SHA256:
        raise ValueError(f"workbook sha256 {digest} differs from the pinned {SHA256}")
    return payload


def cell_date(book: xlrd.Book, sheet: xlrd.sheet.Sheet, row: int, col: int) -> str | None:
    """Return a date cell as ISO text, or None when the cell is not a date."""
    cell = sheet.cell(row, col)
    if cell.ctype != xlrd.XL_CELL_DATE:
        return None
    return xlrd.xldate_as_datetime(cell.value, book.datemode).date().isoformat()


def date_rows(book: xlrd.Book, sheet: xlrd.sheet.Sheet, first: int, last: int) -> list[int]:
    """Rows in ``[first, last)`` whose first two cells are dates."""
    return [
        r
        for r in range(first, last)
        if cell_date(book, sheet, r, 0) is not None and cell_date(book, sheet, r, 1) is not None
    ]


def termination_rows(sheet: xlrd.sheet.Sheet) -> list[int]:
    """Rows labelled "Termination Date"."""
    return [r for r in range(sheet.nrows) if str(sheet.cell(r, 0).value).strip() == "Termination Date"]


def case(
    convention: str, sheet: str, row: int, start: str, end: str, days: int, fraction: float, terminal: str | None
) -> dict:
    """One fixture case citing its workbook sheet and 1-based row."""
    entry = {
        "id": f"isda_{SLUG[convention]}_{sheet.lower().replace(' ', '_').replace('-', '_')}_row{row + 1}",
        "convention": convention,
        "sheet": sheet,
        "row": row + 1,
        "start_date": start,
        "end_date": end,
    }
    if convention == "30e_360_isda":
        entry["end_is_termination_date"] = end == terminal
    entry["expected"] = {"days": days, "year_fraction": fraction, "tolerance": 1e-14}
    return entry


def comparison_cases(book: xlrd.Book) -> list[dict]:
    """The summary table at the top of the "Comparison" sheet."""
    sheet = book.sheet_by_name("Comparison")
    terminal_row = termination_rows(sheet)[0]
    terminal = cell_date(book, sheet, terminal_row, 1)
    cases = []
    for r in date_rows(book, sheet, 0, terminal_row):
        start, end = cell_date(book, sheet, r, 0), cell_date(book, sheet, r, 1)
        for days_col, fraction_col, convention in COMPARISON_COLUMNS:
            days = int(sheet.cell(r, days_col).value)
            fraction = float(sheet.cell(r, fraction_col).value)
            cases.append(case(convention, sheet.name, r, start, end, days, fraction, terminal))
    return cases


def example_cases(book: xlrd.Book, name: str, convention: str) -> list[dict]:
    """The worked examples of one per-convention sheet (day count in column 4)."""
    sheet = book.sheet_by_name(name)
    terminals = termination_rows(sheet)
    cases = []
    for r in date_rows(book, sheet, 0, sheet.nrows):
        terminal = None
        if convention == "30e_360_isda":
            terminal_row = min(t for t in terminals if t > r)
            terminal = cell_date(book, sheet, terminal_row, 1)
        start, end = cell_date(book, sheet, r, 0), cell_date(book, sheet, r, 1)
        days = int(sheet.cell(r, 4).value)
        cases.append(case(convention, name, r, start, end, days, days / 360, terminal))
    return cases


def main() -> None:
    """Write the fixture from every worked example in the pinned workbook."""
    book = xlrd.open_workbook(file_contents=fetch())
    cases = comparison_cases(book)
    for name, convention in SHEETS.items():
        cases += example_cases(book, name, convention)
    suite = {
        "meta": {
            "suite_id": "daycount_isda_30_360",
            "description": (
                "30/360 day counts transcribed from ISDA's worked-example workbook for the 2006 ISDA "
                "Definitions section 4.16(f)-(h), with Actual/360 from its comparison table."
            ),
            "reference_source": {
                "name": "ISDA, Sample calculations under alternative versions of 30/360 and 30E/360 "
                "found in 2006 ISDA Definitions",
                "vendor": "International Swaps and Derivatives Association",
                "url": URL,
                "extra": {
                    "edition": "30-360-2006ISDADefs.xls (2006 ISDA Definitions worked examples)",
                    "retrieved": RETRIEVED,
                    "sha256": SHA256,
                    "notes": "The workbook is labelled for educational use only; rows cite sheet and 1-based row.",
                },
            },
            "generated": {
                "at": f"{RETRIEVED}T00:00:00Z",
                "by": "finstack-quant/core/tests/golden/extract_daycount_isda_30_360.py",
                "command": "uv run --no-sync --with xlrd==2.0.1 python "
                "finstack-quant/core/tests/golden/extract_daycount_isda_30_360.py",
            },
            "status": "certified",
            "schema_version": 1,
        },
        "cases": cases,
    }
    OUT.write_text(json.dumps(suite, indent=2) + "\n")


if __name__ == "__main__":
    main()
