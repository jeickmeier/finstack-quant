"""Generate the Chinese lunar festival and Japanese equinox date tables.

Each table holds one Gregorian date per year in ``FIRST_YEAR..=LAST_YEAR``:

- Chinese New Year (春节) = 1st day of the 1st lunar month.
- Dragon Boat Festival (端午节) = 5th day of the 5th lunar month.
- Mid-Autumn Festival (中秋节) = 15th day of the 8th lunar month.
- Buddha's Birthday (佛誕) = 8th day of the 4th lunar month.
- Chung Yeung Festival (重陽節) = 9th day of the 9th lunar month.
- Ching Ming is the 清明 solar term in UTC+8; Japanese equinoxes are the
  春分/秋分 solar terms in UTC+9.

Dates come from the ``lunar_python`` release pinned by the mise task, except the dated ``OVERRIDES`` taken from the Hong Kong
Observatory conversion tables where the library disagrees with them. The
tables are generated for the whole range; per-calendar year gating (e.g.
``from_year: 2008``) belongs to the JSON calendar definitions.

``data/lunar_tables.provenance.json`` records each table's range, SHA-256,
civil time, how far it was checked against a published primary source, and
where later years are projections. This script refreshes the range and SHA-256
fields; the verification fields are maintained by hand from ``--verify-hko``
and the pinned sources.

Regenerate with ``mise run core-lunar-tables``. Re-check the lunar tables
against downloaded HKO ``T<year>e.txt`` files with::

    uv run --no-project --with lunar_python==1.5.1 python finstack-quant/core/build/gen_lunar_festivals.py --verify-hko DIR
"""

from __future__ import annotations

import argparse
from datetime import datetime, timedelta
import hashlib
from importlib.metadata import version
import json
from pathlib import Path
import re
import sys

from lunar_python import Lunar, Solar

CRATE_ROOT = Path(__file__).resolve().parents[1]
PROVENANCE = "lunar_tables.provenance.json"
FIRST_YEAR = 1970
LAST_YEAR = 2150

LUNAR_FESTIVALS = {
    "chinese_new_year": (1, 1),
    "dragon_boat": (5, 5),
    "mid_autumn": (8, 15),
    "buddhas_birthday": (4, 8),
    "chung_yeung": (9, 9),
}
# Solar term name and hours added to the library's UTC+8 instant for local time.
SOLAR_TERMS = {
    "qing_ming": ("清明", 0),
    "vernal_equinox_jp": ("春分", 1),
    "autumnal_equinox_jp": ("秋分", 1),
}
# (table, year) -> (month, day) published by the Hong Kong Observatory where
# lunar_python differs; each is cited in the provenance file.
OVERRIDES = {
    ("chung_yeung", 2057): (10, 6),
}


def festival_dates(lunar_month: int, lunar_day: int) -> list[tuple[int, int, int]]:
    """Resolve a lunar month and day to its Gregorian date in every table year."""
    rows = []
    for year in range(FIRST_YEAR, LAST_YEAR + 1):
        solar = Lunar.fromYmd(year, lunar_month, lunar_day).getSolar()
        if solar.getYear() != year:
            raise ValueError(f"lunar {lunar_month}/{lunar_day} of {year} fell in {solar.getYear()}")
        rows.append((year, solar.getMonth(), solar.getDay()))
    return rows


def solar_term_dates(name: str, hours_after_utc8: int) -> list[tuple[int, int, int]]:
    """Resolve a solar term to the local civil date in every table year."""
    rows = []
    for year in range(FIRST_YEAR, LAST_YEAR + 1):
        solar = Solar.fromYmd(year, 4, 1).getLunar().getJieQiTable()[name]
        instant = datetime(
            solar.getYear(), solar.getMonth(), solar.getDay(), solar.getHour(), solar.getMinute(), solar.getSecond()
        ) + timedelta(hours=hours_after_utc8)
        rows.append((year, instant.month, instant.day))
    return rows


