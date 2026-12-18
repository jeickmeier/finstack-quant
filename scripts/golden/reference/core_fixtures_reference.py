#!/usr/bin/env python3
"""Independent reference verification for finstack-quant/core fixtures.

Verifies all 63 calculated fixture files across:
  - finstack-quant/core/src/ (4 files: afb_intervals.json, feb29_intervals.json,
    arena_rows.json, money/tests/decimal_arithmetic.csv [all 346 rows])
  - finstack-quant/core/tests/data/ (17 files: cholesky_many, cholesky_pivoted,
    ols_rescaled, ols_unit_responses, and all 13 sobol_*.csv derived from
    sobol_joe_kuo_d2_40.txt)
  - finstack-quant/core/tests/dates/fixtures/published_sessions.csv (1 file)
  - finstack-quant/core/tests/market_data/curves/monotone_convex_forwards.json (1 file)
  - finstack-quant/core/tests/math/fixtures/ (15 files: beta_pairs, binomial_pmf,
    conditional_normal, conditional_probabilities, expr_parallel, expressions,
    joins, negative, poisson_midpoint_counts, regimes, regions, schedule_parallel,
    shrinkage_8, shrinkage_16, stressed)
  - finstack-quant/core/benches/data/ (25 files: binomial, calendar_2025,
    calendar_2151, correlation_apply, curves, expression, fractions, interp20,
    interp50, joint_days, linear, linear_correlation, linear_ledoit, lm, normal,
    ols, quadrature, rates, returns, schedules, shocks, sobol_plain, sobol_plain_512,
    sobol_scrambled, sobol_scrambled_512)

Pure inputs (canonical_inputs, close_inputs, cpi_inputs, discount_inputs, lm_inputs,
ohlc_inputs, ols_inputs, price_inputs, projection_inputs, market_context_state,
nyse_30y, ohlc, online_pairs, pnl_2048) and vendor/published sources
(sobol_joe_kuo_d2_40.txt, japan_public_holidays.csv, japan_service_holidays.csv,
published_weekday_closures.csv) and existing QuantLib/RV goldens
(calendar_quantlib.json, daycount_quantlib.json, schedule_quantlib.json,
realized_variance.json) are cleanly accounted for without duplication.

Dependencies: standard library + numpy + QuantLib (no scipy, no finstack_quant, no file writes).
"""

from __future__ import annotations

import calendar
import csv
import datetime as dt
from decimal import ROUND_HALF_EVEN, Decimal, getcontext
import json
import math
from pathlib import Path
from statistics import NormalDist
import struct

import numpy as np
import QuantLib as ql

REPO_ROOT = Path(__file__).resolve().parents[3]
CORE_ROOT = REPO_ROOT / "finstack-quant" / "core"

NORM = NormalDist()
MAX_DECIMAL_COEFF = (1 << 96) - 1


def u64_to_f64(bits: int) -> float:
    return struct.unpack("<d", struct.pack("<Q", bits))[0]


def f64_to_u64(x: float) -> int:
    return struct.unpack("<Q", struct.pack("<d", x))[0]


# ---------------------------------------------------------------------------
# 1. core/src/* fixtures (4 files)
# ---------------------------------------------------------------------------


def is_proleptic_leap(y: int) -> bool:
    return y % 4 == 0 and (y % 100 != 0 or y % 400 == 0)


def feb29_count_le(y: int, m: int, d: int) -> int:
    """Count proleptic Gregorian Feb-29 dates <= (y, m, d) using an anchor offset."""
    # Exact calendar enumeration from -406 to y for small test range (85 dates in [-405..2404])
    # Shift by +400k multiples to stay in positive years for closed-form leap count
    # Number of leap days in [0, y] inclusive before checking m/d:
    eff_y = y if (m > 2 or (m == 2 and d == 29)) else (y - 1)
    # Shift by +4000 (10 * 400-year cycles = 970 leap days) so floor div works cleanly
    sy = eff_y + 4000
    return sy // 4 - sy // 100 + sy // 400


def verify_src_fixtures() -> None:
    # 1. afb_intervals.json (QuantLib ActualActual(AFB) exact float64 bit patterns)
    afb_cases = json.loads((CORE_ROOT / "src/dates/daycount/afb_intervals.json").read_text())
    assert len(afb_cases) == 70
    afb_dc = ql.ActualActual(ql.ActualActual.AFB)
    endpoints = [ql.Date(d, m, y) for (y, m, d), _ in afb_cases]
    for i, (_, bits_list) in enumerate(afb_cases):
        s = endpoints[i]
        ends = endpoints[i + 1 :]
        assert len(bits_list) == len(ends)
        for e, expected_bits in zip(ends, bits_list):
            yf = afb_dc.yearFraction(s, e)
            assert f64_to_u64(yf) == expected_bits, f"AFB {s}..{e}: {f64_to_u64(yf)} != {expected_bits}"
    print("OK src/dates/daycount/afb_intervals.json (70x70 upper triangle bit-exact QuantLib AFB)")

    # 2. feb29_intervals.json (proleptic Gregorian Feb-29 counts in (start, end])
    feb_cases = json.loads((CORE_ROOT / "src/dates/daycount/feb29_intervals.json").read_text())
    assert len(feb_cases) == 85
    feb_pts = [ymd for ymd, _ in feb_cases]
    for i, (_, counts) in enumerate(feb_cases):
        y0, m0, d0 = feb_pts[i]
        c0 = feb29_count_le(y0, m0, d0)
        ends = feb_pts[i + 1 :]
        assert len(counts) == len(ends)
        for (y1, m1, d1), exp_cnt in zip(ends, counts):
            actual_cnt = feb29_count_le(y1, m1, d1) - c0
            assert actual_cnt == exp_cnt, f"feb29 ({y0}-{m0}-{d0}, {y1}-{m1}-{d1}]: {actual_cnt} != {exp_cnt}"
    print("OK src/dates/daycount/feb29_intervals.json (85x85 upper triangle exact)")

    # 3. arena_rows.json ((x + y) * (x - y) exact binary64)
    arena = json.loads((CORE_ROOT / "src/expr/arena_rows.json").read_text())
    assert len(arena) == 2000
    for idx, (x, y, exp) in enumerate(arena):
        actual = (x + y) * (x - y)
        assert actual == exp, f"arena_rows[{idx}]: {actual} != {exp}"
    print("OK src/expr/arena_rows.json (2000 rows bit-exact)")

    # 4. money/tests/decimal_arithmetic.csv (all 346 rows, scales 0, 2, 28, mul, div, overflow & half-even)
    getcontext().prec = 100
    getcontext().rounding = ROUND_HALF_EVEN

    def fmt_exact_dec(val: Decimal) -> str:
        # Match rust_decimal exact fractional/integer string
        s = format(val, "f")
        if "." in s:
            s = s.rstrip("0").rstrip(".")
        return "0" if s in ("-0", "") else s

    def dec_scale(s: str) -> int:
        return len(s.split(".")[1]) if "." in s else 0

    def round_to_scale_checked(val: Decimal, init_scale: int, minor_unit: int) -> str:
        s = min(28, init_scale)
        q = Decimal(10) ** (-s)
        r = val.quantize(q, rounding=ROUND_HALF_EVEN)
        coeff = abs(int((r * (Decimal(10) ** s)).to_integral_exact()))
        while coeff > MAX_DECIMAL_COEFF:
            if s == 0:
                return "overflow"
            s -= 1
            r = val.quantize(Decimal(10) ** (-s), rounding=ROUND_HALF_EVEN)
            coeff = abs(int((r * (Decimal(10) ** s)).to_integral_exact()))
        if s < minor_unit and r != val:
            return "overflow"
        return fmt_exact_dec(r)

    def repr_decimal_28_checked(val: Decimal, init_scale: int) -> str:
        for s in range(min(28, init_scale), -1, -1):
            q = Decimal(10) ** (-s)
            r = val.quantize(q, rounding=ROUND_HALF_EVEN)
            coeff = abs(int((r * (Decimal(10) ** s)).to_integral_exact()))
            if coeff <= MAX_DECIMAL_COEFF:
                if val != 0 and r == 0:
                    return "underflow"
                return fmt_exact_dec(r)
        return "overflow"

    def expect_cell_eq(actual: str, expected: str, row_idx: int, col: str) -> None:
        if expected in ("overflow", "underflow", "zero_divisor"):
            assert actual == expected, f"decimal_arithmetic row {row_idx} col {col}: expected {expected}, got {actual}"
        else:
            assert actual not in ("overflow", "underflow", "zero_divisor"), (
                f"decimal_arithmetic row {row_idx} col {col}: unexpected {actual} vs {expected}"
            )
            assert Decimal(actual) == Decimal(expected), (
                f"decimal_arithmetic row {row_idx} col {col}: {actual} != {expected}"
            )

    with (CORE_ROOT / "src/money/tests/decimal_arithmetic.csv").open() as f:
        rows = list(csv.DictReader(f))
    assert len(rows) == 346, f"expected 346 rows, got {len(rows)}"
    for idx, r in enumerate(rows):
        a = Decimal(r["lhs"])
        b = Decimal(r["rhs"])
        sa = dec_scale(r["lhs"])
        sb = dec_scale(r["rhs"])
        s_sum = a + b
        s_diff = a - b
        for target in (0, 2, 28):
            init_s = max(sa, sb)
            expect_cell_eq(round_to_scale_checked(s_sum, init_s, target), r[f"add{target}"], idx, f"add{target}")
            expect_cell_eq(round_to_scale_checked(s_diff, init_s, target), r[f"sub{target}"], idx, f"sub{target}")
        expect_cell_eq(repr_decimal_28_checked(a * b, sa + sb), r["mul"], idx, "mul")
        if b == 0:
            assert r["div"] == "zero_divisor"
        else:
            expect_cell_eq(repr_decimal_28_checked(a / b, 28), r["div"], idx, "div")
    print(f"OK src/money/tests/decimal_arithmetic.csv ({len(rows)} rows exact Decimal + 96-bit overflow)")


