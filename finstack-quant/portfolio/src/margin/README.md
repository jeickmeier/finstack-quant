# Portfolio margin, FRTB quote risk, and simulated exposure

Portfolio-level netting-set margin aggregation, FRTB ordinary GIRR/CSR quote
sensitivities, and simulated counterparty exposure profiles for
`finstack-quant-portfolio`. Margin aggregation builds on the `Marginable` trait
and the SIMM/schedule/CCP calculators in `finstack-quant-margin`, reaching
individual holdings through `finstack-quant-valuations`, whose instruments
implement `Marginable` and surface it via `Instrument::as_marginable()`. FRTB
ordinary quote delta builds on `finstack-quant-calibration` and
`finstack-quant-margin`, and exposure simulation builds on
`finstack-quant-models` Monte Carlo paths.

The public surface is `finstack_quant_portfolio::margin`: 6 functions and 19
types spanning SIMM/schedule/CCP margin aggregation, FRTB GIRR/CSR quote
sensitivities, and Monte Carlo exposure profiles. Netting-set grouping is built
per call and stays internal.

## What it does

- Groups positions into netting sets from instrument-provided margin metadata
  (`Marginable::netting_set_id()` and `Marginable::margin_spec()`).
- Extracts per-position SIMM sensitivities, scales them to the held position,
  FX-collapses them into the portfolio base currency, then nets them within
  each netting set before computing initial margin.
- Computes variation margin from netting-set mark-to-market values and
  aggregates per-netting-set results into a portfolio-wide report in the
  portfolio base currency.
- Computes FRTB ordinary GIRR and single-name CDS CSR quote deltas with signed
  position-level reprice evidence and combined coverage diagnostics.
- Simulates portfolio and single-instrument exposure profiles over dated
  Monte Carlo market-state paths with optional cash VM collateralization.

## API

| Item | Role |
|------|------|
| `portfolio_margin(portfolio, market, as_of, current_im_collateral)` | Groups netting sets and computes portfolio IM/VM and per-CSA collateral transfers |
| `NettingSetMargin`, `PortfolioMarginResult` | Per-netting-set and portfolio-wide margin results (`im_breakdown`, `by_csa`, `by_netting_set`, `degraded_positions`, `notes`) |
| `girr_quote_delta(portfolio, market, config, targets)` | Computes ordinary GIRR regulatory quote deltas over calibrated rate targets |
| `GirrQuoteSource`, `GirrQuoteTarget`, `GirrQuoteRisk`, `GirrQuoteDelta` | GIRR target specification, curve source selector, and signed quote reprice result |
| `csr_quote_delta(portfolio, market, config, sources)` | Computes ordinary non-securitisation CSR quote deltas over qualified issuer curves |
| `CsrQuoteClassification`, `CsrQuoteSource`, `CsrQuoteRisk`, `CsrQuoteDelta` | CSR issuer classification, five-vertex source mapping, and signed quote reprice result |
| `RegulatoryQuoteReprice` | Shared position-level signed center/shocked reprice evidence for GIRR and CSR |
| `portfolio_frtb_sensitivities(portfolio, market, config, frtb_config)` | Combined ordinary GIRR + CSR FRTB delta bridge with position mapping coverage |
| `PortfolioFrtbConfig`, `OrdinaryDeltaStatus`, `FrtbUnmappedPosition`, `PortfolioFrtbSensitivitiesResult` | Combined FRTB configuration, unmapped position status/diagnostics, and unified result |
| `portfolio_exposure_profile(portfolio, market, config, pricing)` | Simulates counterparty exposure profiles for a netting-set slice of a portfolio |
| `instrument_exposure_profile(instrument, market, as_of, config, pricing)` | Simulates counterparty exposure profiles for a single instrument |
| `ExposureCashVm`, `ExposureFactor`, `ExposurePathSpec`, `ExposureSimulationConfig` | Cash VM terms, simulated market-factor mappings, Monte Carlo path spec, and simulation config |

Identifiers (`NettingSetId`), specs (`OtcMarginSpec`), methodologies
(`ImMethodology`: `Haircut`, `Simm`, `Schedule`, …), `SimmSensitivities`, and
`FrtbSensitivities` come from `finstack-quant-margin`.

## Conventions

- **Clearing estimate.** The clearing path sums nonnegative standalone proxy IM
  using absolute position scales, with no assumed offsets. Each such netting-set
  result carries `is_approximate = true`; it is not a CCP portfolio-margin replication.
- **Agreement consistency.** `portfolio_margin` returns an error for conflicting
  CSA, clearing, methodology, frequency, or settlement terms within one netting
  set. Trade-specific SIMM credit classifications may differ.

