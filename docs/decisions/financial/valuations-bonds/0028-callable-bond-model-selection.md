# ADR 0028: Callable-bond model selection

**Decision status:** Accepted 2026-11-17 as the callable-bond model-selection overview. The linked detailed decisions govern their respective routes.

**Implementation status:** Implemented and reconciled on 2027-01-01 across
native and registry dispatch, explicit rates-only `HullWhite`, `BDT`, and
`BlackKarasinski` tree profiles (`TreeGridPolicy::{ExactNodes, SnappedSteps}`),
joint rates-credit LSMC, and quote-derived marks.

**Validation status:** Rust unit/integration, Python/WASM parity, QuantLib,
Bloomberg, and interior-boundary BK/2F-OU LSMC benchmarks pass on 2027-01-01
at revision `2fed2eb963`.

**Audit date:** 2026-11-05

**Source revision:** `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`

## Accepted decision

1. Honor an explicit compatible pricing model. For native model selection, exercise rights alone select Tree. Exercise rights with an authored hazard binding or an explicit joint-factor election select RatesCredit. Reject incomplete or incompatible selections. [Bond model routing](03-pv-models.md#accepted-decision-for-checked-bond-pv-selection-and-fractional-recovery-of-par).
2. Require an explicit rates-only subtype of scalar Hull–White, Black–Derman–Toy, or Black–Karasinski. Apply the selected subtype's input and cashflow admission rules. [Rates-only tree exercise](04-rates-tree-exercise.md#accepted-decision-for-checked-bond-rates-trees-and-exercise).
3. Preserve a qualified quote-derived settlement mark as a distinct price authority. OAS and same-model risk require actual repricing on the selected model. Apply ADR 0011 within its supported no-hazard CS01 scope. [Spread and OAS rules](12-spread-quotes.md) · [No-hazard bond CS01](0011-bond-cs01-without-hazard-curve.md).

This overview covers Bond call and put schedules, make-whole terms, and return-floor rights. The detailed owners below govern joint replay, regression, and other numerical controls.

## Observed selection boundary

[Native model selection](03-pv-models.md) treats credit-factor settings, an
attached credit curve and exercise rights as economic inputs when choosing
`RatesCredit`, `HazardRate`, `Tree` or `Discounting`. Explicit registry selection
retains its model semantics; structural `MertonMc` is separate. The detailed
record owns the ordered routing conditions and unsupported combinations.

The public rates-only tree resolver selects Hull–White unless BDT or BK is
explicitly selected. Its default is distinct from the private Ho–Lee
configuration. [Rates-only exercise](04-rates-tree-exercise.md) owns both
configurations, required inputs and supported cashflow domains; a private
configuration is not evidence of public selection or adoption.

A price/yield quote may pin settlement value while the chosen model remains
relevant to risk. OAS is the whole spread over the risk-free curve under every
model ([record 12](12-spread-quotes.md), amended 2026-12-22). As explained by
[PV selection and quote handling](03-pv-models.md), a successful quoted PV does
not establish model calibration or accuracy.

## Canonical methodology owners

| Choice | Authoritative detailed record |
| --- | --- |
| Native/explicit model routing, quote pinning, discounting and hazard recovery | [PV models](03-pv-models.md) |
| Rates-only HW/BDT/BK inputs, clocks, event mapping and exercise | [Rates-only tree exercise](04-rates-tree-exercise.md) |
| Joint deterministic/sample routing and pathwise coupon/principal/recovery replay | [Joint cashflow replay](06-joint-coupon-replay.md) |
| Joint stopping policy, make-whole projection, training/pricing stages and error interpretation | [Bond LSMC](07-lsmc-policy.md) |
| Spread units, quote compounding, OAS inversion and solver failure behavior | [Spread quotes](12-spread-quotes.md) |

Shared numerical owners are the [Hull–White tree](../models-numerical/hull-white-event-grid-and-affine-bonds.md),
[BDT](../models-numerical/bdt-lognormal-curve-fit.md),
[BK](../models-numerical/black-karasinski-trinomial.md) and
[joint marginal calibration](../models-numerical/rates-credit-marginal-calibration.md).
Shared [model-input resolution](../valuations-framework/model-resolution.md)
and [rates-credit configuration](../valuations-framework/rates-credit-grid.md)
remain distinct from the bond's payoff and exercise choices.

## Rationale and alternatives

The source-documented resolver rationale is to share model inputs across PV,
OAS, option decomposition and vega, including the straight comparator leg.
Explicit selection makes the exercise assumptions visible and preserves the selected basis across pricing and risk.

HW permits negative normal short rates; BDT/BK use positive lognormal rates,
with mean reversion in BK. A deterministic cashflow calculation omits exercise
choice and is rejected for option-bearing bonds in those routes. Joint
rates-credit valuation adds default/recovery economics and sampling error when
stochastic. These distinctions do not rank or approve the models.

## Failure and evidence boundaries

The public rates-only resolver does not substitute Ho–Lee or a default
volatility for missing required HW inputs. Rates-only calibration and
unsupported-cashflow errors propagate as documented in its owner. The joint
calibration kernel has different observed fallback branches, including a
failed hazard-root solve returning a bracket midpoint; those branches remain
pending qualification in the linked joint calibration record. OAS trial-error
handling is separately documented in the spread owner.

Detailed evidence retains curve-fit and exercise-grid comparisons, BK limiting
cases, model-sensitive credit-risk tests and OAS round trips. These establish
scoped behavior/internal consistency, not arbitrary-window error bounds or
independent callable-credit accuracy. Joint qualification additionally needs
calibration, regression, sampling and convergence evidence. No tests were
rerun for this audit.

The accepted z-spread CS01 direction retains its scope under
[ADR 0011](0011-bond-cs01-without-hazard-curve.md).

## Follow-up tracking

Callable-bond model selection, rates-tree/joint-LSMC reconciliation, and
no-hazard CS01 checks were closed on 2027-01-01; see the
[scoped follow-up register](../FOLLOW_UPS.md#bond-valuations).
