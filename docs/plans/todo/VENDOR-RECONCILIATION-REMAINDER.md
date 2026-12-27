# Vendor reconciliation: four remaining Bloomberg comparisons

**Status:** Blocked on vendor evidence for B1, B2, C1 and S1. V1 is
[closed](../complete/VENDOR-RECONCILIATION-V1-CLOSEOUT.md). The
[original vendor plan](../partial/VENDOR-RECONCILIATION-REMEDIATION.md)
and [BHCCN design](../partial/BHCCN-BOND-RECONCILIATION.md) retain the
full independent controls, protected comparison baselines and phase exits.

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
