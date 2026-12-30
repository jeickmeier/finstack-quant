# Two 2019Q1-2024Q4 systems. Hold 2025Q1 and Q2 apart. Base R 4.6.1.
# Compare with unconstrained Gaussian OLS and rank-one reduced-rank regression.
options(digits=17)
cycle <- cbind(c(1,2,3,2,0,-1,-2,-1,1,3,2,0,1,-1,-3,-2,1,2,3,0,-2,-1,0,2),
               c(2,0,-1,1,3,1,0,1,-2,-1,2,3,2,1,-1,-3,-1,1,3,2,0,1,-2,-1))
linked <- cbind(c(1,3,2,2,5,7,6,8,6,5,7,9,11,10,8,9,12,11,14,15,13,16,16,18),
                c(3,2,4,2,3,6,7,7,6,4,5,8,10,11,8,7,11,12,12,14,14,14,17,17))
for (y in list(cycle,linked)) {
  n <- nrow(y)
  x <- cbind(1,y[1:23,],rbind(NA,y[1:22,]))
  bic <- sapply(c(3,5), function(k) {
      e <- lm.fit(x[-1,1:k],y[3:n,])$residuals
      log(det(crossprod(e)/22))+log(22)*2*k/22
  })
  p <- which.min(bic)
  xx <- x[p:23,1:(1+2*p)]
  model <- lm.fit(xx,y[(1+p):n,])
  newx <- c(1,y[n,],if(p==2)y[n-1,])
  first <- drop(newx%*%model$coefficients)
  second <- drop(c(1,first,if(p==2)y[n,])%*%model$coefficients)
  shocks <- model$residuals
  direct <- lm.fit(cbind(xx,shocks)[1:(23-p),],y[(p+2):n,])
  projection <- drop(c(newx,0,0)%*%direct$coefficients)
  if (identical(y,linked)) {
    lag <- y[p:23,]
    delta <- diff(y)[p:23,]
    controls <- cbind(rep(1,n-p),if(p==2)diff(y)[1:22,])
    z <- lm.fit(controls,lag)$residuals
    u <- lm.fit(controls,delta)$residuals
    root <- solve(crossprod(z),crossprod(z,u))%*%solve(crossprod(u),crossprod(u,z))
    beta <- eigen(root)$vectors[,1]
    reduced <- lm.fit(cbind(controls,lag%*%beta),delta)
    forecast <- function(last,prior) {
      last + drop(c(1,if(p==2)last-prior,sum(last*beta))%*%reduced$coefficients)
    }
    first <- forecast(y[n,],y[n-1,])
    second <- forecast(first,y[n,])
  }
  print(list(bic=bic,order=p,first=first,second=second,projection=projection))
}
