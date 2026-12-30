# Monetary policy, income risk and bank credit

This is an original one-asset heterogeneous-agent New Keynesian (HANK)
experiment. The economic motivation follows [Kaplan, Moll and Violante](https://www.nber.org/papers/w21897)
on direct and indirect channels of monetary policy. The finite-horizon
equilibrium mapping follows the [sequence-space approach](https://www.nber.org/papers/w26123)
of Auclert, Bardóczy, Rognlie and Straub. The loan schedule, fixed labor
share and payout rule below are specific to this experiment. This case
uses one representative intermediary with endogenous equity and leverage.
It makes no claim to replicate a distribution of banks, a two-asset
calibration or an estimated banking sector.

## Timing and closure

All shocks are announced before the first consumption decision. Stars
denote stationary quantities. Financial positions and loan coupons carry
end-of-period dates. Gross nominal and real returns must be positive. A
write-down is credited to the firm and debited from bank equity.

- Household saving follows the [one-asset controls](household.md). Today’s
  consumption and new deposits are financed by inherited deposits with
  interest, efficiency earnings and the same net distribution per person.
  Each income transition acts from the current date to the next. Beginning
  mass determines today’s aggregate consumption.
- Steady deposits A⁎ equal the stationary saving supply at r⁎. Equity
  N⁎ = A⁎/(λ−1) and loans L⁎ = A⁎+N⁎ implement target leverage λ. With
  C⁎ the stationary consumption level, output Y⁎ = C⁎. The labor bill is
  W⁎ = C⁎ − r⁎A⁎, also the mean stationary efficiency endowment.
- At log output gap g the level of output and the aggregate labor bill
  both scale by exp(g). Each unit of household efficiency earns W divided
  by mean current efficiency. Forward inflation obeys
  π(t) = βπ(t+1) + κg(t) + cost(t). The nominal rule smooths the previous
  rate with the target r⁎ + φππ(t) + φyg(t), adds the monetary innovation,
  then applies any floor. The deposit rate quoted now satisfies
  1+r(t) = (1+i(t))/(1+π(t+1)).
- The bank pays D(t) = D⁎ + δ[N(t−1)−N⁎], with D⁎ = r⁎N⁎ + s⁎L⁎. It adds
  inherited loan interest net of write-downs to inherited equity, then
  subtracts inherited deposit interest and D(t). Firms distribute output
  less the wage bill and realized interest net of write-downs. Negative
  distributions represent capital calls on owners. Government purchases
  are funded by equal household taxes.
- New spread s(t) equals s⁎ times the ratio of actual to target leverage
  raised to the stated sensitivity. The quoted loan rate is r(t)+s(t).
  Financed capital L(t) = L⁎ exp(g(t) − duration × [r(t)+s(t)−r⁎−s⁎]).
  Investment is the change in this capital stock. The production solve
  clears end-of-date deposits plus bank equity against loans using damped
  Newton steps in log output. It independently checks the goods budget
  Y(t) = C(t) + G(t) + L(t) − L(t−1), the loan pricing condition, household
  budgets and probability mass.
- The first date beyond the horizon has zero inflation. The last promised
  deposit return enters one payoff-date household decision at baseline
  earnings. Stationary continuation consumption applies thereafter. No
  terminal redistribution of household assets is imposed. Users can add
  zero-shock dates to examine sensitivity to this finite boundary.

## Independent reference

The fixed values in `tests/structural/hank.rs` were calculated offline
using NumPy 2.5.5 and SciPy 1.18.1. The household reference bisected each
Euler condition across the full feasible saving interval, interpolated
marginal utilities, formed an explicit joint transition matrix and solved
the invariant linear system directly. The independent macro calculation
treated **six levels** as unknowns for three dates, the outputs and loans.
It solved triangular linear systems for inflation and nominal rates, used
the supplied loan candidates in leverage and profits, and passed the three
loan-demand and three goods-clearing errors to SciPy's Powell hybrid root
solver from stationary levels. Both solutions had maximum absolute
equation error below 2.3e-16. The fixed 2e-8 comparison tolerance allows
for accumulation of household-policy and distribution iteration error,
the 1e-9 equilibrium tolerance and different nonlinear root methods.

Asset nodes are (0, 0.25, 0.5, 1, 2, 4, 8), efficiency incomes (0.4, 1.4),
transition rows (0.82, 0.18) and (0.02, 0.98), discount 0.9, risk aversion
2 and r* = 0.02. Stationary output is 1.30873861339823, deposits
0.4369306699115098, equity 0.10923266747787745 and loans
0.5461633373893873. Leverage is 5, spread 0.01, sensitivity 2, duration
2 and payout 0.25. Phillips slope is 0.1, output response 0.25 and
smoothing 0.2. A 0.005 monetary shock at date zero precedes a 0.001
loan write-down at date one.

| Inflation response | Date | Output | Consumption | Bank equity | Loans |
|---:|---:|---:|---:|---:|---:|
|1.5|0|1.297658349828714|1.3044946418744352|0.10923266747787744|0.5393270453436662|
|1.5|1|1.3136883865545128|1.3067699482412127|0.10874155522241544|0.5462454836569662|
|1.5|2|1.3073587533970696|1.308005253645327|0.10909333847758287|0.5455989834087087|
|2|0|1.2981303077493058|1.3046611973325766|0.10923266747787744|0.5396324478061164|
|2|1|1.313294822212922|1.30682809341407|0.10873792408918925|0.5460991766049683|
|2|2|1.3076255573889826|1.3080550911239188|0.10908526322116692|0.5456696428700318|

In the floor control, the floor equals the steady nominal rate and fully
offsets an easing shock of −0.01, leaving every allocation unchanged.
An employment control raises the finding probability by 0.03 on impact.
Given initial shares (0.1, 0.9), the next low-income share is
0.1 × 0.79 + 0.9 × 0.02 = 0.097.
