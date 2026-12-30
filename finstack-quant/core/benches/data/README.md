# Core benchmark reference values

Criterion reads these static inputs and independent controls before timing the production operation.
The tables and the corresponding scalar constants were prepared offline with Python Decimal
at 40 digits, QuantLib 1.43, NumPy 2.5.1 and pandas 3.0.5.
A change to a control requires a new independent calculation under [ADR 0039](../../../../docs/decisions/standards/0039-behavior-and-invariant-tests.md).

| Workload | Independent basis |
| --- | --- |
| Discount, projection, price and CPI | Half-year inputs carry continuous rates of 4% or 3%, WTI starting at 75 with an annual increase of 0.8, and CPI starting at 300 with 2.5% effective annual growth. The query tables use NumPy linear interpolation, exponentials and cubic Bernstein polynomials with monotone Hermite slopes. |
| Curve and context risk | The 10 bp key-rate shock peaks at 5 years between zero weights at 2 and 7 years. Parallel rates, constant hazard survival and parametric yields use analytic values. Context controls retain exact binary64 bits for unchanged pillars, volatility and series shocks. |
| NPV, IRR and rate conversions | ACT/365F 91-day coupon streams use 5% effective yield or split Simpson integration of the Hagan–West piecewise quadratic instantaneous forward. Decimal Newton solutions cover dated and periodic cashflows. Regular par coupons were independently annualized. Equivalent growth over the quoted term gives simple, periodic and continuous rates. |
| Linear and nonlinear systems | The input vectors for the nonlinear least squares benchmark are separate from the solution controls. NumPy least squares recovered the transformed parameters, with the positive quadratic inverse and complex-step derivatives at 0.01. |
| Schedules and year fractions | Gregorian month grids and QuantLib NYSE, Federal Reserve, TARGET, London and Japan calendars. Business-day intervals exclude the end date. IMM uses third Wednesdays or contractual CDS twentieths. The 2151 rule projections supplement weekday holidays with unshifted weekend dates on TARGET and USNY. |
| Statistical workloads | NumPy PCG64 with the benchmark seed and stream, O’Neill sequence initialization and Box–Muller draws. Controls use math.fsum, NumPy sample covariance, R7 quantiles, a fractional lower 5% tail, pandas Fisher skewness and excess kurtosis, and NumPy SVD regression. Price grids use separate inputs, with log returns and 252-day OHLC variance estimates computed offline. |
| Center and scale | Each repeated triple contains its two endpoints and their exact midpoint. The endpoint closest to zero is the origin for one-sided samples. Spans of 4 and two subnormal units give binary exponents 3 and −1072 respectively, so the centered endpoints are ±¼. Opposite maximum finite endpoints use zero as origin and exponent 1024, giving positive endpoint coordinate 1 − 2⁻⁵³. |
| Money and FX | Decimal totals and USD hub conversion using 1.10 USD per EUR and 1.27 USD per GBP. |
| Distribution functions and quadrature | Python NormalDist, erf, erfc and lgamma, 80-point Legendre integration of the Student density, NumPy hermgauss and leggauss nodes and weights. Damped integrals use the real and imaginary parts of the complex exponential antiderivative. |
| Canonical JSON | The 20 input curves use 40 half-year pillars at continuously compounded rates from 3% to 3.95%. Python compact sorted JSON and hashlib SHA-256 with the c1 prefix give the exact v1 byte lengths and digests. |
| Binomial probabilities | Exact integer combinations and 100-digit Decimal powers of the input binary64 probability give every cell. The worksheet checks total probability, mean and variance before rounding. The relative bound is 1e-12 with a scale floor of 1e-300 for subnormal tails. |
| Expressions | NumPy evaluated each column in binary64 order, covering both branches and 26 NaN positions per missing-data case. Decimal supplied transcendental values and midpoint-away-from-zero rounding. Signed zero and the arithmetic chain have exact bit checks. |
| Correlated shocks | NumPy Cholesky used the original order for the 50% equicorrelation matrix and reverse variance order for the scaled covariance matrix. A second binary64 calculation in that fixed order checked the factors and supplied exact sequential shock totals. |
| Matrix operations | NumPy LAPACK supplied Cholesky factors, solves and eigenpairs. Pivot order follows independent conditional variance calculations. Both eigenvector orientations are listed because the sign is arbitrary. The nearest-correlation controls use Newton iteration on the diagonal dual variables. The 1e-9 entry bound covers the benchmark’s 1e-12 relative matrix stopping criterion. Ledoit–Wolf controls use the demeaned 252-day panel and the fourth moment of row lengths. |
| Sobol normals | The [Joe–Kuo table](../../tests/data/sobol_joe_kuo_d2_40.txt) supplied the parameters for 32 coordinates in natural binary index order. Direct bit expansion and scalar prefix permutation with seed 42 gave the raw and scrambled midpoint probabilities. Python NormalDist supplied all 1,024 rows. The 1e-13 absolute bound covers inverse-normal rounding while batch and scalar calls must agree bitwise. |
| Exchange holidays | QuantLib ASX, NYSE, Japan and SSE supplied 2025 weekday closures. The [Japan public holiday list](../../tests/dates/fixtures/japan_public_holidays.csv) and Shanghai festival periods also identify holidays on weekends. BSE uses the [2025 equity calendar](https://www.bseindia.com/markets/MarketInfo/DispNewNoticesCirculars.aspx?page=20241213-30) and [February budget session](https://www.bseindices.com/Downloads/MediaRelease/Special_Trading_Session_for_BSE_Indices_20252001.pdf). |

Dates, counts, schema digests, exact decimal amounts and binary representation checks
are exact. The per-case bounds allow binary64 evaluation order and accumulation.
The curve tolerance is 2e-13 relative with a unit scale floor. Rate conversions allow
1e-12 absolute, root finding 1e-9 and least squares parameters 1e-8.
The existing NPV scales are 1e-7 for money and 1e-9 for unrounded amounts.
Quadrature bounds reflect the order and convergence of the selected rule.
