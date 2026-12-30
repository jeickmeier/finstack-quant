# Offline reference, R 4.6.1 base. No Finstack libraries or generated observations.
# Rscript --vanilla finstack-quant/econ/tests/reference/bayesian_var.R
options(digits=15)
z <- matrix(c(2,1, 1,3, 3,4, -1,1, 1,-2, -1,0, 2,-1, 0,3, 2,1, -1,2, -2,1, 2,2),ncol=2,byrow=TRUE)
# Sequential conditional Student prediction and rank-one updating. Divide
# the marginal likelihood by the probability of any pseudo observations.
update <- function(B,V,S,df,X,Y,dummies=0) {
  evidence <- 0
  for(t in seq_len(nrow(X))) {
    a <- X[t,]
    error <- Y[t,]-drop(a%*%B)
    U <- V%*%a
    d <- 1+sum(a*U)
    f <- df-1
    W <- S*d/f
    if(t>dummies) {
      evidence <- evidence + log(f/2) - log(f*pi) - 0.5*log(det(W)) -
        ((f+2)/2)*log1p(sum(error*solve(W,error))/f)
    }
    V <- V - tcrossprod(U)/d
    B <- B + U%*%t(error)/d
    S <- S + tcrossprod(error)/d
    df <- df+1
  }
  list(coefficients=c(B), covariance=c(S/(df-3)),term=c(V),df=df,evidence=evidence)
}
x <- cbind(1,head(z,-1))
y <- tail(z,-1)
niw <- update(matrix(c(0,.4,-.1,1,.3,-.2),3),
    matrix(c(1,.2,.1,.2,.5,.05,.1,.05,.75),3),
    matrix(c(3,.75,.75,4),2),7,x,y)
print(niw)
# Non-diagonal NIW bivariate predictive mean and SD at step one.
a <- c(1,z[12,])
print(c(drop(a%*%matrix(niw$coefficients,3)),sqrt(diag(matrix(niw$covariance,2))*
                   (1+sum(a*(matrix(niw$term,3)%*%a))))))
# Two lags with both types of dummy data, conditioning on the first two levels.
mn <- function(theta) {
  B <- matrix(0,5,2)
  diag(B[2:3,]) <- c(.75,.25)
  V <- diag(c(10000,(theta[1]/c(1,2,2,4))^2))
  u <- colMeans(z[1:2,])
  Y <- rbind(diag(u)/theta[2],u/theta[3],z[3:12,])
  X <- rbind(cbind(0,diag(u),diag(u))/theta[2],
             c(1,u,u)/theta[3],cbind(1,z[2:11,],z[1:10,]))
  update(B,V,diag(c(1,4)),4,X,Y,3)
}
score <- function(lambda) mn(c(lambda,1.2,.75))$evidence
print(sapply(c(.1,.4,.8,2),score))
print(mn(c(.4,1.2,.75)))
start <- c(.4,1.2,.75)
loss <- function(v) -mn(exp(v))$evidence-sum(dlnorm(exp(v),log(start),.5,log=TRUE))
o <- optim(log(start),loss,method="Nelder-Mead",control=list(reltol=1e-14))
stopifnot(o$convergence==0)
print(o)
print(exp(o$par))
# Independent Minnesota prior, all coefficients stacked by equation.
# Derive conditional estimates via precision cross-products and R Wishart,
# independent of the Rust whitening QR and inverse-Bartlett sampler.
set.seed(809)
cross <- .25
sd <- c(100,.4,.4*cross/2,200,.4*2*cross,.4)
prior <- c(0,.75,0,0,0,.25)
precision <- diag(1/sd^2)
sigma <- S <- diag(c(1,4))
result <- matrix(0,60000,10)
for (i in seq_len(nrow(result))) {
   w <- solve(sigma)
   V <- solve(precision+kronecker(w,crossprod(x)))
   b <- V%*%(precision%*%prior +c(t(x)%*%y%*%w)) + t(chol(V))%*%rnorm(6)
   e <- y-x%*%matrix(b,3)
   sigma <- solve(rWishart(1,15,solve(S+crossprod(e)))[,,1])
   result[i,] <- c(b,sigma)
}
print(colMeans(result[-(1:1000),]))
print(apply(result[-(1:1000),],2,sd))
