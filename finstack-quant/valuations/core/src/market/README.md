# Market

Valuation-owned market conventions and option-volatility lookup policy.

Quote DTOs, quote-to-instrument construction, date resolution, calibration, and
recalibration live in `finstack-quant-calibration`. This module deliberately
contains no quote ingestion or calibration engine.

## Layout

| Path | Visibility | Contents |
|------|------------|----------|
| `conventions/` | public | Convention definitions, typed IDs, and the global registry |

## Conventions

`conventions::ConventionRegistry::try_global()` returns a lazily built,
process-wide singleton loaded from JSON embedded at compile time from
`../../data/conventions/`.

| Registry | Data file | Key type |
|----------|-----------|----------|
| Rate index | [rate_index_conventions.json](../../../../cashflows/data/rate_index_conventions.json) | `finstack_quant_core::types::IndexId` |
| CDS | `cds_conventions.json` | `conventions::ids::CdsConventionKey` |
| Swaption | `swaption_conventions.json` | `conventions::ids::SwaptionConventionId` |
| Inflation swap | `inflation_swap_conventions.json` | `conventions::ids::InflationSwapConventionId` |
| IR future | `ir_future_conventions.json` | `conventions::ids::IrFutureContractId` |
| Cross-currency | `xccy_conventions.json` | `conventions::ids::XccyConventionId` |

Lookups are exact and case-sensitive with no wildcard or regional fallbacks.
`require_rate_index_on` and its `*_on` siblings select the unique entry whose
half-open `[effective_from, effective_to)` interval covers the owner's
governing date; the undated `require_*` / `resolve_cds` helpers succeed only
when the key has a single open-ended row. Every entry carries its positive data
edition and authority/source provenance. `resolve_cds` requires an explicit
`(currency, doc_clause)` row (no `ANY` fallback, no missing-currency NA
fallback, no `Au`/`Nz` remapping, and no first-row `primary_cds_family`).
Calibration builders depend on these valuation-owned conventions.

`conventions::ids` also defines typed identifiers referenced by instruments
and calibration quotes, including `SwaptionConventionId`.

## Dependency boundary

The permanent direction is:

```text
finstack-quant-calibration -> finstack-quant-valuations -> core/models/cashflows
```

Valuations exposes the object-safe recalibration contract in
`crate::recalibration`; calibration implements it. Pricing receives that
service through `PricingOptions` and never imports the calibration crate.
