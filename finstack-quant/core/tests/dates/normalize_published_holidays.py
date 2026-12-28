"""Rewrite the Japan and Hong Kong holiday fixtures from their pinned primary sources.

Run from the repository root::

    uv run --no-sync python finstack-quant/core/tests/dates/normalize_published_holidays.py \
        --fetch target/holiday-sources

``published_holiday_sources.json`` pins each source by URL, edition, retrieval
date and SHA-256. ``--fetch`` downloads every source into the given directory with ``curl``;
without it the directory must already hold the downloads, named by the last
URL path segment. A byte change in any source stops the script before it
writes. The 1999 LegCo paper is a PDF read with ``pdftotext`` (poppler).

Outputs, one ``year,month,day`` row per date:

- ``japan_public_holidays.csv``: every national holiday and substitute day of
  the Cabinet Office list from 1970, the first year the ``jpto`` and ``jpx``
  calendars cover.
- ``hong_kong_general_holidays.csv``: the gazetted general holidays other than
  Sundays for each listed year. Every listed weekday is checked against the
  date, and each year must have the statutory count of 17.
"""

from __future__ import annotations

import argparse
import csv
import datetime as dt
import hashlib
import html
import io
import json
from pathlib import Path
import re
import shutil
import subprocess

FIXTURES = Path(__file__).resolve().parent / "fixtures"
SOURCES = FIXTURES / "published_holiday_sources.json"
JAPAN_FIRST_YEAR = 1970
HK_GENERAL_HOLIDAYS_PER_YEAR = 17
MONTHS = (
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
)
WEEKDAYS = ("Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday")
MONTH = "(" + "|".join(MONTHS) + ")"
WEEKDAY = "(" + "|".join(WEEKDAYS) + ")"


def tool(name: str) -> str:
    """Return the absolute path of a required command-line tool."""
    path = shutil.which(name)
    if path is None:
        raise SystemExit(f"{name} is required")
    return path


def plain_text(raw: bytes) -> str:
    """Return the visible text of an HTML page with entities decoded."""
    text = re.sub(r"<[^>]+>", " ", raw.decode("utf-8"))
    return html.unescape(text).replace("\xa0", " ")


def dated(year: int, month: str, day: str, weekday: str) -> dt.date:
    """Build a listed date and reject it when the listed weekday disagrees."""
    date = dt.date(year, MONTHS.index(month) + 1, int(day))
    if WEEKDAYS[date.weekday()] != weekday:
        raise ValueError(f"{date} is listed as {weekday}")
    return date


def hong_kong_dates(source: dict, raw: bytes) -> list[dt.date]:
    """Extract one year's gazetted general holidays from a Hong Kong source."""
    year = source["year"]
    if source["format"] == "legco_pdf":
        text = subprocess.run(  # noqa: S603 - fixed arguments
            [tool("pdftotext"), "-layout", "-", "-"], input=raw, capture_output=True, check=True
        ).stdout.decode("utf-8")
        rows = [(m, d, w) for w, d, m in re.findall(WEEKDAY + r"\s+(\d{1,2}) " + MONTH, text)]
    elif source["format"] == "gia_press":
        rows = re.findall(MONTH + r"\s+(\d{1,2})\s+" + WEEKDAY, plain_text(raw))
    elif source["format"] == "govhk_table":
        rows = [(m, d, w) for d, m, w in re.findall(r"(\d{1,2})\s+" + MONTH + r"\s+" + WEEKDAY, plain_text(raw))]
    else:
        raise ValueError(f"unknown format {source['format']}")
    dates = sorted({dated(year, month, day, weekday) for month, day, weekday in rows})
    if len(dates) != HK_GENERAL_HOLIDAYS_PER_YEAR:
        raise ValueError(f"{year}: expected {HK_GENERAL_HOLIDAYS_PER_YEAR} general holidays, got {dates}")
    return dates


def japan_dates(raw: bytes) -> list[dt.date]:
    """Extract the Cabinet Office holidays from the first covered year."""
    reader = csv.reader(io.StringIO(raw.decode("shift_jis")))
    next(reader)
    dates = [dt.date(*map(int, row[0].split("/"))) for row in reader if row]
    return sorted(date for date in dates if date.year >= JAPAN_FIRST_YEAR)


def write(path: Path, dates: list[dt.date]) -> None:
    """Write sorted dates as ``year,month,day`` rows."""
    rows = ["year,month,day", *(f"{d.year},{d.month},{d.day}" for d in dates)]
    path.write_text("\n".join(rows) + "\n", encoding="utf-8")


def main() -> None:
    """Verify every pinned source and rewrite the fixtures."""
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("downloads", type=Path, help="directory holding the source downloads")
    parser.add_argument("--fetch", action="store_true", help="download every source first")
    args = parser.parse_args()
    args.downloads.mkdir(parents=True, exist_ok=True)

    outputs: dict[str, list[dt.date]] = {}
    for source in json.loads(SOURCES.read_text(encoding="utf-8"))["sources"]:
        local = args.downloads / source["url"].rsplit("/", 1)[1]
        if args.fetch:
            subprocess.run(  # noqa: S603 - fixed arguments and pinned https URLs
                [tool("curl"), "-fsSL", "-A", "Mozilla/5.0", "-o", str(local), source["url"]], check=True
            )
        raw = local.read_bytes()
        digest = hashlib.sha256(raw).hexdigest()
        if digest != source["sha256"]:
            raise SystemExit(f"{source['url']}: SHA-256 {digest} differs from the pinned {source['sha256']}")
        dates = japan_dates(raw) if source["format"] == "cao_csv" else hong_kong_dates(source, raw)
        outputs.setdefault(source["fixture"], []).extend(dates)

    for fixture, dates in outputs.items():
        write(FIXTURES / fixture, sorted(dates))


if __name__ == "__main__":
    main()
