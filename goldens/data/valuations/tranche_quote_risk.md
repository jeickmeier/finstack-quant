# Daily settlement worksheet for the calibrated CDX 3–7% tranche

This independent calculation covers the case in `tranche_quote_risk.json`,
which [tranche_quote_risk.rs](../../rust/tests/valuations/tranche_quote_risk.rs)
compares with the engine. [generate_tranche_quote_risk.py](generate_tranche_quote_risk.py)
writes that file from the same equations and agrees with every digit below. Two
benchmark cases held these values until `c1a87e4780e5e2a2ae58e50ec070fb30190ff1b3`.
The earlier worksheet used
one conditional mean default time per period. Under
[CREDIT-17](../../../../docs/decisions/financial/models-and-valuations-credit/17-tranche-loss-distribution.md),
[CREDIT-18](../../../../docs/decisions/financial/models-and-valuations-credit/18-tranche-projection.md)
and [CREDIT-19](../../../../docs/decisions/financial/models-and-valuations-credit/19-tranche-risk.md)
each date has its own opening premium balance and closing protection payment.

## Results

All amounts are signed from the protection seller's perspective. The absolute
comparison limits are those of the earlier benchmark. Round only the displayed
values, after evaluating the differences and quotient.

| Measure | Reference | Unit | Strict absolute limit |
| --- | ---: | --- | ---: |
| Dirty PV | −807904.850280 | USD | 1.00 |
| Parallel CS01 | −37571.706897 | USD per +1 bp | 0.25 |
| Parallel correlation delta | +19617.927959 | USD per +0.01 | 0.25 |
| Economic jump to default | −320177.781789 | USD | 0.25 |
| Dirty residual par | 702.605832 | bp | 0.001 |

The USD limits allow for calibration and integration error on USD 10 million.
One unit of normalized error of 10⁻⁸ corresponds to USD 0.10 at this size.
The risk limits allow two valuations in a difference. The par limit represents
about USD 3.99 of residual value at the base annuity. These are acceptance
limits for this input set. They do not certify the accuracy of the engine.

## Dated input and calibration

At the 2025-01-01 close, the underlying is CDX.NA.IG.42, series 42, version 1,
with 125 equal surviving names, 40% recovery and no earlier losses. Both
protection and premium start on 2024-12-20. The last covered day is
2029-12-31. The tranche notional is USD 10 million, receiving 500 bp running
and paying losses. Contractual claims are scheduled, with no booked upfront
or other cash. Same-day cash is included. The Gaussian correlation is 0.25
at each of the 3%, 7%, 10%, 15% and 30% detachment knots.

Use USD-OIS log-linear discount factors on ACT/365F, extending the last
log slope beyond the last knot for the longest CDS payment.

| Year | 0 | 1 | 3 | 5 | 7 | 10 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Discount | 1 | 0.95 | 0.87 | 0.78 | 0.70 | 0.60 |

Bootstrap five unit-notional, senior USD single-name CDS par quotes using
the ISDA North America clean CDSW convention. The dated pillars are exact
calendar offsets. Use quarterly March, June, September and December twentieth
rolls, following on the US Federal Reserve calendar, ACT/360, and an
unadjusted inclusive final accrual day. A surviving coupon pays on its
adjusted date with survival through the last included accrual day. The
2025-01-02 step-in implies a 13-day premium rebate on 2025-01-06.

| Days | Maturity | Final payment | Quote bp | −1 bp hazard | Base hazard | +1 bp hazard |
| ---: | --- | --- | ---: | ---: | ---: | ---: |
| 365 | 2026-01-01 | 2026-01-02 | 60 | 0.009768696736645 | 0.009934270378998 | 0.010099844105065 |
| 1095 | 2028-01-01 | 2028-01-03 | 75 | 0.013620605944583 | 0.013786686207618 | 0.013952766628447 |
| 1825 | 2029-12-31 | 2029-12-31 | 90 | 0.019111871963046 | 0.019279249024916 | 0.019446627020157 |
| 2555 | 2031-12-31 | 2031-12-31 | 110 | 0.028749539517258 | 0.028921653111206 | 0.029093771439853 |
| 3650 | 2034-12-30 | 2035-01-02 | 130 | 0.032875866992684 | 0.033051892104610 | 0.033227928118307 |

