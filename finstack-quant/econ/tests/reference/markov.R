# Offline independent controls. Rscript --vanilla finstack-quant/econ/tests/reference/markov.R
# Enumerate complete hidden paths. No filtering or smoothing recursions.
options(digits=16)
paths <- function(n,k) as.matrix(expand.grid(rep(list(seq_len(k)),n)))
prob <- function(z,pi,A){
    v <- pi[z[,1]]
    for(t in 2:ncol(z)) v <- v*A[cbind(z[,t-1],z[,t])]
    v
}
y <- c(-.7,.3,1.2,-.4,.8)
x <- c(.5,-.1,.7,1,-.3)
pi0 <- c(.4,.6)
A <- matrix(c(.8,.2,.3,.7),2,byrow=TRUE)
Phi <- matrix(c(.4,-.1,-.3,.15),2,byrow=TRUE)
v <- c(.5,1.2)
z <- paths(length(y),2)
w <- prob(z,pi0,A)
e <- sapply(seq_along(y),function(t) y[t]-c(-.8,1.1)[z[,t]]-x[t]*c(.2,-.4)[z[,t]])
for(t in 3:5){
    print(sum(w[z[,t]==1])/sum(w))
    density <- dnorm(e[,t],Phi[z[,t],1]*e[,t-1]+Phi[z[,t],2]*e[,t-2],sqrt(v[z[,t]]))
    print(log(sum(w*density)/sum(w)))
    w <- w*density
    print(sum(w[z[,t]==1])/sum(w))
}
print(log(sum(w)))
print(colSums((z[,3:5]==1)*w)/sum(w))
w <- w/sum(w)
# Exact Gaussian mixture for one step, integrating over all historical paths.
weights <- c(w*A[z[,5],1],w*A[z[,5],2])
m <- c(-.8+.4*.2+Phi[1,1]*e[,5]+Phi[1,2]*e[,4],
       1.1-.4*.4+Phi[2,1]*e[,5]+Phi[2,2]*e[,4])
sd <- rep(sqrt(v),each=nrow(z))
mu <- sum(m*weights)
print(c(sum(w*A[z[,5],1]),mu,sqrt(sum(weights*((m-mu)^2+sd^2)))))
for(p in c(.1,.5,.9)){
 q <- uniroot(function(q) sum(weights*pnorm(q,m,sd))-p,c(-10,10),tol=1e-13)$root
 print(c(q,sum(weights*dnorm(q,m,sd))))
}
# Mean at step two integrates the first future regime and the centered
# stochastic innovation (conditional mean zero).
mu2 <- p2 <- 0
for(a in 1:2) for(b in 1:2) {
 w2 <- w*A[z[,5],a]*A[a,b]
 mu2 <- mu2+sum(w2*(c(-.8,1.1)[b]+c(.2,-.4)[b]*(-.5)+
       Phi[b,1]*(Phi[a,1]*e[,5]+Phi[a,2]*e[,4])+Phi[b,2]*e[,5]))
 p2 <- p2+sum(w2*(b==1))
}
print(c(p2,mu2))

# Three states with a forbidden edge. The prior is stationary.
A3 <- rbind(c(.6,.4,0),c(.2,.5,.3),c(.1,.3,.6))
pi3 <- solve(rbind((t(A3)-diag(3))[1:2,],1),c(0,0,1))
print(pi3)
z3 <- paths(4,3)
w3 <- prob(z3,pi3,A3)
for(t in 1:4) w3 <- w3*dnorm(c(-1,-.1,1,.4)[t],c(-1,0,1)[z3[,t]],.7)
print(log(sum(w3)))
print(sapply(1:3,function(i)colSums(w3*(z3==i))/sum(w3)))

# Fit on complete paths in ordinary probability space using finite differences of
# the likelihood of the weighted Gaussian densities and transitions.
y <- c(-2,-1.4,-1.8,1.4,1.9,2.3,1.7,-2.3,-1.8,-1.6,2.3,1.8,1.6,-1.9)
x <- c(-1,0,1,1,-1,0,1,-1,0,1,1,-1,0,1)
z <- paths(length(y),2)
n <- ncol(z)
i <- z[,-n]
j <- z[,-1]
n11 <- rowSums(i==1 & j==1); n12 <- rowSums(i==1 & j==2)
n21 <- rowSums(i==2 & j==1); n22 <- rowSums(i==2 & j==2)
fit <- function(ar=0,reg=FALSE,sv=FALSE){
  # Transition counts capture the prior mass of each path.
  # Each column of D indexes a date and, for AR, previous and current state.
  g <- if (ar>0) expand.grid(prev=1:2,curr=1:2,t=2:n) else expand.grid(prev=1,curr=1:2,t=1:n)
  D <- sapply(seq_len(nrow(g)),function(r) {
    t <- g$t[r]
    if(ar>0) as.numeric(z[,t]==g$curr[r]&z[,t-1]==g$prev[r])
    else as.numeric(z[,t]==g$curr[r])
  })
  score <- function(theta) {
    a <- plogis(theta[1]); b <- plogis(theta[2])
    pi <- c(b,a)/(a+b)
    means <- theta[3:4]
    variance <- rep_len(exp(theta[seq(5,5+sv)]),2)
    slope <- if(reg) theta[seq(6+sv,7+sv)] else c(0,0)
    phi <- rep_len(if(ar>0) tail(theta,ar) else 0,2)
    M <- means[g$curr]+slope[g$curr]*x[g$t]
    if(ar>0) M <- M+phi[g$curr]*(y[g$t-1]-means[g$prev])
    ell <- dnorm(y[g$t],M,sqrt(variance[g$curr]),log=TRUE)
    mass <- log(pi[z[,1]]) + n11*log1p(-a)+n12*log(a)+n21*log(b)+n22*log1p(-b)+as.vector(D%*%ell)
    -log(sum(exp(mass)))
  }
  start <- c(-1,-1,-1.8,1.8,rep(-2,1+sv),rep(0,2*reg+ar))
  result <- optim(start,score,method="BFGS",control=list(reltol=1e-14,ndeps=rep(1e-6,length(start))))
  stopifnot(result$convergence==0)
  theta <- result$par
  print(c(loglik=-result$value,a=plogis(theta[1]),b=plogis(theta[2]),theta[3:4],
          exp(theta[5:(5+sv)]),tail(theta,2*reg+ar)))
}
fit(reg=TRUE)
fit(reg=TRUE,sv=TRUE)
fit(ar=1)
fit(ar=2,sv=TRUE)

# A deliberately overlapping intercept-only fit, so that multiple dates
# retain substantial posterior weight in both equations.
overlap <- c(-1.1,-.3,-.8,.25,.9,1.5,.55,-.75,.2,-.6,.15,1.1,.8,-.4)
path_mass <- function(theta) {
  a <- plogis(theta[1]); b <- plogis(theta[2])
  P <- rbind(c(1-a,a),c(b,1-b))
  w <- prob(z,c(b,a)/(a+b),P)
  for(t in seq_along(overlap)) {
    w <- w*dnorm(overlap[t],theta[2+z[,t]],exp(theta[5]/2))
  }
  w
}
opt <- optim(c(-1,-1,-.5,.5,log(.25)),function(theta) -log(sum(path_mass(theta))),
             method="BFGS",control=list(reltol=1e-14,ndeps=rep(1e-6,5)))
stopifnot(opt$convergence==0)
print(c(-opt$value,plogis(opt$par[1:2]),opt$par[3:4],exp(opt$par[5])))
w <- path_mass(opt$par)
print(colSums((z==1)*w)/sum(w))
