# History panel reference values

[history.rs](../history.rs) builds a floating coupon schedule with past, current
and future resets, and compares every row with these files. Python Gregorian dates and 40-digit
Decimal gave the values, with no engine output.

| File | Contents |
| --- | --- |
| `fixings_term.json`, `fixings_overnight.json` | The dated fixings, inputs of the calculation |
| `term_*.json`, `overnight_*.json` | The coupons of each cutoff: `fresh`, `mixed` and `historical` |

- 64 quarterly coupons on ACT/360 from January 15, 2025, with 200 bp margin and
  payments moved off weekends.
- Projected fixings follow a 5% continuous rate.
- The cutoffs are December 1, 2024 (`fresh`), July 16, 2025 (`mixed`) and
  January 16, 2041 (`historical`). Older fixings precede every reset.
- The overnight leg observes each weekday and carries it over weekends, without a
  lookback.

Coupons agree within 1e-7 USD on the term leg and 1e-5 USD on the overnight leg.
The wider bound allows a full quarter of daily factor rounding on USD 1,000,000.
