"""Independent reference for ``core/tests/golden/data/period_calendar_reference.json``.

Run from the repository root with
``uv run --no-sync python -m goldens.generators.academic.period_calendar_reference``.
The script does not import the engine. It derives every expected reporting
period, boundary date, step, ordering and LTM window from the cited rules
below with Python's ``datetime`` (``date.isocalendar``/``date.fromisocalendar``
for ISO weeks) and ``calendar.monthrange`` for month lengths, and writes the
fixture.

Dates outside Python's year range 1..9999 (year zero and negative years) use
the proleptic Gregorian 400-year cycle: 400 Gregorian years hold exactly
146,097 days, which is 20,871 whole weeks, so leap years, weekdays and ISO week
numbering repeat with period 400 years (Dershowitz & Reingold (2018), ch. 2
and 5). A date is mapped into Python's range by adding a multiple of 400
years and the same multiple of 146,097 day numbers, and mapped back after.
The engine's supported date domain is the calendar years -9999..=9999; a
period whose start or exclusive end leaves that domain is rejected.

References:
- ISO 8601-1:2019 (2019), *Date and time - Representations for information
  interchange - Part 1: Basic rules*: calendar dates in the proleptic
  Gregorian calendar (year 0000 precedes year 0001) and week dates, where a
  week runs Monday to Sunday and week 01 of a week-year contains its first
  Thursday, so a week-year has 52 or 53 weeks.
- Dershowitz, N. & Reingold, E. M. (2018), *Calendrical Calculations: The
  Ultimate Edition*, Cambridge University Press: the 146,097-day Gregorian
  cycle and the ISO week-date calendar.
- Python Software Foundation (2025), *datetime - Basic date and time types*,
  Python 3.14 documentation: ``date.isocalendar`` and ``date.fromisocalendar``
  implement the ISO 8601 week date.
- CORE-CONVENTIONS-014 (2026), accepted reporting-period/LTM package,
  ``docs/decisions/financial/core-conventions/014-fiscal-periods-ltm.md``:
  fiscal opening and label rule (#2), fiscal day/week/month-block partitions
  from the clamped opening (#3), identifier grammar (#5), range and actuals
  rules (#6), stepping (#7), structural ordering (#8), plan restoration (#10)
  and LTM geometry (#11, #12). Clamped month addition is CORE-CONVENTIONS-007.
"""

from __future__ import annotations

import calendar
import datetime as dt
import json
from pathlib import Path
import re

OUT = Path("finstack-quant/core/tests/golden/data/period_calendar_reference.json")
MODULE = "goldens.generators.academic.period_calendar_reference"

CYCLE_YEARS = 400
CYCLE_DAYS = 146_097
MIN_YEAR = -9999
MAX_YEAR = 9999
MAX_PERIODS = 100_000
I32 = (-(2**31), 2**31 - 1)

CAPACITY = {"D": 366, "W": 53, "M": 12, "Q": 4, "H": 2, "A": 1}
RANK = {"D": 0, "W": 1, "M": 2, "Q": 3, "H": 4, "A": 5}
KIND_NAME = {"D": "daily", "W": "weekly", "M": "monthly", "Q": "quarterly", "H": "semi_annual", "A": "annual"}
BLOCK_MONTHS = {"M": 1, "Q": 3, "H": 6, "A": 12}


class RejectedError(Exception):
    """The cited rules reject the request."""


# Proleptic Gregorian day numbers through the 400-year cycle.


def _cycles(year: int) -> int:
    """Whole 400-year cycles that move ``year`` into Python's date range."""
    return (4000 - year) // CYCLE_YEARS


def day_number(year: int, month: int, day: int) -> int:
    """Proleptic Gregorian day number of a calendar date (Python ordinal scale)."""
    k = _cycles(year)
    return dt.date(year + CYCLE_YEARS * k, month, day).toordinal() - k * CYCLE_DAYS


def _shifted(n: int) -> tuple[dt.date, int]:
    k = (dt.date(4000, 1, 1).toordinal() - n) // CYCLE_DAYS
    return dt.date.fromordinal(n + k * CYCLE_DAYS), k


def ymd(n: int) -> tuple[int, int, int]:
    """Calendar date of a day number."""
    date, k = _shifted(n)
    return (date.year - CYCLE_YEARS * k, date.month, date.day)


def month_length(year: int, month: int) -> int:
    """Days in a month of a proleptic Gregorian year."""
    return calendar.monthrange(year + CYCLE_YEARS * _cycles(year), month)[1]


def year_length(year: int) -> int:
    """Days in a proleptic Gregorian year."""
    return day_number(year + 1, 1, 1) - day_number(year, 1, 1)


def iso_weeks(year: int) -> int:
    """ISO 8601 weeks in a week-year: the week of 28 December."""
    return dt.date(year + CYCLE_YEARS * _cycles(year), 12, 28).isocalendar().week


