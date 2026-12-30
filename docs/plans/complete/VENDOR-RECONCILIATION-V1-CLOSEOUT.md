# Vendor reconciliation: SPX V1 closeout

**Status:** Complete for V1 and its recorded qualification. B1, B2, C1 and
S1 remain in the [vendor remainder](../todo/VENDOR-RECONCILIATION-REMAINDER.md).

The [reconciliation record](../../../goldens/reconciliation/README.md)
identifies the approved discrete SPX variance reference replacement and
retirement of the V1 warning. The continuous-replication control remains
separate. The [independent SPX evidence](../../../goldens/reconciliation/variance.md)
records the sampling schedule, generator and source of the replacement.
The V1 absolute tolerance is unchanged.

The recorded strict Rust and Python batches agree on 715 metric identities:
711 passed, including V1, and the same four unresolved metrics failed.
The recorded normal full gate and scoped host controls passed. The
[comparison ledger](../../../goldens/reconciliation/comparisons.csv) preserves
the frozen targets, observed results, tolerances and dispositions. Those
runs qualify this recorded correction, not new vendor inputs or further
warning retirements.
