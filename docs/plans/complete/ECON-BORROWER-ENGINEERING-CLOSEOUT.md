# Econ borrower and credit workflow: completed engineering

**Status:** Complete for the delivered software and synthetic controls
below. The owner has since accepted the forecasting conventions, and the
[follow-up work](ECON-CREDIT-AND-FORECAST-REMAINDER.md) is complete. Real-data
performance is not established.

- The integrated Econ crate and its baseline policy studies are covered by
  the [initial implementation closeout](ECON-2026-12-13-IMPLEMENTATION-PLAN.md).
  The one-crate integration and initial 22-operation exercise are historical
  baselines, not work to repeat as a new buildout.
- The [dated Juniper replay](../../../finstack-quant/econ/tests/golden/EVIDENCE.md#quarterly-borrower-forecasts--2026-12-14)
  delivers the seven increments of the
  [original borrower design](../partial/ECON-2026-12-14-QUARTERLY-BORROWER-FORECAST.md)
  on its supported synthetic case: cutoff and replay, distributed lags,
  mixed-frequency bridge, conditional paths, issuer panels, predictive
  distributions, combinations and attribution. `a084ea96d1` promoted the
  [forecast kernels](../../../finstack-quant/econ/README.md#quarterly-borrower-forecasts)
  rather than retaining the old all-in-one forecast entry point.
- The [December 14 remediation record](../../../finstack-quant/econ/tests/golden/REMEDIATION.md)
  records the baseline and controls for the 28-slice
  [engineering plan](../partial/ECON-2026-12-14-REMEDIATION.md): IV and GMM
  admission, mask and keyed-map handling, inference and timing regressions,
  and one submission record with reused history, simulations and designs.
  It records matching host calls and resource measurements, including
  inconclusive timings and higher replay memory. It does not approve
  draft methods or certify the undercoverage observed in the bridge study.
- The [credit capstone guide](../../../finstack-quant-py/examples/notebooks/10_capstone/README.md) demonstrates shared
  date and exposure handling and the synthetic baseline-minutes ledger.
  The holdout and live acceptance tests in the
  [original credit plan](../partial/ECON-2026-12-14-CREDIT-80-20.md) are not
  satisfied by that example.