def iso_monday(year: int, week: int) -> int:
    """Day number of the Monday that opens an ISO week."""
    k = _cycles(year)
    return dt.date.fromisocalendar(year + CYCLE_YEARS * k, week, 1).toordinal() - k * CYCLE_DAYS


def iso_week_of(n: int) -> tuple[int, int]:
    """ISO week-year and week containing a day number."""
    date, k = _shifted(n)
    iso = date.isocalendar()
    return (iso.year - CYCLE_YEARS * k, iso.week)


def add_months(n: int, months: int) -> int:
    """CORE-CONVENTIONS-007 clamped month addition: keep the day, clamp to month end."""
    year, month, day = ymd(n)
    new_year, month0 = divmod(year * 12 + month - 1 + months, 12)
    return day_number(new_year, month0 + 1, min(day, month_length(new_year, month0 + 1)))


MIN_DAY = day_number(MIN_YEAR, 1, 1)
MAX_DAY = day_number(MAX_YEAR, 12, 31)


def representable(start: int, end: int) -> tuple[int, int]:
    """Require a period's start and exclusive end to be supported dates."""
    if start < MIN_DAY or end > MAX_DAY:
        raise RejectedError(f"bounds {ymd(start)}..{ymd(end)} leave the supported years")
    return start, end


# Period bounds (record #1 Gregorian, #2/#3 fiscal).


def gregorian_index_max(year: int, kind: str) -> int:
    """Highest Gregorian index of ``kind`` in ``year``."""
    if kind == "D":
        return year_length(year)
    if kind == "W":
        return iso_weeks(year)
    return CAPACITY[kind]


def fiscal_opening(config: tuple[int, int], label: int) -> int:
    """Record #2: January 1 keeps its label year; every other opening is label - 1."""
    month, day = config
    year = label if config == (1, 1) else label - 1
    return day_number(year, month, min(day, month_length(year, month)))


def bounds(config: tuple[int, int] | None, year: int, kind: str, index: int) -> tuple[int, int]:
    """Half-open bounds of a period, or ``RejectedError``."""
    if config is None:
        if not 1 <= index <= gregorian_index_max(year, kind):
            raise RejectedError(f"{kind}{index} does not exist in {year}")
        if kind == "D":
            start = day_number(year, 1, 1) + index - 1
            return representable(start, start + 1)
        if kind == "W":
            start = iso_monday(year, index)
            return representable(start, start + 7)
        step = BLOCK_MONTHS[kind]
        start = day_number(year, (index - 1) * step + 1, 1)
        end = day_number(year + 1, 1, 1) if index == CAPACITY[kind] else day_number(year, index * step + 1, 1)
        return representable(start, end)
    opening = fiscal_opening(config, year)
    following = fiscal_opening(config, year + 1)
    if not 1 <= index <= CAPACITY[kind]:
        raise RejectedError(f"fiscal {kind}{index} exceeds its capacity")
    if kind == "D":
        start = opening + index - 1
        if start >= following:
            raise RejectedError(f"FY{year} has only {following - opening} days")
        return representable(start, start + 1)
    if kind == "W":
        start = opening + 7 * (index - 1)
        if start >= following:
            raise RejectedError(f"FY{year} has no week {index}")
        return representable(start, min(start + 7, following))
    step = BLOCK_MONTHS[kind]
    start = add_months(opening, (index - 1) * step)
    end = following if index == CAPACITY[kind] else add_months(opening, index * step)
    return representable(start, end)


def containing(config: tuple[int, int] | None, n: int, kind: str) -> tuple[int, int]:
    """Year label and index of the period of ``kind`` containing day ``n``."""
    if config is None:
        year = ymd(n)[0]
        if kind == "D":
            return year, n - day_number(year, 1, 1) + 1
        if kind == "W":
            return iso_week_of(n)
        month = ymd(n)[1]
        return year, (month - 1) // BLOCK_MONTHS[kind] + 1
    year = ymd(n)[0]
    label = next(f for f in (year, year + 1) if fiscal_opening(config, f) <= n < fiscal_opening(config, f + 1))
    opening = fiscal_opening(config, label)
    if kind == "D":
        return label, n - opening + 1
    if kind == "W":
        return label, (n - opening) // 7 + 1
    for index in range(1, CAPACITY[kind] + 1):
        start = add_months(opening, (index - 1) * BLOCK_MONTHS[kind])
        end = (
            fiscal_opening(config, label + 1)
            if index == CAPACITY[kind]
            else add_months(opening, index * BLOCK_MONTHS[kind])
        )
        if start <= n < end:
            return label, index
    raise AssertionError("fiscal blocks partition the year")


# Identifier grammar (record #5).

ID_RE = re.compile(r"(FY)?([+-]?[0-9]+)(?:([DWMQH])([0-9]+))?", re.IGNORECASE | re.ASCII)