- **Per-netting-set IM.** Initial margin is computed per netting set, never on a
  gross portfolio basis, then summed into the base currency.
- **Signed, scaled sensitivities.** `Marginable::simm_sensitivities` returns
  per-unit values (the same contract as `mtm_for_vm`). Portfolio margin scales
  them by the signed `Position::scale_factor()` before merging, so a short
  position offsets an equal long — which is what ISDA SIMM netting requires.
- **Explicit FX, before netting.** Sensitivities produced in a currency other
  than the portfolio base currency are converted with an explicit spot factor
  before the netting-set merge. Rebasing a set that carries non-empty
  `fx_delta` is refused because there is no calculation-currency remap policy.
  VM mark-to-market is FX-converted per position.
- **SIMM FX delta from held PV.** For every position valued in a currency
  other than the calculation currency, the aggregator adds SIMM FX delta
  `0.01 × PV` (in base currency) under the position's currency: the P&L of a
  1% rise in that currency. An instrument that emits its own `fx_delta` (FX
  optionality) is left alone.
- **No proxy sensitivities.** A swap or CDS whose curves are missing returns
  an error from `simm_sensitivities`; the position is degraded instead of
  being margined on a duration estimate.
- **Registration is opt-in.** Netting-set grouping ignores any instrument whose
  `as_marginable()` is `None` or whose `netting_set_id()` is `None`.
- **Failures are recorded, not dropped.** A position whose sensitivities, VM
  mark-to-market or IM model (schedule, CCP proxy) cannot be computed lands in
  `PortfolioMarginResult::degraded_positions`, and its netting set lists it in
  `NettingSetMargin::degraded_position_ids` (`is_partial()`): that set's
  figures cover the remaining positions only. `positions_without_margin`
  counts the distinct union of unregistered and degraded positions.
  Informational notes on margined positions (for example, a set with no margin
  spec) go to `PortfolioMarginResult::notes` and are not counted.
- **MPOR.** Schedule and CCP-proxy IM are rescaled from the model's margin
  period of risk to the CSA's (`amount * sqrt(target / source)`) when the CSA
  carries IM terms; a zero source MPOR is rejected.
- **Determinism.** Sensitivity extraction fans out over positions with Rayon
  and collects positionally, so the downstream merge order (portfolio order)
  matches the serial path. `im_breakdown` and `by_csa` are `BTreeMap`-backed,
  and `by_netting_set` serializes in canonical sorted order through internal
  `*Wire` types so every map emits in a stable order.
- **Shared sensitivity JSON.** Nested `sensitivities` use the margin crate's
  `SimmSensitivitiesJson` contract: sorted tuple arrays, such as
  `"ir_delta": [["USD", "5Y", 12500.0]]` and
  `"credit_qualifying_delta": [["financial", "BANK_A", "5Y", 725.0]]`.
  This is also the shape returned by `SimmSensitivities::to_json()`. Credit
  qualifying tuples require a sector before the reference name and tenor.

## Example

```rust,no_run
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_portfolio::{Portfolio, margin::portfolio_margin};
use time::macros::date;

fn report(
    portfolio: &Portfolio,
    market: &MarketContext,
) -> finstack_quant_portfolio::Result<()> {
    // No IM collateral posted yet: every CSA balance is zero.
    let collateral = finstack_quant_core::FxHashMap::default();
    let result = portfolio_margin(portfolio, market, date!(2025 - 01 - 15), &collateral)?;

    println!("Total IM: {}", result.total_initial_margin);
    println!("Total VM: {}", result.total_variation_margin);
    println!("Netting sets: {}", result.by_netting_set.len());

    for (position_id, reason) in &result.degraded_positions {
        eprintln!("degraded: {position_id}: {reason}");
    }
    Ok(())
}
```

## Scope and limits

- This layer reports margin *requirements*. The caller supplies the current
  one-way IM collateral balance per CSA (`current_im_collateral`), from which
  `by_csa` derives the required collateral and the transfer; it does not track
  collateral inventory (eligible assets, haircuts on posted securities) or the
  opposite party's segregated account.
- Results are only as good as the instrument implementations of
  `as_marginable`, `simm_sensitivities`, and `mtm_for_vm`.
- Clearing-house treatment is expressed through the available `ImMethodology`
  variants; venue-specific CCP integrations are out of scope for this crate.

## Tests

```bash
mise run rust-test-filter -- finstack-quant-portfolio margin_aggregation --integration portfolio
mise run rust-test-filter -- finstack-quant-portfolio margin_serialization --integration portfolio
```

## References

- ISDA SIMM: [`docs/REFERENCES.md#isda-simm`](../../../../docs/REFERENCES.md)
- Crate overview: [`../../README.md`](../../README.md)
