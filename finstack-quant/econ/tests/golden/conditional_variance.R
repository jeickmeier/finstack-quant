# Offline controls only, run from finstack-quant/econ. No engine imports.
options(digits=16)
print(R.version.string)
print(packageVersion("jsonlite"))
y <- c(-2,1,-1,.5)
L <- c(2,y^2)
print(c(2,.2 + .1*y^2 + .2*L[1:4]))
for (family in c("garch", "gjr", "igarch", "component", "aparch", "egarch", "fiegarch")) {
  h <- rep(2,6)
  q <- 1.5
  effects <- c(0,0)
  difference <- choose(-.25,0:2)*(-1)^(0:2)
  advance <- function(e,t) {
    z <- e/sqrt(h[t+1])
    g <- .22*(abs(z)-sqrt(2/pi)) - .05*z
    switch(family,
      garch=.2+.05*e^2+.1*L[t]+.2*h[t+1]+.3*h[t],
      gjr=.2+(.1+.15*(e<0))*e^2+.6*h[t+1],
      igarch=.2+.1*e^2+.9*h[t+1],
      component=q[t+1]+.08*e^2+.55*h[t+1]-.63*q[t],
      aparch=(.2+.1*(abs(e)-.2*e)^1.5+.6*h[t+1]^.75)^(4/3),
      egarch=exp(.2+.45*log(h[t+1])+g),
      fiegarch=exp(.11+.45*log(h[t+1])+g+sum(difference[2:3]*effects[c(t+1,t)])))
  }
  for(t in 1:4) {
    q <- c(q,.2+.9*q[t]+.1*(y[t]^2-h[t+1]))
    h[t+2] <- advance(y[t],t)
    z <- y[t]/sqrt(h[t+1])
    effects <- c(effects,.22*(abs(z)-sqrt(2/pi))-.05*z)
  }
  q <- c(q,.2+.9*q[5])
  integral <- function(z) dnorm(z)*advance(sqrt(h[6])*z,5)
  print(family)
  print(c(h[2:6],integrate(integral,-12,12,rel.tol=1e-12)$value))
  if (family=="component") print(q)
}
# Direct polynomial multiplication of (1-phi L)(1-L)^d/(1-beta L).
d <- .4
w <- convolve(c(1,-.2),rev(choose(d,0:3)*(-1)^(0:3)),type="open")
lambda <- -convolve(w,rev(.3^(0:3)),type="open")[2:4]
print(lambda)
print(c(2,.2/.7+embed(c(2,L),3)%*%lambda))

h <- c(2,.2+.1*y[1:3]^2)
z <- y/sqrt(h)
a <- sqrt(gamma(1/1.5)/gamma(2))
print(c(sum(dnorm(y,sd=sqrt(h),log=TRUE)),
        sum(dt(z*sqrt(1.5),6,log=TRUE)+.5*log(1.5/h)),
        sum(log(1.5/(2*a*gamma(1/1.5)*sqrt(h)))-(abs(z)/a)^1.5)))

# Analytic Gaussian ARCH(1) scores and observed information.
y <- unlist(jsonlite::fromJSON("tests/golden/volatility.json",simplifyVector=FALSE)$cases[[1]]$y)
n <- length(y)
X <- rbind(c(0,0),cbind(1,y[-n]^2))
variances <- function(p) as.vector(X%*%p)+c(.4169157219649986,rep(0,n-1))
scores <- function(h) X*(.5*(y^2/h-1)/h)
fit <- optim(c(.2,.1),function(p) -sum(dnorm(y,sd=sqrt(variances(p)),log=TRUE)),
             function(p) -colSums(scores(variances(p))), method="L-BFGS-B",
             lower=c(1e-8,1e-8), upper=c(10,.999999), control=list(factr=1))