def canonical(fiscal: bool, year: int, kind: str, index: int) -> str:
    """Canonical text of an identifier (zero-padded D/W/M indices)."""
    prefix = "FY" if fiscal else ""
    width = {"D": 3, "W": 2, "M": 2}.get(kind, 0)
    return prefix + str(year) + ("" if kind == "A" else f"{kind}{index:0{width}d}")


def parse(text: str, context: tuple[int, int] | str | None) -> tuple[bool, int, str, int]:
    """Parse under ``"standalone"``, the Gregorian builder (``None``) or a fiscal builder."""
    match = ID_RE.fullmatch(text.strip(" "))
    if match is None:
        raise RejectedError("malformed identifier")
    prefixed, year_text, designator, index_text = match.groups()
    year = int(year_text)
    if not I32[0] <= year <= I32[1]:
        raise RejectedError("year does not fit i32")
    kind = designator.upper() if designator else "A"
    index = int(index_text) if index_text else 1
    if index < 1:
        raise RejectedError("index must be at least 1")
    if context == "standalone":
        fiscal = prefixed is not None
    elif context is None:
        if prefixed is not None:
            raise RejectedError("FY identifier in a Gregorian builder")
        fiscal = False
    else:
        fiscal = True
    if fiscal and index > CAPACITY[kind]:
        raise RejectedError("fiscal index exceeds its symbolic capacity")
    if not fiscal:
        bounds(None, year, kind, index)
    elif context not in ("standalone", None):
        bounds(context, year, kind, index)
    return fiscal, year, kind, index


def shift(config: tuple[int, int] | None, period: str, by: int) -> str:
    """Record #7: validate the source, then step in its calendar."""
    fiscal, year, kind, index = parse(period, "standalone")
    if fiscal != (config is not None):
        raise RejectedError("identifier and calendar disagree")
    start, _ = bounds(config, year, kind, index)
    if kind == "D" or (kind == "W" and config is None):
        target = start + by * (1 if kind == "D" else 7)
        if not MIN_DAY <= target <= MAX_DAY:
            raise RejectedError("target date leaves the supported years")
        year, index = containing(config, target, kind)
    else:
        slots = CAPACITY[kind]
        year, slot = divmod(year * slots + index - 1 + by, slots)
        index = slot + 1
        if not I32[0] <= year <= I32[1]:
            raise RejectedError("target year does not fit i32")
    bounds(config, year, kind, index)
    return canonical(fiscal, year, kind, index)


def parse_range(config: tuple[int, int] | None, text: str) -> tuple[tuple, tuple]:
    """Record #6 range grammar under a builder context."""
    if text.count("..") != 1:
        raise RejectedError("range needs exactly one '..'")
    left, right = (part.strip(" ") for part in text.split(".."))
    start = parse(left, config)
    if re.fullmatch(r"[DWMQH][0-9]+", right, re.IGNORECASE | re.ASCII):
        if right[0].upper() != start[2]:
            raise RejectedError("relative end designator differs from the start kind")
        index = int(right[1:])
        if index < 1:
            raise RejectedError("index must be at least 1")
        end = (start[0], start[1], start[2], index)
        if start[0] and index > CAPACITY[start[2]]:
            raise RejectedError("fiscal index exceeds its symbolic capacity")
        bounds(config, end[1], end[2], end[3])
    elif start[2] == "A" and right[:1].isalpha() and right[:2].upper() != "FY":
        raise RejectedError("annual range needs an absolute end year")
    else:
        end = parse(right, config)
    if start[2] != end[2]:
        raise RejectedError("range endpoints differ in kind")
    if (start[1], start[3]) > (end[1], end[3]):
        raise RejectedError("reversed range")
    return start, end


def build(config: tuple[int, int] | None, text: str, cutoff: str | None) -> list[tuple[str, bool]]:
    """Periods and actual flags of a range under a calendar and cutoff."""
    start, end = parse_range(config, text)
    cut = None
    if cutoff is not None:
        cut = parse(cutoff, config)
        if cut[2] != start[2]:
            raise RejectedError("cutoff kind differs from the range kind")
    fiscal, kind = start[0], start[2]
    ids: list[tuple[int, int]] = []
    count = 0
    for year in range(start[1], end[1] + 1):
        first = start[3] if year == start[1] else 1
        if year == end[1]:
            last = end[3]
        elif fiscal:
            last = fiscal_opening(config, year + 1) - fiscal_opening(config, year) if kind == "D" else CAPACITY[kind]
        else:
            last = gregorian_index_max(year, kind)
        count += last - first + 1
        if count > MAX_PERIODS:
            raise RejectedError("range exceeds 100,000 periods")
        ids.extend((year, index) for index in range(first, last + 1))
    for year, index in ids:
        bounds(config, year, kind, index)
    return [
        (canonical(fiscal, year, kind, index), cut is not None and (year, index) <= (cut[1], cut[3]))
        for year, index in ids
    ]


