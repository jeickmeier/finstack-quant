# BHCCN exercise and grid diagnostics

The [original observations](../../finstack-quant/valuations/tests/golden/data/pricing/bloomberg/bond/RECONCILIATION.md)
and [independent price and yield controls](bond.md) remain in force. B1 and
B2 are open. The following probes distinguish the holder comparison, date
geometry and exercise decision. No probe supplies a new target.

## Repricing both legs on one prepared lattice

The original OAS solve uses a May 5 settlement tree. The issuer-call
comparison uses May 1, and the straight settlement price for yield uses May 5.
At either origin, removing the call before preparing the straight leg can
affect the effective step count and how payments are allocated to steps.

An isolated change prepared the original rates-only lattice once per
valuation, then disabled its call and put barriers for the straight rollback.
It preserved custom registry dispatch. The 1,575 regular fixed-income tests
passed, but the original Bloomberg fixture exceeded **both** recorded
warning ceilings.

| Measure | Original | Matched rollback | Vendor | Existing warning ceiling |
| --- | ---: | ---: | ---: | ---: |
| Holder value, USD | −19,533.7134231 | −19,533.5681541 | −19,800 | 266.3 |
| Option-free decimal yield | 0.088215987802 | 0.088215996001 | 0.08815 | 0.00006599 |

The numerical effect of matching the two legs is small compared with the
vendor difference. These ceilings bound a known discrepancy. The actual
acceptance limits remain USD 10 and 0.000005 respectively.

## Calendar refinement on the existing pricer

For a uniform ACT/365F grid a dated event at elapsed day d of D lands
exactly on a node only when N × d is a multiple of D. At the October 15,
2026 coupon, the day fractions are 167/2176 from May 1 and 163/2172 from
May 5. The requested 200 steps fail both tests. The earliest admissible
counts for these individual dates are the respective daily grids. A single
count that fits one origin need not fit the other.

These diagnostic runs used the original Python extension and
public `price_instrument` against the same S23 reconstruction. Each resolution
used a separate May 5 zero-lag diagnostic to solve OAS against 103.3975,
then supplied that spread directly to the May 1 holder calculation. The
fixed-spread runs used 477.1 bp. These diagnostics do not alter the fixture
or assume that future-dated inputs were available on May 1.

| Spread basis | Origin | Steps | OAS bp | Holder USD | Settlement-date option-free yield, decimal |
| --- | --- | ---: | ---: | ---: | ---: |
| Solved | May 5 | 2,172 | 477.02108872 | −19,507.9820 | 0.08822245183 |
| Solved | May 1 | 2,176 | 477.02108872 | −19,493.9612 | — |
| Solved | May 5 | 4,344 | 477.02009342 | −19,508.4256 | 0.08822235754 |
| Solved | May 1 | 4,352 | 477.02009342 | −19,494.4142 | — |
| Fixed | May 5 | 2,172 | 477.1 | −19,498.0953 | 0.08823035198 |
| Fixed | May 1 | 2,176 | 477.1 | −19,484.0782 | — |
| Fixed | May 5 | 4,344 | 477.1 | −19,498.4252 | 0.08823035733 |
| Fixed | May 1 | 4,352 | 477.1 | −19,484.4171 | — |

Both refinements leave a material residual. Agreement between refinements
alone cannot establish external accuracy. In particular, the S23 source
starts on May 5. There is no independent May 1 discount source in this
comparison. No settlement-date yield was read from a grid sized for May 1.

## Strict exercise and literal grids

A separate capture at fixed 477.1 bp with 200 requested steps confirms the
[existing search](../../finstack-quant/valuations/fixed-income/src/bond/pricing/tree/tree_pricer.rs)
selects 274 steps from May 1 and 220 from May 5 for the callable. Both
rights-free runs retain 200 steps. Captures record the following root prices.

| Origin | Callable, USD | Straight, USD |
| --- | ---: | ---: |
| May 1 | 1,038,468.771512 | 1,057,984.598726 |
| May 5 | 1,039,481.512678 | 1,059,001.872583 |

The second isolated experiment matches both legs, admits only exact
uniform BDT and Black–Karasinski dates and uses strict node exercise
for bond short-rate rollback. It passes the independent 365-step
[boundary control](bond.md) for price, signed holder value and yield.
The test exercises both sides of the call threshold.

Both 200-step requests fail date admission under either quote type.
At 2,176 and 4,352 steps, the May 1 fixed-spread run rejects the May 5
source. The May 1 clean-quote run first attempts the May 5 settlement
solve, for which neither count places the first coupon exactly. The
smallest count placing this coupon exactly at both origins is 1,181,568.
A binomial rollback of this size is impractical. Each origin needs its
own approved grid and a valid source at that origin.

These May 5 zero-lag diagnostics use the same clean quote or fixed OAS as
above. The solved runs use the existing Brent objective centered at zero,
a 1,000 bp initial bracket parameter, bounds of −10,000 to 20,000 bp and a
0.000001 bp root tolerance. The returned clean-quote value is the input
dirty target. It does not independently establish the model residual.

| Spread basis | Steps | OAS bp | Returned dirty USD | Holder USD | Option-free decimal yield |
| --- | ---: | ---: | ---: | ---: | ---: |
| Fixed | 2,172 | 477.1 | 1,039,503.916802 | −19,497.461340 | 0.088230351975 |
| Fixed | 4,344 | 477.1 | 1,039,502.943518 | −19,498.409433 | 0.088230357331 |
| Solved | 2,172 | 477.02278529 | 1,039,530.555556 | −19,507.183107 | 0.088222621679 |
| Solved | 4,344 | 477.02015679 | 1,039,530.555556 | −19,508.395715 | 0.088222363883 |

## Disposition

Changing the common exercise resolver unconditionally broke ten callable
loan checks. Restricting pointwise exercise to bond short-rate rollback
restored all ten. The isolated fixed-income suite passed 1,562 tests,
skipped 93 and failed 14 existing bond cases on off-grid dates. These
cover two BDT unit controls, a conditioned curve, a pinned callable
price, five spread and vega checks, and five BDT and Black–Karasinski
validation cases.

The candidate remains outside production. An acceptable replacement
must retain this positive coverage, preflight a bounded allocation,
verify both legs and root residuals independently, and establish the
applicable notice and exercise terms. The original quote, dated evidence,
warning ceilings and tolerances all remain unchanged.

## Reproducing the rejected candidate

The [patch](bond-candidate.patch) applies to the [recorded source versions](bond-sources.json). Only blank context lines were normalized for storage. Applying it to a disposable copy reproduced all 12 candidate hashes, including the independent boundary fixture. Its SHA-256 is `4689cd406b0756afe2f1c97f9298c36ae989c96774fd0df4997c9c31d61e4532`. The following commands are for a disposable copy of the workspace. The last command exposes the 14 failures described above.

```sh
git apply --check docs/vendor-reconciliation/bond-candidate.patch
git apply docs/vendor-reconciliation/bond-candidate.patch
mise run rust-test-filter -- finstack-quant-valuations-fixed-income bhccn_dates --lib
NEXTEST_SUCCESS_OUTPUT=immediate mise run rust-test-filter -- finstack-quant-valuations bond_candidate --integration valuations
NEXTEST_SUCCESS_OUTPUT=immediate mise run rust-test-filter -- finstack-quant-valuations bond_candidate --integration valuations --slow
mise run rust-test-crate -- finstack-quant-valuations-fixed-income
```
