# Convertible Tsiveriotis-Fernandes model: status

**Status:** Partial. The model and its main pricing and risk routes are
implemented; methodology acceptance and remaining product qualification are
not complete.

## Landed

- The `tsiveriotis_fernandes` model key, pricer, lattice, and registry route
  exist. Convertible metrics use the selected pricing model.
- The exercise-kink correction was subsequently applied to both lattices.
  The earlier gamma limitation in the implementation notes is superseded.
- Tests cover model selection, limiting cases, calls, puts, mandatory
  conversion, dividend protection, and zero-coupon cases. The as-built
  comparison retains three QuantLib price fixtures; the former call and put
  comparisons were deliberately dropped.

## Remaining work

- Promote the proposed methodology record to an accepted record, or record
  the owner decision that keeps its current proposal status.
- Resolve and independently test the documented mandatory-convertible coupon
  limitation: those coupons are discounted without the credit spread.
- Reassess the QuantLib fixture scope and tolerances against the accepted
  methodology, and document any intentional exclusions.
- Check the public model selection, host documentation, and reference links
  against the final methodology record.

See [Convertible TF remainder](../todo/CONVERTIBLE-TF-REMAINDER.md) and the
[proposed methodology record](../../decisions/financial/valuations-other-fixed-income/17-convertible-tsiveriotis-fernandes.md).

## Verification

Existing implementation notes and source references were inspected. No
pricing tests or QuantLib comparisons were run for this status update.