def date_list(n: int) -> list[int]:
    """Day number as a ``[year, month, day]`` list."""
    return list(ymd(n))


def outcome(fn):
    """Result of ``fn`` and ``None``, or ``None`` and the rejection reason."""
    try:
        return fn(), None
    except RejectedError as rejected:
        return None, str(rejected)


# Case families.

OCT1, JAN1, JAN15, JAN31, AUG31, FEB29, FEB30, FEB31 = (
    (10, 1),
    (1, 1),
    (1, 15),
    (1, 31),
    (8, 31),
    (2, 29),
    (2, 30),
    (2, 31),
)


def parse_cases() -> list[dict]:
    """Grammar cases: canonical text or rejection."""
    inputs = [
        "2025Q1",
        " 2025q1 ",
        "+0002025Q01",
        "fy2025m3",
        "FY2025M03",
        "2025",
        "+2025",
        "-1",
        "-0001",
        "0",
        "0D366",
        "-1D366",
        "-4D366",
        "2024D366",
        "2023D366",
        "2020W53",
        "2021W53",
        "2026W53",
        "FY2025D366",
        "FY2025D367",
        "FY2025W53",
        "FY2025W54",
        "FY2025M13",
        "FY2147483647Q4",
        "FY-2147483648H2",
        "2147483648",
        "-2147483649",
        "9999",
        "9999M12",
        "9999M11",
        "9999D365",
        "9999D364",
        "9999W52",
        "-9999",
        "-9999D001",
        "-9999W01",
        "-9999W02",
        "2025 Q1",
        "2025-Q1",
        "2025QQ1",
        "2025Q",
        "2025Q0",
        "2025Q5",
        "2025H3",
        "2025M00",
        "2025Q1.0",
        "2025e1",
        "FYFY2025",
        "FY 2025",
        "2025Q+1",
        "Q1",
        "",
        "2025A1",
        "2025D0366",
        "fy+0007w5",
    ]
    cases = []
    for number, text in enumerate(inputs):
        result, rejected = outcome(lambda text=text: canonical(*parse(text, "standalone")))
        case = {"family": "parse", "id": f"parse_{number:02d}", "input": text}
        case.update({"canonical": result} if rejected is None else {"rejected": rejected})
        cases.append(case)
    return cases


def bounds_cases() -> list[dict]:
    """Half-open bounds of standalone and fiscal identifiers."""
    requests = [
        (None, "2020W53"),
        (None, "2021W01"),
        (None, "2026W53"),
        (None, "2004W53"),
        (None, "2009W01"),
        (None, "2024D366"),
        (None, "2025D365"),
        (None, "0D366"),
        (None, "0W01"),
        (None, "0W52"),
        (None, "-1W52"),
        (None, "-1D365"),
        (None, "-1Q4"),
        (None, "-4D060"),
        (None, "2025H2"),
        (None, "2024M02"),
        (None, "9999M11"),
        (None, "9999D364"),
        (None, "9999W52"),
        (None, "-9999"),
        (None, "-9999D001"),
        (None, "-9999W02"),
        (JAN1, "FY2025"),
        (JAN15, "FY2025"),
        (OCT1, "FY2025"),
        (OCT1, "FY2025Q1"),
        (OCT1, "FY2025M12"),
        (FEB29, "FY2024"),
        (FEB29, "FY2024M01"),
        (FEB29, "FY2024M02"),
        (FEB29, "FY2024M12"),
        (FEB29, "FY2025"),
        (FEB29, "FY2024D366"),
        (FEB29, "FY2025D365"),
        (FEB29, "FY2025D366"),
        (FEB30, "FY2024Q4"),
        (FEB31, "FY2025H1"),
        (JAN31, "FY2024M01"),
        (JAN31, "FY2024M02"),
        (JAN31, "FY2024M03"),
        (JAN31, "FY2025M01"),
        (AUG31, "FY2025Q1"),
        (AUG31, "FY2025Q2"),
        (AUG31, "FY2025Q3"),
        (AUG31, "FY2025Q4"),
        (OCT1, "FY2025W52"),
        (OCT1, "FY2025W53"),
        (OCT1, "FY2024W53"),
        (JAN1, "FY2024W53"),
        (JAN1, "FY2025W53"),
        (OCT1, "FY2025D365"),
        (OCT1, "FY2025D366"),
        (OCT1, "FY2024D366"),
        (OCT1, "FY0D001"),
        (OCT1, "FY-9998"),
        (OCT1, "FY-9999"),
        (JAN1, "FY-9999"),
        (OCT1, "FY10000M01"),
        (OCT1, "FY10000M02"),
        (OCT1, "FY10000M03"),
        (OCT1, "FY10000"),
        (OCT1, "FY10000D001"),
        (OCT1, "FY10000W01"),
        (OCT1, "FY10000D092"),
        (OCT1, "FY10000D093"),
        (OCT1, "FY10000W13"),
        (OCT1, "FY10000W14"),
    ]
    cases = []
    for number, (config, text) in enumerate(requests):

        def resolve(config=config, text=text):
            fiscal, year, kind, index = parse(text, "standalone")
            if fiscal != (config is not None):
                raise RejectedError("identifier and calendar disagree")
            return bounds(config, year, kind, index)

        result, rejected = outcome(resolve)
        case = {"family": "bounds", "id": f"bounds_{number:02d}", "calendar": config, "period": text}
        if rejected is None:
            case.update({"start": date_list(result[0]), "end": date_list(result[1])})
        else:
            case["rejected"] = rejected
        cases.append(case)
    return cases


