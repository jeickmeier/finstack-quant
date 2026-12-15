# ECON-022 · Static principal components

**Decision status** — Draft, acceptance pending.

## Estimation and selection

Supply complete observation rows and unique ordered series names.
[Static PCA](../../../../finstack-quant/econ/src/series/pca.rs) subtracts training
means and optionally divides by training standard deviations with divisor
N − 1. Reject constant standardized columns and unresolved centering.
The thin SVD takes the transpose for wide matrices. Numerical rank uses
`8 ε max(N,p) σ₁` for N observations, p series and largest singular value σ₁.
Report retained eigenvalues `σ²/(N−1)` and shares of the full spectrum.

Select a positive component count within rank or the smallest count that
meets a cumulative share in (0,1]. A threshold of one retains the full
numerical rank. Reject splits of numerically tied eigenspaces. Use a
deterministic basis within a retained tie and orient the largest absolute
loading on each axis positively. Individual axes within a tied space lack
a unique statistical interpretation.

## Projection and verification

Freeze column names, means, scales and loadings at training. Project a new
row by applying that transform and multiplying by the retained loadings.
Reconstruction reverses the rotation and restores input units. Training
residuals are observed minus reconstructed levels. Holdout rows must
never enter the training transform.

Compare projections and reconstructions to [R prcomp](../../../REFERENCES.md#econ-pca)
on [four reference designs](../../../../finstack-quant/econ/tests/golden/pca.R).
Use subspaces for ties. Test the rank-one spectrum, wide and tall matrices,
out-of-sample projection and malformed stored results.
