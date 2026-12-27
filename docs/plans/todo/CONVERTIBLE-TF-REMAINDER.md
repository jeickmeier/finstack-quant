# Convertible Tsiveriotis-Fernandes remainder

## Status

Open. The pricing implementation exists and is selectable as
`tsiveriotis_fernandes`. Proposed
[record 17](../../decisions/financial/valuations-other-fixed-income/17-convertible-tsiveriotis-fernandes.md)
still needs the owner's decision.

**Checked 2026-12-27** against `master` at `9bb46a3a3c`. Mandatory coupon
discounting was settled before this plan was written. Each mandatory coupon
is discounted with the spread, and `tf_mandatory_coupons_are_discounted_with_the_spread`
tests it. The record's open question is a different coupon choice, item 2
below.

## Work

1. **Accept or revise the methodology.** Review record 17 and record an
   owner-approved decision. Its proposal already includes the 2026-12-22
   whole-spread OAS exception ([record 03](../../decisions/financial/valuations-other-fixed-income/03-convertible-quotes-risk.md)).
   Keep the product contract and the departure from QuantLib explicit. The
   departure is QuantLib's blended `r + (1 − p) × s` discount, 0.25% apart at
   the money.
2. **Decide the coupon on conversion.** This is the record's one open
   question. Either keep a coupon due at a conversion node, as `tree` does
   under record 02, or drop it under this model, as QuantLib does. If it is
   dropped, change the lattice and the payments valued outside it
   (maturity, post-exercise, settlement) together. Add a regression that
   tells the two rules apart. The three `tf_` fixtures are zero-coupon and
   cannot detect either rule, so add a coupon-bearing reference case.
3. **Complete independent qualification.** The three `usd_convertible_tf_*_3y`
   fixtures are compared with an independent two-component lattice
   (`scripts/golden/quantlib/convertible.py`, 35,072 steps), not with
   QuantLib. The one QuantLib convertible fixture is credit-free and uses
   `tree`. All three are zero-coupon at three years. Add any
   owner-approved call, put, coupon, exercise-boundary or convergence cases.
   The record notes that gamma does not settle as the step count grows.
   Record that as a limitation rather than widening a tolerance.
4. **Align published surfaces and names.** The fixed-income
   [README](../../../finstack-quant/valuations/fixed-income/README.md)
   describes the convertible pricer as "Credit-adjusted tree
   (Tsiveriotis–Fernandes 1998 …)". The default `tree` model is
   jump-to-default, so that label belongs to the optional model only.
   Resolve this together with the follow-up register's "Convertible model
   identity" entry. Check that `jump_to_default`'s refusal under this model
   (`convertible/metrics/default_risk.rs`) is stated in the record and
   tested. Verify model selection, the Python and WASM declarations (the
   spot ladder's `model` argument), the schema and references against the
   accepted record.

## Acceptance

- The methodology record is accepted and matches implementation and public
  documentation.
- The coupon-on-conversion rule is explicit, applied the same way in and
  outside the lattice, and tested.
- Independent price/risk comparisons and convergence limits are recorded;
  unsupported comparisons are labeled rather than hidden by wider tolerances.
- No public text calls the default convertible model Tsiveriotis–Fernandes.
