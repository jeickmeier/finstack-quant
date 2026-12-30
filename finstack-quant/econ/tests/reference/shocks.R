# Offline base-R controls. Run from the root with
# Rscript --vanilla finstack-quant/econ/tests/reference/shocks.R
options(digits=16)
flat <- function(m) as.numeric(t(m))
lag <- matrix(c(.4,.2,0,.5),2,byrow=TRUE)
L <- matrix(c(2,0,1,1),2,byrow=TRUE)
sigma <- tcrossprod(L)
G <- sweep(sigma,2,sqrt(diag(sigma)),"/")
gfevd <- (G^2 + (lag%*%G)^2)/rowSums(L^2+(lag%*%L)^2)
print(rbind(G,lag%*%G,lag%*%lag%*%G))
print(gfevd)
print(gfevd/rowSums(gfevd))
# Adaptive quadrature of the actual complex transfer, independent of the
# closed-form finite cosine integral used by the production code.
band <- function(factor) {
    d <- lag%*%factor
    m <- matrix(0,2,2)
    for(i in 1:2) for(j in 1:2) {
        m[i,j] <- integrate(function(w) Mod(factor[i,j]+d[i,j]*exp(-1i*w))^2,
                            0,pi/2,rel.tol=1e-13)$value/pi
    }
    m / rowSums(L^2+(lag%*%L)^2)
}
print(band(L))
print(band(L)/rowSums(band(L)))
print(band(G))
print(band(G)/rowSums(gfevd))
print(band(G)/rowSums(band(G)))

# Noncommuting lag blocks, a rotated impact factor and external forcing.
A1 <- matrix(c(.3,.2,-.1,.4),2,byrow=TRUE)
A2 <- matrix(c(0,.1,.2,-.2),2,byrow=TRUE)
impact <- matrix(c(1,.5,-.5,1),2,byrow=TRUE)
C <- rbind(cbind(A1,A2),cbind(diag(2),matrix(0,2,2)))
power <- diag(4)
for(j in 0:4) {
    print(flat(power[1:2,1:2]%*%impact))
    power <- C%*%power
}
innov <- matrix(c(.5,-1.5,1,2,-1.5,2,1,-.5),2)
extra <- matrix(c(0,.5,.25,-.25,0,0,-.5,0),2)+c(.1,-.2)
propagate <- function(state,source) {
    path <- matrix(0,4,4)
    for(t in 1:4) {
        state <- C%*%state+c(source[,t],0,0)
        path[,t] <- state
    }
    print(as.numeric(path[1:2,]))
}
propagate(c(3,4,1,2),extra+innov)
propagate(c(3,4,1,2),matrix(0,2,4))
propagate(rep(0,4),extra)
propagate(rep(0,4),innov)

# Independent Gaussian covariance and finite-difference Jacobian of
# the cumulative paths and shares from a VAR(1), using the ML divisor.
Y <- matrix(c(1,3, 2,1, 3,2, 0,-2, 1,-1, -2,3, -1,0, 2,4, 0,1, -1,-2,
              4,2, -2,1, 0,-1, 1,3, 3,-1, -3,2),ncol=2,byrow=TRUE)
n <- nrow(Y)-1
X <- cbind(1,Y[1:n,])
fit <- lm.fit(X,Y[-1,])
B <- t(fit$coefficients[-1,])
S <- crossprod(fit$residuals)/n
print(fit$residuals[,1])
print(S)
v <- matrix(0,7,7)
v[1:4,1:4] <- kronecker(S, solve(crossprod(X))[-1,-1])
pairs <- list(c(1,1),c(1,2),c(2,2))
for(i in 1:3) for(j in 1:3) {
    a <- pairs[[i]][1]; b <- pairs[[i]][2]
    u <- pairs[[j]][1]; z <- pairs[[j]][2]
    v[i+4,j+4] <- (S[a,u]*S[b,z]+S[a,z]*S[b,u])/n
}
theta <- c(flat(B),S[1,1],S[1,2],S[2,2])
curve <- function(t) {
    M <- matrix(t[1:4],2,byrow=TRUE)
    K <- t(chol(matrix(t[c(5,6,6,7)],2)))
    Z <- K^2 + (M%*%K)^2
    c(flat(K),flat(K+M%*%K),flat(K+M%*%K+M%*%M%*%K),
      flat(K^2/rowSums(K^2)),flat(Z/rowSums(Z)))
}
jac <- apply(diag(1e-5,7),2,function(e)(curve(theta+e)-curve(theta-e))/2e-5)
half <- qnorm(.975)*sqrt(diag(jac%*%v%*%t(jac)))
print(curve(theta))
print(curve(theta)-half)
print(curve(theta)+half)

# Exact distribution over all iid Rademacher sequences, also the wild law,
# and over every length-two moving block composition.
u <- c(1,-1,-1,1,1,-1,-1,1)
law <- function(path) {
    a <- coef(lm(path ~ 0+c(1,head(path,-1))))[1]
    if (abs(a)>=.99999) return(NA_real_)
    unname(a)
}
iid <- apply(expand.grid(rep(list(c(-1,1)),8)),1,law)
blocks <- apply(expand.grid(rep(list(1:7),4)),1,function(x)law(u[as.numeric(rbind(x,x+1))]))
for(sample in list(iid,blocks)) {
    print(table(round(sample,3),useNA="always"))
    print(quantile(1+sample,c(.075,.925),na.rm=TRUE))
    print(quantile(1+sample+sample^2,c(.075,.925),na.rm=TRUE))
}
# Normalization by an estimated cross-response. Column 1 must hit -0.25 in
# equation 2. Uncertainty in L[2,1] is part of every nonconstant normalized IRF.
scaled <- function(t) {
    M <- matrix(t[1:4],2,byrow=TRUE)
    K <- t(chol(matrix(t[c(5,6,6,7)],2)))
    K[,1] <- K[,1] * (-.25/K[2,1])
    c(K[,1], (M%*%K)[,1], (M%*%M%*%K)[,1])
}
grad <- apply(diag(1e-6,7),2,function(e)(scaled(theta+e)-scaled(theta-e))/2e-6)
half <- qnorm(.975)*sqrt(diag(grad%*%v%*%t(grad)))
print(scaled(theta))
print(scaled(theta)-half)
print(scaled(theta)+half)
