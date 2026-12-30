# Independent base-R references for switching.rs. Rscript switching.R
# The autoregression conditions on the first observation. Regime-specific
# variances are exp(log variance), switch probabilities are logistic.
options(digits=16)
y <- c(-2,-1.4,-1.8,-2.1,1.4,1.9,2.3,1.7,-2.3,-1.8,-1.6,-1.9,2.3,1.8,1.6,2.1,1.7,-1.9)
ar <- function(theta) {
  a <- plogis(theta[7])
  b <- plogis(theta[8])
  transition <- matrix(c(1-a,b,a,1-b), 2)
  prob <- c(b,a)/(a+b)
  likelihood <- 0
  for (t in 2:16) {
    mass <- prob * dnorm(y[t], theta[1:2]+theta[3:4]*y[t-1], exp(theta[5:6]/2))
    likelihood <- likelihood - log(sum(mass))
    prob <- as.vector((mass/sum(mass)) %*% transition)
  }
  likelihood
}
estimate <- optim(c(-1.8,1.8,0,0,-2,-2,-1,-1),ar,method="BFGS",
                  control=list(reltol=1e-14,ndeps=rep(1e-6,8)))
print(estimate)
# SETAR with delay search over 1:2. Every model uses rows 3:18.
target <- y[3:18]
lagged <- y[2:17]
for (delay in 1:2) {
  driver <- y[(3:18)-delay]
  cuts <- sort(unique(driver))
  rss <- sapply(cuts, function(z) {
    above <- driver > z
    if (min(sum(above),sum(!above)) < 4) return(Inf)
    fit <- lm(target ~ lagged * above)
    if (fit$rank != 4) return(Inf)
    deviance(fit)
  })
  print(c(delay=delay, cutoff=cuts[which.min(rss)], rss=min(rss)))
}
# Fixed-variance dynamic regression predicted using a joint Gaussian
# conditional distribution, without recursive filtering.
x <- c(1,2,3)
prior <- outer(0:2,0:2,function(i,j) 1 + pmin(i,j)/2)
covariance <- (x %o% x) * prior + diag(3)
print(c(prediction = covariance[3,1:2] %*% solve(covariance[1:2,1:2],c(1,4)),
        variance = covariance[3,3] - covariance[3,1:2] %*% solve(covariance[1:2,1:2],covariance[1:2,3])))

# The training sample defines its own ten-dimensional Gaussian likelihood.
# Q=0 is a supported constrained solution when the right derivative is positive.
x <- c(-2,2,1,0,-1,-2,2,1,0,-1)
y <- c(-2,6,-5,4,-6,4,-5,6,-2,-3)
nll <- function(r,q) {
   V <- (x %o% x)*(1+q*outer(0:9,0:9,pmin)) + r*diag(10)
   as.numeric((determinant(V,logarithm=TRUE)$modulus +
               crossprod(y,solve(V,y)) + 10*log(2*pi))/2)
}
opt <- optimize(nll,c(1,40),q=0,tol=1e-12)
inward <- (nll(opt$minimum,1e-7) - opt$objective)/1e-7
stopifnot(abs(opt$minimum - 21.50208878)<2e-6, inward > 0)
print(c(measurement=opt$minimum, process=0, inward=inward, nll=opt$objective))
# With no random state, the likelihood reduces to iid Gaussian noise.
stopifnot(mean(rep(c(-1e6,1e6),5)^2)==1e12)
# A perfect constant has no finite ML solution. det(V)=(10+r) r^9.
singular <- function(r) .5*(log(10+r) + 9*log(r) + 40/(10+r))
stopifnot(singular(1e-30)<singular(1e-10))
# Within-state support includes the intercept even for an indicator whose
# pooled design is full rank. In this limit state one cannot estimate a slope.
x <- c(rep(0,50),rep(c(1,-1),25))
regressors <- cbind(1,x)
stopifnot(qr(regressors)$rank==2,qr(regressors[1:50,])$rank==1,
          qr(regressors[51:100,])$rank==2)
# A neighboring solution with strictly positive state innovation variance.
x <- rep(1,10)
y <- c(1,2,1,4,3,5,6,7,6,9)
free <- optim(c(0,0),function(p) nll(exp(p[1]),exp(p[2])),method="BFGS",
              control=list(reltol=1e-14,ndeps=c(1e-6,1e-6)))
stopifnot(free$convergence==0)
print(c(exp(free$par),free$value))
