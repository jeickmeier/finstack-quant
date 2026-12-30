# Rscript --vanilla finstack-quant/econ/tests/reference/signal_evaluation.R
# Arithmetic excess returns and cross-sectional slopes in signal_evaluation.rs.
options(digits = 16)
x <- c(1, 1, 2, 3)
a <- c(-1, -.3, .1, .03)
# A's total loss leaves no cash. B's delisting proceeds earn the cash rate.
b <- c(0, .005, -.02, .04)
for (y in list(a-.02, (1+a)*(1+b)-1.02*1.01)) {
    print(c(cor(x,y), cor(x,y,method="spearman"), coef(lm(y~x))))
}
# A planted return slope and an unrelated characteristic. Regressions
# and the Parzen quadratic form use a common sample of 240 decisions.
i <- 1:15
value <- function(t) (i * (t %% 16 + 1) + 7*t) %% 17 - 8
noise <- function(t) (i^2 * (t%%48+11) + 7*t) %% 61 - 30
gross <- function(t) 1 + (2*value(t-1) + (i^3 + t^2) %% 37 - 18)/1000
index <- function(t) 1 + (t %% 5 - 2)/1000

# Calendar-weighted Parzen HAC, demeaning adjustment and Student reference.
inference <- function(t, h) {
    width <- max(4*h, 2*ceiling(length(t)^(1/3)))
    u <- abs(outer(t, t, "-"))/width
    W <- ifelse(u < .5, 1-6*u^2*(1-u), 2*pmax(1-u, 0)^3)
    d <- mean(W)
    df <- 1/d-1
    next_open <- -Inf
    windows <- 0L
    for (day in t) {
        if (day >= next_open) {
            windows <- windows+1L
            next_open <- day+h
        }
    }
    stopifnot(windows >= 16, df >= 5, length(t) >= width)
    function(z) {
        n <- nrow(z)
        x <- sweep(z, 2L, colMeans(z))
        se <- sqrt(colSums(x * (W %*% x))/(1-d))/n
        list(mean=colMeans(z), se=se, p=2*pt(-abs(colMeans(z)/se), df), df=df)
    }
}
for (h in c(1,3,6,12)) {
    coefs <- t(vapply(0:239, function(t) {
        path <- t + seq_len(h)
        y <- apply(vapply(path, gross, numeric(15)), 1, prod) - prod(index(path))
        coef(lm(y ~ value(t) + noise(t)))
    }, numeric(3)))
    print(inference(0:239,h)(coefs))
}

# Optional, independent qualification on predetermined held-out seeds.
# Rscript --vanilla finstack-quant/econ/tests/reference/signal_evaluation.R --slow
# Four null designs x four horizons x four statistics. Exact two-sided 99%
# binomial envelope, Bonferroni across all 64 checks. No optional stopping.
if ("--slow" %in% commandArgs(TRUE)) {
    N <- 2000L
    alpha <- .005 / 64
    band <- qbinom(c(alpha, 1-alpha), N, .05)
    print(band)
    scores <- function(assets) {
        spread <- (assets[[3]]+assets[[4]]-assets[[1]]-assets[[2]])/2
        slopes <- (-3*assets[[1]]-assets[[2]]+assets[[3]]+3*assets[[4]])/10
        center <- Reduce('+', assets)/4
        sse <- Reduce('+', lapply(assets, function(a) (a-center)^2))
        ic <- slopes*sqrt(5/sse)
        rank <- lapply(assets, function(x) 1+Reduce('+', lapply(assets, function(y) x>y)))
        rank_ic <- (-3*rank[[1]]-rank[[2]]+rank[[3]]+3*rank[[4]])/10
        list(spread=spread, ic=ic, rank_ic=rank_ic, slope=slopes)
    }
    panel <- function(seed, rho, delay, gaps, shift=0) {
        set.seed(seed)
        t <- 0:239
        if (gaps) t <- t[t %% 9 != 5 & t %% 17 != 1]
        out <- matrix(0L,4,4)
        for (batch in 1:10) {
            # Rows are common dates across assets, columns independent panels.
            # A separate zero benchmark makes the outcomes simple total returns.
            logs <- lapply(1:4, function(j) {
                r <- matrix(rnorm(255L*N/10,sd=.01),255L)
                for(i in 2:nrow(r)) r[i,] <- r[i,] + rho*r[i-1,]
                rbind(0,apply(log1p(r + shift*(j-2.5)), 2, cumsum))
            })
            a <- t + delay + 1
            for (i in 1:4) {
                h <- c(1,3,6,12)[i]
                y <- lapply(logs,function(x) expm1(x[a+h,]-x[a,]))
                test <- inference(t,h)
                out[i,] <- out[i,]+vapply(scores(y), function(x) {
                    p <- test(x)$p
                    stopifnot(all(is.finite(p)))
                    sum(p<.05)
                }, integer(1))
            }
        }
        dimnames(out) <- list(c(1,3,6,12), c("spread","ic","rank_ic","premium"))
        print(out)
        out
    }
    iid <- panel(75001,0,0,FALSE)
    gaps <- panel(75002,0,0,TRUE)
    delayed <- panel(75003,0,2,FALSE)
    persistent <- panel(75004,.35,1,FALSE)
    planted <- panel(75005,0,0,FALSE,.0015)
    checks <- c(iid,gaps,delayed,persistent)
    stopifnot(all(checks>=band[1]),all(checks<=band[2]),all(planted>iid))
}
