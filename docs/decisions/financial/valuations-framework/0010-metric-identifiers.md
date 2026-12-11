# ADR 0010: Metric identifiers and financial attribution

**Status:** Accepted

**Decision date:** 2026-11-04

**Amended:** 2026-12-10, adding the canonical identifier table.

**Category:** Financial conventions

## Decision

Metric keys identify the measure, the relevant curve or instrument, and any
applicable bucket. They are public data contracts. Renaming a key or changing
what it refers to requires explicit agreement.

Z-spread CS01 for a bond is attributed to the instrument ID, such as
`cs01::BOND_A`. A generic `z_spread` qualifier cannot replace that identity.
Display labels and formatting may change while the underlying key and
financial attribution remain intact.

## Rationale

Portfolios, reports, and downstream applications consume metric identifiers.
Removing a qualifier or changing its meaning can merge distinct exposures or
attribute a valid number to the wrong financial source.

## Examples

| Key or change | Meaning or treatment |
|---|---|
| `bucketed_dv01::USD-OIS::10y` | DV01 attributed to the USD-OIS curve's 10-year bucket. |
| `cs01::ACME-HZD` | CS01 attributed to the identified hazard curve. |
| `cs01::BOND_A` | Bond z-spread CS01 attributed to instrument `BOND_A`. |
| Replace `cs01::BOND_A` with `cs01::z_spread` | Violates the decision because instrument identity is lost. |
| Display "10-year USD OIS DV01" while retaining the underlying key | Allowed presentation change. |

## Canonical identifiers

Equivalent economic measures share one key across instrument types. A
product-specific spelling of a shared measure is not registered beside the
canonical key, and no alias resolves the retired spelling.

| Measure | Canonical key | Retired spelling |
|---|---|---|
| Curve-implied par rate, including deposits | `par_rate` | `deposit_par_rate` |
| Accrued income at settlement, including revolvers | `accrued` | `accrued_interest` |
| Fixed-leg present value, including inflation swaps | `pv_fixed` | `fixed_leg_pv` |
| Inflation-leg present value | `pv_inflation` | `inflation_leg_pv` |
| Monetary credit curvature per squared decimal spread | `spread_gamma` | `cs_gamma` |
| FX swap translated PV of outstanding base cash | `base_leg_pv` | `carry_pv` |
| Underlying price derivative, including equity TRS (the `::<underlying>` qualifier is not yet produced) | `delta` | `index_delta` |
| Inflation curvature, including inflation caps and floors | `inflation_convexity` | inflation cap/floor `gamma` |
| Projection-only rate sensitivity, including CMS options | `forward_pv01` | CMS option `delta` |
| Risky premium annuity coefficient, including CDS tranches | `risky_pv01` | tranche `spread_dv01` |

No public spread-DV01 key remains. The reference-security sensitivity behind
a CDS option hedge ratio is computed internally and not published. Parallel
`rho` is not registered where it repeats the `dv01` experiment; discount-only
`rho` stays until per-source `pv01::<curve>` rows replace it. The CDS option
still publishes its hedge ratio as `delta`; `hedge_delta` is not yet a key.

## Enforcement

- Assert exact qualified keys and their attribution in Rust and bindings.
- Verify preservation through serialization and downstream aggregation.
- Include multiple bonds, curves, and buckets to expose collisions or
  accidentally merged exposures.
- Review key changes as public contract changes even when their numerical
  values remain unchanged.

## Implementation notes and references

The existing API conventions specify these key forms, and the metric ID
implementation supports composite identifiers. This ADR does not replace the
per-metric units and sign conventions or claim that every consumer has been
audited for attribution coverage.

- [Metric key conventions](../../../../AGENTS.md).
- [Composite metric IDs](../../../../finstack-quant/valuations/core/src/metrics/ids/composite.rs).
- [Metric invariants](../../../../finstack-quant/valuations/tests/metrics/invariants.rs).
- [Financial units and signs](../conventions/0007-units-and-sign-conventions.md).
- [Bond CS01 without a hazard curve](../valuations-bonds/0011-bond-cs01-without-hazard-curve.md).
