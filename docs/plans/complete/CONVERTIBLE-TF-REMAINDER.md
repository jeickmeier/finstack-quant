# Convertible Tsiveriotis-Fernandes remainder

**Status:** Complete 2026-12-27. The owner accepted
[record 17](../../decisions/financial/valuations-other-fixed-income/17-convertible-tsiveriotis-fernandes.md)
for the optional [Tsiveriotis-Fernandes model](CONVERTIBLE-TSIVERIOTIS-FERNANDES-SPEC.md).

## Completed work

1. **Methodology.** The default `tree` models issuer default explicitly.
   `tsiveriotis_fernandes` applies the credit spread only to cash. Both
   retain the whole-spread OAS convention in [record 03](../../decisions/financial/valuations-other-fixed-income/03-convertible-quotes-risk.md).
2. **Coupon entitlement.** Both models retain completed coupons on
   conversion and discount them to payment. Settlement transfers only
   undelivered claims. [Pricing regressions](../../../finstack-quant/valuations/fixed-income/src/convertible/pricing/tests.rs)
   cover conversion before and on the coupon date, payment lag and coarse
   grids. Preserving event order does not give every event an exact grid knot.
3. **Independent qualification.** All six [price and DV01 cases](../../decisions/financial/valuations-other-fixed-income/17-convertible-tsiveriotis-fernandes.md#independent-qualification)
   passed in Rust, Python and WASM. The three zero-coupon cases use an
   independent split lattice. The coupon, call and put cases use discounted
   coupons and digital option payoffs. Gamma remains grid-sensitive.
4. **Public contract.** The [fixed-income guide](../../../finstack-quant/valuations/fixed-income/README.md),
   schemas and host declarations distinguish the two models. Python and
   WASM tests confirm model selection; both hosts reject `jump_to_default`
   under `tsiveriotis_fernandes`.

## Acceptance

- The methodology record is accepted and matches implementation and public
  documentation.
- The coupon-on-conversion rule is explicit, applied the same way in and
  outside the lattice, and tested.
- Independent price/risk comparisons and convergence limits are recorded;
  unsupported comparisons are labeled rather than hidden by wider tolerances.
- No public text calls the default convertible model Tsiveriotis–Fernandes.
