# Stage 8.1 custom covariance evidence · 2026-12-29

Quant 0.11.0 development. D001 and E107, fit-local callback case,
against the 6df1a43128650bef96b84d5391a6262bd93b30b9 scope index.

For the two-row constant-only host example, responses 0 and 2 have mean
1, residuals −1 and 1, and influence rows −0.5 and 0.5. The supplied HC0
variance is 0.5. Residual degrees of freedom equal one. Group identifiers
are strings to retain adjacent integers above 2^53 exactly. No pooling,
missing-value exclusion, scaling of callback returns or degrees-of-freedom
correction occurs in the engine.

The independent weighted sample below uses R stats 4.6.1 and its QR
factorization. It has positive residual degrees of freedom, small design
condition number and no uncertain exclusion decisions. Compare coefficients,
scores and errors to 1e−12 absolute to cover factorization roundoff.
The ordinary and weighted designs supply fixed covariance matrices
prepared outside the test.

```r
f <- lm(c(1,2,1,4) ~ c(0,1,2,3), weights=c(1,2,3,4))
scores <- (model.matrix(f) * (weights(f)*residuals(f))) %*% summary(f)$cov.unscaled
coef(f)
scores
crossprod(scores)
sqrt(diag(crossprod(scores)))
```

The fitted coefficients are (0.4, 1). Scores in intercept, slope order
are (0.30, −0.12), (0.36, −0.12), (−0.42, 0) and (−0.24, 0.24).
The HC0 matrix has diagonal (0.4536, 0.0864) and off-diagonal −0.1368.
The corresponding standard errors are 0.6734983296193093 and 0.2939387691339814.

Rust cases in ../custom.rs exercise the fitted input, exact return, grouping
validation, rank failure, reordered axes, malformed dimensions, NaN,
asymmetry, indefiniteness, semidefinite support and propagation of callbacks
that return errors. The installed extension
(`finstack-quant-py/tests/test_econ_callbacks.py`) and Node WASM facade
(`finstack-quant-wasm/tests/facade/econ_callbacks.test.mjs`) passed the
constant-only case with large identifiers, isolated reentrant callbacks,
original exception identity, malformed results and asynchronous rejection.
The nested estimator supplies the independently known HC1 variance of 1.
The pinned Julia runtime was unavailable locally. This evidence covers the
custom estimator contract only.
