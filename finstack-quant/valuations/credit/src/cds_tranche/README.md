# CDS Tranche

Synthetic CDO tranche on a CDS index (CDX / iTraxx). Attachment and
detachment use percentage points of original pool notional. For example,
`0.5` means 0.5% and `3.0` means 3%. Credit-event losses and recoveries
use fractions of the original pool.

## Conventions

- Strikes must satisfy `0 <= attach_pct < detach_pct <= 100` and remain
  distinct in fractional and surviving-pool coordinates. If the combined
  integration error can span the surviving band, a common correlation lets
  the pricer integrate the normalized band payoff directly. Separate base
  correlations at that precision return a validation error.

- `CdsTranche::new` requires a `TrancheSchedule` and `TrancheTerms`.
  The quarterly twentieth profile specifies an accrual anchor and a
  Following payment calendar. Bespoke slices specify contiguous dates,
  actual payments and full day-count context. Final accrual includes
  the maturity day, even when payment rolls to a later business day.
- State the first covered day separately. Loss and recovery at a civil
  close reduce the next day's opening premium balance. Settlement terms
  include protection lag, same-day eligibility, quote basis, confirmed
  claims and numerical limits.
- Bind a numeric base correlation to a pool by series, version,
  contractual maturity, market origin and `CopulaSpec::fingerprint()`.
  Numeric sources have an empty quote ID list. An unbound index cannot
  supply tranche correlation.

Import path:
`finstack_quant_valuations::instruments::credit_derivatives::cds_tranche`
(`CdsTranche` is also re-exported at `finstack_quant_valuations::instruments`).
