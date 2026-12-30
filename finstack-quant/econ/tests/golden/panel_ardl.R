# Offline numerical references for panel_ardl.rs. No Quant runtime required.
# From workspace root, Rscript --vanilla finstack-quant/econ/tests/golden/panel_ardl.R
options(digits = 16)
print(R.version.string)
x <- c(1,4,2,3,7,6,5,10,9,8)
yy <- rbind(c(1,2,5,2,3,6,7,7,11,10),
            c(2,6,5,4,8,12,11,14,18,17),
            c(2,1,0,2,4,4,6,7,6,4))
df <- data.frame(dy = c(apply(yy, 1, diff)), lag = c(t(yy[,1:9])),
                 level = rep(x[1:9], 3), dx = rep(diff(x), 3),
                 id = rep(1:3, each = 9))
byid <- split(df, df$id)

# Unrestricted mean group and sample covariance of its mean.
mods <- lapply(byid, function(data) lm(dy ~ lag + level + dx, data))
cb <- do.call(rbind, lapply(mods, coef))
mg <- -cb[,3] / cb[,2]
print(cb)
print(colMeans(cb))
print(mg)
print(c(mean(mg), var(mg)/3, sqrt(var(mg)/3), sum(sapply(mods, logLik))))
print(resid(mods[[1]]))

# Concentrated likelihood via Brent search. Expected information after
# projecting the long-run derivative onto the local nuisance complement.
restricted <- function(b) {
    lapply(byid, function(data) lm(dy ~ I(lag - b*level) + dx, data))
}
profile <- function(b) sum(sapply(restricted(b), logLik))
opt <- optimize(profile, c(-1,4), maximum = TRUE, tol = 1e-12)
print(opt)
b <- opt$maximum
pooled <- restricted(b)
cb <- do.call(rbind, lapply(pooled, coef))
print(cb)
print(colMeans(cb))
info <- sapply(1:3, function(i) {
    local <- lm(level ~ I(lag - b*level) + dx, byid[[i]])
    cb[i,2]^2 * sum(resid(local)^2) / (deviance(pooled[[i]])/9)
})
print(c(1/sum(info), sqrt(1/sum(info))))
h <- (mean(mg)-b)^2 / (var(mg)/3 - 1/sum(info))
print(c(h, pchisq(h, 1, lower.tail = FALSE)))

# DFE with explicit indicators and entity CR1 including the indicator rank.
m <- lm(dy ~ lag + level + dx + factor(id), df)
print(coef(m))
long <- -coef(m)[3] / coef(m)[2]
Z <- model.matrix(m)
U <- rowsum(Z * resid(m), df$id)
B <- solve(crossprod(Z))
V <- B %*% crossprod(U) %*% B * 3/2 * 26/21
d <- c(0,-long,-1,0,0,0) / coef(m)[2]
print(c(long, as.numeric(t(d) %*% V %*% d), logLik(m), deviance(m)/27))

# Fit levels directly with two autoregressive lags and two current drivers.
z <- c(2,1,3,3,5,2,1,1,0,2)
models <- lapply(1:3, function(i) {
    t <- 3:10
    y <- yy[i,]
    fit <- lm(y[t] ~ y[t-1] + y[t-2] + x[t] + z[t] + I(t-1))
    print(coef(fit))
    coef(fit)[4:5] / (1-sum(coef(fit)[2:3]))
})
print(colMeans(do.call(rbind, models)))

# Omit period 5 for unit 1. Its responses at dates 5 and 6 are unavailable.
gapped <- lm(dy ~ lag + level + dx, byid[[1]][-c(4,5),])
print(coef(gapped))

# Multivariate ARDL(2,2) on six histories of 40 periods. Supply complete
# observations and fixed R results through a portable golden suite.
set.seed(817)
raw <- lapply(1:6, function(i) {
    x <- cumsum(sample(-5:5, 40, replace = TRUE))
    z <- cumsum(sample(-4:6, 40, replace = TRUE))
    y <- i + 0.75*x - 0.3*z + round(rnorm(40, sd = 1 + i/5), 3)
    data.frame(entity = i, period = 1:40, y = y, x = x, z = z)
})
history <- lapply(raw, function(r) {
    with(r, data.frame(dy = diff(y)[2:39], lag = y[2:39], x = x[2:39],
        z = z[2:39], dy1 = diff(y)[1:38], dx = diff(x)[2:39],
        dz = diff(z)[2:39], dx1 = diff(x)[1:38], dz1 = diff(z)[1:38]))
})
unit_fits <- function(b) {
    lapply(history, function(d) {
        d$ec <- d$lag - d$x * b[1] - d$z * b[2]
        lm(dy ~ ec + dy1 + dx + dz + dx1 + dz1, d)
    })
}
opt <- optim(c(0.75, -0.3), function(b) -sum(sapply(unit_fits(b), logLik)),
             method = "BFGS", control = list(reltol = 1e-14, ndeps = rep(1e-6, 2)))
stopifnot(opt$convergence == 0)
models <- unit_fits(opt$par)
J <- matrix(0, 228, 44)
for (i in 1:6) {
    model <- models[[i]]
    rows <- (i-1)*38 + 1:38
    J[rows, 1:2] <- -coef(model)[2] * as.matrix(history[[i]][c("x","z")])
    J[rows, 2 + (i-1)*7 + 1:7] <- model.matrix(model)
    J[rows,] <- J[rows,] / sqrt(deviance(model)/38)
}
full <- do.call(rbind,raw)
case <- list(
    spec = list(names = c("x","z"), order = list(p = 2, q = 2), method = "pmg",
                trend = "constant"),
    long_run = opt$par, covariance = solve(crossprod(J))[1:2,1:2],
    short_run = colMeans(do.call(rbind,lapply(models,coef)))[3:7],
    log_likelihood = -opt$value
)
case$spec$rows <- lapply(seq_len(nrow(full)), function(i) {
    r <- full[i,]
    list(entity = r$entity, period = r$period, y = r$y, x = c(r$x,r$z))
})
source_path <- "finstack-quant/econ/tests/golden/panel_ardl.R"
meta <- list(
    suite_id = "econ_panel_ardl", description = "Two-driver pooled mean group",
    reference_source = list(name = "R stats", version = as.character(packageVersion("stats"))),
    generated = list(at = "2026-12-29", by = basename(source_path),
                     command = paste("Rscript --vanilla", source_path),
                     environment = list(R = R.version.string, platform = R.version$platform,
                                        jsonlite = as.character(packageVersion("jsonlite")))),
    status = "provisional", schema_version = 1L,
    extra = list(source_md5 = unname(tools::md5sum(source_path)), seed = 817L,
                 axes = "x, z in long-run order. dy1, dx, dz, dx1, dz1 in short-run order.",
                 tolerance = "2e-7 absolute for slopes and covariance, 1e-9 for log likelihood"))
jsonlite::write_json(list(meta = meta, cases = list(case)), sub("[.]R$", ".json", source_path),
                     auto_unbox = TRUE, pretty = TRUE, na = "null", digits = 16)