Each hazard is an annual ACT/360 decimal intensity for the interval ending
on that row. For day $d$ after valuation, let $h_d$ be its intensity divided
by 360, $S_d=\exp(-\sum_{i=1}^{d}h_i)$ and $D_d$ its discount. For
$0\le u\le1$ define the discounted default density within day $d$ by

$$
w_d(u)=D_{d-1}S_{d-1}h_d
\exp\left(u[\log(D_d/D_{d-1})-h_d]\right).
$$

Let $a_d$ count days from the adjusted accrual start to day $d$. Integrate
$w_d$ for the default leg, and $w_d(u)(a_d+0.5+u)/360$ for default
accrual. For a quote $s$ in bp solve

$$
0.60\sum_d\int_0^1 w_d(u)\,du
=10^{-4}s\left[
\sum_i D_{p_i}S_{e_i}\frac{n_i}{360}
+\sum_d\int_0^1 w_d(u)\frac{a_d+0.5+u}{360}\,du
-D_{5}\frac{13}{360}
\right],
$$

where $p_i$ is the payment day, $e_i$ the final included day and $n_i$
the calendar day count for coupon $i$. The discounted rebate factor is
0.03608574662805967. Solve sequentially in maturity order using Brent's
method on [0, 0.70] with absolute intensity tolerance 10⁻¹⁵. Repeat after
moving all five quoted spreads together by −1 bp and +1 bp. Only the first
three segments affect this tranche.

## Daily tranche calculation

At each of the 1,825 civil closes after valuation, use marginal default
probability $p_d=1-S_d$. Conditional on a standard normal factor $z$ the
future default count $K$ has binomial parameters $n$ and

$$
q_d(z)=\Phi\left(\frac{\Phi^{-1}(p_d)-\sqrt{\rho}\,z}{\sqrt{1-\rho}}\right).
$$

One default costs $b=0.60/125=0.0048$ of the original pool. With $n$ live
names, previously recognized loss is $r=(125-n)b$. For $x>0$, set
$j=\lfloor x/b\rfloor$. Conditional capped loss is

$$
C(x)=bnq_d\,\Pr[\operatorname{Bin}(n-1,q_d)<j]
+x\,\Pr[\operatorname{Bin}(n,q_d)>j].
$$

Evaluate the tails via regularized incomplete beta functions. Integrate
$[C(0.07-r)-C(0.03-r)]/0.04$ over the factor density for cumulative
expected tranche loss $L_d$. Even if all names default, pool recoveries of
40% cannot reach this layer from the senior end. The opening premium
fraction on day $d$ is therefore $1-L_{d-1}$ with zero loss through
valuation. The base terminal marginal default probability is
0.0742236674388623 and terminal fractional tranche loss is 0.324634535675580.

Use a weekends-only following calendar for the tranche. Premium periods
roll on adjusted quarterly twentieth dates. Include the 13 days from the
first accrual date through valuation and the 12 days of the final stub
through maturity. For each coupon sum opening premium fractions over
its days for $B_i$, then discount the entire coupon on payment day $p_i$.
With tranche notional $N$, let $A$ be dirty premium in USD per bp and $P$
the positive magnitude of protection in USD.

$$
A=\frac{N}{360\cdot10000}\sum_i D_{p_i}B_i,\qquad
P=N\sum_{d=1}^{1825}D_d(L_d-L_{d-1}),\qquad V=500A-P.
$$

