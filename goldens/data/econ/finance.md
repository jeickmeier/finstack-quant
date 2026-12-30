# Financial inference qualification

The [reference generator](finance.py) builds three synthetic level series
from two independent walks and a stationary spread. It uses statsmodels
0.15.0 and SciPy 1.18.1 for the following checks on the same observations.

- Use three lags in the Johansen levels VAR, two augmenting lags in
  Engle–Granger and four Bartlett lags in the KPSS test of the known spread.
- Regress changes on two factors and an intercept. Test zero intercept and
  a first loading of two with a three-lag uncorrected HAC sandwich. Check
  the Chow split after 25 rows, residual CUSUM and three-lag ARCH LM.
- Adjust five probabilities using Holm, Bonferroni and both false discovery
  rate corrections. These probabilities share data and test dependence
  assumptions must be assessed separately in practical applications.
- Check signed VaR −6.5 and ES −10.5 at 80% confidence. Compare coverage
  and independence with SciPy likelihood ratios and joint tail calibration
  with a two-lag Bartlett matrix of uncentered scores.

Regenerate the [fixture](finance.json) with
`uv run --no-project --script goldens/data/econ/finance.py`.
The Rust checks read the stored values and use the combined tolerance
`1e-10 + 1e-8 × abs(reference)`. Neither Python nor R is needed at test time.

## Repeated samples

The [Rust experiments](../../../finstack-quant/econ/tests/qualification.rs) use independent PCG streams for
repeated samples. The following acceptance criteria were selected before
running the simulations. They check the stated synthetic designs and do
not establish error control for all portfolio statistics or market regimes.

| Experiment | Samples × rows | Null and alternative | Acceptance |
|---|---:|---|---|
| Common-date bootstrap, seed 61001 | 600 × 240 | Two excess means share a benchmark. All three returns are independent standard Gaussian. Compare a joint zero null and a false −0.5 null for the first mean. Use 399 draws of single dates. | 5% family-wise error, 95% simultaneous coverage, ≥90% power |
| Bartlett HAC, seed 61002 | 800 × 720 | Intercept of a Gaussian MA(1) with lag coefficient 0.6. Compare a zero mean with a 0.35 shift, using 10 lags. | 5% Wald size, 95% coverage, ≥90% power. Mean standard error within 10% of the exact sampling SD. |
| Persistence, seed 61003 | 800 × 400 | Gaussian white noise versus its cumulative sum. Test the unit root with DF and variance ratio at two periods, and stationarity with level KPSS at four lags. | 5% size, ≥90% power |
| Tail calibration, seed 61004 | 800 × 1000 | Uniform returns on [−1,1] at 80% confidence imply VaR −0.6 and ES −0.8. Challenge each test with undercoverage, clustered exceptions or ES −0.7 at the true VaR. | 5% size, ≥90% power |
| AR(1) grid inversion, seed 61005 | 200 × 96 | Gaussian shocks and a zero starting level with persistence 0.5 or 0.98. Use 99 draws per grid point. | 95% half-life coverage in both designs |

For nominal 5% size and 95% coverage, allow four binomial Monte Carlo
standard errors plus one percentage point for approximation error. Count
every path, including an empty nonexplosive confidence set as a miss.
Fail on any numerical error or missing statistic. The power floors are absolute.
The half-life experiment runs separately in the slow profile.

The seeded run with `path_stream` selectors covered 192 of 200 true
half-lives at persistence 0.5 and 194 of 200 at 0.98. With 200 samples the Monte Carlo standard
error at nominal 95% coverage is about 1.54 percentage points. The
experiment checks for large distortions near a unit root.

```sh
mise run rust-test-filter -- finstack-quant-econ qualification
mise run rust-test-filter -- finstack-quant-econ qualification --slow
```
