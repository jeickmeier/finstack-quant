# Offline reference (R 4.6.1, MASS 7.3-65). Run manually, outside the tests.
options(digits = 17)
library(MASS)
y <- c(-4,-3,-2,-1,1,2,3,4,100)
report <- function(center, s, psi) {
  u <- (y - center)/s
  w <- psi(u)
  se <- sqrt(sum((s*u*w)^2))/sum(psi(u, deriv=1))
  print(c(center=center,scale=s,se=se,weight=w[9]))
}
for (psi in list(psi.huber, psi.bisquare)) {
  # MASS::rlm rounds qnorm(.75) to .6745. Match exact MAD scaling.
  scale <- function(b) median(abs(y-b))/qnorm(.75)
  m <- uniroot(function(b) sum((y-b)*psi((y-b)/scale(b))),
               c(-1,1), tol=1e-13)$root
  report(m, scale(m), psi)
}
# Optimize S scale directly over the location parameter, then solve
# the fixed-scale MM score. Neither step uses subsampling or IRLS.
rho <- function(u) 1 - pmax(1 - (u/1.54764)^2, 0)^3
sc <- function(b) uniroot(function(s) mean(rho((y-b)/s))-.5,
                          c(.01,1000), tol=1e-13)$root
sfit <- optimize(sc,c(-4,4),tol=1e-12)
report(sfit$minimum, sfit$objective,
       function(u,deriv=0) psi.bisquare(u, c=1.54764, deriv=deriv))
mm <- uniroot(function(b) sum((y-b)*psi.bisquare((y-b)/sfit$objective)),
              c(-4,4),tol=1e-13)
report(mm$root, sfit$objective, psi.bisquare)
# The two groups have separate intercepts. Use empirical quantiles
# and transform independent group locations to intercept and slope.
a <- c(0,1,3,5,100)
b <- c(2,3,6,9,10)
for (p in c(.25,.5,.75)) {
  qa <- quantile(a,p,type=1,names=FALSE)
  qb <- quantile(b,p,type=1,names=FALSE)
  r <- c(a-qa,b-qb)
  v <- function(e) length(e)*p*(1-p)/sum(dnorm(e,sd=2))^2
  print(c(qa,qb-qa,sum(r*(p-(r<0))),sqrt(v(a-qa)),
          sqrt(v(a-qa)+v(b-qb)), -v(a-qa)))
}
# Hall-Sheather rule with iid residual quantiles.
t <- .5
n <- 21
z <- qnorm(t)
h <- n^(-1/3)*qnorm(.975)^(2/3)*(1.5*dnorm(z)^2/(2*z^2+1))^(1/3)
density <- 2*h/diff(quantile(-10:10,c(t-h,t+h),type=7))
print(c(h,sqrt(t*(1-t)/n)/density))
# Two independent groups with identical errors, second location shifted by 2.
u <- (y-mm$root)/sfit$objective
var.mm <- sum((sfit$objective*u*psi.bisquare(u))^2) / sum(psi.bisquare(u,deriv=1))^2
print(c(sd.slope=sqrt(2*var.mm),covariance=-var.mm))
# A separate asymmetric sample moves the MM optimum away from its S start.
y <- c(-4,-3,-2,-1,1,2,3,4,7,100)
sfit <- optimize(sc,c(-4,4),tol=1e-12)
report(sfit$minimum, sfit$objective,
       function(u,deriv=0) psi.bisquare(u, c=1.54764, deriv=deriv))
mm <- uniroot(function(b) sum((y-b)*psi.bisquare((y-b)/sfit$objective)),
              c(-4,4),tol=1e-13)
report(mm$root, sfit$objective, psi.bisquare)
