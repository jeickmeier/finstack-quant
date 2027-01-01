"""Regenerate ``calendar_quantlib.json`` by running QuantLib.

Run from the repository root::

    uv run --no-sync python goldens/data/core/generate_calendar_quantlib.py

For each Finstack calendar paired with a QuantLib calendar below, the case
lists every weekday from 2000-01-01, or the start of the Finstack calendar's
supported period when later, to 2050-12-31 that QuantLib closes. The
test checks every weekday in that window against Finstack's calendar: a listed
date must be a holiday and every other weekday a business day.

Two further windows cover what that one leaves out. Four of the calendars are
listed again for 2151, past the last year of the lunar and equinox tables, where
every holiday comes from a rule. ``asx`` is listed from 2012 to 2025, the years in
which it agrees with ``Australia(ASX)`` on every weekday.

Only pairs that agree on every weekday in their window are listed. The twelve
Finstack calendars below were checked against their nearest QuantLib 1.43
calendar on 2026-12-05 over the main window; ``bse``, ``jpx``, ``hkhk``, ``ficc_gsd``,
``weekends_only`` and ``weekday-me`` have not been compared with QuantLib. Every date QuantLib closes and Finstack keeps open was checked
against a primary source, as was every one-off Finstack closure below; for the
four lunar calendars, Finstack-only closures rest on the per-date sources in
their JSON (``sse``, ``nse``, and the ``hkex`` and ``sgsi`` exceptions) and on
spot checks of the gazetted lists for rule-derived dates. ``hkex`` dates after
2027 are statutory projections that no published list yet covers. Finstack is
right wherever it was checked, so these calendars stay out of the main window:

- ``sifma`` (``UnitedStates(GovernmentBond)``) and ``tsx`` (``Canada(TSX)``):
  QuantLib opens 12 September 2001. The Bond Market Association closed the US
  bond market that day; US Treasury release po605 of 12 September says it "will
  resume trading tomorrow". The Bank of Canada update of 12 September 2001 says
  "Equity and futures markets were closed today".
- ``jpto`` (``Japan()``): QuantLib closes 6 May 2003. The Cabinet Office holiday
  list (syukujitsu.csv), which includes every substitute day, has only 3 and 5
  May that year.
- ``eurex`` (``Germany(Eurex)``): QuantLib opens Whit Monday 2015. Eurex
  circular 164/14 cancelled all trading on 25 May 2015 as a one-off; the 2014
  calendar and circular 004/16 show Whit Monday open in 2014 and 2016.
- ``six`` (``Switzerland()``): ``Switzerland()`` is a bank calendar (``chzh``
  pairs with it) and has no 24 or 31 December. SIX closes the exchange on both
  days. QuantLib has no SIX calendar, so this is a missing counterpart.
- ``defr`` (``Germany(Settlement)``): QuantLib opens 31 December and 31 October
  2017. The Bundesbank lists 24 and 31 December as bank non-business days
  ("Bankfeiertage"); Hesse made 31 October 2017 a statutory holiday (GVBl. 2013
  Nr. 25 p. 566).
- ``auce`` (``Australia(Settlement)``) and ``asx`` (``Australia(ASX)``): QuantLib
  1.43 opens 26 April 2011 (NSW Government Gazette No. 75 of 2010 appoints it a
  bank holiday; ASX's 2011 calendar shows it closed), the NSW additional Anzac
  days 27 April 2026 and 26 April 2027 (NSW holiday table and RBA bank-holiday
  list), and for ``asx`` 26 April 2010 (ASX's 2010 calendar shows it closed).
  QuantLib's development branch has the three NSW dates; its ASX calendar still
  has no substitute.
- ``hkex`` (``HongKong(HKEx)``): QuantLib has no data before 2004 or, in 1.43,
  after 2025, has none of the typhoon and rainstorm closures Finstack records,
  misses Christmas substitutes such as 27 December 2004 and 2021 (GovHK lists), and
  closes 10 May 2012, its 2011 Buddha's Birthday date (the 2012 holiday was
  Saturday 28 April, GovHK 2012 list).
- ``sgsi`` (``Singapore(SGX)``): QuantLib has no data for 2011 or 2015-2018 and
  closes five ordinary days that the Ministry of Manpower lists as working
  days: 28 October 2008 and 23 October 2014 (Deepavali was the 27th and 22nd),
  16 November 2009 (withdrawn), 15 January 2010 (Chinese New Year was 14-15
  February) and 20 March 2026 (Hari Raya Puasa was Saturday 21 March).
- ``sse`` (``China(SSE)``): QuantLib closes 4 April, 9 June and 15 September in
  every year up to 2008, a ``y <= 2008`` scoping bug; State Council Decree 513
  made Qingming, Dragon Boat and Mid-Autumn holidays from 1 January 2008
  (SSE session records for those 13 dates were not obtained). It
  also lacks the 2000-2003 Spring Festival, SARS and year-end closures Finstack
  cites from SSE notices.
- ``nse`` (``India(NSE)``): QuantLib's NSE calendar is NSE's clearing-holiday
  list ("Clearing holidays for the National Stock Exchange"), so it closes
  settlement-only days that are trading days, such as 19 February (Shivaji
  Jayanti) and 1 April (annual bank closing). Finstack's ``nse`` is the cash
  market's trading calendar. QuantLib also lacks the pre-2005 dates, election
  and emergency closures, Muhurat-only Diwali days, and NSE circular 93/2013,
  which moved Muharram from 14 to 15 November 2013.
"""

