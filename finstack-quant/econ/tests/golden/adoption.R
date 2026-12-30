# Offline references only. Run from the workspace root, independently of Rust.
options(digits = 16)
library(jsonlite)
dir <- "finstack-quant/econ/tests/golden"
r <- read_json(file.path(dir, "did.json"), simplifyVector = FALSE)$cases[[1]]
j <- c(9, 11, 12, 13)
b <- unlist(r$estimates)[j]
V <- do.call(rbind, lapply(r$covariance, unlist))[j, j]
wald <- b[1]^2 / V[1, 1]
print(c(mean(b[-1]), sqrt(sum(V[-1, -1])) / 3, wald, pchisq(wald, 1, lower.tail = FALSE)))
z <- qnorm(1 - .05 / 8)
print(b[2] - z * sqrt(V[2, 2]) - 1.5 * (abs(b[1]) + z * sqrt(V[1, 1])))
# Scalar folded-normal quantiles via the noncentral chi-square distribution.
for (k in c(1, 3)) for (h in seq_len(k)) {
    w <- diag(4)[h + 1, ] + h * diag(4)[1, ]
    sd <- sqrt(drop(crossprod(w, V %*% w)))
    B <- .1 * h * (h + 1) / 2
    print(drop(crossprod(w, b)) + c(-1, 1) * sd * sqrt(qchisq(1 - .05/k, 1, ncp = (B/sd)^2)))
}
if (requireNamespace("HonestDiD", quietly = TRUE)) {
    print(packageVersion("HonestDiD"))
    result <- HonestDiD::findOptimalFLCI(b[1:2], V[1:2, 1:2], M = .1,
                                         numPrePeriods = 1, numPostPeriods = 1)
    print(result)
    stopifnot(length(result$FLCI) == 2,
              max(abs(result$FLCI - c(4.896533149148719, 9.396396143780574))) < 1e-5)
} else {
    message("HonestDiD unavailable. Only analytic FLCI comparisons run.")
}

d <- data.frame(y = unlist(r$y), u = unlist(r$spec$entities),
                t = unlist(r$spec$periods), tr = unlist(r$treated))
d$event <- with(d, ifelse(u < 7, t-2, ifelse(u < 18, t-3, -1)))
print(coef(lm(y ~ factor(u) + factor(t) + relevel(factor(event), "-1"), data = d))[35:38])
print(coef(lm(y ~ factor(u) + factor(t) + tr, data = d))[35])
m <- lm(y ~ factor(u) + factor(t), data = d, subset = !tr)
print(tapply(d$y - predict(m, d), d$event, mean))
pre <- lm(y ~ factor(u) + factor(t) + I(event == -2), data = d, subset = !tr)
print(tail(coef(pre), 1))

# Single date 3 onset, two pre-periods. Weight perturbations vary both
# fitted entry probabilities and the second stage.
d <- data.frame(a = c(1,3,2,0,4,2,3,2), b = c(3,4,2,5,1,2,4,2),
                c = c(8,5,9,6,4,1,4,4), d = c(7,10,12,9,7,8,4,4),
                z = c(0,0,0,1,0,1,1,1), G = c(1,1,1,1,0,0,0,0))
compare <- function(w, method) {
    d$w <- w
    if (method == "adjust") {
        m <- lm(I(c-b) ~ z, data = d, subset = G == 0, weights = w)
        return(weighted.mean((d$c - d$b - predict(m, d))[1:4], w[1:4]))
    }
    if (method == "lags") {
        return(coef(lm(I(c - (a+b)/2) ~ G + b + I(b-a), data = d, weights = w))[2])
    }
    p <- if (method == "fixed") c(.75,.75,.75,.25,.75,.25,.25,.25) else
        predict(glm(G ~ z, data = d, family = quasibinomial(), weights = w), type = "response")
    d$wt <- w * ifelse(d$G > 0, 1, p / (1-p))
    coef(lm(I(c-b) ~ G, data = d, weights = wt))[2]
}
for (method in c("fixed", "fitted", "lags", "adjust")) {
    w <- rep(1, 8)
    eps <- 1e-4
    deriv <- sapply(1:8, function(i) {
        (compare(w + diag(8)[,i]*eps, method) - compare(w - diag(8)[,i]*eps, method)) / (2*eps)
    })
    print(method)
    print(c(compare(w, method), sqrt(sum(deriv^2))))
}

# Bernoulli outcomes are already the sampled data. No outcome construction
# is required from the Rust runner.
set.seed(81229)
draws <- replicate(512, paste0(rbinom(384, 1, .5), collapse = ""))
stopifnot(identical(draws, readLines("finstack-quant/econ/tests/data/adoption_coverage.txt")))
print(qbinom(c(.00005, .99995), 512, .95))

# Exhaustive joint signed score distribution, independent of PCG. The same
# 8-sign vector premultiplies every column of the multivariate regression.
Y <- as.matrix(d[c("a", "c", "d")]) - d$b
m <- lm(Y ~ G, d)
X <- model.matrix(m)
scores <- residuals(m) * solve(crossprod(X), t(X))[2, ]
signs <- as.matrix(expand.grid(rep(list(c(-1, 1)), 8)))
joint <- abs(signs %*% sweep(scores, 2, sqrt(colSums(scores^2)), "/"))
maxima <- apply(joint, 1, max)
print(quantile(maxima, .95, type = 1))
print(tail(table(maxima), 6))
