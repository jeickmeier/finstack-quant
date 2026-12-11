# Convertible Tsiveriotis-Fernandes remainder

## Status

Open. The pricing implementation exists, but the methodology record is still
a proposal and one documented coupon limitation remains.

## Work

1. **Accept or revise the methodology.** Review the proposed
   [Tsiveriotis-Fernandes record](../../decisions/financial/valuations-other-fixed-income/17-convertible-tsiveriotis-fernandes.md)
   and record an owner-approved decision. Keep the product contract and the
   QuantLib comparison limitations explicit.
2. **Resolve mandatory coupon discounting.** Decide whether mandatory
   convertible coupons should include the credit spread. If changed, update
   the lattice and all out-of-lattice payment paths consistently; add a
   regression that distinguishes the selected behavior.
3. **Complete independent qualification.** Reassess the retained three
   QuantLib fixtures and tolerances, then add any owner-approved call, put,
   coupon, exercise-boundary, or convergence cases needed to qualify the
   accepted methodology.
4. **Align published surfaces.** Verify model selection, Python/WASM
   declarations, schema, references, and the convertible documentation
   against the accepted record.

## Acceptance

- The methodology record is accepted and matches implementation and public
  documentation.
- Mandatory coupon treatment is explicit, consistently applied, and tested.
- Independent price/risk comparisons and convergence limits are recorded;
  unsupported comparisons are labeled rather than hidden by wider tolerances.
