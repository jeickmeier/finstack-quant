# Callable loan reference values

The [model clock decision](../../../../../docs/decisions/financial/models-analytic/rate-clock-and-projection.md)
assigns volatility and spread time to ACT/365F. The USD discount curve,
interest accrual and XIRR in these examples retain ACT/360. These tables
give results of a separate offline NumPy worksheet using analytical drift
normalization, calendar dates and bisection. It imports no Finstack code.
Running it with the former ACT/360 model clock first recovered the previous
references at the precision shown. All error bounds stay unchanged.

## Discount and exercise

All examples start with USD 10 million paying 6% from January 1, 2025.
The base curve is flat at 5% continuously compounded. Pay at modified
following dates with weekends excluded. The five-year quarterly example
settles January 2 and becomes callable at 101 on January 1, 2027.

Let `d` be calendar days per step from settlement to maturity, `h = d/365`,
`a = 0.01 h^(3/2)` and `s` be the continuous annual spread. For equal up
and down probabilities, the discount at step `k` after `j` up moves is

```text
exp(-0.05 d/360 - s h - (2j-k) a) / cosh(k a).
```

Each independent sign in the integrated walk contributes a factor
`cosh(i a)` to the unconditional discount moment. Dividing the products
at successive maturities gives the single denominator above. This avoids
fitting drift numerically. For deterministic rates set `a = 0`. The
rates-credit spread case has zero factor volatility, with the quoted OAS
replacing hazard losses.

Roll back the mean of the two successor values. At a live call cap the
continuation at the outstanding redemption plus unpaid earned interest.
Add scheduled cash separately. Apply the level exercise correction to the
two nodes bracketing a crossing. With crossing fraction `f` and local
exercising-side slope magnitude `m`, the corrections to the minimum are
`m ((1-f)/24 - max(1/2-f,0)^2/2)` and
`m (f/24 - max(f-1/2,0)^2/2)`. These integrate the two half cells and
remove the average excess. Measure slope by linearly interpolating the
crossing and next exercising-side differences, tapering at a grid edge.

Book each payment once at its nearest step, moving a first-call-date
payment to the first eligible call step. Carry cash and call amounts from
the actual event date to the node using the signed day offset and daily
rate `0.05/360 + s/365`. Only the base curve applies before settlement.
For the three-step straight loan the exact DCF at payment dates uses
`s = 4 log(1 + (0.02/4) exp(-0.05 (365/360)/4))` to express the
quarterly 200 bp spread continuously.

| Quarterly case | Former ACT/360 | ACT/365F |
| --- | ---: | ---: |
| Zero-spread PV, 100 steps | 10,177,304.159995 | 10,180,540.382078 |
| Implied clean percent, stripping one day of accrual at settlement | 101.770511060 | 101.802877775 |
| 75 bp PV, 100 steps | 9,947,066.866329 | 9,953,832.859822 |
| 75 bp deterministic joint PV | 10,090,821.879782 | 10,095,397.251338 |
| 200 bp quarterly straight PV | 9,563,166.457865 | 9,574,646.606226 |
| March 31 valuation, April 1 settlement root, 40 steps | 10,165,917.578032 | 10,168,984.510332 |
| March 31 PV with April 1 coupon | 10,314,484.911195 | 10,317,551.417562 |

The two 75 bp binary64 pins encode 9953832.859821778 and
10095397.251338165 before display rounding.

## Represented half days

The quarterly grid spans 1,825 days. For a call at step `k` choose the
closest represented calendar coordinate `n/365` to `(1825/365) (k/100)`,
preferring the later day for equal distances. The former target was
`((1825/360)/100) k` with candidates `n/360`. At mathematical half days
the represented distances can differ. Exactly six of the live calls
change date in the accrual worksheet. Each day's accrued cash on this
bullet is 1/6000 of par. The actual step and active coupon stay fixed.

| Step | Former date | ACT/365F date |
| ---: | --- | --- |
| 46 | 2027-04-21 | 2027-04-22 |
| 54 | 2027-09-14 | 2027-09-15 |
| 58 | 2027-11-26 | 2027-11-27 |
| 66 | 2028-04-20 | 2028-04-21 |
| 78 | 2028-11-25 | 2028-11-26 |
| 86 | 2029-04-21 | 2029-04-20 |

## Risk and yield

For the five-year semiannual loan settling January 3, solve for the
spread that equates the root to the clean quote plus two days of accrued
interest. Freeze that spread during equal and opposite one basis point
shocks to the native curve. DV01 is half the difference of the up and
down PVs. Option value is callable PV less straight PV.

| Measure | Former ACT/360 | ACT/365F |
| --- | ---: | ---: |
| Embedded option USD at zero spread | -248,267.479832 | -244,948.707934 |
| OAS in bp at 95 clean | 196.365097 | 199.714264 |
| Callable USD at 50 bp | 10,013,017.032064 | 10,018,664.319424 |
| Straight USD at 50 bp | 10,184,531.552388 | 10,187,636.330679 |
| Embedded option USD at 50 bp | -171,514.520324 | -168,972.011255 |
| OAS in bp at 90 clean | 326.937109 | 331.701577 |
| DV01 at that OAS | -3,852.009988 | -3,857.617274 |
| DV01 at zero OAS | -2,937.714092 | -2,928.548652 |

For yields solve for `y` by discounting each promised payment at
`(1+y)^(-days/360)` to the January 3 settlement root at zero spread.
For early redemption include scheduled cash on the call date and apply
the premium to remaining principal. The four-year semiannual bullet has
a 101 call on January 1, 2027. The five-year quarterly loan amortizes
2.5% of remaining principal per period and has a 102 call on July 1, 2027.

| Annual decimal yield | Former ACT/360 | ACT/365F |
| --- | ---: | ---: |
| Bullet to maturity | 0.055380076135 | 0.055317823926 |
| Bullet to call | 0.055311879444 | 0.055194110190 |
| Amortizer to maturity | 0.054179053144 | 0.054118154797 |
| Amortizer to call | 0.055970753753 | 0.055868518123 |