def tables() -> dict[str, list[tuple[int, int, int]]]:
    """Every table with the dated HKO overrides applied."""
    result = {name: festival_dates(*day) for name, day in LUNAR_FESTIVALS.items()}
    result |= {name: solar_term_dates(*term) for name, term in SOLAR_TERMS.items()}
    for (name, year), (month, day) in OVERRIDES.items():
        result[name][year - FIRST_YEAR] = (year, month, day)
    return result


def csv_text(rows: list[tuple[int, int, int]]) -> str:
    """Render year, month and day rows in year order."""
    return "\n".join(["year,month,day", *(f"{y},{m},{d}" for y, m, d in rows)]) + "\n"


def write(data_dir: Path) -> None:
    """Write the CSVs and refresh their range and SHA-256 in the provenance file."""
    provenance_path = data_dir / PROVENANCE
    provenance = json.loads(provenance_path.read_text(encoding="utf-8"))
    provenance["library"] = f"lunar_python=={version('lunar_python')}"
    for name, rows in tables().items():
        text = csv_text(rows)
        (data_dir / f"{name}.csv").write_text(text, encoding="utf-8")
        entry = provenance["tables"][name]
        entry["first_year"], entry["last_year"] = FIRST_YEAR, LAST_YEAR
        entry["sha256"] = hashlib.sha256(text.encode()).hexdigest()
    provenance_path.write_text(json.dumps(provenance, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def hko_dates(path: Path, year: int) -> tuple[dict[tuple[int, int], tuple[int, int]], tuple[int, int] | None]:
    """Parse one HKO conversion table into regular-month lunar days and Ching Ming.

    A repeated month label marks the leap month, so the first occurrence of a
    lunar (month, day) in the Gregorian year is the regular month's.
    """
    lunar: dict[tuple[int, int], tuple[int, int]] = {}
    ching_ming = None
    month = None
    for line in path.read_text(encoding="latin-1").splitlines():
        match = re.match(r"(\d+)/(\d+)/(\d+)\s+(.*?)\s{2,}\w+day\s*(.*)$", line.rstrip())
        if not match:
            continue
        g_year, g_month, g_day = map(int, match.group(1, 2, 3))
        label, term = match.group(4).strip(), match.group(5).strip()
        start = re.match(r"(\d+)(?:st|nd|rd|th) Lunar [Mm]onth", label)
        if start:
            month, day = int(start.group(1)), 1
        else:
            day = int(label)
        if g_year == year and month is not None:
            lunar.setdefault((month, day), (g_month, g_day))
        if g_year == year and term == "Bright & Clear":
            ching_ming = (g_month, g_day)
    return lunar, ching_ming


def verify_hko(hko_dir: Path) -> int:
    """Count table rows that differ from every HKO ``T<year>e.txt`` in ``hko_dir``."""
    generated = tables()
    mismatches = 0
    years = sorted(int(p.stem[1:-1]) for p in hko_dir.glob("T*e.txt"))
    for year in years:
        lunar, ching_ming = hko_dates(hko_dir / f"T{year}e.txt", year)
        published = {name: lunar.get(day) for name, day in LUNAR_FESTIVALS.items()} | {"qing_ming": ching_ming}
        for name, date in published.items():
            ours = generated[name][year - FIRST_YEAR][1:]
            if ours != date:
                mismatches += 1
                sys.stdout.write(f"{name} {year}: table {ours}, HKO {date}\n")
    sys.stdout.write(f"Checked {len(years)} HKO years ({years[0]}-{years[-1]}): {mismatches} mismatches.\n")
    return mismatches


def main() -> None:
    """Write the tables, or compare them with downloaded HKO conversion tables."""
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--verify-hko", type=Path, metavar="DIR")
    args = parser.parse_args()
    if args.verify_hko:
        raise SystemExit(1 if verify_hko(args.verify_hko) else 0)
    write(CRATE_ROOT / "data")
    sys.stdout.write(f"Wrote {len(LUNAR_FESTIVALS) + len(SOLAR_TERMS)} tables for {FIRST_YEAR}-{LAST_YEAR}.\n")


if __name__ == "__main__":
    main()