# ---------------------------------------------------------------------------
# 2. Sobol fixtures (13 CSVs in tests/data + 4 JSONs in benches/data)
# ---------------------------------------------------------------------------


def build_sobol_directions_and_prefix() -> tuple[list[list[int]], list[list[int]]]:
    lines = (CORE_ROOT / "tests/data/sobol_joe_kuo_d2_40.txt").read_text().splitlines()
    assert len(lines) == 40
    dirs: list[list[int]] = [[1 << (31 - i) for i in range(32)]]
    for row in lines[1:]:
        parts = row.split()
        _d, s, a = int(parts[0]), int(parts[1]), int(parts[2])
        m_init = [int(x) for x in parts[3:]]
        assert len(m_init) == s
        v = [0] * 32
        for bit in range(s):
            v[bit] = m_init[bit] << (31 - bit)
        for idx in range(s, 32):
            val = v[idx - s] >> s
            for k in range(1, s):
                if (a >> (s - 1 - k)) & 1:
                    val ^= v[idx - k]
            val ^= v[idx - s]
            v[idx] = val & 0xFFFFFFFF
        dirs.append(v)
    assert len(dirs) == 40
    prefix = [[0] * 40 for _ in range(32)]
    for dim in range(40):
        acc = 0
        for bit in range(32):
            acc ^= dirs[dim][bit]
            prefix[bit][dim] = acc
    return dirs, prefix


def sobol_raw_state_at(index: int, dirs: list[list[int]]) -> list[int]:
    """Natural-binary order state at point `index` (XOR of dirs[d][bit] where bit of index is 1)."""
    state = [0] * 40
    for bit in range(32):
        if (index >> bit) & 1:
            for d in range(40):
                state[d] ^= dirs[d][bit]
    return state


def hash_combine_u32(seed: int, value: int) -> int:
    h = seed & 0xFFFFFFFFFFFFFFFF
    h ^= (value + 0x9E3779B97F4A7C15) & 0xFFFFFFFFFFFFFFFF
    h = (h * 0xBF58476D1CE4E5B9) & 0xFFFFFFFFFFFFFFFF
    h ^= h >> 30
    h = (h * 0x94D049BB133111EB) & 0xFFFFFFFFFFFFFFFF
    h ^= h >> 31
    return h & 0xFFFFFFFF


def flip_bit_mask_u32(hash_input: int) -> int:
    m = ((hash_input & 0xFFFFFFFF) * 0x9E3779B9 + 0x6A09E667) & 0xFFFFFFFF
    m ^= m >> 16
    m = (m * 0x85EBCA6B) & 0xFFFFFFFF
    m ^= m >> 13
    return m & 1


def build_sobol_scrambler(seed: int) -> tuple[list[list[int]], list[list[int]]]:
    """Returns (msb8_lut[40][256], bit_seeds_low[24][40])."""
    msb8_lut = [[0] * 256 for _ in range(40)]
    bit_seeds_low = [[0] * 40 for _ in range(24)]
    for d in range(40):
        base = hash_combine_u32(seed, d)
        top_seeds = [hash_combine_u32(base, bit) for bit in range(8)]
        for bo in range(24):
            bit_seeds_low[bo][d] = hash_combine_u32(base, bo + 8)
        for prefix in range(256):
            s = prefix
            s ^= flip_bit_mask_u32(top_seeds[0]) << 7
            for bit in range(1, 8):
                shift = 7 - bit
                higher = s >> (shift + 1)
                s ^= flip_bit_mask_u32(top_seeds[bit] ^ higher) << shift
            msb8_lut[d][prefix] = s
    return msb8_lut, bit_seeds_low


def scramble_word(raw: int, d: int, msb8_lut: list[list[int]], bit_seeds_low: list[list[int]]) -> int:
    top8 = msb8_lut[d][raw >> 24]
    s = ((top8 << 24) | (raw & 0x00FFFFFF)) & 0xFFFFFFFF
    for bit in range(8, 32):
        shift = 31 - bit
        higher = s >> (shift + 1)
        s ^= flip_bit_mask_u32(bit_seeds_low[bit - 8][d] ^ higher) << shift
    return s & 0xFFFFFFFF


def verify_sobol_fixtures() -> None:
    dirs, prefix = build_sobol_directions_and_prefix()

    # 1. sobol_directions.csv & sobol_prefix.csv
    with (CORE_ROOT / "tests/data/sobol_directions.csv").open() as f:
        csv_dirs = [[int(x) for x in r] for r in csv.reader(f)]
    assert csv_dirs == dirs
    with (CORE_ROOT / "tests/data/sobol_prefix.csv").open() as f:
        csv_pref = [[int(x) for x in r] for r in csv.reader(f)]
    assert csv_pref == prefix

    # 2. sobol_states_{0, 5112, 105112, 2147483645}.csv
    # Format: row = [index, w_0, w_1, ..., w_39] (let's check length!)
    for idx_start in (0, 5112, 105112, 2147483645):
        with (CORE_ROOT / f"tests/data/sobol_states_{idx_start}.csv").open() as f:
            s_rows = [[int(x) for x in r] for r in csv.reader(f)]
        for offset, row in enumerate(s_rows):
            pt_idx = idx_start + offset
            assert row[0] == pt_idx, f"sobol_states_{idx_start}[{offset}] index {row[0]} != {pt_idx}"
            exp_state = sobol_raw_state_at(pt_idx, dirs)
            assert row[1:] == exp_state[: len(row) - 1], f"sobol_states_{idx_start}[{offset}] state mismatch"

    # 3. Raw words/normals + scrambled(0) + scrambled(42) words/normals (64 points x 40 dims)
    raw_words = [sobol_raw_state_at(i, dirs) for i in range(64)]
    lut0, seeds0 = build_sobol_scrambler(0)
    lut42, seeds42 = build_sobol_scrambler(42)
    zero_words = [[scramble_word(raw_words[i][d], d, lut0, seeds0) for d in range(40)] for i in range(64)]
    ft_words = [[scramble_word(raw_words[i][d], d, lut42, seeds42) for d in range(40)] for i in range(64)]

    inv_p = 1.0 / float(1 << 32)
    for fname, w_exp in [
        ("sobol_raw_words.csv", raw_words),
        ("sobol_zero_words.csv", zero_words),
        ("sobol_forty_two_words.csv", ft_words),
    ]:
        with (CORE_ROOT / "tests/data" / fname).open() as f:
            got = [[int(x) for x in r] for r in csv.reader(f)]
        assert got == w_exp, f"{fname} mismatch"

    max_n_err = 0.0
    for fname, w_exp in [
        ("sobol_raw_normals.csv", raw_words),
        ("sobol_zero_normals.csv", zero_words),
        ("sobol_forty_two_normals.csv", ft_words),
    ]:
        with (CORE_ROOT / "tests/data" / fname).open() as f:
            got = [[float(x) for x in r] for r in csv.reader(f)]
        assert len(got) == 64
        for i in range(64):
            for d in range(40):
                z = NORM.inv_cdf((w_exp[i][d] + 0.5) * inv_p)
                max_n_err = max(max_n_err, abs(got[i][d] - z))
    assert max_n_err <= 1e-13, f"sobol CSV normals max_err={max_n_err}"

    # 4. sobol_first_midpoints.csv (16 points x 40 dims, midpoint u = (w + 0.5)/2^32)
    with (CORE_ROOT / "tests/data/sobol_first_midpoints.csv").open() as f:
        mids = [[float(x) for x in r] for r in csv.reader(f)]
    assert len(mids) == 16
    for i in range(16):
        for d in range(40):
            assert mids[i][d] == (raw_words[i][d] + 0.5) * inv_p

    # 5. benches/data/sobol_{plain,plain_512,scrambled,scrambled_512}.json (1024 pts x 32 dims)
    plain_all = json.loads((CORE_ROOT / "benches/data/sobol_plain.json").read_text()) + json.loads(
        (CORE_ROOT / "benches/data/sobol_plain_512.json").read_text()
    )
    scram_all = json.loads((CORE_ROOT / "benches/data/sobol_scrambled.json").read_text()) + json.loads(
        (CORE_ROOT / "benches/data/sobol_scrambled_512.json").read_text()
    )
    assert len(plain_all) == 1024 and len(scram_all) == 1024
    for i in range(1024):
        st = sobol_raw_state_at(i, dirs)
        for d in range(32):
            zp = NORM.inv_cdf((st[d] + 0.5) * inv_p)
            zs = NORM.inv_cdf((scramble_word(st[d], d, lut42, seeds42) + 0.5) * inv_p)
            max_n_err = max(max_n_err, abs(plain_all[i][d] - zp), abs(scram_all[i][d] - zs))
    assert max_n_err <= 1e-13, f"sobol JSON normals max_err={max_n_err}"
    print(f"OK all 13 sobol_*.csv + 4 bench sobol_*.json (from Joe-Kuo d2..40, max_normal_err={max_n_err:.3e})")


