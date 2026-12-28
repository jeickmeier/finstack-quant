"""Regenerate ``data/sifma_settlement_source.json`` from SIFMA's published workbook.

Run from the repository root::

    uv run --no-sync --with openpyxl==3.1.5 python finstack-quant/core/tests/golden/extract_sifma_settlements.py

The script downloads the "SIFMA Settlement Dates Calendar 2026-2027" workbook
linked from SIFMA's "MBS Notification and Settlement Dates" page, refuses any
file whose SHA-256 differs from the pinned edition, and transcribes the
"2024 onward readable format" sheet: one Notification row and one Settlement
row per month, each with a date for Class A, B, C and D. Every cell is copied
as published. A month label must name the month and year of every date in its
two rows, the two rows must follow each other in that order, and each month
appears once, so a misread row is rejected rather than transcribed.
"""

from __future__ import annotations

import datetime
import hashlib
import io
import json
from pathlib import Path
import re
from typing import Any
import urllib.request

import openpyxl

PAGE = "https://www.sifma.org/resources/general/mbs-notification-and-settlement-dates"
URL = "https://www.sifma.org/wp-content/uploads/2024/08/SIFMASettlementDatesCalendar-2026-2027.xlsx"
SHA256 = "17acc6bdeee26b6d59a4260980ebc2f87302deba1fe4085a7964f298efbec702"
RETRIEVED = "2026-12-28"
SHEET = "2024 onward readable format"
HEADER = ("SettlementMonth", "DateType", "ClassA", "ClassB", "ClassC", "ClassD")
CLASSES = ("a", "b", "c", "d")
MONTHS = {
    name: number
    for number, names in enumerate(
        (
            ("jan", "january"),
            ("feb", "february"),
            ("mar", "march"),
            ("apr", "april"),
            ("may",),
            ("jun", "june"),
            ("jul", "july"),
            ("aug", "august"),
            ("sep", "september"),
            ("oct", "october"),
            ("nov", "november"),
            ("dec", "december"),
        ),
        start=1,
    )
    for name in names
}
LABEL = re.compile(r"^([A-Za-z]+)(\d{4})$")
OUT = Path(__file__).resolve().parent / "data" / "sifma_settlement_source.json"


def fetch() -> bytes:
    """Download the workbook and check it is the pinned edition."""
    request = urllib.request.Request(URL, headers={"User-Agent": "Mozilla/5.0"})
    with urllib.request.urlopen(request, timeout=60) as response:  # noqa: S310 -- fixed https URL constant
        payload = response.read()
    digest = hashlib.sha256(payload).hexdigest()
    if digest != SHA256:
        raise ValueError(f"workbook sha256 {digest} differs from the pinned {SHA256}")
    return payload


def parse_label(label: object, row: int) -> tuple[int, int]:
    """Read a settlement-month label such as ``Jan2026`` or ``June2027``."""
    match = LABEL.match(str(label).strip())
    if match is None or match.group(1).lower() not in MONTHS:
        raise ValueError(f"row {row}: unreadable settlement month {label!r}")
    return int(match.group(2)), MONTHS[match.group(1).lower()]


def class_dates(values: tuple[Any, ...], year: int, month: int, row: int) -> dict[str, str]:
    """Copy the four class cells, each a midnight date inside the labelled month."""
    dates: dict[str, str] = {}
    for name, value in zip(CLASSES, values[2:6], strict=True):
        if not isinstance(value, datetime.datetime) or value.time() != datetime.time(0, 0):
            raise ValueError(f"row {row}: Class {name.upper()} cell {value!r} is not a date")
        if (value.year, value.month) != (year, month):
            raise ValueError(f"row {row}: Class {name.upper()} date {value.date()} is outside {year}-{month:02d}")
        dates[name] = value.date().isoformat()
    return dates


def transcribe(payload: bytes) -> dict[str, Any]:
    """Transcribe every month of the readable sheet."""
    book = openpyxl.load_workbook(io.BytesIO(payload), read_only=True, data_only=True)
    rows = [
        (number, values)
        for number, values in enumerate(book[SHEET].iter_rows(values_only=True), start=1)
        if any(value is not None for value in values)
    ]
    header = tuple(rows[0][1][: len(HEADER)])
    if header != HEADER:
        raise ValueError(f"unexpected header {header!r}")
    body = rows[1:]
    if len(body) % 2:
        raise ValueError("Notification and Settlement rows must come in pairs")
    months: list[dict[str, Any]] = []
    notes: list[dict[str, Any]] = []
    for (first_row, first), (second_row, second) in zip(body[::2], body[1::2], strict=True):
        if (first[1], second[1]) != ("Notification", "Settlement") or first[0] != second[0]:
            raise ValueError(f"rows {first_row}-{second_row}: expected one month's Notification then Settlement")
        year, month = parse_label(first[0], first_row)
        months.append({
            "year": year,
            "month": month,
            "label": first[0],
            "notification": class_dates(first, year, month, first_row),
            "settlement": class_dates(second, year, month, second_row),
        })
        notes.extend(
            {"row": number, "label": values[0], "date_type": values[1], "note": values[6]}
            for number, values in ((first_row, first), (second_row, second))
            if len(values) > 6 and values[6] is not None
        )
    keys = [(entry["year"], entry["month"]) for entry in months]
    if keys != sorted(set(keys)):
        raise ValueError("settlement months must be unique and in calendar order")
    return {
        "meta": {
            "source": "SIFMA, MBS Notification and Settlement Dates",
            "page": PAGE,
            "url": URL,
            "sha256": SHA256,
            "retrieved": RETRIEVED,
            "workbook_modified": book.properties.modified.date().isoformat(),
            "sheet": SHEET,
            "notes": notes,
            "first_month": f"{keys[0][0]}-{keys[0][1]:02d}",
            "last_month": f"{keys[-1][0]}-{keys[-1][1]:02d}",
            "generator": "finstack-quant/core/tests/golden/extract_sifma_settlements.py",
        },
        "months": months,
    }


def main() -> None:
    """Write the transcription."""
    fixture = transcribe(fetch())
    OUT.write_text(json.dumps(fixture, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
