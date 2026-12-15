# Independent R benchmarks for src/survival/. Requires survival and nnet.
library(survival)
library(nnet)
print(packageVersion("survival"))
print(packageVersion("nnet"))
options(digits = 15)

# Same ordering of states as the Rust example. Censor at the close.
cause <- factor(c("default", "refinance", "censor"), levels = c("censor", "default", "refinance"))
s <- survfit(Surv(rep(1:2, each = 3), rep(cause, 2)) ~ 1)
print(s$pstate)
stopifnot(max(abs(s$pstate - rbind(c(4,1,1)/6,c(2,4-0.5,4-0.5)/9))) < 1e-12)
# Known lagged score with asymmetric default and refinance effects.
d <- data.frame(x = rep(-1:1, each = 3),
                y = factor(rep(c("stay", "default", "refinance"), 3),
                           levels = c("stay", "default", "refinance")),
                n = c(4, 1, 3, 4, 2, 1, 3, 4, 2))
m <- multinom(y ~ x, data = d, weights = n, trace = FALSE, maxit = 1000, reltol = 1e-14)
print(coef(m))
print(logLik(m))
print(predict(m,data.frame(x = 0.25),type = "probs"))
# Direct binary comparison with the two-quarter example.
b <- glm(cbind(c(1,2), c(9,8)) ~ c(0,1), family=binomial())
print(coef(b))
print(logLik(b))
# Log likelihood excluding binomial coefficients.
print(sum(c(1,9,2,8)*log(c(.1,.9,.2,.8))))

# Censor-aware monitoring. Censor just after each quarter's outcomes.
d <- data.frame(t = rep(1:2, each = 3), exit = c(1, 2, 0, 0, 1, 0),
                p = c(.8, .4, .5, .2, .3, .1))
evaluate <- function(d) {
    censored <- d$exit == 0 & d$t < 2
    g <- survfit(Surv(d$t + 0.5*censored, censored) ~ 1)
    w <- ifelse(censored, 0, 1 / summary(g, times = 1:2)$surv[d$t])
    i <- d$exit == 1
    diff <- outer(d$p[i], d$p[!i], "-")
    pairs <- outer(w[i], w[!i])
    c(incidence = mean(i*w), brier = mean((d$p - i)^2*w),
      auc = sum(pairs * ((diff > 0) + 0.5 * (diff == 0))) / sum(pairs))
}
print(evaluate(d))
K <- nrow(d)
jack <- sapply(1:K, function(i) evaluate(d[-i, ]))
print(apply(jack, 1, sd)*(K-1)/sqrt(K))

# Grouped counts at x = 0,1. The unpenalized intercept removes any common
# offset. Independent penalized Newton steps use the analytic block Hessian.
grouped <- function(counts, ridge) {
    m <- ncol(counts) - 1
    x <- cbind(1,0:1)
    b <- matrix(0, 2, m)
    penalty <- diag(rep(c(0,ridge),m))
    for(i in 1:30) {
        p <- exp(cbind(0, x %*% b))
        p <- p / rowSums(p)
        u <- p[,-1,drop=FALSE]
        gradient <- c(crossprod(x, u*rowSums(counts)-counts[,-1,drop=FALSE])) + penalty %*% c(b)
        if(max(abs(gradient)) < 1e-13) break
        hessian <- penalty
        for(j in 1:2) {
            v <- diag(u[j,],m) - tcrossprod(u[j,])
            hessian <- hessian + sum(counts[j,])*kronecker(v,tcrossprod(x[j,]))
        }
        b <- b - matrix(solve(hessian,gradient),2,m)
    }
    stopifnot(max(abs(gradient)) < 1e-13)
    for(unit in c(1,100)) {
        offset <- 1e7
        raw <- rbind(b[1,]-offset*b[2,]/unit,b[2,]/unit)
        translated <- cbind(1,offset+unit*(0:1))
        q <- exp(cbind(0, translated %*% raw))
        q <- q/rowSums(q)
        stopifnot(max(abs(p-q)) < 1e-8)
        stopifnot(abs(sum((b[2,]^2)*ridge) - sum(raw[2,]^2)*ridge*unit^2) < 1e-12)
    }
    print(c(b, sum(counts * log(p)), p[,2], p[1,2] + p[1,1]*p[2,2]))
}
for(lambda in c(.01,0)) {
    grouped(rbind(c(6,1,3),c(2,6,2)),lambda)
    grouped(rbind(c(9,1),c(4,6)),lambda)
}