def from_date_cases() -> list[dict]:
    """Period containing a date for each kind and calendar."""
    requests = [
        (None, "W", (2021, 1, 1)),
        (None, "W", (2024, 12, 30)),
        (None, "W", (2027, 1, 1)),
        (None, "W", (2005, 1, 2)),
        (None, "W", (2008, 12, 29)),
        (None, "W", (0, 1, 1)),
        (None, "W", (-1, 12, 31)),
        (None, "D", (0, 12, 31)),
        (None, "D", (-1, 12, 31)),
        (None, "Q", (-1, 11, 30)),
        (None, "W", (-9999, 1, 1)),
        (None, "W", (-9999, 1, 8)),
        (None, "D", (9999, 12, 30)),
        (None, "D", (9999, 12, 31)),
        (None, "M", (9999, 12, 31)),
        (None, "W", (9999, 12, 31)),
        (OCT1, "A", (2024, 9, 30)),
        (OCT1, "A", (2024, 10, 1)),
        (OCT1, "W", (2025, 9, 30)),
        (OCT1, "D", (2025, 9, 30)),
        (JAN15, "A", (2024, 1, 14)),
        (JAN15, "A", (2024, 1, 15)),
        (FEB29, "M", (2023, 3, 27)),
        (FEB29, "M", (2023, 3, 28)),
        (FEB29, "D", (2024, 2, 28)),
        (FEB29, "W", (2024, 2, 28)),
        (FEB29, "A", (2024, 2, 29)),
        (FEB29, "A", (2025, 2, 27)),
        (FEB29, "A", (2025, 2, 28)),
        (JAN31, "M", (2024, 3, 30)),
        (JAN31, "M", (2024, 3, 31)),
        (AUG31, "Q", (2025, 2, 28)),
        (AUG31, "Q", (2025, 3, 1)),
        (OCT1, "D", (9999, 10, 1)),
        (OCT1, "M", (9999, 11, 30)),
        (OCT1, "Q", (9999, 10, 1)),
    ]
    cases = []
    for number, (config, kind, date) in enumerate(requests):

        def classify(config=config, kind=kind, date=date):
            year, index = containing(config, day_number(*date), kind)
            bounds(config, year, kind, index)
            return canonical(config is not None, year, kind, index)

        result, rejected = outcome(classify)
        case = {
            "family": "from_date",
            "id": f"from_date_{number:02d}",
            "calendar": config,
            "kind": KIND_NAME[kind],
            "date": list(date),
        }
        case.update({"period": result} if rejected is None else {"rejected": rejected})
        cases.append(case)
    return cases


def range_cases() -> list[dict]:
    """Range expansion, cutoffs and the resource cap."""
    first_day = day_number(2000, 1, 1)
    cap_year, cap_index = containing(None, first_day + MAX_PERIODS - 1, "D")
    over_year, over_index = containing(None, first_day + MAX_PERIODS, "D")
    at_cap = canonical(False, cap_year, "D", cap_index)
    over_cap = canonical(False, over_year, "D", over_index)
    requests = [
        (None, "2025Q1..Q4", None),
        (None, "2025Q1..QQ4", None),
        (None, "2025Q1..M4", None),
        (None, "2025Q3..2025Q3", None),
        (None, "2025Q4..2025Q1", None),
        (None, "2025Q1..2025M04", None),
        (None, "-1Q3..0Q2", None),
        (None, "-2..+1", None),
        (None, "2024..2026", None),
        (None, "2024..Q4", None),
        (None, "2020W52..2021W02", None),
        (None, "2024D365..2025D002", None),
        (None, "FY2025Q1..Q4", None),
        (None, "2025Q1..FY2025Q4", None),
        (None, "2025Q1..Q4..Q4", None),
        (None, "2025Q1", None),
        (None, "2025Q1..Q4", "2025Q2"),
        (None, "2025Q1..Q4", "2024Q4"),
        (None, "2025Q1..Q4", "2026Q1"),
        (None, "2025Q1..Q4", "2025M06"),
        (None, "2025Q1..Q4", "2025Q5"),
        (None, "2025Q1..Q4", "FY2025Q2"),
        (None, f"2000D001..{at_cap}", None),
        (None, f"2000D001..{over_cap}", None),
        (None, "9999M10..M11", None),
        (None, "9999M11..M12", None),
        (None, "-9999..-9998", None),
        (OCT1, "FY2025Q1..Q4", "FY2025Q2"),
        (OCT1, "2025Q1..Q4", "2025Q2"),
        (OCT1, "FY2025W52..FY2026W02", None),
        (FEB29, "FY2024D365..FY2025D002", None),
        (OCT1, "FY2025D365..FY2025D366", None),
        (OCT1, "FY2025M11..FY2026M02", "FY2026M01"),
        (OCT1, "FY10000M01..M02", None),
        (OCT1, "FY10000M01..M03", None),
        (OCT1, "FY2025..FY2027", "FY2026"),
    ]
    cases = []
    for number, (config, text, cutoff) in enumerate(requests):
        result, rejected = outcome(lambda config=config, text=text, cutoff=cutoff: build(config, text, cutoff))
        case = {
            "family": "range",
            "id": f"range_{number:02d}",
            "calendar": config,
            "range": text,
            "actuals_until": cutoff,
        }
        if rejected is not None:
            case["rejected"] = rejected
        elif len(result) <= 64:
            case["periods"] = [[period, actual] for period, actual in result]
        else:
            case["summary"] = {
                "count": len(result),
                "first": result[0][0],
                "last": result[-1][0],
                "actual_count": sum(actual for _, actual in result),
            }
        cases.append(case)
    return cases


