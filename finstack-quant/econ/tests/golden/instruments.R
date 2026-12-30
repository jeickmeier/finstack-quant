options(digits=16)
n <- 16
set.seed(311)
z <- matrix(sample(-5:5,n*3,TRUE), ncol=3)
d <- cbind(z[,1]+z[,2]+sample(-3:3,n,TRUE),z[,3]+sample(-3:3,n,TRUE))
y <- 3+2*d[,1]-d[,2]+sample(-6:6,n,TRUE)
x <- cbind(1,d)
Z <- cbind(1,z)
a <- scale(cbind(y,d),scale=FALSE)
b <- qr.resid(qr(Z),cbind(y,d))
h <- qr.fitted(qr(Z),x)
print(t(z)); print(t(d)); print(y)
liml <- min(eigen(solve(crossprod(b),crossprod(a)))$values)
print(liml)
print(liml-1/12)
print(coef(lm(y~d)))
for (k in c(0,1,liml,liml-1/12,0.5)) {
  w <- x-k*(x-h)
  B <- solve(crossprod(w,x),t(w))
  beta <- B%*%y; print(c(k,beta))
  e <- y-x%*%beta
  print(diag(tcrossprod(B))*sum(e^2)/13)
  print(diag(tcrossprod(B%*%diag(as.numeric(e))))*16/13)
  if (k==1) {
    S <- n*summary(lm(e~z))$r.squared
    print(c(S,pchisq(S,1,lower.tail=FALSE)))
  }
}
print(summary(lm(d[,1]~z))$r.squared);print(summary(lm(d[,2]~z))$r.squared)
print(summary(lm(d[,1]~z))$fstatistic)
print(4*min(eigen(solve(crossprod(b[,2:3]),crossprod(a[,2:3]-b[,2:3])))$values))
# Orthogonal scalar null contrasts with e_y and e_d linearly independent.
print(qf(.95,1,5))
print(2+ c(-1,1)*sqrt(5/qf(.95,1,5)-.25^2))