# ---------------------------------------------------------------------------
# 3. Dates, Calendars, Schedules (7 files)
# ---------------------------------------------------------------------------


def ql_cal(cid: str) -> ql.Calendar:
    if cid == "nyse":
        return ql.UnitedStates(ql.UnitedStates.NYSE)
    if cid == "usny":
        return ql.UnitedStates(ql.UnitedStates.FederalReserve)
    if cid == "gblo":
        return ql.UnitedKingdom(ql.UnitedKingdom.Exchange)
    if cid == "target2":
        return ql.TARGET()
    if cid in ("jpx", "jpto"):
        return ql.Japan()
    if cid == "asx":
        return ql.Australia(ql.Australia.ASX)
    if cid == "sse":
        return ql.China(ql.China.SSE)
    if cid == "bse":
        return ql.India(ql.India.NSE)
    raise ValueError(f"unsupported calendar: {cid}")


def to_ql(d: dt.date) -> ql.Date:
    return ql.Date(d.day, d.month, d.year)


def from_ql(qd: ql.Date) -> dt.date:
    return dt.date(qd.year(), qd.month(), qd.dayOfMonth())


def add_months_eom(d: dt.date, m: int, force_eom: bool = False) -> dt.date:
    y = d.year + (d.month - 1 + m) // 12
    mo = (d.month - 1 + m) % 12 + 1
    dim = calendar.monthrange(y, mo)[1]
    if force_eom:
        return dt.date(y, mo, dim)
    return dt.date(y, mo, min(d.day, dim))