def shift_cases() -> list[dict]:
    """Contextual stepping across year and domain boundaries."""
    requests = [
        (None, "2020W53", 1),
        (None, "2021W01", -1),
        (None, "2026W01", -1),
        (None, "2024D366", 1),
        (None, "2025D001", -366),
        (None, "2025Q4", 1),
        (None, "0Q1", -1),
        (None, "-1H2", 3),
        (None, "2025M03", -27),
        (None, "2025", 0),
        (None, "2021W53", 0),
        (None, "2023D366", 0),
        (None, "9999M10", 1),
        (None, "9999M11", 1),
        (None, "-9999Q1", -1),
        (None, "-9999D002", -1),
        (None, "-9999D001", -1),
        (None, "2025", 2147483647),
        (None, "FY2025Q1", 1),
        (OCT1, "FY2025M11", 2),
        (OCT1, "FY2025Q4", -5),
        (OCT1, "2025Q1", 1),
        (OCT1, "FY2025W53", 1),
        (OCT1, "FY2026W01", -1),
        (OCT1, "FY2025W50", 10),
        (OCT1, "FY2025D365", 1),
        (OCT1, "FY2025D366", 0),
        (OCT1, "FY2024D366", 1),
        (FEB29, "FY2024D366", 1),
        (FEB29, "FY2025D365", 1),
        (FEB29, "FY2025D001", -1),
        (FEB29, "FY2025D001", -366),
        (JAN1, "FY2024D366", -366),
        (OCT1, "FY10000D001", -1),
        (OCT1, "FY10000M01", 1),
        (OCT1, "FY10000M02", 1),
    ]
    cases = []
    for number, (config, period, by) in enumerate(requests):
        result, rejected = outcome(lambda config=config, period=period, by=by: shift(config, period, by))
        case = {"family": "shift", "id": f"shift_{number:02d}", "calendar": config, "period": period, "by": by}
        case.update({"result": result} if rejected is None else {"rejected": rejected})
        cases.append(case)
    return cases


def order_cases() -> list[dict]:
    """Structural total order of mixed identifiers and kinds."""
    groups = [
        ["2025", "FY2025W53", "2025M12"],
        ["2025M12", "2025", "FY2025W53"],
        ["FY2025Q1", "2025Q1", "2024Q4", "2025H1", "2025D001", "2024", "FY2024", "-1", "0D001", "-1W52"],
        ["2025Q2", "2025Q1", "2025Q1", "FY2025Q1"],
        ["2025W01", "2024W52", "2026W53", "2025D001", "2024D366"],
    ]
    cases = []
    for number, group in enumerate(groups):
        parsed = [parse(text, "standalone") for text in group]
        ordered = sorted(parsed, key=lambda p: (p[1], RANK[p[2]], p[3], p[0]))
        cases.append({
            "family": "order",
            "id": f"order_{number:02d}",
            "periods": group,
            "sorted": [canonical(*p) for p in ordered],
        })
    kinds = ["annual", "daily", "semi_annual", "weekly", "quarterly", "monthly"]
    by_name = {name: code for code, name in KIND_NAME.items()}
    cases.append({
        "family": "kind_order",
        "id": "kind_order",
        "kinds": kinds,
        "sorted": sorted(kinds, key=lambda name: RANK[by_name[name]]),
    })
    return cases


