# Environmental accounts and change attribution

The checks in `tests/macro_econ/footprint.rs` use fixed values from an offline
base R 4.6.1 calculation using `solve` and matrix products. They require no
external data or runtime reference package. Absolute tolerance 1e-11 allows
for last-place variation in the dense solve and differences of polar paths
on a scale below 150.

## Physical accounting conventions

The [pymrio equations](https://pymrio.readthedocs.io/en/latest/math.html)
define production stressors F, output-normalized intensities S, Leontief
requirements L, footprint multipliers M = SL and direct final-use stressors
F_Y. For each indicator, the two reported ways to allocate embodied flows
are diag(S)LY by producer and diag(M)Y by purchased product. Column totals
agree. Territorial production excludes F_Y in F and includes it once in
regional totals. The final consumer account adds F_Y once, outside the
production chain. A demand shock changes production only. Negative physical
flows denote removals. A zero-spending final use retains its physical flows
with no direct intensity.

The synthetic 2020 annual table in million CAD at basic prices has supplier
rows (A goods, B services) and household columns (A, B). Intermediate rows
are (20, 5), (20, 0), final rows (70, 5), (10, 20) and output (100, 50).
The exact inverse has rows (1, 0.1), (0.2, 0.8) divided by 0.78. Production
of (10, 10) tonnes CO2 and household emissions (1, 1) imply consumption
(15.74358974358974, 6.256410256410257) and total 22. Increasing A's domestic
goods purchases by 7.8 adds (1, 0.4) tonnes across producers. The same
shock adds 0.38 cubic metres of net water for production (5, −3) and direct
use (0, 2). Pooling both regions and industries gives a single activity with
output 150, intermediate sales 45, final sales 105 and production 20. Its
multiplier is 20/105, so the pooled shock adds 1.485714285714286 tonnes.

## Two-period controls

In the original label order, 2021 intermediate rows are (10, 10), (15, 5),
final rows (80, 10), (15, 25), gross outputs (110, 60), production emissions
(22, 6) and household emissions (2, 4). The test supplies both axes in
reverse order. Output-normalized production intensities change from
(0.1, 0.2) to (0.2, 0.1). The total changes by use are
(7.994728013419603, 4.005271986580398), including (1, 3) directly.

For the [Dietzenbacher and Los polar paths](https://research.rug.nl/en/publications/structural-decomposition-techniques-sense-and-sensitivity/),
the independent calculation averaged two matrix products per factor. Each
had the factor's later-minus-earlier difference in its position. One had
all preceding factors at later values and all following factors at earlier
values, the other exchanged the two periods. With (S, L, Y) the global
effects are (5, −2.024682482626407, 5.024682482626408). The split case
replaces Y by its column-normalized product mix, the diagonal matrix of
destination expenditure shares, and total spending times the identity.
The corresponding demand effects are −0.01952012264666105,
−0.02905746798700570 and 5.073260073260073 tonnes. No direct flows enter
these embodied effects.

## Boundary cases

Combining regions alone keeps the two production industries, sums their
household destinations and leaves their production and impact totals
unchanged. Assigning all final sales to A with the original two regions
leaves B's one direct unit and gives A the twenty production units plus
one direct unit. With B production inactive, A has self-purchases 20,
output 100 and final sales (70, 10). The production footprint intensity
per final monetary unit is 10/80. Both households still have one direct
unit, giving consumer accounts (9.75, 2.25).

## Independent package replay · 29 December 2026

Run the [pymrio controls](pymrio_check.py) from the workspace root.

```sh
uv run --no-project --with pymrio==0.8.0 python finstack-quant/econ/tests/reference/pymrio_check.py
```

All seven comparisons passed. Output and bilateral trade are exact.
Technical coefficients, production intensities, multipliers, embodied
household demand and the extra order use absolute tolerance 1e−12.
The package's `calc_e` reports production emissions embodied in purchases,
14.74358974358974 and 5.256410256410257 tonnes. The consumption totals
above additionally include each household's direct tonne.
