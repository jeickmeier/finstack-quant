# Independent point score, error decomposition and nested-model reference.
options(digits=17)
a <- c(10,12,11,14,15,13)
f <- c(9,14,10,12,14,14)
g <- c(10,13,12,13,16,13)
base <- c(7,8,10,12,11,14)
rms <- function(x) sqrt(mean(x^2))
v <- mean((f-a)^2)
print(c(mean(f-a),mean(abs(f-a)),sqrt(v),100*mean(abs((f-a)/a)),
    200*mean(abs(f-a)/(abs(f)+abs(a))), mean(abs(f-a))/2,
    sqrt(v)/(rms(f)+rms(a)), sqrt(v)/rms(a-base)))
print(c(mean(f-a)^2, (sd(f)-sd(a))^2*5/6, 2*sd(a)*sd(f)*(1-cor(f,a))*5/6)/v)
d <- (a-f)^2-(a-g)^2+(f-g)^2
w <- pmax(1-abs(outer(1:6,1:6,"-"))/2,0)
se <- sqrt(drop(crossprod(d-mean(d),w%*%(d-mean(d)))))/6
print(c(mean(d),mean(d)/se,pnorm(mean(d)/se,lower.tail=FALSE)))
