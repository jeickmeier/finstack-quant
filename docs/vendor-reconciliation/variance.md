# SPX variance reconciliation

The original benchmark compared two distinct quantities. On December 20, 2026 the user approved changing only the scheduled expectation to 0.05091971890924 and retiring V1 after strict comparisons passed. The [continuous control](../../finstack-quant/valuations/tests/golden/variance_strip.rs) retains 0.050716547628677736. Both have the original absolute tolerance 0.000023149141326173073. The contract, surface and discount factors are unchanged.

## Independent calculation

The [generator](../../goldens/generators/quantlib/variance.py) uses QuantLib 1.44.1 Black premiums and Federal Reserve business dates with NumPy 2.5.5 Gauss–Legendre quadrature. Neither the generator nor its input preparation imports the Rust engine. The valuation date is April 30, 2026 before close. The [contract](../../finstack-quant/valuations/tests/golden/data/pricing/quantlib/variance_swap/spx_variance_swap_1y_skew_quantlib.json) has zero dividends, spot 100, a continuous 4% ACT/365F curve and one year to maturity. The skew uses the same one-year forward anchor at all expiries. For each endpoint, split the integration at that date's forward, using puts below and calls above. For log strike relative to forward, the integrand for cumulative variation is twice the undiscounted option premium divided by strike. Integrate over strikes 10 to 600.

The [interval record](../../finstack-quant/valuations/tests/fixtures/spx_variance_intervals.csv) contains 252 distinct closes, 251 returns and no past fixings. For each interval use the increase in cumulative variation Q and the dated log carry c. Sum Q + (c − Q/2)² and multiply by 252/251 once, following [Equity 15](../decisions/financial/valuations-equity-and-composition/15-variance-swap.md#L51). This is the specified discrete approximation for a smile. It makes no assertion about jump risk or an exact stochastic-volatility law.

| Nodes per side | One-year cumulative variation | Scheduled expectation |
| ---: | ---: | ---: |
| 64 | 0.05071647548868406 | 0.05091971890923432 |
| 128 | 0.05071647548868734 | 0.05091971890923798 |
| 256 | 0.05071647548868532 | 0.05091971890923595 |

Extending the strike bounds to 1 and 1,800 at 128 nodes gave 0.05091971890924077. The 128-node estimate rounded to 14 decimal places supplies the approved value. Changes under these refinements were below 1e−14 in the aggregate, an empirical precision check. The USD 1 million receive position at 0.04 strike variance has independent discounted value USD 10,491.55060651. A separate 20% constant-volatility calculation with the same dates gives 0.04016156004841583. The Rust tests check all date pairs and projected moments, including unequal interval lengths, and exercise both flat and strip routes.

## Continuous control

The [C++ QuantLib 1.44 engine](../../goldens/generators/quantlib/cpp/variance_reference.cpp) uses a common anchor strike at or below the forward and wing extension parameter 5. The observed results with the same bounded smile were as follows.

| Strike step | Replicated variance |
| ---: | ---: |
| 0.125 | 0.050716764048763796 |
| 0.0625 | 0.050716547628677736 |
| 0.03125 | 0.05071649352368125 |
| 0.015625 | 0.050716479997433235 |

The retained 0.0625-step level is the independent control on the production Carr–Madan kernel. The one-point production strike grid has a larger discretization error than the external integrations. The inherited absolute allowance originally covered twice the change on halving the production grid. It is now fixed in the generator. No new tolerance is fitted to the observed difference. The contractual comparison yielded 0.05093521255774943, about 0.000015494 above the scheduled reference.

## Reproduction

Use the repository QuantLib generator environment with QuantLib C++ 1.44 installed. The second command writes a comparison copy outside the tracked references. The numerical evidence is generated offline. Tests only consume the checked-in values.

```sh
uv run --no-sync python -m goldens.generators.quantlib.generate --product variance_swap --check
uv run --no-sync python -m goldens.generators.quantlib.variance > target/spx-intervals.csv
cmp target/spx-intervals.csv finstack-quant/valuations/tests/fixtures/spx_variance_intervals.csv
mise run rust-test-filter -- finstack-quant-valuations variance_strip --integration valuations
```
