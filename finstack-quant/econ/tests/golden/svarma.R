# Offline independent controls. Run Rscript --vanilla from the repository root.
options(digits=17)
# For a scalar MA the inverse is stats::filter forward or backward.
inverse <- function(y,b) {
    if (abs(b)<1) return(as.numeric(filter(y,-b,method="recursive")))
    c(rev(as.numeric(filter(rev(y[-1])/b,-1/b,method="recursive"))),0)
}
score <- function(e,b,H,method) {
    u <- e/H
    logjac <- -length(u)*(log(abs(H))+log(max(1,abs(b))))
    if (method=="student") {
        s <- sqrt(4/6)
        return(logjac+sum(dt(u/s,6,log=TRUE)-log(s)))
    }
    logjac+sum(dlogis(u,scale=sqrt(3)/pi,log=TRUE))
}
y <- c(1,0,-1,0,1,0,-1,0)
for (b in c(.5,2)) {
    H <- if (b<1) 1 else .5
    e <- inverse(y,b)[2:7]
    print(c(e/H,score(e,b,H,"student")))
}
# Direct matrix implementation of (3.10) using orthogonal projection
# and Gaussian Euclidean-distance kernels. No component-wise loops.
U <- cbind(c(1,-1,0,2,-2,1,-1,2,-2,1,0,-1),
           c(-1,2,1,0,-2,-1,2,-1,1,-2,0,1))
F <- c(2,1,0,-2,-1,0,1,2,3,-2,0,1)
n <- nrow(U)
h <- 4
w <- (1-(1:(h-1))/h)^2
M <- function(j,index) {
    m <- length(index)
    P <- diag(m)-matrix(1/m,m,m)
    K <- exp(-as.matrix(dist(U[index-j,]))^2/2)
    P%*%K%*%P
}
d <- center <- variance <- 0
for (j in 1:(h-1)) {
    s <- (j+1):n
    A <- tcrossprod(U[s,])*M(j,s)
    d <- d+w[j]*sum(A)/length(s)
    center <- center+w[j]*mean(diag(A))
    for (l in 1:(h-1)) {
        t <- (max(j,l)+1):n
        B <- tcrossprod(U[t,])^2*M(j,t)*M(l,t)
        variance <- variance+2*w[j]*w[l]*mean(B)
    }
}
z <- (d-center)/sqrt(variance)
print(c(d,center,variance,z,pnorm(z,lower.tail=FALSE)))
for(j in 1:2) print(as.numeric(anova(lm(U[3:n,j]~1),lm(U[3:n,j]~F[2:11]+F[1:10]))[2,5:6]))
# Fixed centered input in the iterative controls. Distinct from filter checks.
set.seed(12132026)
shocks <- round(rt(40,6),1)
sample_y <- shocks + 0.5*c(0,head(shocks,-1))
dput(sample_y)
# Independent profile maximization over scalar coefficient and scale.
# Root the exact scale score at each candidate, then optimize by Brent.
for (method in c("student","logistic")) {
    for (flip in c(FALSE,TRUE)) {
        profile <- function(root,report=FALSE) {
            b <- if (flip) 1/root else root
            e <- inverse(sample_y,b)[4:37]
            gradient <- function(H) {
                u <- e/H
                if (method=="student") return(sum(7*u*u/(4+u*u)-1))
                z <- pi*u/sqrt(3)
                sum(z*tanh(z/2)-1)
            }
            H <- uniroot(gradient,c(.001,100),tol=1e-13)$root
            ll <- score(e,b,H,method)
            if(report) return(c(b,H,ll))
            ll
        }
        fit <- optimize(profile,c(.001,.999),maximum=TRUE,tol=1e-12)
        print(c(method,flip))
        print(profile(fit$maximum,TRUE))
    }
}
# One-dimensional GMM pilot and independent parameterization of the
# identity-weighted independence criterion. Use nlminb with reciprocal
# coefficient below unity for the flipped model.
n <- length(sample_y)
A <- embed(sample_y,4)
e <- residuals(lm(A[,1]~0+A[,2:4]))
x <- head(e,-1)
Z <- A[-1,2:4]
b0 <- unname(coef(lm(A[-1,1]~0+fitted(lm(x~0+Z)))))
s0 <- sqrt(mean((A[-1,1]-b0*x)^2))
print(c(b0,s0))
for (flip in c(FALSE,TRUE)) {
    g <- function(p){
        b <- if(flip) 1/p[1] else p[1]
        u <- inverse(sample_y,b)[4:37]/p[2]
        powers <- cbind(u,u^2-1,u^3-u)
        B <- crossprod(powers[-1,],powers[-34,])/33
        sum(c(mean(u),mean(u^2)-1,B[1,],B[2,1:2],B[3,1])^2)
    }
    res <- nlminb(c(b0,if(flip)b0*s0 else s0),g,lower=c(.001,.001),upper=c(.999,100),
                  control=list(rel.tol=1e-14))
    print(c(if(flip)1/res$par[1] else res$par[1],res$par[2],res$objective))
}
# Planted ARMA(1,1) with nonunit contemporaneous loading.
u <- 2*c(1,-1,2,-2,1,-1,0)
print(c(0,as.numeric(filter(u+0.5*c(0,head(u,-1)),0.25,method="recursive"))))
# A coupled explosive root and a stable conjugate pair.
B <- rbind(c(2,.25,-.125),c(0,0,-.5),c(0,.5,0))
E <- rbind(c(0,1,-1),c(-1,0,2),c(2,0,1),c(-2,1,-1),c(1,-1,-1),c(0,0,0))
print(E+rbind(c(0,0,0),head(E,-1))%*%t(B))