print(fit)
h <- variances(fit$par)
S <- scores(h)
V <- solve(crossprod(X,X*((y^2/h-.5)/h^2)))
print(V)
print(V%*%crossprod(S)%*%V)
B <- crossprod(apply(scale(S,center=TRUE,scale=FALSE),2,cumsum))/n
print(diag(B)/diag(crossprod(S)))
print(sum(diag(solve(crossprod(S),B))))
z <- y/sqrt(h)
u <- z[-n]
print((n-1)*summary(lm(I(z[-1]^2)~I(u<0)+pmin(u,0)+pmax(u,0)))$r.squared)
# Additional density and dynamic MLEs. Parameters in natural units.
r <- y-.13
h0 <- .4169157219649986
lagged <- r[-n]
ar <- function(x,b,init=h0) c(init,as.numeric(filter(x,b,method="recursive",init=init)))
ged <- function(p) {
  h <- c(h0,p[1]+p[2]*lagged^2)
  if (min(h)<=0 || p[3]<=0) return(Inf)
  s <- p[3]
  scale <- sqrt(h*gamma(1/s)/gamma(3/s))
  sum(log(2*scale*gamma(1/s)/s)+(abs(r)/scale)^s)
}
normal <- function(h) if (any(!is.finite(h) | h<=0)) Inf else -sum(dnorm(r,sd=sqrt(h),log=TRUE))
igarch <- function(p) normal(ar(p[1]+p[2]*lagged^2,1-p[2]))
gjr <- function(p) normal(ar(p[1]+(p[2]+(lagged<0)*p[3])*lagged^2,p[4]))
aparch <- function(p) if (p[1]<=0 || p[2]<=0 || abs(p[3])>=1 || p[4]<=0 || p[5]<=0) Inf else normal(ar(p[1]+p[2]*(abs(lagged)-p[3]*lagged)^p[5],p[4],h0^(p[5]/2))^(2/p[5]))
figarch <- function(p) {
  j <- 0:14
  w <- convolve(c(1,-p[2]),rev(choose(p[3],j)*(-1)^j),type="open")
  v <- -convolve(w,rev(p[4]^j),type="open")[2:15]
  normal(c(h0,p[1]/(1-p[4])+embed(c(rep(h0,13),lagged^2),14)%*%v))
}
component <- function(p) {
  q <- h <- rep(h0,n)
  for (t in 1:(n-1)) {
     q[t+1] <- p[1]+p[4]*q[t]+p[5]*(r[t]^2-h[t])
     h[t+1] <- q[t+1]+p[2]*(r[t]^2-q[t])+p[3]*(h[t]-q[t])
  }
  normal(h)
}
fiegarch <- function(p) {
  w <- choose(-p[4],0:13)*(-1)^(0:13)
  h <- rep(h0,n)
  shock <- rep(0,n+13)
  for (t in 1:(n-1)) {
    z <- r[t]/sqrt(h[t])
    shock[t+13] <- p[2]*(abs(z)-sqrt(2/pi))+p[3]*z
    h[t+1] <- exp(p[1]+p[5]*(log(h[t])-p[1])+sum(shock[(t+13):t]*w))
  }
  normal(h)
}
refine <- function(fn,p){
    x <- optim(p,fn,method="BFGS",control=list(reltol=1e-14,ndeps=rep(1e-6,length(p))),hessian=TRUE)
    print(x$par)
    print(x$value)
    stopifnot(x$convergence==0,all(eigen(x$hessian)$values>0))
    print(eigen(x$hessian)$values)
}
refine(ged,c(.2,.1,1.5))
refine(gjr,c(.08,.05,.1,.7))
refine(aparch,c(.08,.1,.1,.7,1.5))
refine(figarch,c(.08,.2,.4,.3))
refine(fiegarch,c(-.9,.1,-.05,.2,.5))

# A separate sample with identifiable permanent and transitory innovations.
# Fixed seed and coefficients, no production recursion.
set.seed(66)
z <- rnorm(400)
h0 <- 1
h <- q <- rep(1,n)
for(t in 1:(n-1)){
  shock <- h[t]*(z[t]^2-1)
  q[t+1] <- .015+.985*q[t]+.08*shock
  h[t+1] <- q[t+1]+.5*(h[t]-q[t])+.2*shock
}
r <- z*sqrt(h)
lagged <- r[-n]
writeLines(sprintf("%.17g",r),"tests/golden/conditional_variance_returns.txt")
refine(igarch,c(.01,.1))
refine(component,c(.015,.2,.3,.985,.08))
# Laplace exponential shock correction, integrating both tails directly.
h <- 2
for(e in c(-2,1,-1,.5)){
  z <- e/sqrt(h)
  h <- exp(.2+.45*log(h)+.22*(abs(z)-sqrt(.5))-.05*z)
}
f <- function(z) exp(.2+.45*log(h)+.22*(abs(z)-sqrt(.5))-.05*z-sqrt(2)*abs(z))/sqrt(2)
print(c(h,integrate(f,-Inf,Inf,rel.tol=1e-12)$value))
