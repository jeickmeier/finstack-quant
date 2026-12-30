# Independent dense calendar weight matrices for Stage 9.1, run offline in base R.
options(digits=17)
windows <- function(dates, bandwidth) {
    u <- abs(outer(dates, dates, "-")) / (bandwidth + 1)
    v <- 6 * pi * u / 5
    qs <- 3 * (sin(v) / v - cos(v)) / v^2
    diag(qs) <- 1
    list(tukey_hanning = ifelse(u < 1, (1 + cos(pi * u)) / 2, 0),
         quadratic_spectral = qs)
}
z <- scale(cbind(c(1,3,5,8,2,9,4), c(4,0,2,1,6,3,5)), scale=FALSE)
for (t in list(1:7, c(1,2,3,4,5,7,8))) {
    print(lapply(windows(t, 3), function(w) crossprod(z, w %*% z) / nrow(z)))
}
model <- lm(c(1,4,3,8,9,8,10,13) ~ I(1:8))
x <- model.matrix(model)
scores <- residuals(model) * x %*% solve(crossprod(x))
for (w in c(list(diag(8)), windows(c(-2,-1,1,4,5,6,7,8), 2))) {
    print(crossprod(scores, w %*% scores))
}