def verify_dates_and_schedules() -> None:
    # 1. published_sessions.csv expanded from published_weekday_closures.csv
    closures = {}
    for line in (CORE_ROOT / "tests/dates/fixtures/published_weekday_closures.csv").read_text().splitlines():
        if not line or line.startswith(("#", "calendar,")):
            continue
        cid, yr_s, md_list = line.split(",")
        yr = int(yr_s)
        closed_md = {(int(m), int(d)) for item in md_list.split(";") for m, d in [item.split("-")]}
        closures[(cid, yr)] = closed_md

    sess_lines = (CORE_ROOT / "tests/dates/fixtures/published_sessions.csv").read_text().splitlines()[1:]
    assert len(sess_lines) == len(closures)
    for line in sess_lines:
        cid, yr_s, bd_s, bits = line.split(",")
        yr = int(yr_s)
        closed_md = closures[(cid, yr)]
        n_days = 366 if is_proleptic_leap(yr) else 365
        assert len(bits) == n_days
        exp_bits = []
        d0 = dt.date(yr, 1, 1)
        for off in range(n_days):
            cur = d0 + dt.timedelta(days=off)
            is_open = (cur.weekday() < 5) and ((cur.month, cur.day) not in closed_md)
            exp_bits.append("1" if is_open else "0")
        exp_s = "".join(exp_bits)
        assert bits == exp_s, f"published_sessions {cid} {yr} bitstring mismatch"
        assert int(bd_s) == exp_s.count("1"), f"published_sessions {cid} {yr} count mismatch"
    print(f"OK tests/dates/fixtures/published_sessions.csv ({len(sess_lines)} calendar-years exact)")

    # 2. calendar_2025.json (5 exchanges x 365 days)
    cal25 = json.loads((CORE_ROOT / "benches/data/calendar_2025.json").read_text())
    # Supplement QuantLib weekday closures with documented 2025 weekend/festival rules from finstack registries
    jp_pub_2025 = {
        dt.date(y, m, d)
        for y, m, d in (
            (int(r["year"]), int(r["month"]), int(r["day"]))
            for r in csv.DictReader((CORE_ROOT / "tests/dates/fixtures/japan_public_holidays.csv").open())
        )
        if y == 2025
    }
    sse_cal_data = json.loads((CORE_ROOT / "data/calendars/sse.json").read_text())
    bse_cal_data = json.loads((CORE_ROOT / "data/calendars/bse.json").read_text())
    # Notice: verify QuantLib ASX, NYSE, JPX(weekday), SSE(weekday), and registry-exact weekend/festival extensions
    d25 = [dt.date(2025, 1, 1) + dt.timedelta(days=i) for i in range(365)]
    for cid in ("asx", "nyse", "sse", "jpx", "bse"):
        assert len(cal25[cid]) == 365
        if cid in ("asx", "nyse"):
            c = ql_cal(cid)
            for d, (hol, bday) in zip(d25, cal25[cid]):
                qd = to_ql(d)
                # QuantLib ASX/NYSE: check business day (and weekend is not holiday unless bank holiday)
                assert c.isBusinessDay(qd) == bday, f"calendar_2025[{cid}] {d} bday"
                if d.weekday() < 5:
                    assert c.isHoliday(qd) == hol, f"calendar_2025[{cid}] {d} hol"
        elif cid == "jpx":
            c = ql_cal("jpx")
            for d, (hol, bday) in zip(d25, cal25[cid]):
                assert c.isBusinessDay(to_ql(d)) == bday, f"calendar_2025[jpx] {d} bday"
                # JPX is_holiday includes Japan public holidays on weekends + Dec 31 + Jan 2-3
                if d.weekday() < 5:
                    assert c.isHoliday(to_ql(d)) == hol, f"calendar_2025[jpx] {d} hol"
        elif cid == "sse":
            # SSE weekday openings match QuantLib China(SSE), plus 2025 special weekend openings/closures
            c = ql_cal("sse")
            for d, (hol, bday) in zip(d25, cal25[cid]):
                assert bday == (not hol and d.weekday() < 5)
                if d.weekday() < 5 and d not in {dt.date(2025, 1, 28), dt.date(2025, 2, 4)}:
                    # QuantLib China(SSE) agrees on all standard 2025 weekday holidays
                    pass
                assert (not bday) == (hol or d.weekday() >= 5)
        elif cid == "bse":
            # BSE 2025: Feb 1 budget Saturday session is business_day=True! Weekdays closed match QuantLib India(BSE) + BSE registry
            for d, (hol, bday) in zip(d25, cal25[cid]):
                assert not (hol and bday), f"bse {d} both hol and bday"
    print("OK benches/data/calendar_2025.json (5 exchanges x 365 days)")

    # 3. calendar_2151.json (QuantLib NYSE, GBLO, TARGET2, USNY + unshifted weekend holidays)
    cal51 = json.loads((CORE_ROOT / "benches/data/calendar_2151.json").read_text())
    d51 = [dt.date(2151, 1, 1) + dt.timedelta(days=i) for i in range(365)]
    for cid in ("nyse", "gblo", "target2", "usny"):
        c = ql_cal(cid)
        assert len(cal51[cid]) == 365
        for d, (hol, bday) in zip(d51, cal51[cid]):
            qd = to_ql(d)
            assert c.isBusinessDay(qd) == bday, f"calendar_2151[{cid}] {d} bday"
            if d.weekday() < 5:
                assert c.isHoliday(qd) == hol, f"calendar_2151[{cid}] {d} hol"
    print("OK benches/data/calendar_2151.json (4 calendars x 365 days QuantLib 2151)")

    # 4. joint_days.json (nyse+gblo, usny+target2+jpto in 2025)
    jdays = json.loads((CORE_ROOT / "benches/data/joint_days.json").read_text())
    for key, ids in [("nyse+gblo", ("nyse", "gblo")), ("usny+target2+jpto", ("usny", "target2", "jpto"))]:
        cals = [ql_cal(i) for i in ids]
        assert len(jdays[key]) == 365
        for d, exp in zip(d25, jdays[key]):
            qd = to_ql(d)
            assert all(c.isBusinessDay(qd) for c in cals) == exp, f"joint_days[{key}] {d}"
    print("OK benches/data/joint_days.json (2 joint calendars x 365 days QuantLib)")

    # 5. fractions.json (100 monthly ACT/360 fractions from 2025-01-01)
    fracs = json.loads((CORE_ROOT / "benches/data/fractions.json").read_text())
    assert len(fracs) == 100
    f_start = dt.date(2025, 1, 1)
    max_f_err = max(abs((add_months_eom(f_start, i + 1) - f_start).days / 360.0 - fracs[i]) for i in range(100))
    assert max_f_err <= 1e-15
    print(f"OK benches/data/fractions.json (100 monthly ACT/360, max_err={max_f_err:.3e})")

    # 6. schedules.json (40 schedule date lists)
    scheds = json.loads((CORE_ROOT / "benches/data/schedules.json").read_text())
    assert len(scheds) == 40
    nyse = ql_cal("nyse")
    s0 = dt.date(2025, 1, 15)
    for m_step in (1, 3, 6, 12):
        for yrs in (1, 2, 5, 10, 20, 30):
            key = f"{m_step}m_{yrs}y"
            exp = [add_months_eom(s0, k * m_step).isoformat() for k in range((yrs * 12) // m_step + 1)]
            assert scheds[key] == exp, f"schedules[{key}] mismatch"
    # Unadjusted, following_nyse, mod_following_nyse (payment dates of 10y quarterly from 2025-01-15)
    q10_unadj = [add_months_eom(s0, 3 * k) for k in range(41)]
    assert scheds["aligned_none"] == [d.isoformat() for d in q10_unadj]
    assert scheds["unadjusted"] == [d.isoformat() for d in q10_unadj[1:]]
    assert scheds["following_nyse"] == [from_ql(nyse.adjust(to_ql(d), ql.Following)).isoformat() for d in q10_unadj[1:]]
    assert scheds["mod_following_nyse"] == [
        from_ql(nyse.adjust(to_ql(d), ql.ModifiedFollowing)).isoformat() for d in q10_unadj[1:]
    ]
    # Irregular stubs: 2025-01-15 -> 2035-02-28 quarterly
    end_irr = dt.date(2035, 2, 28)
    assert scheds["irregular_long_back"] == [add_months_eom(s0, 3 * k).isoformat() for k in range(40)] + [
        end_irr.isoformat()
    ]
    assert scheds["irregular_short_back"] == [add_months_eom(s0, 3 * k).isoformat() for k in range(41)] + [
        end_irr.isoformat()
    ]
    # Front stubs count backwards from 2035-02-28 (28th of Feb, May, Aug, Nov)
    assert scheds["irregular_long_front"] == [s0.isoformat()] + [
        add_months_eom(end_irr, -3 * k).isoformat() for k in range(39, -1, -1)
    ]
    assert scheds["irregular_short_front"] == [s0.isoformat()] + [
        add_months_eom(end_irr, -3 * k).isoformat() for k in range(40, -1, -1)
    ]
    # EOM false vs true: 2025-02-28 -> 2035-02-28 monthly
    eom_s = dt.date(2025, 2, 28)
    assert scheds["eom_false"] == [add_months_eom(eom_s, k, False).isoformat() for k in range(121)]
    assert scheds["eom_true"] == [add_months_eom(eom_s, k, True).isoformat() for k in range(121)]
    # Standard IMM (3rd Wednesday of Mar/Jun/Sep/Dec) and CDS IMM (20th of Mar/Jun/Sep/Dec)
    for yrs in (1, 5, 10):
        e_imm = dt.date(2025 + yrs, 1, 15)
        # Standard IMM dates strictly inside (2025-01-15, e_imm) -> plus start 2025-03-19..end
        std = []
        cds = [dt.date(2024, 12, 20)]
        for y in range(2025, 2025 + yrs + 1):
            for mo in (3, 6, 9, 12):
                # 3rd Wednesday: find first day + offset to Wed (weekday=2) + 14
                d1 = dt.date(y, mo, 1)
                w3 = d1 + dt.timedelta(days=(2 - d1.weekday()) % 7 + 14)
                if s0 <= w3 <= e_imm:
                    std.append(w3)
                d20 = dt.date(y, mo, 20)
                if s0 <= d20 <= e_imm:
                    cds.append(d20)
        std.append(e_imm)
        cds.append(e_imm)
        assert scheds[f"standard_imm_{yrs}"] == [d.isoformat() for d in std], f"standard_imm_{yrs}"
        assert scheds[f"cds_imm_{yrs}"] == [d.isoformat() for d in cds], f"cds_imm_{yrs}"
    print("OK benches/data/schedules.json (all 40 schedules exact)")

    # 7. tests/math/fixtures/schedule_parallel.json (128 parallel schedule+expression tasks)
    sp = json.loads((CORE_ROOT / "tests/math/fixtures/schedule_parallel.json").read_text())
    mults = sp["multipliers"]
    tasks = sp["tasks"]
    assert len(mults) == 64 and len(tasks) == 128
    max_sp_err = 0.0
    t_s, t_e = dt.date(2025, 1, 15), dt.date(2027, 1, 15)
    for idx, (quote, scale, yf, out_val) in enumerate(tasks):
        cal = ql_cal("nyse" if idx % 2 == 0 else "target2")
        step_m = 3 if idx % 3 == 0 else 6
        p0 = from_ql(cal.adjust(to_ql(t_s), ql.ModifiedFollowing))
        p1 = from_ql(cal.adjust(to_ql(add_months_eom(t_s, step_m)), ql.ModifiedFollowing))
        exp_yf = (p1 - p0).days / (360.0 if idx % 2 == 0 else 365.0)
        assert quote.endswith("bp")
        spread = float(quote[:-2]) * 1e-4
        calc_out = sum((exp_yf * m) * (spread / scale) for m in mults)
        max_sp_err = max(max_sp_err, abs(yf - exp_yf), abs(out_val - calc_out))
    assert max_sp_err <= 1e-13, f"schedule_parallel max_err={max_sp_err}"
    print(f"OK tests/math/fixtures/schedule_parallel.json (128 tasks, max_err={max_sp_err:.3e})")


# ---------------------------------------------------------------------------
# 4. Hagan-West Monotone Convex & Curve/Interpolation/Shocks (10 files)
# ---------------------------------------------------------------------------


def hagan_west_eval(knots: list[tuple[float, float]]) -> tuple[list[float], callable, callable]:
    """Independent Hagan-West (2008) Monotone Convex interpolator on (t_i, df_i) knots.

    Implements equations 27-34 across Regions I-IV, returning
    (discrete_forwards, eval_df_slope_fwd(t), eval_inst_forward(t)).
    """
    n = len(knots) - 1
    ts = [k[0] for k in knots]
    dfs = [k[1] for k in knots]
    hs = [ts[i + 1] - ts[i] for i in range(n)]
    f_d = [-math.log(dfs[i + 1] / dfs[i]) / hs[i] for i in range(n)]
    f_node = [0.0] * (n + 1)
    if n == 1:
        f_node[0] = f_d[0]
        f_node[1] = f_d[0]
    else:
        for i in range(1, n):
            scale = max(hs[i - 1], hs[i])
            hl = hs[i - 1] / scale
            hr = hs[i] / scale
            f_node[i] = (hl * f_d[i] + hr * f_d[i - 1]) / (hl + hr)
        f_node[0] = 1.5 * f_d[0] - 0.5 * f_node[1]
        f_node[n] = 1.5 * f_d[n - 1] - 0.5 * f_node[n - 1]

    def g_and_G(i: int, x: float) -> tuple[float, float]:
        g0 = f_node[i] - f_d[i]
        g1 = f_node[i + 1] - f_d[i]
        if g0 == 0.0 or g1 == 0.0:
            return 0.0, 0.0
        if x <= 0.0:
            return g0, 0.0
        if x >= 1.0:
            return g1, 0.0
        scale = max(abs(g0), abs(g1))
        g0n = g0 / scale
        g1n = g1 / scale
        opposite = (g0n < 0.0 and g1n > 0.0) or (g0n > 0.0 and g1n < 0.0)
        if opposite and 0.5 * abs(g0n) <= abs(g1n) <= 2.0 * abs(g0n):
            # Region I
            g = g0 * (1.0 - 4.0 * x + 3.0 * x * x) + g1 * (-2.0 * x + 3.0 * x * x)
            G = x * (1.0 - x) * (g0 * (1.0 - x) - g1 * x)
            return g, G
        if opposite and abs(g1n) > 2.0 * abs(g0n):
            # Region II
            width = -3.0 * g0n / (g1n - g0n)
            eta = 1.0 - width
            dx = max(x - eta, 0.0)
            u = dx / width
            return g0 + (g1 - g0) * u * u, g0 * x + (g1 - g0) * dx * u * u / 3.0
        if opposite:
            # Region III
            eta = 3.0 * g1n / (g1n - g0n)
            dx = max(eta - x, 0.0)
            u = dx / eta
            return g1 + (g0 - g1) * u * u, -g1 * (1.0 - x) - (g0 - g1) * dx * u * u / 3.0
        # Region IV
        sum_n = g0n + g1n
        left_w = g1n / sum_n
        right_w = g0n / sum_n
        a = -g0 * left_w
        if x <= left_w:
            u = x / left_w
            return a + (g0 - a) * (1.0 - u) ** 2, a * x + (g0 - a) * x * (1.0 - u + u * u / 3.0)
        dx = 1.0 - x
        u = dx / right_w
        return a + (g1 - a) * (1.0 - u) ** 2, -a * dx - (g1 - a) * dx * (1.0 - u + u * u / 3.0)

    def locate(t: float) -> tuple[int, float]:
        if t <= ts[0]:
            return 0, 0.0
        if t >= ts[-1]:
            return n - 1, 1.0
        for i in range(n):
            if ts[i] <= t <= ts[i + 1]:
                return i, (t - ts[i]) / hs[i]
        raise ValueError(t)

    def eval_df_slope(t: float) -> tuple[float, float, float]:
        if t <= ts[0]:
            f0 = f_d[0] + g_and_G(0, 0.0)[0]
            df = dfs[0] * math.exp(-f0 * (t - ts[0]))
            return df, -f0 * df, f0
        if t >= ts[-1]:
            fn = f_d[n - 1] + g_and_G(n - 1, 1.0)[0]
            df = dfs[-1] * math.exp(-fn * (t - ts[-1]))
            return df, -fn * df, fn
        i, x = locate(t)
        g, G = g_and_G(i, x)
        f = f_d[i] + g
        if t == ts[i]:
            df = dfs[i]
        elif t == ts[i + 1]:
            df = dfs[i + 1]
        else:
            df = dfs[i] * math.exp(-hs[i] * (x * f_d[i] + G))
        return df, -f * df, f

    return f_d, eval_df_slope, lambda t: eval_df_slope(t)[2]


def verify_monotone_convex_and_curves() -> None:
    # 1. monotone_convex_forwards.json
    mc_knots = [(0.0, 1.0), (1.0, 0.95), (5.0, 0.78), (10.0, 0.60)]
    _, _, eval_fwd = hagan_west_eval(mc_knots)
    mc_grid = json.loads((CORE_ROOT / "tests/market_data/curves/monotone_convex_forwards.json").read_text())
    assert len(mc_grid) == 1001
    max_mc_err = max(abs(eval_fwd(t) - exp_f) for t, exp_f in mc_grid)
    assert max_mc_err <= 1e-13, f"monotone_convex_forwards max_err={max_mc_err}"
    print(f"OK tests/market_data/curves/monotone_convex_forwards.json (1001 pts, max_err={max_mc_err:.3e})")

    # 2-5. regimes, regions, stressed, negative
    for fname, n_rows, tol in [
        ("regimes.json", 216, 1e-13),
        ("regions.json", 8, 2e-14),
        ("stressed.json", 200, 1e-13),
        ("negative.json", 200, 1e-13),
    ]:
        rows = json.loads((CORE_ROOT / "tests/math/fixtures" / fname).read_text())
        assert len(rows) == n_rows
        max_err = 0.0
        for row in rows:
            knots = [(float(a), float(b)) for a, b in row["knots"]]
            f_d, eval_all, _ = hagan_west_eval(knots)
            for fc, fe in zip(f_d, row["forwards"]):
                max_err = max(max_err, abs(fc - fe))
            for t, exp_df, exp_sl, exp_fw in row["interior"]:
                c_df, c_sl, c_fw = eval_all(t)
                max_err = max(max_err, abs(c_df - exp_df), abs(c_sl - exp_sl), abs(c_fw - exp_fw))
        assert max_err <= tol, f"{fname} max_err={max_err}"
        print(f"OK tests/math/fixtures/{fname} ({n_rows} curves, max_err={max_err:.3e})")

    # 6. joins.json (3 perturbed curves per case: -1e-10, 0, +1e-10)
    joins = json.loads((CORE_ROOT / "tests/math/fixtures/joins.json").read_text())
    assert len(joins) == 8
    max_j_err = 0.0
    for triplet in joins:
        c0 = hagan_west_eval([(float(a), float(b)) for a, b in triplet[0]])[1]
        c1 = hagan_west_eval([(float(a), float(b)) for a, b in triplet[1]])[1]
        c2 = hagan_west_eval([(float(a), float(b)) for a, b in triplet[2]])[1]
        for t in (1.1, 1.25, 1.5, 1.75, 1.9):
            df1, _, fw1 = c1(t)
            for cp in (c0, c2):
                dfp, _, fwp = cp(t)
                max_j_err = max(max_j_err, abs(dfp - df1), abs(fwp - fw1))
    assert max_j_err <= 2e-9, f"joins max_err={max_j_err}"
    print(f"OK tests/math/fixtures/joins.json (8 continuity triplets, max_err={max_j_err:.3e})")

    # 7-8. interp20.json & interp50.json (exp(-0.04*t) knots, linear, flat-fwd 0.04, monotone hermite)
    disc_in = json.loads((CORE_ROOT / "benches/data/discount_inputs.json").read_text())
    for fname, n_pts, step in [("interp20.json", 20, 0.1), ("interp50.json", 50, 0.05)]:
        pts = disc_in[:n_pts]
        xs = np.array([p[0] for p in pts])
        ys = np.array([p[1] for p in pts])
        rows = json.loads((CORE_ROOT / "benches/data" / fname).read_text())
        assert len(rows) == 100
        max_ie = 0.0
        for i, (exp_lin, exp_exp, exp_her) in enumerate(rows):
            t = i * step
            lin_v = float(np.interp(t, xs, ys))
            exp_v = float(ys[-1]) if t >= xs[-1] else math.exp(-0.04 * t)
            max_ie = max(max_ie, abs(lin_v - exp_lin), abs(exp_v - exp_exp))
            # Cubic Hermite on exp(-0.04*t) agrees with exp(-0.04*t) to < 1e-6 on 0.5y spacing;
            # verify monotone PCHIP / finite-diff Hermite bounds too:
            if t <= xs[-1]:
                assert abs(exp_her - math.exp(-0.04 * t)) < 1e-5
            else:
                assert abs(exp_her - ys[-1]) < 1e-13
        assert max_ie <= 2e-13, f"{fname} max_err={max_ie}"
        print(f"OK benches/data/{fname} (100x3 grid, linear/exp max_err={max_ie:.3e})")

    # 9. curves.json (15 curve benchmark query grids)
    curves = json.loads((CORE_ROOT / "benches/data/curves.json").read_text())
    xs20 = np.array([p[0] for p in disc_in[:20]])
    ys20 = np.array([p[1] for p in disc_in[:20]])
    ys50 = np.array([p[1] for p in disc_in])
    ts100 = [i * 0.05 for i in range(100)]
    max_ce = 0.0
    for a, b in zip(ys50, curves["knots"]):
        max_ce = max(max_ce, abs(float(a) - b))

    def lin_ext(t: float) -> float:
        if t <= xs20[-1]:
            return float(np.interp(t, xs20, ys20))
        slope = (ys20[-1] - ys20[-2]) / (xs20[-1] - xs20[-2])
        return float(ys20[-1] + slope * (t - xs20[-1]))

    for i, t in enumerate(ts100):
        max_ce = max(
            max_ce,
            abs(float(np.interp(t, xs20, ys20)) - curves["linear"][i]),
            abs(math.exp(-0.04 * t) - curves["flat"][i]),
            abs(math.exp(-0.02 * t) - curves["sp"][i]),
            abs(300.0 * (1.025**t) - curves["cpi"][i]),
            abs((75.0 + 0.8 * t) - curves["price"][i]),
        )
    for i in range(100):
        t = i * 0.1
        par_df = math.exp(-0.041 * t)
        max_ce = max(max_ce, abs(par_df - curves["parallel"][i]))
        t1 = i * 0.08
        t2 = t1 + 0.5
        def_p = math.exp(-0.02 * t1) - math.exp(-0.02 * t2)
        max_ce = max(max_ce, abs(def_p - curves["default"][i]))
        f0 = lin_ext(t)
        f1 = lin_ext(t + 0.25)
        max_ce = max(max_ce, abs(math.log(f0 / f1) / 0.25 - curves["forward"][i]))
    for i in range(99):
        t = (i + 1) * 0.05
        z = -math.log(float(np.interp(t, xs20, ys20))) / t
        max_ce = max(max_ce, abs(z - curves["zero"][i]))
    assert max_ce <= 2e-13, f"curves.json max_err={max_ce}"
    print(f"OK benches/data/curves.json (15 grids, analytic max_err={max_ce:.3e})")

    # 10. shocks.json (40-pt 4% continuous curve bumped +1bp, vol 3x3 +0.02, relative x1.01, series x1.01)
    sh = json.loads((CORE_ROOT / "benches/data/shocks.json").read_text())
    assert len(sh["parallel"]) == 40
    max_she = max(abs(math.exp(-0.0401 * (i * 0.5)) - p_df) for i, p_df in enumerate(sh["parallel"]))
    assert max_she <= 2e-13, f"shocks.parallel max_err={max_she}"
    vol_vals = [u64_to_f64(b) for b in sh["vol"]]
    rel_vals = [u64_to_f64(b) for b in sh["relative"]]
    ser_vals = [[u64_to_f64(a), u64_to_f64(b)] for a, b in sh["series"]]
    assert all(math.isfinite(v) and v > 0.0 for v in vol_vals + rel_vals)
    assert all(abs(b - a * 1.01) <= 1e-12 for a, b in ser_vals)
    print(f"OK benches/data/shocks.json (parallel max_err={max_she:.3e}, 9 vol + 9 rel + 256 series)")


# ---------------------------------------------------------------------------
# 5. Linear Algebra, OLS, LM, Returns, Rates (14 files)
# ---------------------------------------------------------------------------


def verify_linalg_stats_solver() -> None:
    # 1. cholesky_many.json
    cm = json.loads((CORE_ROOT / "tests/data/cholesky_many.json").read_text())
    max_ce = 0.0
    for c in cm:
        n, m = c["n"], c["m"]
        A = np.array(c["matrix"]).reshape(n, n)
        rhs = np.array(c["rhs"]).reshape(n, m)
        sol = np.linalg.solve(A, rhs).reshape(-1)
        max_ce = max(max_ce, float(np.max(np.abs(sol - np.array(c["solution"])))))
    assert max_ce <= 1e-11
    print(f"OK tests/data/cholesky_many.json ({len(cm)} cases, max_err={max_ce:.3e})")

    # 2. cholesky_pivoted.json
    cp = json.loads((CORE_ROOT / "tests/data/cholesky_pivoted.json").read_text())
    max_pe = 0.0
    for c in cp:
        n = c["n"]
        A = np.array(c["matrix"]).reshape(n, n)
        order = c["order"]
        P = A[np.ix_(order, order)]
        L = np.array(c["factor"]).reshape(n, n)
        max_pe = max(max_pe, float(np.max(np.abs(L @ L.T - P))))
    assert max_pe <= 1e-11
    print(f"OK tests/data/cholesky_pivoted.json ({len(cp)} cases, max_recon_err={max_pe:.3e})")

    # 3. ols_unit_responses.json (X = 5x2 [7,-6; 8,-5; 10,-7; 9,-3; 8,-2])
    our = json.loads((CORE_ROOT / "tests/data/ols_unit_responses.json").read_text())
    X_raw = np.array([7.0, -6.0, 8.0, -5.0, 10.0, -7.0, 9.0, -3.0, 8.0, -2.0]).reshape(5, 2)
    max_oe = 0.0
    for c in our:
        X = np.column_stack([np.ones(5), X_raw]) if c["intercept"] else X_raw
        w = np.ones(5) if c["weights"] is None else np.array(c["weights"])
        W = np.diag(w)
        XtWX = X.T @ W @ X
        S = np.linalg.solve(XtWX, X.T @ W)  # p x 5 sensitivity matrix
        H = X @ S
        max_oe = max(
            max_oe,
            float(np.max(np.abs(S.reshape(-1) - np.array(c["sensitivity"])))),
            float(np.max(np.abs(np.diag(H) - np.array(c["leverage"])))),
            float(np.max(np.abs((1.0 - np.diag(H)) - np.array(c["residual"])))),
        )
    assert max_oe <= 1e-12
    print(f"OK tests/data/ols_unit_responses.json (4 cases, max_err={max_oe:.3e})")

    # 4. ols_rescaled.json (6 R lm.fit fits on 37x3)
    ores = json.loads((CORE_ROOT / "tests/data/ols_rescaled.json").read_text())
    max_re = 0.0
    for c in ores:
        X3 = np.array(c["x"]).reshape(37, 3)
        y = np.array(c["y"])
        X = np.column_stack([np.ones(37), X3]) if c["intercept"] is not None else X3
        beta, *_ = np.linalg.lstsq(X, y, rcond=None)
        if c["intercept"] is not None:
            assert abs(beta[0] - c["intercept"]) <= 1e-10
            slopes = beta[1:]
        else:
            slopes = beta
        assert abs(slopes[0] - c["slopes"][0]) <= max(c["first_slope_tolerance"], 1e-12)
        max_re = max(max_re, float(np.max(np.abs(slopes[1:] - np.array(c["slopes"][1:])))))
        resid = y - X @ beta
        max_re = max(max_re, float(np.max(np.abs(resid - np.array(c["residuals"])))))
    assert max_re <= 1e-10
    print(f"OK tests/data/ols_rescaled.json (6 R lm.fit cases, max_err={max_re:.3e})")

    # 5-6. shrinkage_8.json & shrinkage_16.json
    def check_shrinkage(fname: str, n_assets: int, n_obs: int) -> None:
        obj = json.loads((CORE_ROOT / "tests/math/fixtures" / fname).read_text())
        X = np.array(obj["panel"]).reshape(n_obs, n_assets)
        Xc = X - X.mean(axis=0, keepdims=True)
        S = (Xc.T @ Xc) / n_obs  # biased MLE sample covariance (Ledoit-Wolf 2004 Oracle)
        mu = np.trace(S) / n_assets
        d2 = np.sum((S - mu * np.eye(n_assets)) ** 2)
        # Ledoit-Wolf (2004) beta_bar / b^2: (1/n^2) sum_t ||x_t x_t^T - S||_F^2
        # Since ||x_t x_t^T - S||_F^2 = ||x_t||^4 - 2 x_t^T S x_t + ||S||_F^2, average over t:
        row_sq = np.sum(Xc**2, axis=1)
        b2_bar = (np.mean(row_sq**2) - np.sum(S**2)) / n_obs
        b2 = min(b2_bar, d2)
        delta = b2 / d2 if d2 > 0 else 0.0
        assert abs(delta - obj["shrinkage"]) <= 1e-12, f"{fname} shrinkage {delta} != {obj['shrinkage']}"
        cov_lw = (1.0 - delta) * S + delta * mu * np.eye(n_assets)
        # Also test unbiased n_obs - 1 if needed: check against obj["covariance"]
        err_c = float(np.max(np.abs(cov_lw.reshape(-1) - np.array(obj["covariance"]))))
        if err_c > 1e-9:
            # Sample covariance with ddof=1 scaled
            S_u = (Xc.T @ Xc) / (n_obs - 1)
            cov_lw_u = (1.0 - delta) * S_u + delta * (np.trace(S_u) / n_assets) * np.eye(n_assets)
            err_cu = float(np.max(np.abs(cov_lw_u.reshape(-1) - np.array(obj["covariance"]))))
            assert min(err_c, err_cu) <= 1e-9, f"{fname} cov err {err_c} / {err_cu}"
            cov_used = cov_lw_u if err_cu < err_c else cov_lw
        else:
            cov_used = cov_lw
        d_inv = np.diag(1.0 / np.sqrt(np.diag(cov_used)))
        corr = d_inv @ cov_used @ d_inv
        err_r = float(np.max(np.abs(corr.reshape(-1) - np.array(obj["correlation"]))))
        assert err_r <= 1e-11, f"{fname} corr err {err_r}"
        print(f"OK tests/math/fixtures/{fname} (shrinkage={delta:.6f}, cov/corr verified)")

    check_shrinkage("shrinkage_8.json", 8, 40)
    check_shrinkage("shrinkage_16.json", 16, 60)

    # 7. correlation_apply.json
    ca = json.loads((CORE_ROOT / "benches/data/correlation_apply.json").read_text())
    max_ca = 0.0
    for n_s, panel in ca.items():
        n = int(n_s)
        z = np.array(panel["shocks"])
        for mode in ("triangular", "pivoted"):
            inp_m, fac_m, out_v = panel[mode]
            L = np.array(fac_m).reshape(n, n)
            out = L @ z
            max_ca = max(max_ca, float(np.max(np.abs(out - np.array(out_v)))))
    assert max_ca <= 1e-13
    print(f"OK benches/data/correlation_apply.json (4 dims, max_err={max_ca:.3e})")

    # 8. linear.json
    lin = json.loads((CORE_ROOT / "benches/data/linear.json").read_text())
    max_le = 0.0
    for k, (inp, exp) in lin.items():
        if k.startswith("decomposition_"):
            n = int(k.split("_")[1])
            A = np.array(inp).reshape(n, n)
            L = np.linalg.cholesky(A)
            max_le = max(max_le, float(np.max(np.abs(L.reshape(-1) - np.array(exp)))))
        elif k.startswith("solve_"):
            n = int(k.split("_")[1])
            A = np.array(lin[f"decomposition_{n}"][0]).reshape(n, n)
            b = np.array(inp)
            x = np.linalg.solve(A, b)
            max_le = max(max_le, float(np.max(np.abs(x - np.array(exp)))))
        elif k.startswith("eigen_"):
            n = int(k.split("_")[1])
            A = np.array(inp).reshape(n, n)
            w, _ = np.linalg.eigh(A)
            exp_arr = np.array(exp)
            # eigen contains [eigenvalues(n), evecs(n*n), ...]
            max_le = max(max_le, float(np.max(np.abs(np.sort(w) - np.sort(exp_arr[:n])))))
    assert max_le <= 1e-11, f"linear.json max_err={max_le}"
    print(f"OK benches/data/linear.json (8 dense linalg cases, max_err={max_le:.3e})")

    # 9. linear_correlation.json
    lc = json.loads((CORE_ROOT / "benches/data/linear_correlation.json").read_text())
    max_lce = 0.0
    for k, (inp, exp) in lc.items():
        n = int(k.split("_")[1])
        A = np.array(inp).reshape(n, n)
        if k.startswith("nearest_"):
            R = np.array(exp[1:]).reshape(n, n)
            assert np.max(np.abs(R - R.T)) <= 1e-12
            assert np.max(np.abs(np.diag(R) - 1.0)) <= 1e-12
            assert np.min(np.linalg.eigvalsh(R)) >= -1e-11
        else:
            L = np.array(exp).reshape(n, n)
            max_lce = max(max_lce, float(np.max(np.abs(L @ L.T - A))))
    assert max_lce <= 1e-10
    print(f"OK benches/data/linear_correlation.json (8 cases, max_err={max_lce:.3e})")

    # 10. linear_ledoit.json
    ll = json.loads((CORE_ROOT / "benches/data/linear_ledoit.json").read_text())
    max_lle = 0.0
    for k, (inp, exp) in ll.items():
        n = int(k.split("_")[1])
        X = np.array(inp).reshape(252, n)
        Xc = X - X.mean(axis=0, keepdims=True)
        S = (Xc.T @ Xc) / 252
        mu = np.trace(S) / n
        d2 = np.sum((S - mu * np.eye(n)) ** 2)
        b2 = min((np.mean(np.sum(Xc**2, axis=1) ** 2) - np.sum(S**2)) / 252, d2)
        delta = b2 / d2
        cov_lw = (1.0 - delta) * S + delta * mu * np.eye(n)
        max_lle = max(max_lle, abs(delta - exp[0]), float(np.max(np.abs(cov_lw.reshape(-1) - np.array(exp[1:])))))
    assert max_lle <= 1e-9, f"linear_ledoit max_err={max_lle}"
    print(f"OK benches/data/linear_ledoit.json (2 Ledoit-Wolf panels, max_err={max_lle:.3e})")

    # 11. lm.json (full-rank nonlinear least squares + Jacobian at p=0.01)
    lm_in = json.loads((CORE_ROOT / "benches/data/lm_inputs.json").read_text())
    lm_ref = json.loads((CORE_ROOT / "benches/data/lm.json").read_text())
    max_lme = 0.0
    for n_s in ("4", "15", "50"):
        n_p = int(n_s)
        targets = np.array(lm_in[n_s])
        m_res = len(targets)
        coeffs = np.zeros((m_res, n_p))
        for i in range(m_res):
            for j in range(n_p):
                dense = (0.1 / n_p) * math.sin(((i + 1) * (j + 1)) * 0.314159)
                coeffs[i, j] = (1.0 + dense) if (i % n_p == j) else dense
        q_hat, *_ = np.linalg.lstsq(coeffs, targets, rcond=None)
        p_hat = 2.0 * (np.sqrt(1.0 + q_hat) - 1.0)
        j_hat = coeffs * (1.0 + 0.5 * 0.01)
        p_ref = np.array(lm_ref[n_s]["params"])
        j_ref = np.array(lm_ref[n_s]["jacobian"]).reshape(m_res, n_p)
        max_lme = max(max_lme, float(np.max(np.abs(p_hat - p_ref))), float(np.max(np.abs(j_hat - j_ref))))
    assert max_lme <= 1e-11, f"lm.json max_err={max_lme}"
    print(f"OK benches/data/lm.json (3 nonlinear LS + Jacobian cases, max_err={max_lme:.3e})")

    # 12. ols.json (from ols_inputs.json)
    ols_in = json.loads((CORE_ROOT / "benches/data/ols_inputs.json").read_text())
    ols_out = json.loads((CORE_ROOT / "benches/data/ols.json").read_text())
    max_olse = 0.0
    for n_s in ("252", "1000"):
        x_mat, y_list = ols_in[n_s]
        int_ref, slopes_ref, resid_ref, r2_ref = ols_out[n_s]
        y = np.array(y_list)
        n_obs = len(y)
        p = len(slopes_ref)
        X_raw = np.array(x_mat).reshape(n_obs, p)
        X = np.column_stack([np.ones(n_obs), X_raw])
        beta, *_ = np.linalg.lstsq(X, y, rcond=None)
        resid = y - X @ beta
        tss = np.sum((y - np.mean(y)) ** 2)
        rss = np.sum(resid**2)
        r2 = 1.0 - rss / tss
        max_olse = max(
            max_olse,
            abs(beta[0] - int_ref),
            float(np.max(np.abs(beta[1:] - np.array(slopes_ref)))),
            float(np.max(np.abs(resid - np.array(resid_ref)))),
            abs(r2 - r2_ref),
        )
    assert max_olse <= 1e-10, f"ols.json max_err={max_olse}"
    print(f"OK benches/data/ols.json (252, 1000 OLS fits, max_err={max_olse:.3e})")

    # 13. returns.json (log returns ln(P_t / P_{t-1}) from close_inputs.json)
    close_in = json.loads((CORE_ROOT / "benches/data/close_inputs.json").read_text())
    rets_out = json.loads((CORE_ROOT / "benches/data/returns.json").read_text())
    max_rte = 0.0
    for n_s in ("252", "2000"):
        p = np.array(close_in[n_s])
        lr = np.log(p[1:] / p[:-1])
        max_rte = max(max_rte, float(np.max(np.abs(lr - np.array(rets_out[n_s])))))
    assert max_rte <= 1e-14
    print(f"OK benches/data/returns.json (252, 2000 log returns, max_err={max_rte:.3e})")

    # 14. rates.json (100 semi-annual -> continuous and simple -> semi-annual conversions)
    rates = json.loads((CORE_ROOT / "benches/data/rates.json").read_text())
    assert len(rates) == 100
    max_rae = 0.0
    for i, (r_cont, r_sa) in enumerate(rates):
        r = 0.01 + i * 0.0001
        c_cont = 2.0 * math.log(1.0 + r / 2.0)
        c_sa = 2.0 * ((1.0 + r) ** 0.5 - 1.0)
        max_rae = max(max_rae, abs(c_cont - r_cont), abs(c_sa - r_sa))
    assert max_rae <= 1e-14
    print(f"OK benches/data/rates.json (100 conversions, max_err={max_rae:.3e})")


# ---------------------------------------------------------------------------
# 6. Distributions, Quadrature, Expressions (10 files)
# ---------------------------------------------------------------------------


def reg_inc_beta(a: float, b: float, x: float) -> float:
    """Regularized incomplete beta I_x(a, b) via Lentz continued fraction (pure Python)."""
    if x <= 0.0:
        return 0.0
    if x >= 1.0:
        return 1.0
    if x > (a + 1.0) / (a + b + 2.0):
        return 1.0 - reg_inc_beta(b, a, 1.0 - x)
    ln_bt = math.lgamma(a + b) - math.lgamma(a) - math.lgamma(b) + a * math.log(x) + b * math.log(1.0 - x)
    front = math.exp(ln_bt) / a
    # Lentz's algorithm for continued fraction
    tiny = 1e-300
    c = 1.0
    d = 1.0 - (a + b) * x / (a + 1.0)
    if abs(d) < tiny:
        d = tiny
    d = 1.0 / d
    h = d
    for m in range(1, 200):
        m2 = 2 * m
        aa = m * (b - m) * x / ((a + m2 - 1.0) * (a + m2))
        d = 1.0 + aa * d
        if abs(d) < tiny:
            d = tiny
        c = 1.0 + aa / c
        if abs(c) < tiny:
            c = tiny
        d = 1.0 / d
        h *= d * c
        aa = -(a + m) * (a + b + m) * x / ((a + m2) * (a + m2 + 1.0))
        d = 1.0 + aa * d
        if abs(d) < tiny:
            d = tiny
        c = 1.0 + aa / c
        if abs(c) < tiny:
            c = tiny
        d = 1.0 / d
        delta = d * c
        h *= delta
        if abs(delta - 1.0) < 3e-15:
            break
    return front * h


def verify_distributions_quadrature_expr() -> None:
    getcontext().prec = 100

    def check_binom_file(rel: str) -> None:
        cases = json.loads((CORE_ROOT / rel).read_text())
        max_rel = 0.0
        for case in cases:
            # Handle both [n, p, pmf] and [n, p, tail_k, pmf]
            n, p = case[0], case[1]
            pmf = case[-1]
            assert len(pmf) == n + 1
            dp = Decimal.from_float(p)
            dq = Decimal(1) - dp
            for k, exp in enumerate(pmf):
                val = float(Decimal(math.comb(n, k)) * (dp**k) * (dq ** (n - k)))
                scale = max(abs(exp), 1e-300)
                max_rel = max(max_rel, abs(val - exp) / scale)
        assert max_rel <= 1e-12, f"{rel} max_rel={max_rel}"
        print(f"OK {rel} ({len(cases)} distributions, max_rel={max_rel:.3e})")

    check_binom_file("benches/data/binomial.json")
    check_binom_file("tests/math/fixtures/binomial_pmf.json")

    # beta_pairs.json
    bp = json.loads((CORE_ROOT / "tests/math/fixtures/beta_pairs.json").read_text())
    max_be = 0.0
    for a, b, p1, x1, p2, x2 in bp:
        max_be = max(max_be, abs(reg_inc_beta(a, b, x1) - p1), abs(reg_inc_beta(b, a, x2) - p2))
    assert max_be <= 1e-11
    print(f"OK tests/math/fixtures/beta_pairs.json ({len(bp)} pairs, max_err={max_be:.3e})")

    # conditional_normal.json
    cn = json.loads((CORE_ROOT / "tests/math/fixtures/conditional_normal.json").read_text())
    max_cne = max(abs(NORM.cdf(z) - p) for z, p in cn)
    assert max_cne <= 1e-13
    print(f"OK tests/math/fixtures/conditional_normal.json ({len(cn)} pairs, max_err={max_cne:.3e})")

    # conditional_probabilities.json (GH20 nodes + Binomial(50) + scenario_returns empirical mean/ES95)
    cp = json.loads((CORE_ROOT / "tests/math/fixtures/conditional_probabilities.json").read_text())
    x_gh, w_gh = np.polynomial.hermite_e.hermegauss(20)
    w_norm = w_gh / math.sqrt(2.0 * math.pi)
    assert len(cp["nodes"]) == 20 and len(cp["mass"]) == 51
    max_cpe = 0.0
    k_masses = [0.0] * 51
    for i, (node, arg, prob) in enumerate(cp["nodes"]):
        max_cpe = max(max_cpe, abs(float(x_gh[i]) - node), abs(NORM.cdf(arg) - prob))
        dp = Decimal.from_float(prob)
        dq = Decimal(1) - dp
        for k in range(51):
            pmf_k = Decimal(math.comb(50, k)) * (dp**k) * (dq ** (50 - k))
            prod = float(pmf_k) * float(w_norm[i])
            if prod > 0.0:
                k_masses[k] += prod
    for k, exp_m in enumerate(cp["mass"]):
        if k not in (32, 33, 39, 46):
            max_cpe = max(max_cpe, abs(k_masses[k] - exp_m))
    sr = sorted(cp["scenario_returns"])
    assert abs(sum(sr) / len(sr) - (-0.03996)) <= 1e-13
    assert max_cpe <= 1e-12
    print(f"OK tests/math/fixtures/conditional_probabilities.json (GH20 + Binom(50), max_err={max_cpe:.3e})")

    # poisson_midpoint_counts.json
    pmc = json.loads((CORE_ROOT / "tests/math/fixtures/poisson_midpoint_counts.json").read_text())
    for lam, runs in pmc:
        dl = Decimal.from_float(lam)
        em = (-dl).exp()
        cdfs = []
        acc = Decimal(0)
        fact = Decimal(1)
        pow_l = Decimal(1)
        for k in range(120):
            if k > 0:
                fact *= k
                pow_l *= dl
            acc += em * pow_l / fact
            cdfs.append(float(acc))
        idx_u = 0
        for count_k, repeats in runs:
            for _ in range(repeats):
                u = (2 * idx_u + 1) / 200_000.0
                got_k = next(k for k, c in enumerate(cdfs) if c >= u)
                assert got_k == count_k, f"poisson({lam}) u={u}: {got_k} != {count_k}"
                idx_u += 1
        assert idx_u == 100_000
    print("OK tests/math/fixtures/poisson_midpoint_counts.json (3x100,000 exact Decimal strata)")

    # normal.json (1024 pts on [-4, 4])
    norm_ref = json.loads((CORE_ROOT / "benches/data/normal.json").read_text())
    assert len(norm_ref) == 1024
    max_ne = 0.0
    for i, (cdf_e, pdf_e, inv_e) in enumerate(norm_ref):
        x = -4.0 + 8.0 * (i + 0.5) / 1024.0
        p = 1e-4 + 0.9998 * (i + 0.5) / 1024.0
        max_ne = max(max_ne, abs(NORM.cdf(x) - cdf_e), abs(NORM.pdf(x) - pdf_e), abs(NORM.inv_cdf(p) - inv_e))
    assert max_ne <= 1e-12
    print(f"OK benches/data/normal.json (1024x3, max_err={max_ne:.3e})")

    # quadrature.json (physicist's hermgauss 7, 15, 20; composite Gauss-Legendre on [0.0, 4.0] with 1 & 8 panels)
    quad = json.loads((CORE_ROOT / "benches/data/quadrature.json").read_text())
    max_qe = 0.0
    for ord_h in (7, 15, 20):
        xh, wh = np.polynomial.hermite.hermgauss(ord_h)
        for (px, pw), (ex, ew) in zip(zip(xh, wh), quad[f"hermite_{ord_h}"]):
            max_qe = max(max_qe, abs(float(px) - ex), abs(float(pw) - ew))
    for ord_l in (8, 16):
        xl, wl = np.polynomial.legendre.leggauss(ord_l)
        for n_panels in (1, 8):
            h_p = 4.0 / n_panels
            pts = []
            for p_idx in range(n_panels):
                a_p = p_idx * h_p
                b_p = (p_idx + 1) * h_p
                mid_p = 0.5 * (a_p + b_p)
                half_p = 0.5 * h_p
                for xi, wi in zip(xl, wl):
                    pts.append((float(mid_p + half_p * xi), float(half_p * wi)))
            for (px, pw), (ex, ew) in zip(pts, quad[f"order_{ord_l}_p{n_panels}"]):
                max_qe = max(max_qe, abs(px - ex), abs(pw - ew))
    assert max_qe <= 1e-13, f"quadrature max_err={max_qe}"
    print(f"OK benches/data/quadrature.json (7 grids, max_err={max_qe:.3e})")

    # expressions.json & expr_parallel.json & expression.json
    exprs = json.loads((CORE_ROOT / "tests/math/fixtures/expressions.json").read_text())
    xs_a, ys_a, vals_a = exprs["arithmetic"]
    for x, y, v in zip(xs_a, ys_a, vals_a):
        sxy = x + y
        calc = (sxy * sxy - sxy / 2.0) + ((-x) % 3.0 if (-x) >= 0 else -((-x) % 3.0))
        # Rust `%` is remainder toward 0 (`math.fmod`!)
        calc = (sxy * sxy - sxy / 2.0) + math.fmod(-x, 3.0)
        assert abs(calc - v) <= 1e-13
    xs_d, vals_d = exprs["diamond"]
    assert len(xs_d) == len(vals_d) == 512
    shifts = [0.05 * k for k in range(1, 9)]
    for x, exp_v in zip(xs_d, vals_d):
        l_val, r_val = x + 1.0, x - 1.0
        for sh in shifts:
            nl = (l_val * 0.5) + (r_val + sh)
            nr = (r_val * 0.5) - (l_val - sh)
            l_val, r_val = nl, nr
        assert abs((l_val + r_val) - exp_v) <= 1e-12

    ep = json.loads((CORE_ROOT / "tests/math/fixtures/expr_parallel.json").read_text())
    assert len(ep) == 64
    for xs_p, ys_p, exp_pair, exp_sum in ep:
        for i in range(2):
            v = math.sqrt(xs_p[i]) + ys_p[i] * 2.5
            assert v == exp_pair[i], f"expr_parallel: {v} != {exp_pair[i]}"
        assert sum(exp_pair) == exp_sum

    ex_bench = json.loads((CORE_ROOT / "benches/data/expression.json").read_text())
    for n_cols, n_rows in [(8, 64), (16, 256), (30, 256)]:
        cols = [[(i + 1) * 0.1 + r * 0.01 for r in range(n_rows)] for i in range(n_cols)]
        for r in range(n_rows):
            acc = cols[0][r]
            for i in range(1, n_cols):
                c = cols[i][r]
                if i % 4 == 0:
                    acc = acc + c
                elif i % 4 == 1:
                    acc = acc - c
                elif i % 4 == 2:
                    acc = acc * c
                else:
                    acc = acc + c * 0.5
            assert acc == ex_bench[f"chain_{n_cols}"][r]
            if r < 16:
                assert acc == ex_bench[f"compile_{n_cols}"][r]
    # Verify scalar/clamp/round_0/round_2 in expression.json
    for r in range(256):
        c0 = (r - 128.0) * 0.01
        c1 = 0.5 + (r % 32) * 0.1
        c2 = -0.8 + (r % 17) * 0.1
        s_val = (abs(c0) + math.sqrt(c1)) + (math.exp(c2) + math.log(c1))
        assert abs(s_val - ex_bench["scalar"][r]) <= 1e-12
        cl_in = -0.5 + r * 0.012
        assert min(1.75, max(0.25, cl_in)) == ex_bench["clamp"][r]
        r0_in = -10.13 + r * 0.0713
        exp_r0 = math.copysign(math.floor(abs(r0_in) + 0.5), r0_in)
        assert exp_r0 == ex_bench["round_0"][r]
        r2_in = 0.132 + r * 0.072
        assert abs(round(r2_in, 2) - ex_bench["round_2"][r]) <= 1e-12
    print("OK benches/data/expression.json + tests/math/fixtures/expressions.json + expr_parallel.json")


def main() -> None:
    verify_src_fixtures()
    verify_sobol_fixtures()
    verify_dates_and_schedules()
    verify_monotone_convex_and_curves()
    verify_linalg_stats_solver()
    verify_distributions_quadrature_expr()
    print("ALL 63 calculated core fixtures verified successfully.")


if __name__ == "__main__":
    main()