from __future__ import annotations

import datetime as dt
import json
from pathlib import Path

import QuantLib as ql  # noqa: N813

OUT = Path(__file__).resolve().parent / "calendar_quantlib.json"
START = dt.date(2000, 1, 1)
END = dt.date(2050, 12, 31)
US = ql.UnitedStates

# Finstack calendar id -> (QuantLib label, QuantLib calendar, first date Finstack supports when after START).
PAIRS = {
    "target2": ("TARGET()", ql.TARGET(), None),
    "gblo": ("UnitedKingdom(UnitedKingdom.Settlement)", ql.UnitedKingdom(ql.UnitedKingdom.Settlement), None),
    "usny": ("UnitedStates(UnitedStates.FederalReserve)", US(US.FederalReserve), None),
    "nyse": ("UnitedStates(UnitedStates.NYSE)", US(US.NYSE), None),
    "sofr": ("UnitedStates(UnitedStates.SOFR)", US(US.SOFR), dt.date(2018, 4, 2)),
    "nerc": ("UnitedStates(UnitedStates.NERC)", US(US.NERC), dt.date(2011, 1, 1)),
    "cato": ("Canada(Canada.Settlement)", ql.Canada(ql.Canada.Settlement), None),
    "chzh": ("Switzerland()", ql.Switzerland(), dt.date(2022, 1, 1)),
    "nzau": ("NewZealand(NewZealand.Auckland)", ql.NewZealand(ql.NewZealand.Auckland), None),
    "brbd": ("Brazil(Brazil.Settlement)", ql.Brazil(ql.Brazil.Settlement), dt.date(2001, 1, 1)),
}
FAR_YEAR = 2151
FAR_CALENDARS = ("nyse", "gblo", "target2", "usny")
ASX = ("Australia(Australia.ASX)", ql.Australia(ql.Australia.ASX))
ASX_WINDOW = (dt.date(2012, 1, 1), dt.date(2025, 12, 31))


def weekday_holidays(calendar: ql.Calendar, start: dt.date, end: dt.date) -> list[str]:
    """Every weekday from ``start`` to ``end`` that ``calendar`` closes, as ISO dates."""
    holidays = []
    day = start
    while day <= end:
        if day.weekday() < 5 and not calendar.isBusinessDay(ql.Date(day.day, day.month, day.year)):
            holidays.append(day.isoformat())
        day += dt.timedelta(days=1)
    return holidays


def case(case_id: str, calendar_id: str, label: str, calendar: ql.Calendar, start: dt.date, end: dt.date) -> dict:
    """One Finstack calendar against its QuantLib counterpart over a window."""
    return {
        "id": case_id,
        "description": f"{calendar_id} against QuantLib {label}",
        "calendar": calendar_id,
        "quantlib_calendar": label,
        "start_date": start.isoformat(),
        "end_date": end.isoformat(),
        "weekday_holidays": weekday_holidays(calendar, start, end),
    }


def main() -> None:
    """Write the regenerated fixture."""
    far_start, far_end = dt.date(FAR_YEAR, 1, 1), dt.date(FAR_YEAR, 12, 31)
    suite = {
        "meta": {
            "suite_id": "calendar_quantlib_parity",
            "description": (
                "Weekday holidays of Finstack calendars that agree with a QuantLib calendar on every weekday "
                f"of the case window: {START} to {END}, {FAR_YEAR} for four rule-based calendars and 2012 to "
                "2025 for asx. Each case lists the weekdays QuantLib closes; every other weekday in the "
                "window is a business day."
            ),
            "reference_source": {
                "name": "QuantLib",
                "version": ql.__version__,
                "vendor": "QuantLib Project",
                "url": "https://www.quantlib.org/",
                "notes": "Generated by generate_calendar_quantlib.py in this directory.",
            },
            "generated": {
                "at": dt.datetime.now(dt.UTC).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
                "by": "goldens/data/core/generate_calendar_quantlib.py",
                "command": "uv run --no-sync python goldens/data/core/generate_calendar_quantlib.py",
            },
            "status": "provisional",
            "schema_version": 1,
        },
        "cases": [
            *(
                case(calendar_id, calendar_id, label, calendar, supported or START, END)
                for calendar_id, (label, calendar, supported) in PAIRS.items()
            ),
            *(
                case(f"{calendar_id}_{FAR_YEAR}", calendar_id, *PAIRS[calendar_id][:2], far_start, far_end)
                for calendar_id in FAR_CALENDARS
            ),
            case("asx", "asx", *ASX, *ASX_WINDOW),
        ],
    }
    OUT.write_text(json.dumps(suite, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
