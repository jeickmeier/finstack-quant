# Models remediation remainder

**Status:** Complete. `mise run all` passed, including Rust, Python, WASM
and all 145 example notebooks.

This plan covers only Blocker and High findings from the November models
review. Its Major findings map to High. The broader
[model follow-up register](../../decisions/financial/FOLLOW_UPS.md#analytic-models)
remains separate.

## Blocker

1. **Rates-credit calibration (#6):** Reject failed roots and infeasible
   discount and survival targets. Distinguish exact zero integrated hazard from
   a failed fit. Independently replay both marginals within the accepted
   tolerances before publishing; preserve the last valid tree on failure.
   Verify both calibration and the fixed-income pricing caller.
2. **Exact contractual lattice events (#5):** Place exercise, cash-dividend,
   convertible entitlement and principal events on exact uniform nodes. Use
   the smallest exact step count at or above the request, or reject the grid
   before allocating it if it exceeds the node budget. For convertibles, keep
   ACT/365F diffusion and use dated curve factors with log-linear fractional
   mapping. Remove the obsolete core nearest-step helper. Check both credit
   models, lifecycle ordering, off-grid events, node budgets, PV, DV01 and
   settlement.
3. **SABR wing quotes (#4):** Use the accepted signed CEV distance and time
   correction consistently in direct quotes, prepared calibration and its
   derivatives. Qualify normal, Black and shifted quotes, near-ATM and wing
   limits, calibration replay and host parity.

## High

4. **Lookback history (#15):** Reject an inconsistent supplied extremum at the
   Rust pricing boundary for all four payoff forms, including expiry and
   zero-volatility inputs. Preserve valid seasoned history and distinguish it
   from strictly prior observations that still need today's eligible fixing.
5. **SVI fit acceptance (#16):** Share one finite Durrleman scan between direct
   and dated SVI calibration. Cover observed log-moneyness and reject sampled
   negative density or incomplete evidence even if quote fit is good. A clean
   scan is not a global no-arbitrage certificate.
6. **Structural credit (#19–20):** Preserve the accepted CreditGrades origin
   mass and stable tails; keep zero-coupon debt and CDS spreads distinct.
   Remove hidden leverage-hazard caps and floors, and validate the post-PIK
   denominator before division. Check pricing consumers and host entry points.

## Closeout

- Use existing regressions to verify historical Blocker and High fixes. Reopen
  an old or ungraded item only on a current production reproduction with a
  confirmed Blocker or High impact.
- Run scoped crate tests and lints, plus focused Python and WASM checks when
  exposed behavior changes. Use fixed independent references and declared
  tolerances. Update the applicable methodology decisions and source ledgers.
- Run `mise run all`. Only after verification passes, mark this plan
  **Complete**, move it to `../complete/`, and update inbound references.
