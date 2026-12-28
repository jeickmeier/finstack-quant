# Calibration audit remainder

## Status

**Complete for the implementation and verification scope recorded here.**
The listed remediation slices, their focused regressions and generated
binding/schema updates are complete. This closeout does not claim that the
entire calibration surface has passed independent qualification or that every
historical finding has been re-baselined. The accepted calibration records and
[FOLLOW_UPS](../../decisions/financial/FOLLOW_UPS.md#calibration-orchestration-solvers-and-replay)
remain authoritative for that work. Re-baseline findings against current
source and tests before changing behavior; non-reproduction and owner-decision
items from the former plan are not automatic defects.
The moved source paths in the three coverage ledgers now resolve, and hashes
were refreshed for reviewed changes in this slice. Pre-existing hash drift
remains in 18 calibration-target, 5 rate-model and 36 framework entries; do
not bulk-refresh those hashes without reviewing the underlying algorithms.

The former plan is no longer in the tree. Read its finding IDs (B1 to B8,
M9 to M21), decisions D1 to D6 and slices 1.x and 2.x with
`git show 042b499cf4^:docs/plans/CALIBRATION-AUDIT-REMEDIATION-PLAN.md`.
Its code locations are from 2026-11-19. Some files have moved since, for
example `solver/global.rs` and `build/helpers.rs`.

**Checked 2026-12-27** against `master` at `9bb46a3a3c`, after the
2026-12-23 calibration refactors.

## Work

1. **Fix cross-currency basis admission** (former 2.4, B4). Done: replace
   the fixed factor cap with rate-derived factor bounds and reject
   non-local bootstrap interpolation and non-base currency admission.
   Regression coverage is in `targets/xccy_basis.rs`; the owning target
   record and source ledger are updated.
2. **Resolve term-cap first-period treatment.** Done: the first-period
   convention is carried from quote through the shared schedule preparation;
   spot-start and included-first-coupon cases are covered by
   `hull_white/cap_schedule/tests.rs` and `tests/calibration/hull_white_regressions.rs`.
3. **Close out calibration risk and replay paths** (former 2.8, B2, M20).
   Done: rate and hazard replay use exact executed bindings; quote shocks use
   `CachedRecalibrationProvider`. Attribution's missing-curve path now has a
   typed-error regression in `finstack-quant/attribution/src/metrics_based/tests.rs`.
4. **Complete calibration property parity** (former 1.11, D6). Done:
   calibration properties are checked, passive data views are marked
   `literal`, and computed `is_valid` has a WASM twin. The ledger backlog
   ceiling remains zero; the unread wire setting remains removed in
   [API-AND-CREDIT-CONTEXT-CLOSEOUTS](API-AND-CREDIT-CONTEXT-CLOSEOUTS.md).
5. **Resolve the selected Phase 1 and Phase 2 findings.** Done for the
   reviewed items below:
   - Former 1.2: fixed. The shared conversion uses
     `absolute_tolerance / max(positive_quote_vols)`; target and unit
     regressions cover the absolute budget at the largest quote.
   - Former 2.10: the discontinuous `+0.5` repair is removed. Each
     parametric step now requires explicit finite positive tau bounds and a
     seed inside those bounds; NSS ranges must be disjoint in either
     orientation. The disjoint-boundary regression is in
     `targets/parametric.rs`, and the steep-market regression supplies
     narrow per-step bounds around its generating seed.
   - Former 2.9: fixed per the owner choice that quote labels match
     `params.index`, not the output `curve_id`; the identity regression is
     in `targets/inflation.rs`, with an end-to-end distinct-ID case in
     `tests/calibration/inflation.rs`.
   - Former 2.5: `RateBounds.max_rate=0.50` is a calibration search bound,
     not a hazard validation cap. `ValidationConfig.max_hazard_rate`
     defaults to `None`. The default negative-rate switch and other
     validation-policy gaps remain open under framework record 16.
   - Other former finding IDs were not re-baselined in this implementation
     slice and are not claimed as resolved here. Their dispositions belong
     with the current accepted records and follow-ups, not this closeout.
6. **Verify the implementation slices and hand off open qualifications.**
   The full calibration-crate tests and
   lint pass for the current Rust slice; generated schemas and host wire
   declarations are refreshed; and the selected slice-gate stages pass across
   resumed runs. The term-cap cross-language API slice was also generated
   and tested. Independent dated market fixtures and the full record-specific
   solver-boundary, final-artifact repricing and replay matrix remain open in
   the calibration entries in `FOLLOW_UPS.md`.

## Acceptance

- No unexplained factor cap or unconditional first-period omission remains.
- Exact quote identity and missing-dependency behavior are covered by focused
  tests.
- The listed remediation changes, focused regressions and generated files are
  complete and validated.
- Historical finding reconciliation, unreviewed coverage-ledger hash drift
  and independent market/path qualification are not represented as complete;
  their accepted records remain the source of truth.
