# ECON-030 · Performance hypothesis tests

**Decision status** — Draft, acceptance pending.

**Implementation** — [Custom metric](../../../../finstack-quant/econ/src/series/metric.rs)
and [Sharpe comparison](../../../../finstack-quant/econ/src/series/sharpe.rs).

## Choosing the hypothesis

For a scalar metric M, test M(A) against a fixed target or M(A) − M(B)
against a prespecified difference. Zero denotes equality for a pair.
Both series must represent the same consecutive periods in the same order.
The caller supplies the metric, its units and any annualization. The
[volatility example](../../../../finstack-quant/econ/README.md#test-a-performance-metric)
uses the existing Analytics implementation. The interval covers the
estimated quantity in those units, without subtracting the null.

## Circular block bootstrap

1. Compute the observed statistic T. Sample a uniform starting row with
   replacement for each [circular block](../../../REFERENCES.md#econ-metric-test).
   Use a PCG stream with the supplied seed and stream zero. Wrap at N,
   truncate the last block at N total observations and use identical
   indices for both series. Block length ranges from one to floor(N/2).
2. Evaluate the same metric on each full sampled series, then subtract
   for a pair. Each draw gives an error e = T* − T. The standard error
   is the sample standard deviation of the B errors.
3. Against the target t, report (1 + count of |e| ≥ |T − t|)/(B + 1).
   Include numerical ties within 8ε times the larger of |T| and |T − t|.
   This is a two-sided bootstrap approximation. The added count prevents a
   simulated probability of zero.
4. At coverage c, use the ceil(c(B + 1))th smallest absolute error as the
   radius around T. Require B ≥ 2 and 0 < c ≤ B/(B + 1). Defaults are
   999 draws, 95% coverage and a zero target. Preserve the function and
   settings when replaying a result.

For example, the sum of [0, 1, 2, 3, 4] is 10. With seed 42, blocks of
two and nine draws, five absolute errors reach the distance to 7. The
reported probability is 6/10. The eighth absolute error is 6, giving
the 75% interval [4, 16].

Use a deterministic finite-valued metric on stationary, weakly dependent
observations. Choose blocks that capture relevant serial dependence.
Length one assumes independent rows. Validity depends on the statistic
and the sampling process. Extremes such as maximum drawdown, near-zero
denominators or structural breaks require separate assessment. Callback
errors or nonfinite values abort the test. No draws are discarded.
The routine rejects variation indistinguishable from rounding error
and caps observation visits at one billion per series.

## Paired Sharpe inference

The [dedicated Sharpe test](../../../REFERENCES.md#econ-sharpe-test)
uses an analytic standard error for the difference of two sample ratios.
Inputs are matched per-period excess returns. For each strategy let μ be
the mean, σ the population standard deviation on the sample, θ = μ/σ and
z = (r − μ)/σ. The influence score is z − θ(z² − 1)/2.

For P periods per year set f = sqrt(P(N − 1)/N). This converts fθ to the
annualized ratio using sample standard deviation. Apply [Bartlett
HAC](17-correlogram.md) to the paired difference of scores with the
specified maximum lag. If V is this long-run variance, report standard
error f sqrt(V/N). Divide the difference by this standard error and use
a two-sided standard normal reference and pointwise normal interval.
The lag window adjusts the uncertainty. The reported ratios retain
square-root annualization even for serially correlated returns.

Require finite fourth moments, joint stationarity and weak dependence.
Small samples can overreject. Constant returns or a degenerate comparison
such as identical return paths do not identify a test statistic.

## Evidence

The [metric tests](../../../../finstack-quant/econ/tests/series/metric.rs)
check the hand calculation, paired volatility, wrapping and failures.
The [Sharpe checks](../../../../finstack-quant/econ/tests/series/sharpe.rs)
compare with a four-moment NumPy calculation at bandwidths zero and two,
with absolute tolerance 1e−13. These checks establish arithmetic on the
fixtures. They do not establish coverage for every user-defined metric.
