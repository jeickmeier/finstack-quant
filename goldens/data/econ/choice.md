# Stage 8.6 pooled choice evidence · 2026-12-29

D015, D016, D017, E105 and E116 are partial. Quant 0.11.0 development.
Compared methods are independent cross-sectional maximum likelihood on
fully observed rows, with Fisher covariance, no penalty and continuous
derivatives. The binary event is category 1. Ordered models use increasing
cutpoints on a latent score without a constant. Multinomial category 0
is the reference.

## Predeclared cases

Use the reported coefficients, summed log likelihood, fitted probabilities
and continuous effects of R stats::glm, MASS::polr and nnet::multinom on
synthetic nonseparated samples. Compare to absolute 2e−7 on binary fits,
2e−5 for polr and multinom with quasi-Newton termination. Check analytic
intercept-only fits to 1e−10. Check separation, missing categories,
incorrect profiles and incompatible diagnostics explicitly. Reuse the
categorical samples in ordinary R binary GLMs for split logits and the
joint parallel-slopes test. Treat indefinite or singular Hausman differences
as unavailable, never as a zero statistic.

## Reference preparation and checks

The scope index pins MacroEconometricModels.jl to
`6df1a43128650bef96b84d5391a6262bd93b30b9`. The six choice cases still need a direct Julia comparison.
R 4.6.1, MASS 7.3-65 and nnet 7.3-20 supply separate estimates.
The six cases use one complete predictor and 30 rows. Quasi-Newton order
is slope then cuts for ordered responses, and intercept then slope for each
nonbase category for multinomial logit. The tests compare every probability
and the full category effect vector to fixed package targets. This checks
normalization and the zero-sum derivative restriction without constructing
domain results in test code. Binary classification uses a 0.6 threshold.
Multiclass ties take the first maximum.

- [R generator](choice.R) SHA-256
  `ed6724de80704c0a6298231fb4b87652bfa658751fcd43f3e2c86820db17e023`.
- [Fixed cases](choice.json) SHA-256
  `ffb04d8e18c1b51c46c4a136c841c98e3c90338a1107af2419b74f3d4c839911`.

Generate offline from the workspace root with
`Rscript --vanilla goldens/data/econ/choice.R`.
For ordered fits the reference comparison excludes the observed-Hessian
covariance reported by polr. The engine reports expected information.
The Brant test compares nonconstant slopes across cumulative splits,
accounting for nested responses following the [proportionality test
description](https://pmc.ncbi.nlm.nih.gov/articles/PMC10410795/).
The [Hausman–McFadden comparison](https://docs.iza.org/dp5826.pdf)
uses reduced minus shared full model covariance and chi-square tails
with two degrees of freedom. With category 1 omitted the difference
has two negative eigenvalues, so no statistic or probability is supported.
For omission of the original base, rebasing full-model coefficients
and covariance by the contrast [−I, I] gives a statistic of
0.03404177034071815. The reduced fit is R's binomial GLM for category
2 over 1. For ordered generalized residuals use central differences
of log polr category probabilities at x = −2, shifting the linear index
by ±1e−6. The logistic scores are −0.3307633414939559, 0.5840340658869181
and 0.914797407380874. Probit gives −0.5705158361568596, 0.8091035577084682
and 1.8289292054163298.

For the cross-host binary example, one failure and three successes imply
event probability 0.75, log odds 1.0986122886681098 and intercept standard
error 1.1547005383792517. With predictor levels 1 and 2 and observed odds
1/3 and 3, a one-unit change multiplies odds by nine.

The Rust [goldens](../../rust/tests/econ/choice.rs) and
[crate tests](../../../finstack-quant/econ/tests/choice.rs) exercise all five links and the average, mean
and specified-profile conventions. The [Python](../../python/test_econ.py) and
[WASM](../../wasm/econ.test.mjs) goldens also cover the six package
references, including both specification tests. The shared
browser case covers binary logit and absent-category rejection. The full
six-case browser replay and live Julia comparisons remain unverified.
