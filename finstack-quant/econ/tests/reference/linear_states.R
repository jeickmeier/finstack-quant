# Standalone base R reference only. Joint conditioning in observation space.
options(digits = 16)
ll <- function(x,V) drop(-0.5*(length(x)*log(2*pi)+log(det(V))+crossprod(x,solve(V,x))))
conditional <- function(times,z,R,cross,y,keep,n,h) {
    states <- 0:(n+h-1)
    M <- function(i,j) 1 + 0.25*outer(i,j,pmin)
    V <- M(times,times)*outer(z,z) + R +
        outer(z,cross) * outer(times,times,">") + outer(cross,z) * outer(times,times,"<")
    X <- M(states,times)*outer(rep(1,length(states)),z) +
        outer(rep(1,length(states)),cross) * outer(states,times,">")
    solve_on <- function(i,j) {
        if(!length(j)) return(c(0, M(states[i],states[i])))
        q <- solve(V[j,j,drop=FALSE],X[i,j])
        c(sum(q*y[j]), M(states[i],states[i])-sum(X[i,j]*q))
    }
    for(i in 1:n) {
        pred <- solve_on(i,intersect(keep,which(times < states[i])))
        post <- solve_on(i,intersect(keep,which(times <= states[i])))
        smooth <- solve_on(i,keep)
        print(c(pred,post,smooth))
    }
    F <- V[keep,keep,drop=FALSE]
    print(ll(y[keep],F))
    future <- which(times>=n)
    print(drop(V[future,keep,drop=FALSE]%*%solve(F,y[keep])))
    print(V[future,future,drop=FALSE]-V[future,keep,drop=FALSE]%*%solve(F,V[keep,future,drop=FALSE]))
}
conditional(0:5,rep(1,6),diag(3,6),rep(0.5,6),c(4,0,-1,2),c(1,3,4),4,2)
conditional(rep(0:3,each=2),c(1,2,3,1,0.5,-1,2,1),kronecker(diag(4),matrix(c(3,1,1,2),2)),rep(0,8),c(4,2,0,-1,2,0),c(1,2,4,5),3,1)

# Flat initial level, first date missing and observations at dates two and three.
# Direct GLS using the covariance of shocks alone.
V <- 0.25*outer(0:3,0:3,pmin)
j <- c(2,3)
y <- c(4,-1)
F <- V[j,j]+diag(3,2)
a <- solve(F,c(1,1))
mu <- sum(y*a)/sum(a)
b <- 1-V[,j]%*%a
print(mu+V[,j]%*%solve(F,y-mu))
print(diag(V-V[,j]%*%solve(F,V[j,])) + drop(b)^2/sum(a))
print(ll(diff(y),matrix(6.25,1,1)))

# Exact scalar stabilizing root, transition 1, Q=1/4, R=3, C=1/2.
P <- (-0.75+sqrt(0.75^2+2))/2
print(c(P,3*P/(P+3), P/(P+3), (P+0.5)/(P+3), 1-(P+0.5)/(P+3)))

# Two static diffuse coefficients reduce to ordinary regression with known scale.
x <- cbind(1,0:2)
y <- c(4,6,7)
fit <- lm.fit(x,y)
print(fit$coefficients)
print(solve(crossprod(x)))
print(drop(-0.5*(log(2*pi)+log(det(crossprod(x)))+crossprod(fit$residuals))))
print(drop(c(1,3)%*%fit$coefficients))
print(drop(1+c(1,3)%*%solve(crossprod(x),c(1,3))))
