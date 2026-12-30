# Offline controls only. No invocation by tests. Base R stats, FFT via mvfft.
options(digits = 17)
y <- c(2, -1, 0, 5, 2, 3, -2, 3, 0, 1, -1, 0, 3)
x <- c(-1, 2, 1, 0, 0, 5, 2, 1, -2, 3, 4, 3, 2)
z <- cbind(y, x)
# Match R taper, demean, bin width, one-sided folding, retaining DC separately.
spec <- spec.pgram(z[1:8,], plot = FALSE, taper = .25, demean = TRUE,
                   detrend = FALSE, fast = FALSE)
print(spec$spec * c(2,2,2,1) / 8)
print(spec$phase)
# Complete length-seven segments, hop five, one trailing observation discarded.
# Smoothed estimates via R's ordinary circular Daniell kernel, including DC.
segment <- function(rows) {
    sample <- z[rows, ]
    ft <- mvfft(scale(sample, center = TRUE, scale = FALSE))
    cbind(Mod(ft)^2, ft[,1] * Conj(ft[,2])) / 49
}
two <- (segment(1:7) + segment(6:12)) / 2
average <- function(v) kernapply(v, kernel("daniell", 1), circular = TRUE)
bins <- apply(two, 2, average)[1:4,] * c(1,2,2,2)
cross <- bins[,3]
print(cbind(Re(bins[,1:2]), re = Re(cross), im = Im(cross),
            phase = Arg(cross), gain = Mod(cross) / Re(bins[,2]),
            coherence = Mod(cross)^2 / Re(bins[,1]) / Re(bins[,2])))
