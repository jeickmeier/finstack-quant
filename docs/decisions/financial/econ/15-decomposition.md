# ECON-015 · Two-period decomposition of output changes

**Decision status** — Draft, acceptance pending.

**Implementation status** — Observed in [`decompose`](../../../../finstack-quant/econ/src/macro_econ/balance.rs).

**Validation status** — Evidence located in [decomposition tests](../../../../finstack-quant/econ/tests/macro_econ/balance.rs).
See the [scope and audit date](README.md) and [open comparisons](FOLLOW_UPS.md#sector-accounts).

## Scope and proposed rationale

Attribute observed gross output changes between two [national
tables](08-accounts.md). [Averaging two polar paths](../../../REFERENCES.md#econ-decompose)
shares interactions between changes in technology and demand. This is an
accounting attribution. It does not establish a causal effect. With more
than two determinants the result can still depend on the chosen order.

## Selection and computation

1. Match both sector axes to the base-period labels. Use the baseline
   output, requirements matrix L and final-demand vector f from each
   table. Apply the [sector-level baseline check](08-accounts.md#baseline-and-selection)
   to both tables before switching any factors. When metadata is supplied,
   require it for both periods with
   matching region, unit, valuation and aggregate labels, and increasing
   years. There is no price or currency conversion.
2. By default switch technology L and final demand f. In an additive
   decomposition demand can instead be split into aggregate level and
   product shares. Supplying category detail splits it into total level,
   shares by destination and product mix within each destination.
   The breakdown must add to each sector’s demand and total demand must
   be positive for a split. A destination with no demand has zero product
   shares.
3. Start from the base output. Switch one determinant at a time to the
   current value, evaluating `L f` at every combination including both
   endpoints. This keeps small differences from reported levels in the
   residual and gives unchanged technology a neutral contribution. Repeat
   in reverse switching order, also starting at the base. Every selected
   determinant must appear exactly once.
4. Additive effects average the two output increments for each determinant.
   Multiplicative analysis requires unsplit demand and positive output at
   every switch. It takes the geometric mean of each pair of output ratios.
   A ratio of one denotes no change.

## Reconciliation

The technology and combined demand effects must sum to the observed change
or multiply to the observed ratio. The output includes the residual in base
sector order. A scaled discrepancy exceeding `1e-9` fails the calculation.

## Evidence

Hand changes in a single sector check both polar increments and growth
ratios. Other tests permute labels on both axes and split destination
effects. Numeric comparisons use `1e-9 × max(1, |expected|)`.
