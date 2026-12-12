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

- `CdsTranche::new` honors `ScheduleParams`, including its `stub` and
  `roll_rule` (`cds_imm` or `none`; `imm` is rejected). `standard()` and
  `example()` are the IMM constructors (`roll_rule = cds_imm`, 20th of
  Mar/Jun/Sep/Dec).
- Single-name CDS valuation still defaults to Bloomberg CDSW clean; that
  is independent of the tranche roll rule.

Import path:
`finstack_quant_valuations::instruments::credit_derivatives::cds_tranche`
(`CdsTranche` is also re-exported at `finstack_quant_valuations::instruments`).
