# Reproduce the assertions in src/factors/tests.rs with Rscript --vanilla.
# Base R 4.6.1. Condition the full stacked Gaussian distribution instead
# of running a Kalman filter, comparing EM estimates, conditional moments
# and simultaneous release impacts in the schema example. Tolerance 1e-8.
options(digits = 16)
month <- 0:17
signal <- c(0, 1, 3, 2, 1, -1, -2, -1)[month %% 8 + 1]
x <- cbind(orders = signal + month %% 3, survey = 2*signal - month %% 4,
           output = ifelse(month %% 3 == 2 & month < 17, 10 + signal + month %% 5, NA))
# Represent monthly factors from two presample months through the final month.
# Orders and survey measure the current state, output a quarter average.
measurements <- function(n) {
    I <- diag(n+2)
    i <- seq_len(n)
    M <- I[i+2,]
    list(M, M, (M + I[i+1,] + I[i,])/3)
}
condition <- function(x, p) {
    n <- nrow(x)
    maps <- measurements(n)
    L <- matrix(0,n+2,n+2)
    L[cbind(4:(n+2),3:(n+1))] <- 1
    z <- sweep(sweep(x,2,p$mu),2,p$scale,"/")
    H <- do.call(rbind,Map("*",maps,p$beta))
    observed <- which(!is.na(z))
    noise <- rep(p$noise, each=n)[observed]
    W <- H[observed,]/sqrt(noise)
    y <- z[observed]/sqrt(noise)
    # Posterior precision and determinant lemma. The AR difference
    # operator has unit determinant, including the presample states.
    R <- chol(crossprod(diag(n+2) - p$rho * L) + crossprod(W))
    P <- chol2inv(R)
    b <- crossprod(W,y)
    m <- P %*% b
    loglik <- -0.5 * (length(y)*log(2*pi) + sum(log(noise)) + 2*sum(log(diag(R)))
                      + sum(y*y) - sum(b*m))
    pred <- rep(p$mu,each=n) + rep(p$scale,each=n) * drop(H %*% m)
    list(m=drop(m), P=P, ll=loglik, yhat=pred,
         var=(p$noise[3] + sum(H[3*n,]*(P %*% H[3*n,])))*p$scale[3]^2)
}
estimate <- function(x) {
    maps <- measurements(nrow(x))
    end <- max(which(rowSums(!is.na(x)) > 0))
    init <- scale(x[seq_len(end),])
    init[is.na(init)] <- 0
    pc <- prcomp(init[,1:2])
    p <- list(mu=colMeans(x,na.rm=TRUE), scale=apply(x,2,sd,na.rm=TRUE),
              beta=c(pc$rotation[,1]*pc$sdev[1],0), noise=rep(1,3), rho=0.25)
    state <- condition(x,p)
    for (i in 1:200) {
        moment <- state$P + tcrossprod(state$m)
        p$rho <- max(-0.999,min(0.999,sum(diag(moment[4:(end+2),3:(end+1)]))/sum(diag(moment)[3:(end+1)])))
        for (j in 1:3) {
            rows <- which(!is.na(x[,j]))
            A <- maps[[j]][rows,]
            y <- x[rows,j]
            z <- (y - p$mu[j])/p$scale[j]
            B <- sum((A %*% moment) * A)
            b <- sum(z * (A %*% state$m))
            p$beta[j] <- b/B
            p$noise[j] <- max(1e-8,(sum(z^2) - b^2/B)/length(z))
        }
        new <- condition(x,p)
        if (abs(new$ll-state$ll) <= 1e-4*(1+abs(state$ll))) {
            ll <- new$ll - sum(colSums(!is.na(x))*log(p$scale))
            target <- tail(new$yhat,1)
            print(c(iterations=i,log_likelihood=ll,rho=p$rho,estimate=target,variance=new$var))
            return(list(p=p, estimate=target))
        }
        state <- new
    }
    stop("failed EM")
}
baseline <- estimate(x)
prior <- x
prior[18,1:2] <- NA
previous <- estimate(prior)
revised <- prior
revised[13,1] <- 1.5
updated <- x
updated[13,1] <- 1.5
current <- estimate(updated)
before_news <- condition(revised,previous$p)
after_news <- condition(updated,previous$p)
# Both intermediate levels for the quarterly replay branch, measured
# with the same frozen parameters as the initial vintage.
steps <- c(previous$estimate,before_news$yhat[54],after_news$yhat[54],current$estimate)
stopifnot(max(abs(steps-c(12.182972401499283,12.182973404888957,
                          12.290640879511989,12.269156045961045)))<1e-8)
print(c(revision=before_news$yhat[54]-previous$estimate,
        news=after_news$yhat[54]-before_news$yhat[54],
        refit=current$estimate-after_news$yhat[54]))
for (j in 1:2) {
    # Condition on the other series exactly at its previous expectation.
    observed <- updated
    observed[18,3-j] <- before_news$yhat[18*(3-j)]
    print(c(impact=condition(observed,previous$p)$yhat[54]-before_news$yhat[54]))
}

# Juniper quarter closes. Reuse bridge.R's first-vintage holdout grid.
invisible(capture.output(source("finstack-quant/econ/tests/reference/bridge.R")))
monthly <- subset(s$nowcast$monthly, name %in% c("orders","inputs") & period <= 8102)
indicator <- function(name, t) {
    z <- monthly[monthly$name==name,]
    z <- z[order(z$period,z$month),]
    z <- z[seq_len(3*t),]
    z$value[z$available > q$period_end[t]-1] <- NA
    c(rep(NA_real_,3), tail(z$value,-3) / head(z$value,-3) - 1)
}
compare <- function(t) {
    output <- rep(NA_real_, 3*t)
    output[3*seq_len(t-1)] <- y[seq_len(t-1)]
    sample <- cbind(orders=indicator("orders",t), inputs=indicator("inputs",t), output)
    c(bridge=predict_at(t,2,1), factor=estimate(sample)$estimate) - y[t]
}
print(rowMeans(abs(vapply(holdout,compare,numeric(2)))))
