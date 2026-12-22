# Bond Future

Exchange bond future on a deliverable basket. The basket holds each bond's
definition and conversion factor, and pricing finds the cheapest to deliver.

## Conventions

- The model price is the lowest carry-adjusted forward clean price over
  conversion factor in the basket. Variation-margin futures are not discounted
  further. The seller's delivery options carry no value in the model.
- `bond_future_basis` ranks the basket by implied repo rate: the simple rate on
  `repo_day_count` at which buying a bond at its dirty price on its settlement
  date and delivering it for the invoice price breaks even, coupons received
  before delivery reinvested at that rate. The highest is the cheapest to
  deliver.
- `gross_basis`, `net_basis`, `implied_repo` and `conversion_factor` are the
  cheapest bond's row of that ranking.
- To price the future as if one bond were delivered, give it a one-bond basket.
- `ust_conversion_factor` reproduces the CME method. The factor the exchange
  publishes is authoritative; store it on the deliverable.

Import path:
`finstack_quant_valuations::instruments::fixed_income::bond_future`
(`BondFuture` is also re-exported at `finstack_quant_valuations::instruments`).
