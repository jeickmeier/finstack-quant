# Stage 8.1 · Regression and distribution diagnostics

The [Rust integration tests](../diagnostics.rs) contain fixed fixtures.
The independent values below were prepared offline with statsmodels 0.15.0,
SciPy 1.18.1, NumPy 2.5.5, arch 9.0.0 and R 4.6.1. No reference calculation
runs during the tests. Use absolute tolerances of 2e−12 for these
well-conditioned small designs and 2e−11 for the cubic RESET projection
and fitted Weibull AD, which introduces a root solve. Counts, selected
laws, degrees of freedom and rejected specifications are discrete checks.

## Aligned mean and variance tests

Take consecutive responses [2, −1, 4, 0.5, 3, 2.5, 7, 3.8, 8, 6, 9, 14],
an intercept and the integers 1 through 12 as a slope. The nested alternative
adds the column [1, 1, 0, 1, 0, 1, 0, 1, 0, 1, 1, 1] to those exact rows.
All OLS fits use unit weights and an unrestricted Gaussian variance.
The score test uses the restricted variance with divisor N. Use the
[statsmodels regression diagnostics](https://www.statsmodels.org/stable/diagnostic.html)
and model comparison methods, plus statsmodels OLS and N R² on absolute
and log squared innovations for Glejser and Harvey. The latter requires
every residual to be distinguishable from zero. OLS auxiliary designs
must have full rank, including all interactions and squares for White.

| Reference call or regression | Statistic | Reference law |
|---|---:|---|
| linear_reset, highest power 3 | 1.8030472876470567 | F(2,8) |
| compare_lr_test | 1.8141722134256284 | χ²(1) |
| compare_lm_test | 1.6836952197647095 | χ²(1) |
| het_white | 3.3040557272612467 | χ²(2) |
| het_breuschpagan, studentized | 0.442219630444296 | χ²(1) |
| Glejser | 0.001915905771260551 | χ²(1) |
| Harvey | 0.3500021518617009 | χ²(1) |
| acorr_breusch_godfrey, two zero-padded lags | 3.5321094230938113 | χ²(2) |
| durbin_watson | 2.451532163355635 | Descriptive |
| het_arch, two lags, ddof 1, ten rows | 4.02159804578692 | χ²(2) |
| acorr_ljungbox, Box–Pierce, three lags, model_df 1 | 3.7948889494796783 | χ²(2) |
| acorr_ljungbox, Ljung–Box, three lags, model_df 1 | 5.160586050998491 | χ²(2) |

An additional White comparison uses all 32 rows of R datasets::mtcars in
original order, with mpg as the response and wt as the slope. In the
[published lmtest::bptest example](https://yongy-github.github.io/econometrics/assumptions.html)
the studentized test on wt and its square reports 1.3663 with df 2 and
probability 0.505. Allow half the final printed unit. Independent R 4.6.1
lm fits, followed by pchisq on the auxiliary N R², give 1.36629669494839
and 0.505024494221461 for comparison to 2e−12.

For the raw responses, [BDS](https://www.statsmodels.org/stable/generated/statsmodels.tsa.stattools.bds.html)
at dimension 3 and strict radius 4 gives z = 3.3863164622203272 and
two-sided probability 0.0007083764318537468. There are ten complete
embeddings. The raw Durbin–Watson example [1, −1, 1, −1] has difference
energy 12 and level energy 4, giving exactly 3.

The joint sign-bias regression uses squared standardized innovations
against an intercept, lagged negative indicator, lagged negative part
and lagged positive part. For [−2, 1, 4, −0.5, 3, 2.5, −7, 3.8, 8, −6, 9, −14]
the eleven-row statsmodels regression gives N R² = 5.196658832370501
against χ²(3). For [the first arch reference](../../../../goldens/data/econ/volatility.json), arch
GARCH.compute_variance with the saved constant mean, Gaussian parameters
and sample-variance initialization followed by statsmodels OLS gives
2.8045644216130525 on 399 rows. Allow 1e−3 for the propagation of the
reference fit's 1e−4 coefficient uncertainty through the variance recursion.

## Normality

Use two columns in order, the integers 1 through 12 and the responses above.
An initial offline conversion from R's sample standard deviation to
population units inverted the scale ratio. The reference now centers each
column and divides directly by the root mean squared deviation. Both
second moments were checked to be one. R used an eigendecomposition
of the correlation matrix and SciPy used zscore with ddof 0 followed by
fractional_matrix_power with exponent −0.5. SciPy jarque_bera gives
0.7402806983226562 and 0.9834127775181275. The sum after whitening
is 1.701397528506264 and the [Doornik–Hansen transformations, appendix
equations 1–2](https://www.doornik.com/research/normal2.pdf#page=7) give
2.8449668703119184 in R. SciPy skewtest confirmed the transformed skewness
scores −0.86632299338 and 1.33285638873. Both joint references are χ²(4). For a single column
of integers −5 through 5, the population-moment Jarque–Bera value is
0.6821833333333333.

Independent R matrix inversion of the population covariance and pairwise
Mahalanobis inner products give Mardia skewness times N/6 of
1.7581593404036902 and standardized Mardia kurtosis of −0.7539087090271064.
For Henze–Zirkler use squared bandwidth 0.5 × [N(2p+1)/4]^(2/(p+4))
and distances from the diagonal and off-diagonal inner products.
R gives 0.27547190451695025 and the moment-matched lognormal upper tail
is 0.6660118991219731. No small-sample calibration is asserted.

## Continuous marginal laws

The sample is [0.1, 0.5, 1, 2, 3]. The first numerical column uses
[SciPy cramervonmises](https://docs.scipy.org/doc/scipy/reference/generated/scipy.stats.cramervonmises.html)
with fixed parameters. The final two columns use R CDFs with moment
estimates, unadjusted Anderson–Darling and centered Cramér–von Mises
(Watson). R solved the Weibull coefficient of variation with uniroot on
shape in [0.5, 3]. Estimated variance has divisor N except for normal
Lilliefors, which uses N−1.

| Family and fixed parameters | Fixed CvM | Fitted AD | Fitted Watson |
|---|---:|---:|---:|
| Normal mean 0.2, SD 1.2 | 0.36420152285654683 | 0.2699305970880159 | 0.040097899546188365 |
| Exponential mean 1 | 0.07251823436870733 | 0.1797533216738234 | 0.023182176809242887 |
| Logistic location 0.5, scale 1 | 0.1768586655576778 | 0.3247448864181912 | 0.04908299568061754 |
| Gumbel maxima location 0.3, scale 2 | 0.09983707053833207 | 0.23539395876439606 | 0.03491094955315819 |
| Gamma shape 1.3, scale 0.7 | 0.09587560964921046 | 0.36424028485597493 | 0.03776250209743581 |
| Weibull shape 2.1, scale 1 | 0.14299072092264142 | 0.28830671557344445 | 0.03327958951895285 |
| Chi-squared df 3.5 | 0.4945943954636948 | 0.26329939095134947 | 0.026290544567555252 |

Specified continuous nulls simulate independent probability integral
transforms. Fitted nulls simulate in canonical location and scale units
and estimate all free parameters again. Both paths use inclusive
upper tails and the plus-one correction. With exponential mean fixed at 1,
SciPy's exact two-sided KS test gives 0.2646647167633873 and probability
0.7964724095540473. Statsmodels Lilliefors gives 0.2070789676428626 for
normal and 0.18022511689974652 for exponential. Independent R simulation
with set.seed(101), 100,000 normal then 100,000 exponential samples of
length five and refitting each sample gave 0.71405 and 0.96659 respectively.
For 9,999 PCG simulations at seed 5, the probability tolerances are 0.025
against exact KS and 0.03 against the independent refitted runs. They
cover at least six Monte Carlo standard errors on these three cases.

Independent R draws at set.seed(501) use the estimated location and
scale in sample units. Re-estimate the parameters on 20,000 samples of
size five per family in table order. R's Gumbel simulation subtracts the
scaled logarithm of a standard exponential from the fitted location.
With 1,999 independent PCG replicates per test at seed 5, an absolute
tolerance of 0.071 covers six combined binomial standard errors at
the largest possible variance plus the one-draw correction.

| Fitted family | AD upper tail | Watson upper tail |
|---|---:|---:|
| Normal | 0.73850 | 0.71625 |
| Exponential | 0.98695 | 0.98465 |
| Logistic | 0.67410 | 0.61755 |
| Gumbel | 0.91030 | 0.85735 |
| Gamma | 0.57985 | 0.79105 |
| Weibull | 0.69975 | 0.83655 |
| Chi-squared | 0.92735 | 0.97440 |

The normality and regression reference laws are nominal. Fixed-parameter
Lilliefors and fitted Lilliefors outside normal and exponential are unsupported.
The lmtest comparison uses the published output because the package was
unavailable locally.
