# Stage 12 reference calculations on fixed statistical and linear-algebra inputs.
# structural_r.md gives the independently prepared systems and their units.
check <- function(actual, expected) {
  stopifnot(
    length(actual) == length(expected), all(is.finite(actual)),
    max(abs(actual - expected)) <= 1e-12
  )
}
check(stats::filter(c(0.3, 0, 0), 0.8, method = "recursive"), c(0.3, 0.24, 0.192))
check(stats::ARMAacf(ar = 0.8, lag.max = 2), c(1, 0.8, 0.64))
check(stats::ARMAacf(ma = 2, lag.max = 1), c(1, 0.4))
check(stats::ARMAtoMA(ar = 0.8, ma = -1, lag.max = 2), c(-0.2, -0.16))
check(solve(matrix(0.36), 0.09), 0.25)
# Lender equations under full repayment at both debt choices.
check(solve(diag(c(1.04, 1.04)), c(1, 1)), c(0.9615384615384616, 0.9615384615384616))
# Risk-neutral one-period claims with low-state default and 20% recovery.
check(solve(diag(c(1.04, 1.04)), c(0.36, 0.76)), c(0.3461538461538462, 0.7307692307692307))
# Stationary cohort and state flows include the unit-mass equation.
check(qr.solve(rbind(c(-0.5, 1), c(1, 1)), c(0, 1)), c(0.6666666666666666, 0.3333333333333333))
check(sort(eigen(rbind(c(1, -1), c(-1.5, 0.5)), only.values = TRUE)$values), c(-0.5, 2))
check(
  qr.solve(rbind(c(-2, 1), c(2, -1), c(1, 1)), c(0, 0, 1)),
  c(0.3333333333333333, 0.6666666666666666)
)
# Implicit HJB block at the binding liquid constraint during a 20% shock.
check(
  solve(rbind(c(5, -2), c(-1, 4)), c(0.1823215567939546, 0.1823215567939546)),
  c(0.06077385226465153, 0.06077385226465153)
)
source("finstack-quant/econ/tests/reference/perturb.R", local = TRUE)
message("Stage 12 passed eleven independent controls and the perturbation study with ", R.version.string)
