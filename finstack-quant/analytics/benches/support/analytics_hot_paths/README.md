# Performance benchmark references

These controls were prepared offline with Python Decimal at 90 significant digits, using only the declared inputs. No engine output entered the calculations. The CSV fields are shortest round-trip binary64 decimals and ISO dates in observation order. The smaller scalar targets are literals in [analytics_hot_paths.rs](../../analytics_hot_paths.rs).

## Inputs

Synthetic daily panels start at a baseline date of 2020-01-01. Observation one ends on 2020-01-02. All annual rates have 252 observations per year. Simple returns are fractions. For the synthetic panels, the independent calculation indexed each SplitMix64 word by the seed plus one-based observation number, then converted the word to binary64, divided by 2⁶⁴, subtracted 0.5 and multiplied by 0.04. Every input used its binary64 value, including the rates and confidence levels.

| Operation | Input | Independent calculation |
| --- | --- | --- |
| Historical VaR and ES | Seed 42 at 2,500 observations and 43 at 100,000, confidence 0.95 | Sort ascending. Interpolate at zero-based rank (n − 1)(1 − c) for R-7 VaR. For ES average exactly n(1 − c) observations, with fractional weight on the last included value. Retain the return sign. |
| Volatility and Sharpe | Seed 7 at 2,500 observations or the two price series, annual effective cash 0.02 | Center all returns in a separate pass. Annualize the sample standard deviation by √252. For Sharpe subtract the 252nd root of gross annual cash less one from the arithmetic mean, divide by sample deviation and multiply by √252. |
| Construction | 750 prices per column, starting at 100 and 50 with steps 0.02 and −0.005 | Form binary64 levels by index multiplication and addition. Compute consecutive price ratios minus one at high precision and round each return once. |
| Drawdowns | Seed 11 at 10,000 observations or each constructed price series | Divide cumulative gross wealth by its running maximum including initial wealth one and subtract one. |
| Rolling regression | Seeds 17 and 18, 2,500 rows, window 63 | Refit every window using centered cross-products. Regress the second column on the first, reporting the intercept times 252 and the slope. |
| Multiple regression | Seeds 23–25 predicting seed 26, 2,500 rows | Solve the four normal equations with an intercept by high-precision elimination. Recompute all residuals. Use 2,496 residual degrees of freedom for adjusted R² and annualized residual volatility. |
| Correlation | Seeds 31–80 with 1,000 rows each | Compute every entry as a centered dot product divided by the product of the two centered norms. |
| Monthly report | Seed 47 at 2,500 observations | Multiply gross returns by calendar month of the ending date. Include partial months. Count signs and runs in the 83 occupied months. Compute means by sign, profit factor from total gains and loss magnitude, payoff from their means, CPC as win rate times profit factor times payoff and Kelly as win rate minus loss rate divided by payoff. |

## Cases and precision

The explicit tail controls use confidence 0.75 for a tie across a fractional cutoff, a strictly positive sample and a terminal loss. The singleton uses 0.95. Rejections check invalid confidence and identify the first nonfinite return before a later invalid loss. The three-row cancellation control uses zero cash on returns ending 2025-01-02, 2025-01-03 and 2025-01-06 from a 2024-12-31 baseline.

One mixed ES observation comprises four calls in order. The first mix uses ordinary seed 42, tied, invalid confidence 1.0 and ordinary seed 42. The held-out mix uses invalid confidence 1.0, seed 500301 twice and tied. Both measure all four returned results together. Their invocation latencies describe batches of four, never single-call p95.

Dates, labels, counts, error categories and the two price-derived return arrays are exact. The signed tail limits of 2e−16 and 2e−18 on the smaller price return scale cover binary64 interpolation and final rounding. Annual volatility allows 1e−14 absolute error. The Sharpe cancellation case retains the 2e−32 absolute bound. The ordinary Sharpe, regression, matrix and aggregated outputs use 1e−12 absolute error for floating-point accumulation and annualization. Drawdown allows 1e−13 on 749 returns and 1e−12 on 10,000 for accumulated product roundoff.

## Array identity

| File | Fields | SHA-256 |
| --- | --- | --- |
| prices.csv | 749 rows of date, A return, B return, A drawdown, B drawdown | `f400d89abd0bc8cfe8fc635f5f2075808a86d3ef2d5b74af6ec94aca2aa6aa9b` |
| drawdown.csv | 10,000 drawdowns | `4c6750d70492e4202eed1ba978364733dd9a85819218ff92b54068fa56b9d787` |
| rolling.csv | 2,438 rows of date, annual alpha and beta | `717a7ec3fff31d2d62cf08314862d1bb5aaee72eb61624dc0d69529c8a4ed380` |
| correlation.csv | 50 rows of 50 correlations, T0 through T49 | `e670d03e69bb4a03f49acc352b41af92c832248066bd471ad4fef184a5198bc4` |
