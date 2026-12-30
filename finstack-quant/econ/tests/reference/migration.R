# Rscript finstack-quant/econ/tests/reference/migration.R
# Independent references for migration/ordered.rs including quarterly compounding.
library(MASS)
options(digits = 16)
print(packageVersion("MASS"))
d <- expand.grid(end = ordered(0:2), stress = c(-1, 1), start = 0:2)
d$n <- c(6, 3, 1, 4, 4, 2, 3, 5, 2, 2, 4, 4, 2, 3, 5, 1, 2, 7)
model <- polr(end ~ start + stress, d, weights = n, method = "probit",
              control = list(reltol = 1e-14, maxit = 1000))
stopifnot(model$convergence == 0)
print(coef(model))
print(model$zeta)
print(logLik(model))
p <- diag(4)
for (j in 1:2) {
  pred <- predict(model, data.frame(start=0:2, stress=c(-1,1)[j]), type="probs")
  h <- c(.1, .2)[j]
  p <- p %*% rbind(cbind((1-h)*pred,h),c(0,0,0,1))
  print(p)
}
# Cluster influence sums for row-weighted multiclass Brier score.
probs <- rbind(c(.6,.3,.1),c(.4,.5,.1),c(.2,.6,.2))
y <- diag(3)
brier <- rowSums((probs-y)^2)
u <- rowsum(brier-mean(brier), c("A","A","B"))
print(c(mean(brier),sqrt(2*sum(u^2))/3))

# One additional released A->B transition ending in quarter 4. The decision
# in that same quarter must start in B. In the nine consistent rows, A
# and B starts finish in A with probabilities 2/4 and 2/5 respectively.
slope <- qnorm(2/4) - qnorm(2/5)
print(slope)
stopifnot(abs(slope - 0.2533471031358) < 1e-12)
