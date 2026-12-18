# Cashflow benchmark reference values

These fixed inputs and controls were prepared outside Criterion with Python Gregorian dates,
QuantLib 1.43, 40-digit Decimal and NumPy 2.5.1. Rates are decimal unless a field
explicitly states basis points or percentages. Dollar controls use a USD 1,000,000
principal unless the workload specifies another currency or balance.
A change to a control requires a new independent calculation under [ADR 0039](../../../../docs/decisions/standards/0039-behavior-and-invariant-tests.md).

| Workload | Independent basis |
| --- | --- |
| Fixed coupons, accrual and fees | January 15, 2025 issue, 6% ACT/365F, 25 bp ACT/360 fees. Calendar cases use QuantLib Federal Reserve dates with the two-day payment lag starting on the adjusted date. Contractual maturity stays on January 15. Monthly accrued probes use the preceding contractual boundary. |
| Principal | Equal repayments and signed deltas, declining monthly balances and 90-day repayment paths. Fixed level payments were solved from the affine terminal balance at two payment levels. PIK capitalizes the full coupon for 24 months and half until month 60. Monthly cash rows use 8% and quarterly PIK movements use 9%. |
| Floating coupons | ACT/360 with 4.5% continuous projection and 200 bp spread. Three-month deposits use QuantLib SOFR reset and value dates. Overnight cases carry weekday observations through weekends with zero or five business days of lookback. Monthly forward inputs include the 3% to 7% sloped instantaneous rate and the 2% to 7.5% step. |
| History | The two dated fixing inputs are separate from the six cutoff controls. The 64 quarterly coupons use a 5% continuous ACT/360 projection, 200 bp margin and weekend-only payment adjustment. Fresh, mixed and historical cutoffs are December 1, 2024, July 16, 2025 and January 16, 2041. Extra stale observations precede all resets. |
| Observation replay | QuantLib Federal Reserve and SOFR dates with ACT/360 weights, two-day shift or cutoff, 4% daily floor and 5.5% cap. The dated input tape is separate from the independently weighted simple and sequentially compounded rates. Settlement includes 100 bp margin and 75% cash. |
| Aggregation and sculpting | Decimal currency buckets, weighted ACT/365F repayment life and annual ladders with explicit PV input at 85% of each dated amount. Semiannual NPV uses NumPy interpolation of log USD-OIS factors. Debt capacity uses discounted CFADS at 6%, a 1.30 target DSCR and the specified cap, balloon and LLCR. |
| Credit | Separate 360-month input paths and monthly transition controls. Annual rates use their equivalent monthly survival. Loss and timing cases use changes in original-balance default fraction and beginning survival. Severity gives recovery and fee tier controls are in basis points. |

Dates, counts, fee tiers and decimal totals are exact. Fractions allow 1e-12 and
rates allow 1e-11 to 1e-10 for projection and compounding roundoff. Most amount
bounds are 1e-7 to 1e-6 dollars. The 1e-5 dollar overnight bound allows a full
quarter of daily factor rounding on a million-dollar principal.
