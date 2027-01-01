# Two USD corporate bond cross-sections

The [USD spread profile](../../../../finstack-quant/curve_fit/examples/usd_spreads.json)
is sensitive to support in two samples from Seminario's Peru corporate
bond table. Classification follows the publisher, without a separate
private-issuer or country-of-risk screen. A five-row
minimum left **only the BBB cohort** with the three knots needed to fit.
Losing two bonds could remove that curve altogether. These measurements
describe support and sensitivity in the two samples. They do not establish
that the profile or its illustrative penalties are calibrated to a portfolio.

## Reproduction

Use the PDF text layer on page 4 of Seminario SAB's [1 August 2025](https://www.seminariosab.com.pe/files/2025/RENTA%20VARIABLE/ANALISIS%20DE%20MERCADO/RESUMEN%20DEL%20MERCADO/Informe%20Diario%2001-08-25.pdf#page=4)
and [12 August 2025](https://www.seminariosab.com.pe/files/2025/RENTA%20VARIABLE/ANALISIS%20DE%20MERCADO/RESUMEN%20DEL%20MERCADO/Informe%20Diario%2012-08-25.pdf#page=4) reports. The tables
attribute the observations to Bloomberg and Seminario. The observations are
not distributed here. Keep each date separate and preserve printed order.

- Use the publisher's corporate classification across the investment-grade
  and high-yield sections, all sectors, seniorities and ownership types. Use the instrument's Fitch grade, removing a trailing
  plus or minus. Keep only grades declared by the profile. Do not fill a
  missing grade from another agency. This yields 35 and 34 observations
  respectively, including four BB and four B bonds each day. The second
  sample excludes the 2028 Hunt Oil bond, which was absent from the extracted
  table. No other date supplies an observation.
  Independent transcription caught two missing Fitch grades in an initial
  table extraction. Both reports rate COFIDE 5.95 due 2029 and MIVIVIENDA
  4.625 due 2027 BBB. They are rows five and six of each sample below.
  Both full samples and all deletion studies start from these corrected rows.
- Read amount outstanding in USD millions as the raw weight, modified
  duration in years as the coordinate, and the reported G-spread in bp as
  the response. Label the sample USD from the report's dollar column. The
  table does not provide a separate issue currency for verification on every
  row. For example, [Niagara Energy's financial statements](https://documents.bvl.com.pe/empresas/alertas/AnexosParte1.pdf#page=121)
  independently identify its 2034 issue as USD. A second spot check using
  [iShares CEMB holdings](https://www.ishares.com/us/products/239525/ishares-j-p-morgan-em-corporate-bond-etf/latest-holdings.csv)
  dated 30 December 2026 found USD for BCP 5.85 due 2029, Southern Copper
  7.50 due 2035 and 6.75 due 2040, and both Transmantaro bonds. The
  linked file rolls forward. No exchange rate, price, yield or maturity is
  used to infer a spread or duration.
- To check transcription, serialize UTF-8 CSV in order
  `rating,currency,weight,duration,spread`, with this header, LF including
  a final LF, no quotes, integer weights and spreads, and durations with
  two decimals. The SHA-256 digests are
  `a07ff54af02da05b4b81417e5b9b25262f53dd6490736cc30308b63cea9319db`
  and `0b85ba28190754a62a88622af3e6b2f9ea7673a6e8baed4bb755a3fe64747ed5`.
- After `mise run python-sync` and `mise run python-build`, read the
  profile JSON as a `finstack_quant.curve_fit.ModelSpec` and use
  `fit(spec, data)` on a pandas frame with float64 numeric columns.
  Read `get_diagnostics().cohorts` and `get_diagnostics().constraints`.
  For the removal study, run the identical specification once for each
  unordered pair of BBB rows omitted, keeping all other rows in order.
  For count sensitivity, vary only `min_count` on the full sample. For
  burn-in sensitivity, vary only `burn_in` on the full sample.

## Independent checks

R 4.6.1 `cut(right = FALSE)` at the fixed cell boundaries 0.75, 1.5, 2.5,
4, 6, 8.5, 12.5, 17.5 and 25, with open outer ends, gives the BBB cell counts
below. Both ranges exclude the 0.5-year candidate. No row reaches 12.5 years.

| Date | BBB rows | Range (years) | 0.5 | 1 | 2 | 3 | 5 | 7 | 10 |
| --- | ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 Aug | 27 | 0.63–12.27 | 1 | 0 | 8 | 3 | 7 | 5 | 3 |
| 12 Aug | 26 | 0.61–12.24 | 1 | 1 | 6 | 3 | 7 | 5 | 3 |

The five rows in the seven-year cell admit that knot exactly. A pair
touching the cell takes it away. Of 351 pairs on 1 August, 231 avoid it.
On 12 August, 210 of 325 pairs avoid it, but 15 of those pairs reduce
the two-year cell below five. Thus 120 and 130 omissions respectively
should leave too few knots. No pair moves either range end through a retained
candidate. BB and B lack three supported knots, and no adjacent rating
comparison can be enforced in this sample.

For a separate numerical check on the admitted BBB rows, SciPy 1.18.1
`gaussian_kde` with the amounts as weights supplied normalized mass and
effective sample size. Their product gives the fitting weights. In R 4.6.1,
`mgcv` 1.9-4 `smoothCon` with an unscaled `cr` penalty on 2, 5 and 7
and `magic` with curvature weight 5 supply a QR fit. A single currency
has zero offset. For the scale, replicate residuals by integer raw weight
and use `quantile(type = 1)` for the center and `mad(low = TRUE)` at that
center. Apply `MASS::psi.huber` (7.3-65) to obtain the weights of each of 20 adapting
solves. At the frozen threshold, separately minimize the squared norm of the
penalized Huber score by BFGS. Use the last adapting estimate to initialize
R's `optim`, with an analytic gradient using `psi.huber(deriv = 1)`,
`reltol = 1e-15`, `abstol = 1e-28` and `maxit = 1000`.
The largest absolute score entry in the two
solutions was below 3e-12. This uses the same written adaptation rule and
an independent basis, median, linear solver and final optimizer.

| Date | Kish size | Frozen MAD scale (bp) | Independent 2, 5, 7 year values (bp) | Least eigenvalue through burn-in |
| --- | ---: | ---: | --- | ---: |
| 1 Aug | 20.112920 | 19.386331 | 106.652644, 149.599321, 144.588480 | 0.066863 |
| 12 Aug | 19.971154 | 15.865853 | 96.669877, 128.817684, 126.180229 | 0.064651 |

Eigenvalues are for the penalized system scaled once at the initial diagonal,
using R's symmetric eigensolver on the squared-loss fit and each adapting
solve. Both samples lie well away from singularity. An eigenvalue and a
Cholesky pivot need not coincide.

## Production measurements

The public Rust and Python APIs read the [example specification](../../../../finstack-quant/curve_fit/examples/usd_spreads.json)
with SHA-256 `e0e4808ecdc503361459ddba379237b8e4084269c7424a3800ca039770cbb62b`.
The fit used the full profile, including all six grades and the five ladder
steps. On both dates AAA, AA and A returned `no_data`. BB and B returned
`unidentified` at the knot check. Every comparison was skipped because
one or both cohorts lacked a fit. Only BBB converged.

| Date | Updates | Frozen scale (bp) | Threshold (bp) | Minimum pivot | BBB USD predictions at 2, 5, 7 years (bp) |
| --- | ---: | ---: | ---: | ---: | --- |
| 1 Aug | 21 | 19.386331 | 26.074615 | 0.127899 | 106.652644, 149.599321, 144.588480 |
| 12 Aug | 21 | 15.865853 | 21.339573 | 0.122408 | 96.669877, 128.817684, 126.180229 |

Compared before rounding, the largest absolute difference from the
independent optimizer was 3.75e-8 bp on 1 August and 4.60e-7 bp on
12 August. The production fit stops on a relative coefficient change.
The independent optimizer targets the frozen score directly. These are
observed discrepancies, with no change to any test tolerance.

- Omitting each pair in turn left 231 and 195 converged BBB fits,
  respectively. Of the remaining cases, 120 and 115 retained only
  2 and 5 years. The last 15 on 12 August retained only 5 and 7.
  All 250 failures were at the knot check, matching the independent
  counts. None reached a pivot or iteration failure.
- Setting the minimum to three added three- and ten-year knots on both dates.
  Four left the same knots as five. Six and seven left too few knots on
  both dates. The full samples cannot determine an optimal minimum.
- At 0, 3 and 8 burn-in updates the frozen scales were 17.040907,
  18.999307 and 19.382603 bp on 1 August, and 16.656872, 15.286414
  and 15.867994 bp on 12 August. The 2 bp threshold floor never
  determined a reported threshold. Twenty updates moved each scale
  by under 0.004 bp relative to eight. Neither date tests the
  behavior of a binding floor, a near-singular system, the 400-update
  budget limit or a binding cross-rating order.

### How far the surviving curves moved

Repeat each pair deletion with a minimum of three as a sensitivity study.
For each converged fit, read the three USD predictions at 2, 5 and 7 years.
Measure the largest absolute change among these three relative to the
full sample of that date at the same count. These are descriptive movements
in bp. They do not measure pricing errors or the largest change over all
durations.

| Date | Minimum | Knots left (years) | Pairs | Median move | Largest move | Updates | Lowest pivot |
| --- | ---: | --- | ---: | ---: | ---: | --- | ---: |
| 1 Aug | 5 | 2, 5, 7 | 231 | 3.19 | 13.21 | 21–28 | 0.098060 |
| 12 Aug | 5 | 2, 5, 7 | 195 | 2.89 | 11.99 | 21–35 | 0.088879 |
| 1 Aug | 3 | 2, 3, 5, 7, 10 | 210 | 4.54 | 12.92 | 21–37 | 0.275730 |
| 1 Aug | 3 | 2, 3, 5, 7 | 66 | 2.57 | 6.70 | 21–22 | 0.086806 |
| 1 Aug | 3 | 2, 5, 7, 10 | 66 | 3.35 | 8.51 | 21–33 | 0.366228 |
| 1 Aug | 3 | 2, 5, 7 | 9 | 2.00 | 4.36 | 21 | 0.156611 |
| 12 Aug | 3 | 2, 3, 5, 7, 10 | 190 | 3.93 | 12.18 | 21–38 | 0.241322 |
| 12 Aug | 3 | 2, 3, 5, 7 | 63 | 3.12 | 7.65 | 21–35 | 0.076684 |
| 12 Aug | 3 | 2, 5, 7, 10 | 63 | 3.09 | 10.50 | 21–47 | 0.336233 |
| 12 Aug | 3 | 2, 5, 7 | 9 | 2.17 | 4.85 | 21–25 | 0.129201 |

With a minimum of three, all BBB fits survived. The three- and ten-year
knots dropped precisely when a pair touched their respective three-row
cells. Both dates saw their largest movement at this minimum when all
five knots remained. The effect of changing support cannot be isolated
from the effect of removing the bonds themselves.

The independent calculation above was repeated from the source rows for
both minima, including every pair deletion. The cut counts, restricted to
candidates within the remaining range, identified the same 1,106 admissible
BBB fits out of 1,356 including the four full-sample fits. Each admitted
sample used freshly normalized weights and a new `mgcv` basis at the
retained knots. The smallest scaled eigenvalue through adaptation was
0.044019. The largest absolute final score entry was 1.66e-11.
Across the 3,318 predictions, the largest absolute difference from the
independent optimizer was 2.77e-6 bp. It occurred on 12 August at a
minimum of three after removing the first and eleventh observations
of the extracted table. The fit took 47 updates. The measured separation
from the pivot cutoff of 1e-10 supports admission here, while leaving
the exact location of that cutoff untested by these data.
