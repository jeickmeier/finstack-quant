# Run with Rscript --vanilla finstack-quant/econ/tests/reference/correlation.R.
# Independent GJR and scalar DCC reference. Work in return units and
# optimize by derivative-free simplex, matching the fixed backcast.
y <- jsonlite::read_json("finstack-quant/econ/tests/golden/volatility.json")$cases[[1]]$y
y <- unlist(y)
n <- length(y) / 2
X <- cbind(y[1:n], 0.40 * y[n + 1:n] + 0.8 * y[1:n] * (-1)^(floor((0:(n-1))/16)))
fit <- function(r, asym=FALSE) {
    v <- mean(r^2)
    evaluate <- function(p, report=FALSE) {
        omega <- p[1]
        alpha <- p[2]
        beta <- p[3]
        gamma <- if (asym) p[4] else 0
        if (min(omega,alpha,beta,alpha+gamma) < 0 || alpha+beta+gamma/2 >= 1) return(1e8)
        h <- c(v,numeric(length(r)))
        for (i in seq_along(r)) h[i+1] <- omega + (alpha+gamma*(r[i]<0))*r[i]^2 + beta*h[i]
        sd <- sqrt(head(h,-1))
        ll <- sum(dnorm(r,sd=sd,log=TRUE))
        if (report) list(p=p,ll=ll,nextvar=tail(h,1),z=r/sd) else -ll
    }
    start <- c(0.08,0.1,0.75,if (asym) 0.10)
    res <- optim(start,evaluate,method="Nelder-Mead",control=list(maxit=5000,reltol=1e-14))
    stopifnot(res$convergence==0)
    evaluate(res$par,TRUE)
}
gjr <- fit(y,TRUE)
margins <- lapply(1:2,function(i) fit(X[,i]))
z <- sapply(margins, function(m) m$z)
target <- crossprod(z)/n
estimate <- function(p, report=FALSE) {
    if (min(p)<0 || sum(p)>=1) return(1e8)
    q <- target
    ll <- 0
    for (i in 1:n) {
        rho <- q[1,2]/sqrt(q[1,1]*q[2,2])
        ll <- ll - (log(1-rho^2) + (rho^2*sum(z[i,]^2) - 2*rho*prod(z[i,]))/(1-rho^2))/2
        q <- (1-sum(p))*target + p[1]*tcrossprod(z[i,]) + p[2]*q
    }
    h <- diag(sqrt(sapply(margins,function(m)m$nextvar)))
    if (report) list(p=p,ll=ll,covariance=h%*%cov2cor(q)%*%h) else -ll
}
res <- optim(c(0.1,0.8),estimate,method="Nelder-Mead",control=list(reltol=1e-14))
stopifnot(res$convergence==0)
options(digits=14)
print(gjr[1:3])
print(lapply(margins,function(m)m[1:3]))
print(estimate(res$par,TRUE))
# 1.96 standard errors of the second-step variance omega + (alpha z^2 + beta) h
# averaged over 100,000 independent paths, for each margin. More than 7 of 40
# such intervals miss with probability p.
print(sapply(margins,function(m) 1.96*m$p[2]*m$nextvar*sqrt(2/1e5)))
print(c(p=pbinom(7,40,0.05,lower.tail=FALSE)))
stopifnot(min(eigen(estimate(res$par,TRUE)$covariance, symmetric=TRUE)$values) > 0)
# Probe each weight separately and along the fixed-persistence tangent.
for (d in list(c(1,0), c(0,1), c(1,-1))) {
    for (s in c(-1,1)) stopifnot(estimate(res$par+s*1e-6*d) >= res$value-1e-9)
}
