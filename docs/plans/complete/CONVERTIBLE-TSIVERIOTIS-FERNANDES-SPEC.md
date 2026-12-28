# Convertible Tsiveriotis-Fernandes model: status

**Status:** Complete 2026-12-27. [Accepted record 17](../../decisions/financial/valuations-other-fixed-income/17-convertible-tsiveriotis-fernandes.md)
defines the model, exercise rules and scope of qualification.

## Model contract

- The registry and spot ladder support `tsiveriotis_fernandes` as an
  alternative to the default jump-to-default equity model, `tree`.
- The TF lattice discounts the cash component, including mandatory coupons,
  with the credit spread and discounts the equity component risk-free.
- Both lattices retain completed coupons on conversion. Binding cash exits
  replace continuation before smoothing the conversion boundary.

## Verification

The [completed qualification work](CONVERTIBLE-TF-REMAINDER.md) covers six
independent PV and DV01 cases across Rust, Python and WASM. The separate
credit-free QuantLib comparison uses `tree`. QuantLib's convertible engine
[blends rates by conversion probability](../../decisions/financial/valuations-other-fixed-income/17-convertible-tsiveriotis-fernandes.md#departure-from-quantlib)
and is not a credit-bearing TF benchmark.

The [grid sweep](../../decisions/financial/valuations-other-fixed-income/17-convertible-tsiveriotis-fernandes.md#grid-sensitivity-and-limits)
shows that ATM gamma does not converge reliably as the step count increases.
