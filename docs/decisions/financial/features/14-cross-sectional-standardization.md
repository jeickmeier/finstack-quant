# FEATURES-014: Cross-sectional centering, population and robust standardization

**Decision status:** Accepted 2026-11-17.

**Implementation status:** [Production code](../../../../finstack-quant/features/src/cross_sectional.rs). Partition transforms retain small deviations and check the final population score, MAD ratio or min–max distance.

**Validation status:** [Controls](../../../../finstack-quant/features/tests/features/cross_contract.rs) cover near-constant data, median ties and subnormal projections. See [verification and limits](README.md#verification).

**Audit date / revision:** 2026-11-05 / `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`. See [scope and source ledger](README.md).

## Accepted decision

1. Use equally weighted finite observations within each exact time or time-and-group partition and preserve missing rows. Demean subtracts the arithmetic mean in input units. Zscore divides centered values by population standard deviation. MinmaxScale maps the minimum and maximum to 0 and 1. Constant partitions, including singletons, give zero for all three.
2. RobustZscore uses the Type-7 median and median absolute deviation with the existing normal-consistency factor 0.6744897501960817. An eligible constant partition gives zero. When values vary but MAD is zero, return missing throughout that partition. [Shared statistics](04-scaled-statistics-and-quantiles.md).
3. Use checked scaled arithmetic to preserve small representable differences. Apply the whole-call numerical failure rule from [FEATURES-002](02-parameters-missing-and-failure.md).

For [2, 2, 2, 10], demeaning gives [−2, −2, −2, 6], min-max scaling gives [0, 0, 0, 1], and MAD is zero. All four robust scores are missing.

## Historical audit

The following observations and evidence describe the earlier audit. The current implementation and validation status appear above.

**Earlier implementation assessment.** Four transforms and exact partitioning are implemented. Varying zero-MAD partitions and checked arithmetic require reconciliation.

**Earlier validation.** An independent majority-flat example checked centering, min-max, and MAD. Rust fixtures were inspected. Zero-MAD and extreme-scale qualification remain pending.

## Observed scope and selection

`Zscore`, `Demean`, `RobustZscore` and `MinmaxScale` accept no parameters. They operate independently on finite values in each exact time partition or grouped `(time_key,group)` partition, with missing rows excluded and preserved as None. There is no weighting, minimum population size, sector inference or financial-unit conversion.

## Ordered variants

- **Population z-score:** use [scaled centered values](04-scaled-statistics-and-quantiles.md), calculate their population SD (denominator n), and divide each centered value by that SD. If SD<=0 emit 0 for every finite row. Singleton partitions therefore emit 0. The output is dimensionless and differs from the sample denominator used by rolling z-score.
- **Demean:** compute scaled Kahan raw mean, then emit raw `x-mean`. Output retains input units. Finite raw values can still have an unrepresentable centered difference; final validation rejects it.
- **Robust z-score:** scale the sample by max(max_abs, f64::MIN_POSITIVE), sort, and calculate Type-7 median c. Sort absolute deviations from c, take their Type-7 median MAD, and emit `0.6744897501960817*(x/scale-c)/MAD`. If MAD<=0 emit 0 for *all* finite rows, including outliers in a majority-flat sample. The normal-consistency constant is not a claim that the sample is normally distributed.
- **Min-max:** divide values by max_abs (use scale 1 for all-zero input), find normalized minimum/maximum, and emit `(x/scale-min)/(max-min)`. A nonpositive range gives 0. Otherwise output is dimensionless in [0,1] up to floating arithmetic.

All-empty finite partitions leave missing outputs. Each transform is recomputed independently; population z-score and robust z-score do not carry state. Robust-zero-MAD behavior differs deliberately in code from Hampel's replacement rule in [FEATURES-022](22-hampel-filter.md); one must not infer a shared zero-MAD policy from their shared constant.

## Rationale and alternatives

The source documents population normalization and MAD normal-consistency scaling; comments explain scale stability. Proposed rationale is comparable cross-sectional signals, but no adoption rationale for population rather than sample dispersion or all-zero robust results was found. Alternatives include sample z-scores, zero-MAD missing/errors, or preserving the sign of zero-MAD outliers. They require explicit decisions.

## Evidence

- Owning [cross-sectional helpers](../../../../finstack-quant/features/src/cross_sectional.rs): `zscore`, `demean`, `robust_zscore`, `minmax_scale`; shared constants/statistics in [types](../../../../finstack-quant/features/src/types.rs).
- Inspected [transform tests](../../../../finstack-quant/features/tests/features/transforms.rs): tied sample [1,2,2,4] has specified robust scores and min-max results; singleton and grouped population z-scores are checked. These small numerical fixtures use 1e-12 absolute tolerance.
- Inspected [audit regressions](../../../../finstack-quant/features/tests/features/audit_regressions.rs): dimensionless unit sweeps and opposite-sign 1e308 z-score avoid raw-scale overflow. Same-method comparisons cannot certify independent accuracy.

See the [baseline review](README.md#baseline-review) and [Features register](../FOLLOW_UPS.md#features).
