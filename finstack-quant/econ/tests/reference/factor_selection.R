# Independent LAPACK and direct DFT controls, run from the workspace root.
invisible(capture.output(source("finstack-quant/econ/tests/reference/generalized_factors.R")))
windows <- c(5, 6, 7, 8)
print(floor(4 * (windows / 100)^(2 / 9)))
scale_ref <- sqrt(colMeans(scale(z[1:8, ], scale = FALSE)^2))
scores <- sapply(windows, function(w) {
  mean(sapply(9:10, function(t) {
    fit <- recover(z[(t - w):(t - 1), ])
    mean(((fit$forecasts[1, ] - z[t, ]) / scale_ref)^2)
  }))
})
print(scores)
winner <- windows[which.min(scores)]
print(winner)
for (t in 11:12) {
  fit <- recover(z[(t - winner + 1):t, ])
  print(fit$now[winner, ])
  print(fit$ratios)
}
print(recover(z[5:12, ])$ratios)

# Integrated control. All training samples and pilot targets use changes.
changes <- diff(z)
scale_ref <- sqrt(colMeans(scale(changes[1:7, ], scale = FALSE)^2))
scores <- sapply(c(6, 7), function(w) {
  mean(sapply(8:9, function(t) {
    fit <- recover(changes[(t - w):(t - 1), ])
    mean(((fit$forecasts[1, ] - changes[t, ]) / scale_ref)^2)
  }))
})
print(scores)
winner <- c(6, 7)[which.min(scores)]
print(winner)
level <- z[10, ]
for (t in 10:11) {
  fit <- recover(changes[(t - winner + 1):t, ])
  level <- level + fit$now[winner, ]
  print(level)
}

# A missing pilot target also leaves a hole in the next training window.
rag <- z
rag[9, 4] <- NA
sc <- sqrt(colMeans(scale(rag[1:8, ], scale = FALSE)^2))
loss <- sapply(c(6, 7, 8), function(w) {
  mean(unlist(lapply(9:10, function(t) {
    fit <- recover(rag[(t - w):(t - 1), ])
    ((fit$forecasts[1, ] - rag[t, ]) / sc)^2
  })), na.rm = TRUE)
})
print(loss)
w <- c(6, 7, 8)[which.min(loss)]
print(w)
for (t in 11:12) print(recover(rag[(t - w + 1):t, ])$now[w, ])
