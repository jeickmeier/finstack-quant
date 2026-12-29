# Econ borrower forecasts and credit pilot: remaining work

**Status:** Open. The [engineering closeout](../complete/ECON-BORROWER-ENGINEERING-CLOSEOUT.md)
records the synthetic cases and checks already delivered. This queue
consolidates the remaining work from the
[forecast design](../partial/ECON-2026-12-14-QUARTERLY-BORROWER-FORECAST.md),
[28-slice remediation](../partial/ECON-2026-12-14-REMEDIATION.md)
and [credit pilot](../partial/ECON-2026-12-14-CREDIT-80-20.md).
Those plans retain the detailed acceptance cases and review IDs.

Checked 2026-12-27: nothing below has started. Decision records 04, 19 and 25
are still "Draft, acceptance pending". The Econ changes since then
(`cd39be32f4` independent bvar/dcc Monte Carlo streams and `21979ab035`
bounded SVD) do not touch the Juniper borrower replay, but they do change
seeded bvar forecasts and quantiles and later-period dcc forecasts. Re-run
any engineering evidence that pinned those values on the final candidate. The
capstone to extend is
[`10_capstone/credit_extension.ipynb`](../../../finstack-quant-py/examples/notebooks/10_capstone/credit_extension.ipynb).

## Close forecast decisions and evidence

1. **Remediation 14, 21 and 22: record owner decisions.** Reconcile the
   draft [DiD support rule](../../decisions/financial/econ/04-adoption.md),
   [forecast-depth and testing rule](../../decisions/financial/econ/19-forecast-tests.md)
   and [bridge conditioning rule](../../decisions/financial/econ/25-bridge-nowcasts.md)
   with independent controls. In particular, separate descriptive estimates
   from inference affected by singleton groups, keep fiscal horizon distinct
   from common recursion depth, and never fill missing conditional bridge
   covariance from a different information set. Report coverage, width,
   tail misses, available dates and withholding by mask and pending horizon.
   The observed bridge undercoverage is evidence, not an accepted threshold.
2. **Finish engineering sign-off by review ID.** Use the
   [31-item delivery index](../partial/ECON-2026-12-14-REMEDIATION.md#delivery-and-coverage-index)
   and [final acceptance](../partial/ECON-2026-12-14-REMEDIATION.md#final-acceptance)
   to match positive and negative controls to the current public kernels.
   Replay all dated Juniper decisions through matching hosts, including
   isolated decisions with prior archives, reordered inputs, unavailable
   attempts and delayed first and revised actuals. Preserve original
   decisions and weights when later information changes scores.
   Record which gates and browser examples were exercised on the final
   candidate. Keep elapsed time, memory, output size and unsupported cases
   separate; remeasure only comparisons without usable, matched evidence.

## Deliver the credit pilot without claiming synthetic coverage

| Work | Remaining deliverable |
| --- | --- |
| Baseline and demand | Freeze the current installed artifact identities, observed workflow volumes and manual baseline minutes. Use the first three quarters for priorities; reserve the fourth and shadow one live cycle. Count difficult, rejected and abandoned decisions. |
| Statement review and surveillance | Reproduce a dated statement and covenant bridge, attribution, peer comparisons and a borrower watchlist using real eligible filings and revisions. Reconcile first and revised releases, material exclusions, stale data and escalation thresholds with an independent reviewer. |
| Downside and recovery | Replay reverse stress, the first binding constraint, funding gap and separately authorized recovery for multiple facilities. Use independent waterfall and mandate controls; missing material cash flows or assumptions must block the affected recommendation. |
| Allocation | Replay dated opportunity sets against no trade, feasible equal allocation and incumbent policy with realistic execution and terminal proceeds. Reprice the final portfolio, check parent and stress caps, liquidity and minimum tickets independently, and reject infeasible recommendations. |
| Qualification and handoff | Extend the capstone with a restatement, second facility and competing deal; preserve the earlier snapshot. Check missing quarter, stale price, revised cash plan and infeasible mandate. Run the fresh installed Rust/wheel/npm/browser consumers and affected numerical and host gates before release. |

## Acceptance

- Freeze estimation choices, thresholds, model-switch rules and the
  independent review criteria before the holdout. Report point errors,
  forecast availability, downside calibration and time saved separately.
  Report macro and borrower forecasting separately with an accepted case in
  each. Do not infer future performance from the Juniper simulation.
- Count baseline minutes for independently accepted decisions divided by
  all eligible baseline minutes; count shared work once. Require at least
  80% in both the blind replay and live shadow period. Keep decision counts,
  actual time saved and funded/committed exposure coverage separate. In each
  period require an independently accepted decision in each of statements,
  credit and allocation, and no unresolved material reconciliation,
  look-ahead or mandate failures.
- Keep missing real outcomes, product approvals and unsupported cases open
  rather than substituting synthetic records. The
  [specialist credit plan](CREDIT-ANALYTICS-DEFERRED-BACKLOG.md) is separate work.