def ltm(config, rows: list[str], target: str) -> dict:
    """Record #11/#12 window geometry over a plan of ``rows``."""
    parsed = [parse(row, config) for row in rows]
    goal = parse(target, "standalone")
    if goal not in parsed:
        raise RejectedError("target is not a plan period")
    kind = goal[2]
    if kind == "W":
        raise RejectedError("weekly LTM is unsupported")
    upto = parsed[: parsed.index(goal) + 1]
    if kind == "D":
        end = bounds(config, goal[1], kind, goal[3])[1]
        start = add_months(end, -12)
        if start < MIN_DAY:
            raise RejectedError("window start leaves the supported years")
        slots = [p for p in upto if bounds(config, p[1], kind, p[3])[0] >= start]
        required = end - start
    else:
        count = CAPACITY[kind]
        first = parse(shift(config, target, 1 - count), "standalone")
        slots = [p for p in upto if (p[1], p[3]) >= (first[1], first[3])]
        required = count
    return {
        "slots": [canonical(*p) for p in slots],
        "missing": required - len(slots),
        "required": required,
        "window_start": date_list(start) if kind == "D" else None,
    }


def ltm_cases() -> list[dict]:
    """Reporting and daily LTM windows and their errors."""
    weekdays_2025 = [
        canonical(False, 2025, "D", n - day_number(2025, 1, 1) + 1)
        for n in range(day_number(2025, 1, 1), day_number(2026, 1, 1))
        if dt.date.fromordinal(n).weekday() < 5
    ]
    requests = [
        ("monthly", None, {"range": "2024M01..2025M06"}, "2025M03"),
        ("quarterly", None, {"range": "2024Q1..2025Q4"}, "2025Q1"),
        ("leading_missing", None, {"range": "2025Q1..Q4"}, "2025Q2"),
        ("semi_annual", None, {"range": "2024H1..2025H2"}, "2025H1"),
        ("semi_annual_leading_missing", None, {"range": "2025H1..H2"}, "2025H1"),
        ("annual", None, {"range": "2023..2025"}, "2024"),
        ("fiscal_quarterly", OCT1, {"range": "FY2024Q1..FY2025Q4"}, "FY2025Q2"),
        ("fiscal_monthly_feb29", FEB29, {"range": "FY2024M01..FY2025M12"}, "FY2025M01"),
        ("daily_dec30", None, {"range": "2024D001..2025D365"}, "2025D364"),
        ("daily_leading_missing", None, {"range": "2025D060..2025D365"}, "2025D365"),
        ("daily_weekdays_only", None, {"rows": weekdays_2025}, "2025D365"),
        ("daily_leap_window", None, {"range": "2024D001..2025D059"}, "2025D059"),
        ("fiscal_daily_feb29", FEB29, {"range": "FY2024D001..FY2025D365"}, "FY2025D365"),
        ("weekly", None, {"range": "2024W01..2025W10"}, "2025W05"),
        ("fiscal_weekly", OCT1, {"range": "FY2024W01..FY2025W53"}, "FY2025W10"),
        ("absent_target", None, {"range": "2024Q1..Q4"}, "2025Q1"),
        ("other_kind_target", None, {"range": "2024Q1..Q4"}, "2024M03"),
        ("reporting_history_outside_domain", None, {"range": "-9999Q1..Q4"}, "-9999Q3"),
        ("reporting_history_at_domain_start", None, {"range": "-9999Q1..Q4"}, "-9999Q4"),
        ("daily_history_outside_domain", None, {"range": "-9999D001..D020"}, "-9999D010"),
    ]
    cases = []
    for name, config, plan, target in requests:
        rows = [period for period, _ in build(config, plan["range"], None)] if "range" in plan else plan["rows"]
        result, rejected = outcome(lambda config=config, rows=rows, target=target: ltm(config, rows, target))
        case = {"family": "ltm", "id": f"ltm_{name}", "calendar": config, "plan": plan, "target": target}
        if rejected is not None:
            case["rejected"] = rejected
        else:
            slots = result["slots"]
            case["missing"] = result["missing"]
            case["required"] = result["required"]
            if result["window_start"] is not None:
                case["window_start"] = result["window_start"]
            if len(slots) <= 16:
                case["slots"] = slots
            else:
                case["slot_summary"] = {"count": len(slots), "first": slots[0], "last": slots[-1]}
        cases.append(case)
    return cases


def wire_row(config, period: str, actual: bool) -> dict:
    """Plan wire row of ``period`` with its canonical bounds."""
    fiscal, year, kind, index = parse(period, config)
    start, end = bounds(config, year, kind, index)
    as_text = lambda n: "{:04d}-{:02d}-{:02d}".format(*ymd(n))  # noqa: E731 - years here are 0..9999
    return {
        "id": canonical(fiscal, year, kind, index),
        "start": as_text(start),
        "end": as_text(end),
        "is_actual": actual,
    }


