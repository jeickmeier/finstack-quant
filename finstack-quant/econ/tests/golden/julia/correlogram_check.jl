using Test
using MacroEconometricModels

# Synthetic complete regular sample used by the Rust correlogram comparison.
y = [4.0, 3.0, 2.0, 8.0, -2.0, 1.0, 6.0, 5.0, 1.0, 7.0, -3.0, 4.0]
x = [2.0, 1.0, 4.0, 0.0, -2.0, -3.0, 2.0, 3.0, -4.0, 6.0, 2.0, 0.0]
r = acf_pacf(y; lags=4, method=:levinson, conf_level=0.95)
c = ccf(y, x; lags=4, conf_level=0.95)
# The Rust test compares these regular-sample estimates with base R.
@test r.acf ≈ [-31/63,-1/18,1/9,-2/21] atol=1e-12
@test r.pacf ≈ [-0.492063492063492,-0.392785904255319,-0.18759532282664,-0.213739735814463] atol=1e-12
@test last(r.q_stats) ≈ 4.17071241515686 atol=1e-12
@test c.ccf ≈ [0.205635424535863,0.250305292038035,-0.310378562127163,-0.000770170129347791,
               0.425133911399986,-0.342725707559771,0.0916502453923882,-0.138630623282604,
               -0.114755349272822] atol=1e-12
println((input_y=y, input_x=x, method=:levinson, lags=4,
         acf=r.acf, pacf=r.pacf, ljung_box=r.q_stats, q_pvalues=r.q_pvalues,
         ccf_y_x=c.ccf))

U = hcat(y, x)
for kernel in (:bartlett, :parzen)
    omega = lrcov(U; kernel=kernel, bandwidth=3, prewhiten=false, demean=true)
    println((method=:lrcov, kernel=kernel, bandwidth=3,
             prewhiten=false, demean=true, covariance=omega))
    target = kernel == :bartlett ?
        [2.75 0.776041666666667; 0.776041666666667 4.05613425925926] :
        [2.85416666666667 1.14561631944444; 1.14561631944444 4.51714409722222]
    @test omega ≈ target atol=1e-12
end

# Gap-specific synthetic example: the pinned vector API has no period-index
# argument, so it treats sorted observations as consecutive. This reports its
# result for comparison while making that calendar convention explicit.
gap_periods = [4, 1, 2, 7, 5, 3, 8]
gap_values = [8.0, 1.0, 3.0, 9.0, 2.0, 5.0, 4.0]
gap_other = [1.0, 4.0, 0.0, 3.0, 6.0, 2.0, 5.0]
order = sortperm(gap_periods)
sorted_gap_values = gap_values[order]
sorted_gap_other = gap_other[order]
gap_result = acf_pacf(sorted_gap_values; lags=3, method=:levinson, conf_level=0.95)
gap_cross = ccf(sorted_gap_values, sorted_gap_other; lags=3, conf_level=0.95)
println((gap_periods=sort(gap_periods), sorted_values=sorted_gap_values,
         api_assumption=:consecutive_rows, pair_counts_consecutive=length(sorted_gap_values) .- (0:3),
         acf=gap_result.acf, pacf=gap_result.pacf,
         ljung_box=gap_result.q_stats, q_pvalues=gap_result.q_pvalues,
         ccf=gap_cross.ccf))
for kernel in (:bartlett, :parzen)
    omega = lrcov(hcat(sorted_gap_values, sorted_gap_other); kernel=kernel,
                  bandwidth=3, prewhiten=false, demean=true)
    println((gap_lrcov_kernel=kernel, covariance=omega))
end
@test length(gap_result.acf) == 3
