# Offline R 4.6.1 references. Run from the workspace root with Rscript --vanilla.
source_path <- "finstack-quant/econ/tests/golden/reduced.R"
flat <- function(x) as.numeric(t(x))
x <- cbind(c(0,2,-1,3,2,1,0,-1,-1,4,2,3,1,1,0,-1,2,3,4,1),
           c(3,5,2,-1,4,0,3,0,-1,1,1,2,4,-2,0,1,-1,3,0,-1))
k <- 2
p <- 2
h <- 3
m <- 4
lagged <- embed(x,p+1)
Y <- lagged[,1:k]
X <- cbind(1,lagged[,-(1:k)])
n <- nrow(Y)
ols <- lm.fit(X,Y)
B <- t(ols$coefficients)
U <- ols$residuals
sigma <- crossprod(U)/n
L <- t(chol(sigma))
Z <- t(solve(L,t(U)))
jb <- n*sum(colMeans(Z^3)^2/6+(colMeans(Z^4)-3)^2/24)
pt <- n^2 * sum(sapply(1:m,function(i){
    C <- crossprod(U[-(1:i),],U[1:(n-i),])/n
    sum(diag(t(C)%*%solve(sigma,C)%*%solve(sigma)))/(n-i)
}))
ll <- sapply(1:p,function(order){
    E <- lm.fit(X[,1:(1+order*k)],Y)$residuals
    -n/2*(k*(1+log(2*pi))+as.numeric(determinant(crossprod(E)/n)$modulus))
})
A <- rbind(B[,-1],cbind(diag(2),matrix(0,2,2)))
roots <- eigen(A)$values
stopifnot(max(Mod(roots))<1)
long <- solve(diag(k)-B[,2:3]-B[,4:5])
state <- flat(tail(x,2)[2:1,])
forecast <- NULL
for(i in 1:h) {
    state <- A%*%state+c(B[,1],0,0)
    forecast <- c(forecast,state[1:k])
}
# Solve the stacked simultaneous prediction system for all future errors.
G <- diag(h*k)
G[3:4,1:2] <- G[5:6,3:4] <- -B[,2:3]
G[5:6,1:2] <- -B[,4:5]
V <- solve(G)%*%kronecker(diag(h),sigma)%*%solve(t(G))
R <- rbind(c(0,1,0,0,0,0),c(1,0,0,0,-1,0))
target <- c(1,0.5)
K <- V%*%t(R)%*%solve(R%*%V%*%t(R))
cm <- forecast+K%*%(target-R%*%forecast)
cv <- V-K%*%R%*%V
system <- list(x=flat(x),likelihood=ll,coefficients=flat(B),companion=flat(A),
               roots=unname(cbind(Re(roots),Im(roots))),long_run=flat(long),forecast=forecast,
               corrected=flat(crossprod(U)/(n-ncol(X))),
               portmanteau=pt,pt_probability=pchisq(pt,k*k*(m-p),lower.tail=FALSE),
               normality=jb,jb_probability=pchisq(jb,2*k,lower.tail=FALSE),
               mean=as.numeric(cm),covariance=flat(cv))
# Recreate ENAP's 1,500-row simulated example using R stats.
set.seed(5)
second <- arima.sim(n=1500,list(ar=.8))
set.seed(5)
published <- cbind(rnorm(1500)+.1*second,second)
if(requireNamespace("vars",quietly=TRUE)) {
    colnames(published) <- c("x","y")
    print(vars::Bcoef(vars::VAR(published,p=1,type="none")))
}
# Scalar residual bootstrap, computed in batches of independent series.
set.seed(30417)
series <- c(1,0,-1,-1,2,0,-1,2,1,-1,0,2,-2,1,0,-1,1,2,0,-1)
fit <- lm(series[-1]~series[-length(series)]-1)
pool <- residuals(fit)-mean(residuals(fit))
raw <- as.numeric(coef(fit))
M <- 100000
draw <- function(b) {
    sumxx <- sumxy <- 0
    x <- rep(series[1],M)
    for(i in seq_along(pool)){
        y <- b*x+sample(pool,M,replace=TRUE)
        sumxy <- sumxy+x*y
        sumxx <- sumxx+x*x
        x <- y
    }
    sumxy/sumxx
}
bias <- mean(draw(raw))-raw
adjust <- function(beta) {
    final <- beta
    open <- abs(beta)<1
    for(step in 100:1) {
        candidate <- beta-step*bias/100
        ok <- open & abs(candidate)<1
        final[ok] <- candidate[ok]
        open[ok] <- FALSE
        if(!any(open)) break
    }
    final
}
corrected <- adjust(raw)
betas <- adjust(draw(corrected))
out <- matrix(0,M,3)
last <- tail(series,1)
for(i in 1:3){
    last <- last*betas+sample(pool,M,replace=TRUE)
    out[,i] <- last
}
bootstrap <- list(x=series,bias=bias,point=as.numeric(tail(series,1))*corrected^(1:3),
                  mean=colMeans(out),lower=apply(out,2,quantile,.1),upper=apply(out,2,quantile,.9))
meta <- list(suite_id="econ_reduced",description="System VAR diagnostics, prediction and restrictions",
             reference_source=list(name="R stats and published vars example",version=as.character(packageVersion("stats"))),
             generated=list(at="2026-12-29",by=basename(source_path),
                            command=paste("Rscript --vanilla",source_path),
                            environment=list(R=R.version.string,platform=R.version$platform,
                                             jsonlite=as.character(packageVersion("jsonlite")))),
             status="provisional",schema_version=1L,
             extra=list(source_md5=unname(tools::md5sum(source_path)),seed=30417,replications=M))
cases <- list(list(system=system,published=flat(published),bootstrap=bootstrap))
jsonlite::write_json(list(meta=meta,cases=cases),sub("[.]R$",".json",source_path),
                     pretty=TRUE,auto_unbox=TRUE,digits=16,null="null")
