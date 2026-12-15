# Run from the repository root with Rscript --vanilla. Base R forms one
# joint normal distribution over all dates and conditions it directly.
# This reference never runs a sequential filter or backward smoother.
source_path <- "finstack-quant/econ/tests/golden/kalman.R"
initial <- c(1, -.5)
P <- matrix(c(2,.3,.3,1),2)
Tmat <- matrix(c(.8,.25,-.1,.6),2,byrow=TRUE)
drift <- c(.2,-.1)
Q <- matrix(c(.3,-.05,-.05,.1),2)
Z <- matrix(c(1,.5,-.25,1,1,-1),3,byrow=TRUE)
offset <- c(.5,-.5,1)
R <- matrix(c(2,.2,.3,.2,1,-.1,.3,-.1,1.5),3)
y <- c(2,NA,3, NA,NA,NA, .5,-1,2, NA,.25,NA, 1,.5,NA)
h <- 2L
joint <- function(initial,P,Tmat,drift,Q,Z,offset,R,y,h) {
    k <- nrow(Tmat)
    m <- nrow(Z)
    n <- length(y) %/% m
    periods <- n + h
    rows <- function(t, width) (t-1L)*width + seq_len(width)
    row_major <- function(A) as.numeric(t(A))

    # Solve the stacked state equations in one block. The first shock is the
    # initial-state deviation, all later shocks have covariance Q.
    lag <- matrix(0, periods, periods)
    lag[cbind(2:periods,1:(periods-1))] <- 1
    propagate <- solve(diag(k*periods) - kronecker(lag, Tmat))
    W <- kronecker(diag(periods), Q)
    W[1:k,1:k] <- P
    mx <- as.numeric(propagate %*% c(initial, rep(drift, periods-1)))
    Vx <- propagate %*% W %*% t(propagate)
    H <- kronecker(diag(periods), Z)
    my <- as.numeric(H %*% mx) + rep(offset, periods)
    Vxy <- Vx %*% t(H)
    Vy <- H %*% Vxy + kronecker(diag(periods), R)
    available <- which(!is.na(y))
    residual <- y - head(my, length(y))

    # Condition the target coordinates on each information set by block
    # elimination of the observed covariance with base::solve.
    conditional <- function(mu, V, cross, target, used) {
        a <- mu[target]
        B <- V[target,target,drop=FALSE]
        if (length(used)) {
            C <- cross[target,used,drop=FALSE]
            gain <- t(solve(Vy[used,used,drop=FALSE], t(C)))
            a <- a + as.numeric(gain %*% residual[used])
            B <- B - gain %*% t(C)
        }
        list(mean=a, covariance=row_major(B))
    }
    states <- function(last) {
        lapply(seq_len(n), function(t) {
            used <- available[available <= m*last(t)]
            conditional(mx, Vx, Vxy, rows(t,k), used)
        })
    }
    paths <- list(predicted=states(function(t) t-1L), filtered=states(identity),
                  smoothed=states(function(t) n),
                  forecast=lapply(n + seq_len(h), function(t) {
                      conditional(my, Vy, Vy, rows(t,m), available)
                  }))
    V <- Vy[available,available]
    e <- residual[available]
    ll <- -.5 * (length(e)*log(2*pi) + as.numeric(determinant(V, logarithm=TRUE)$modulus)
                 + as.numeric(crossprod(e, solve(V,e))))
    expected <- list(periods=n, states=k, series=m, observed=length(e), log_likelihood=ll)
    for (path in names(paths)) {
        for (field in c("mean","covariance")) {
            expected[[paste(path,field,sep="_")]] <- unlist(lapply(paths[[path]], "[[", field))
        }
    }
    spec <- list(initial_mean=initial, initial_covariance=row_major(P),
                 transition=row_major(Tmat), state_offset=drift,
                 process_covariance=row_major(Q), observation=row_major(Z),
                 observation_offset=offset, measurement_covariance=row_major(R), horizon=h)
    list(y=y, spec=spec, expected=expected)
}
meta <- list(
    suite_id="econ_kalman", description="Batch Gaussian conditioning with a ragged observation panel",
    reference_source=list(name="R base", version=as.character(getRversion())),
    generated=list(at="2026-12-14", by=basename(source_path),
                   command=paste("Rscript --vanilla", source_path),
                   environment=list(R=R.version.string, platform=R.version$platform,
                                    jsonlite=as.character(packageVersion("jsonlite")))),
    status="provisional", schema_version=1L,
    extra=list(source_md5=unname(tools::md5sum(source_path)),
               prior="Explicit moments before the first observation",
               method="Stacked affine system, base::solve, Gaussian log density over observed cells",
               tolerance="Absolute plus relative 1e-12"))
# The second system has one exact observation of x1 + 2 x2. After a
# completely missing date, a noisy reading updates only the remaining
# uncertain direction. The process itself is constant over time.
cases <- list(
    joint(initial,P,Tmat,drift,Q,Z,offset,R,y,h),
    joint(c(0,0),diag(c(2,3)),diag(2),c(0,0),matrix(0,2,2),
          matrix(c(1,0,2,1),2),c(0,0),diag(c(0,.5)),
          c(1,NA,NA,NA,NA,0),1L)
)
jsonlite::write_json(list(meta=meta, cases=cases), sub("[.]R$", ".json", source_path),
                     auto_unbox=TRUE, pretty=TRUE, digits=16, na="null")

# An exact rank-one exposure with large offsetting loadings simplifies to a
# scalar. Condition jointly on the first and third readings, skipping date two.
loading <- sum(c(16777216,-16777215))
stopifnot(loading==1)
V <- matrix(loading^2,2,2) + 0.01*diag(2)
gain <- solve(V,rep(loading,2))
print(c(first_variance=V[1,1], log_density=dnorm(1,sd=sqrt(V[1,1]),log=TRUE),
        posterior_first=loading/V[1,1],
        posterior_final=sum(gain*c(1,2)), final_covariance=1-sum(gain)))
stopifnot(abs(sum(gain*c(1,2)) - 3/2.01)<1e-12,
          abs(1-sum(gain)-1/201)<1e-12)
