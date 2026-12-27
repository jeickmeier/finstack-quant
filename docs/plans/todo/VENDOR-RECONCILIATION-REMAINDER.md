# Vendor reconciliation: four remaining Bloomberg comparisons

**Status:** Blocked on vendor evidence for B1, B2, C1 and S1. V1 is
[closed](../complete/VENDOR-RECONCILIATION-V1-CLOSEOUT.md). The
[original vendor plan](../partial/VENDOR-RECONCILIATION-REMEDIATION.md)
and [BHCCN design](../partial/BHCCN-BOND-RECONCILIATION.md) retain the
full independent controls, protected comparison baselines and phase exits.

Checked 2026-12-27: all four IDs are still open. Each is a warning-only
entry in the
[discrepancy ledger](../../../finstack-quant/valuations/tests/golden/known_benchmark_discrepancies.json)
with these bounds: B1 USD 266.30, B2 `6.599e-05`, C1 USD 492.95 and S1
USD 24.27. Two things changed after the comparisons were frozen:

- **Frozen hashes are stale.** `fa4170f0c5` tightened companion tolerances in
  the BHCCN fixture (OAS 3 bp to half a 0.1 bp tick, embedded-option vega USD
  200 to 50) and dropped the cap DV01's USD 25 absolute allowance. The
  protected B1, B2 and C1 tolerances are unchanged. The `fixture_after_sha256`
  values in `comparisons.csv` no longer match for B1, B2 and C1, so re-record
  the baseline before comparing against it.
- **The ledger now holds 131 entries outside this plan.** #251 introduced the
  ledger with display-tick tolerances. The extra entries are:
  - 127 metrics across 20 CDX option tickets, owned by the
    [CDX option reconciliation](../../../finstack-quant/valuations/tests/golden/data/pricing/bloomberg/cds_option/RECONCILIATION.md);
  - BHCCN `oas`, beside B1 and B2;
  - the cap's `dv01`, beside C1;
  - `npv` and `dv01` of the 5-year SOFR receive-fixed swap.

  Fold the BHCCN and cap entries into the B1/B2 and C1 investigations. Track
  the CDX options and the swap in their own plan rather than widening this one.

| ID | Required next evidence and closure condition |
| --- | --- |
| B1 · BHCCN holder option | Establish an authorized May 1 information set, separate May 5 settlement entitlement and financing, and identify the exact screen measure and unrounded signed value. Compare both dated holder legs on one valid spread and model; distinguish holder PV from buyer dirty price. The settlement screen's 50-dollar half-tick cannot justify the USD 10 allowance. |
| B2 · BHCCN option-free yield | Verify the straight leg's dated buyer invoice and entitled maturity cashflows at the same fitted callable spread, then invert the yield independently on the settlement basis. Establish the comparable unrounded screen inputs. Retain the independent QuantLib invoice/yield controls and the original absolute decimal-yield allowance `0.000005`. |
| C1 · SOFR cap PV | Acquire the original calibration instruments, weights, parameters and fixing/curve conventions. Reconcile all 20 payment rows before changing the aggregate. Hold the historical sigma fixed until provenance is approved; keep the independent Gaussian control and original absolute USD 1 or relative `0.00001` tolerance. |
| S1 · payer swaption vega | Identify the exact shock, curve and quote units and whether the ticket reports an analytic vega or a one-sided repricing. Independently replay the observed shock and calibration; keep the analytic Bachelier check separate. Preserve the USD 5 allowance per 0.01 absolute Normal volatility. |

## Execute and qualify

- Start from the [frozen comparisons](../../vendor-reconciliation/comparisons.csv)
  and [reproduction record](../../vendor-reconciliation/README.md#reproduction-and-limits).
  Capture revisions, source/report hashes, artifact versions, effective
  conventions and exact output keys. Compare isolated and bundled calls.
- For BHCCN, follow the [seven investigations](../partial/BHCCN-BOND-RECONCILIATION.md#seven-investigations)
  to isolate spread laws, curve roles and compounding, exact grid and
  exercise, contractual rights and model risk. Keep rejected candidates
  and interaction effects separate. The
  [grid experiment](../../vendor-reconciliation/bond-grid.md) is not
  production qualification.
- Do not change a protected input, reference, allowance or warning ceiling
  without the required approval; a new ticket is a holdout, not a replacement.
  If evidence is insufficient at the original tolerance, keep that ID blocked.
- Retire each warning only after the independent controls, strict native and
  Python runs, public WASM regressions and the applicable full gate pass.
  Verify companion metrics, missing/duplicate/stale warning rejection and
  original case coverage before and after. Record model, vendor comparability
  and warning dispositions separately.
