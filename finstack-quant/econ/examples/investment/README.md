# Juniper investment research replay

On 30 September 2025, how much free cash flow might Juniper Packaging generate in Q4? What would a downside path imply for its credit outlook? Could the gap between an issuer's dynamic and seasonal forecasts have helped select bonds or equities in earlier reviews?

Start with the compact study. The [forecast module](forecast.rs) freezes
the inputs visible at each cutoff. The [credit module](credit.rs) follows
the borrower after an individual facility exits. The [market module](markets.rs)
scores issuer selection separately from asset rotation. The [timing
check](timing.rs) perturbs later data to test whether a past decision changes.

The [Rust example](../investment.rs) joins the [quarterly release archive](../quarterly_borrower.json) to [synthetic loan histories and markets](../investment.json). Run these commands from the checkout root.

```sh
uv run --no-sync python finstack-quant/econ/tests/data/investment/investment.py --check
cargo run -p finstack-quant-econ --example investment
cargo run -p finstack-quant-econ --example investment -- --check-timing
```

The compact run prints the review. Adding `--check-timing` exercises
the information cutoff. Use `--export` for the machine-readable trace
consumed by the checks below. Keep the [independent credit controls](../../tests/data/README.md#how-the-controls-are-used)
separate from the calls used to generate the trace.

To compare the three hosts, first build the Python and WASM packages from the same checkout. Then save the Rust calls and replay each one in Python and Node. The trace includes the inputs derived from earlier fits as well as the outputs. Regenerate it when the checkout changes.

```sh
cargo run -p finstack-quant-econ --example investment -- --export > target/investment-replay.json
uv run --no-sync python finstack-quant/econ/tests/data/investment/investment.py --verify-trace target/investment-replay.json
uv run --no-sync python finstack-quant-py/examples/scripts/investment.py target/investment-replay.json
node finstack-quant-wasm/examples/investment.mjs target/investment-replay.json
uv run --no-sync python finstack-quant/econ/tests/data/investment/investment_cases.py --test target/investment-replay.json
```

For 240 issuers, generate the extended supplement under `target/`. The same 12 names define the original sector comparison. The expanded sample adds histories to the credit models and all eligible names to security selection. Use `investment_cases.py --write` only after reviewing a deliberate change to the experiment. The manifest comes from dated inputs, independently of exported calls. The `--test` runs check both hosts against fresh calls and deliberately corrupted traces.

```sh
uv run --no-sync python finstack-quant/econ/tests/data/investment/investment.py --full
uv run --no-sync python finstack-quant/econ/tests/data/investment/investment.py --full --check
cargo run -p finstack-quant-econ --example investment -- --full --check-timing
cargo run -p finstack-quant-econ --example investment -- --full --export > target/investment-expanded.json
uv run --no-sync python finstack-quant/econ/tests/data/investment/investment.py --full --verify-trace target/investment-expanded.json
uv run --no-sync python finstack-quant/econ/tests/data/investment/investment_cases.py --test target/investment-expanded.json
```

## Reading the evidence

The September 30 review freezes information through **September 29, 2025 inclusive**. Each historical decision uses its own cutoff. The timing check changes future releases, grades, exits and replacements, truncates listings and perturbs returns. It compares the frozen source IDs, training inputs, open exposures, forecast paths and ranking signals. It also delays the BoxCo grade, its opening confirmation and the August market release one day across the cutoff. Realizations enter only on the separate scoring clock.

The `--verify-trace` command compares 112 compact and 1,656 expanded issuer, scenario and horizon combinations with [fixed independent credit references](../../tests/data/investment_credit.json), including a separate [expanded downside panel](../../tests/data/investment_credit_downside.json). The offline NumPy worksheet starts from the dated Juniper archive and the compact or expanded investment supplement. The September cutoff is day 20360. Training omits Spruce and stops at Q2 2025. Predictors use the first FCF print two quarters earlier in USD 10 million. Seasonal regressions by issuer and a block Gaussian conditional VAR supply the projected exposures.

For each panel, Newton solves of the multinomial and ordered probit scores provide coefficients and cutpoints. The predictor penalty is 0.1 on raw logit slopes and standardized probit slopes. Default precedes scheduled payoff at age 16 and the refinancing and prepayment risks are conditional on survival before term. Each stored path row gives FCF, borrower hazard, cumulative default, refinancing and prepayment hazards, four cumulative facility exit probabilities in cause order, remaining loan survival and the cumulative grade matrix including absorbing default. The checks allow 1e-11 for SVD versus QR exposures, 1e-6 for Newton versus finite-difference BFGS coefficients and 1e-7 for probabilities propagated through up to twelve quarters.

| Research question | Timing and interpretation |
| --- | --- |
| How did market responses vary with volatility? | Estimate a two-state model of equity returns on 2010–17. From 2018 onward, classify each month using its filtered probability of the higher-variance state. Local projections use the previous month's classification. The impact reported per 100 bp of rate surprise is a linearly scaled association. |
| Which releases changed the macro outlook? | The factor study estimates Q3 log output growth from monthly employment, inflation and credit indicators. Compare cutoffs 30 days apart. Keep the quarterly borrower's original bridge equations and decimal driver units for its base and downside paths. |
| Which cash forecast was most accurate? | Select an elastic-net penalty on 2018–22 walk-forward folds and freeze it at end-2022. Evaluate this model and the rolling seasonal and dynamic forecasts against first releases on the same 12 quarter-end decisions in 2023–25. One quarter forward requires two steps from the latest filing. |
| What happens after refinancing? | Train through 2025 Q2 (8101), holding out Spruce. Given a surviving borrower and verified exposure at the opening of Q3 (8102), use Q1 FCF for Q3, Q2 FCF for Q4 and the frozen Q3 nowcast for 2026 Q1, all in USD 10 million. The borrower default hazard feeds both the survivor grade model and the open loan. Allocate default first, then maturity at age 16. Before maturity, apply conditional refinancing and prepayment hazards only to survivors. A replacement starts a new spell. Firm-012 refinances and later defaults in training. BoxCo's July replacement enters at age one. Juniper matures at step nine. |
| How accurate were the credit forecasts? | Evaluate the four-quarter base path from 8101 through 2026 Q2 (8105). The original 12 issuers and the expanded 205 eligible issuers each include Pulp, observed through 2025 Q4 and censored at two quarters. BoxCo defaults at step four. Score borrower default and each loan cause with censoring weights. Score grade probabilities on 11 and 204 observed endpoints respectively. Grade and default losses have different scales. |
| Did rankings predict subsequent performance? | Rank credit and equities separately by dynamic less seasonal FCF in USD 10 million. Use the latest released characteristics and membership. Compare against investment-grade and equity indices respectively. Rotate four broad markets against cash. The September cutoff admits returns through August, so October is the second Bayesian VAR forecast row. Keep unsupported signals missing. Compound security and benchmark returns separately at 1, 3, 6 and 12 months. Reinvest terminal proceeds in cash. An exit between the snapshot and entry can leave an unresolved return. |
| Did securities move around filings? | Use a synthetic weekday calendar and map after-close news to the next session. Estimate a market model over 50 preceding sessions with a three-session gap. Sum abnormal returns over sessions −1 through +1. |

The compact sample contains 12 initially listed issuers and four additional historical defaults. Month and quarter ordinals start at zero in year zero. Release days count from 1970-01-01. Returns are simple decimals and the spread characteristic is in basis points. The [generator](../../tests/data/investment/investment.py) plants a lagged value effect and an independent null signal. It includes a borrower default after refinancing, a delisting and a volatility change. Outcomes extend through 2028 Q4.

The example checks timing, data flow and numerical agreement. Its few simulated defaults can produce counterintuitive stress responses. Validate direction, calibration and predictive performance on real held-out vintages before using any estimates in investment decisions.