| Payment | Opening fractions summed over days | Discounted USD per bp |
| --- | ---: | ---: |
| 2025-03-20 | 89.9757784521 | 247.2080887638 |
| 2025-06-20 | 91.7696098030 | 248.8978110724 |
| 2025-09-22 | 93.3392182875 | 249.8327779053 |
| 2025-12-22 | 89.7950541678 | 237.2924025226 |
| 2026-03-20 | 86.0900075589 | 225.0565937782 |
| 2026-06-22 | 90.8221751852 | 234.7531508308 |
| 2026-09-21 | 86.6674339143 | 221.5710463377 |
| 2026-12-21 | 85.3313581735 | 215.7760647569 |
| 2027-03-22 | 83.9213578441 | 209.8962366421 |
| 2027-06-21 | 82.4568330638 | 203.9841110266 |
| 2027-09-20 | 80.9531022919 | 198.0800447650 |
| 2027-12-20 | 79.4224246972 | 192.2152806955 |
| 2028-03-20 | 77.6499108966 | 185.4494104059 |
| 2028-06-20 | 76.2957966083 | 179.7249212094 |
| 2028-09-20 | 74.0707412030 | 172.0986942865 |
| 2028-12-20 | 71.0911934808 | 162.9426781405 |
| 2029-03-20 | 68.2067558226 | 154.2409045672 |
| 2029-06-20 | 67.5927602110 | 150.7632693396 |
| 2029-09-20 | 65.4781472457 | 144.0505570570 |
| 2029-12-20 | 62.7285397205 | 136.1356588407 |
| 2029-12-31 | 8.1230118819 | 17.5998590774 |

## Risk reconstruction

| Scenario | A in USD per bp | P in USD | V in USD |
| --- | ---: | ---: | ---: |
| Base | 3987.569562021 | 2801689.631290 | −807904.850280 |
| Quotes −1 bp | 3995.763733893 | 2768155.485469 | −770273.618522 |
| Quotes +1 bp | 3979.373491331 | 2835103.777982 | −845417.032316 |
| Correlation 0.24 | 3988.778012583 | 2821833.028317 | −827444.022026 |
| Correlation 0.26 | 3986.618906621 | 2781517.619418 | −788208.166108 |
| One default at valuation | 3915.665427472 | 3085915.345805 | −1128082.632068 |

CS01 and correlation delta each use half the higher-input mark less half
the lower-input mark. For correlation move every knot together, keeping
the base hazard curve. For jump to default use 124 surviving names with
original pool weights. The realized loss of 0.48% is below attachment, so
immediate payout is zero. Subtract the base mark from the surviving mark.
The dirty residual par spread in bp is $P/A$ with no rebate on the tranche.

## Independent checks

The offline calculation used Python 3.14.9 on macOS arm64, NumPy 2.5.5,
SciPy 1.18.1 and QuantLib 1.44.1 for the Federal Reserve and weekends-only
calendars. It used binary64 arithmetic and no random sampling or Finstack
pricing outputs. The main calculation used 12-point Gauss–Legendre
integration per CDS day and a 256-point Gauss–Legendre rule on [−10, 10]
for the standard normal factor, repeated at 192 points.

For a second calculation, integrate the CDS exponential using
$I_0(x)=\operatorname{expm1}(x)/x$ and
$I_1(x)=\sum_{k=0}^{6}x^k/[k!(k+2)]$ for the constant and linear terms,
where $x=\log(D_d/D_{d-1})-h_d$. Integrate the tranche using 384-point
probabilists' Gauss–Hermite quadrature with weights normalized by
$\sqrt{2\pi}$. Sum the conditional binomial probabilities for counts
0 through 14 weighted by remaining tranche fraction
$\max(0,\min(1,(0.07-r-bK)/0.04))$. Higher counts leave no balance.
The three calculations gave the following values before final rounding.

| Factor rule | PV USD | CS01 USD | Correlation USD | Jump USD | Par bp |
| --- | ---: | ---: | ---: | ---: | ---: |
| Legendre 192 | −807904.850279509 | −37571.706896912 | 19617.927958899 | −320177.781788733 | 702.605832378255 |
| Legendre 256 | −807904.850279704 | −37571.706896911 | 19617.927958900 | −320177.781788749 | 702.605832378305 |
| Hermite 384 | −807904.850279563 | −37571.706896918 | 19617.927958904 | −320177.781788743 | 702.605832378269 |
