# ECON-027 · Sector and issuer forecasts

**Decision status** — Draft, acceptance pending. [Inventory and evidence scope](README.md).

## Choice and scope

The [panel models](../../../../finstack-quant/econ/src/forecast/peers.rs)
use observations from several issuers to estimate shared exposures. A pooled
equation can project a new borrower in a represented sector. An issuer
intercept captures persistent differences at the cost of requiring a
retained history for that borrower. Compare the same measure, units,
forecast horizon and economic assumptions. See the
[indexed prediction convention](../../../REFERENCES.md#econ-forecast).

## Estimation and selection

Freeze the latest membership for each issuer at the decision cutoff.
Use that sector classification throughout the estimation sample. Exclude
inactive and held-out names from training. Pooled and within models share
the same initial sample from the frozen decision snapshot. Outcomes must
precede the origin. Each outcome, contemporaneous macro driver and local
exposure from exactly the preceding quarter must fall inside the training
window. For example, a window starting at quarter 8086 can first use debt
from 8086 to estimate interest for 8087. Projection holds the last
disclosed local exposure fixed. The panel uses the declared driver names,
independently of the lag grid used by the individual borrower equation.

- The pooled design includes a constant, common driver slopes, indicators
  for all sectors after the first in lexical order, and the requested
  sector-by-driver interactions. The first sector sets the reference
  intercept and slopes. Interactions require at least two sectors and must
  name drivers in the design.
- The static issuer model uses [within slopes](02-panel.md). On the rows
  retained after singleton pruning recover each issuer intercept as
  `aᵢ = mean(yᵢ) − mean(Xᵢ)′ β`. Forecast `aᵢ + Xᵢ,new′ β`. This gives the
  fitted level of an explicit issuer-indicator regression. No future time
  effect or sector interaction enters this fit. A missing retained effect
  leaves the projection unavailable. The separate [linear prediction
  API](01-linear.md) continues to require an ordinary or weighted design.

Use CR1 clustered by issuer, or set `two_way` for [two-way CR1](20-dependence.md)
by issuer and fiscal period. The resulting coefficient errors describe uncertainty
in the estimates. When the linear fit flags a zero or unresolved standard
error, keep the coefficient and its warning and return a null error for that
term. A [predictive distribution](28-forecast-distributions.md)
also requires assumptions about future shocks.

## Peer comparison

Use the same dated exposure for the forecast and its rank. It must be in
the training window and from a quarter strictly before the projection.
The schedule groups USD outcomes by both sector and comparable bucket.
The key contains the sector's UTF-8 byte length, sector and bucket separated
by colons. Other measures group by sector. An issuer without a classification
gets its own group. Keep holdouts out of the estimation panel and peer set
even when requesting predictions for them.

Remove the focal issuer and held-out peers. Retain only same-sector peers
with supported predictions. The unit `USD` additionally requires the same nonempty
comparability group. Report excluded peers with reasons, the eligible count,
median and focal forecast minus median in the target units. Rank is one plus
the number of strictly better peers under the stated direction. Ties have
equal rank. With no eligible peers the median, difference and rank are absent.
For example, a focal value of 7 and peers 5, 7, 9 give a median of 7,
difference 0 and rank 2 when higher is better.