def restore_cases() -> list[dict]:
    """JSON restore payloads and whether the record accepts them."""
    gregorian = "gregorian"
    fiscal_oct = {"fiscal": {"start_month": 10, "start_day": 1}}
    q = lambda period, actual=False: wire_row(None, period, actual)  # noqa: E731
    fq = lambda period, actual=False: wire_row(OCT1, period, actual)  # noqa: E731
    shifted = dict(q("2025Q2"), start="2025-04-02")
    requests = [
        ("plan_valid", "plan", {"calendar": gregorian, "periods": [q("2025Q1", True), q("2025Q2"), q("2025Q3")]}, True),
        (
            "plan_fiscal_valid",
            "plan",
            {"calendar": fiscal_oct, "periods": [fq("FY2025Q4", True), fq("FY2026Q1")]},
            True,
        ),
        ("plan_wrong_bound", "plan", {"calendar": gregorian, "periods": [q("2025Q1"), shifted]}, False),
        ("plan_fiscal_row_in_gregorian_plan", "plan", {"calendar": gregorian, "periods": [fq("FY2025Q1")]}, False),
        ("plan_gregorian_row_in_fiscal_plan", "plan", {"calendar": fiscal_oct, "periods": [q("2025Q1")]}, False),
        (
            "plan_fiscal_row_wrong_config_bounds",
            "plan",
            {"calendar": {"fiscal": {"start_month": 4, "start_day": 1}}, "periods": [fq("FY2025Q1")]},
            False,
        ),
        ("plan_duplicate", "plan", {"calendar": gregorian, "periods": [q("2025Q1"), q("2025Q1")]}, False),
        ("plan_reversed", "plan", {"calendar": gregorian, "periods": [q("2025Q2"), q("2025Q1")]}, False),
        ("plan_mixed_kind", "plan", {"calendar": gregorian, "periods": [q("2025Q1"), q("2025M04")]}, False),
        ("plan_unknown_field", "plan", {"calendar": gregorian, "periods": [q("2025Q1")], "extra": 1}, False),
        (
            "plan_row_missing_flag",
            "plan",
            {"calendar": gregorian, "periods": [{k: v for k, v in q("2025Q1").items() if k != "is_actual"}]},
            False,
        ),
        ("plan_missing_calendar", "plan", {"periods": [q("2025Q1")]}, False),
        (
            "plan_nonexistent_period",
            "plan",
            {
                "calendar": gregorian,
                "periods": [{"id": "2021W53", "start": "2022-01-03", "end": "2022-01-10", "is_actual": False}],
            },
            False,
        ),
        ("period_gregorian_valid", "period", q("2024D366", True), True),
        ("period_gregorian_wrong_end", "period", dict(q("2025Q1"), end="2025-03-31"), False),
        ("period_standalone_fiscal", "period", fq("FY2025Q1"), False),
        ("fiscal_config_valid_feb31", "fiscal_config", {"start_month": 2, "start_day": 31}, True),
        ("fiscal_config_month_13", "fiscal_config", {"start_month": 13, "start_day": 1}, False),
        ("fiscal_config_day_0", "fiscal_config", {"start_month": 1, "start_day": 0}, False),
        ("fiscal_config_day_32", "fiscal_config", {"start_month": 1, "start_day": 32}, False),
        ("fiscal_config_unknown_field", "fiscal_config", {"start_month": 1, "start_day": 1, "country": "US"}, False),
    ]
    return [
        {"family": "restore", "id": f"restore_{name}", "target": target, "payload": payload, "accepted": accepted}
        for name, target, payload, accepted in requests
    ]


def main() -> None:
    """Write the fixture."""
    suite = {
        "meta": {
            "suite_id": "period_calendar_reference",
            "description": (
                "Reporting-period identifiers, Gregorian/ISO and fiscal bounds, date classification, ranges and "
                "actuals cutoffs, stepping, structural order, LTM windows and validated restoration, derived "
                "independently from ISO 8601 week dates (Python datetime), the proleptic Gregorian 400-year "
                "cycle and the accepted CORE-CONVENTIONS-014 rules."
            ),
            "reference_source": {
                "name": "ISO 8601-1:2019 week dates via Python datetime; CORE-CONVENTIONS-014 hand derivation",
                "version": "Python " + ".".join(map(str, __import__("sys").version_info[:3])),
                "vendor": "ISO; Python Software Foundation",
                "url": "https://docs.python.org/3/library/datetime.html#datetime.date.isocalendar",
                "notes": "Generated by goldens/generators/academic/period_calendar_reference.py; no engine import.",
            },
            "generated": {
                "at": "2026-12-28T00:00:00Z",
                "by": MODULE,
                "command": f"uv run --no-sync python -m {MODULE}",
            },
            "status": "certified",
            "schema_version": 1,
        },
        "cases": parse_cases()
        + bounds_cases()
        + from_date_cases()
        + range_cases()
        + shift_cases()
        + order_cases()
        + ltm_cases()
        + restore_cases(),
    }
    OUT.write_text(json.dumps(suite, indent=1) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
