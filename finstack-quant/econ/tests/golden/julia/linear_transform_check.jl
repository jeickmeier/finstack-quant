using Test
using MacroEconometricModels

@testset "published stationarity transforms and inverses" begin
    levels = [100.0, 110.0, 121.0, 132.0, 145.2, 159.72]
    logs = log.(levels)
    growth = levels[2:end] ./ levels[1:end-1] .- 1
    expected = [
        [100.0, 110.0, 121.0, 132.0, 145.2, 159.72],
        [10.0, 11.0, 11.0, 13.199999999999989, 14.52000000000001],
        [1.0, 0.0, 2.1999999999999886, 1.3200000000000216],
        logs,
        logs[2:end] - logs[1:end-1],
        logs[3:end] - 2 .* logs[2:end-1] + logs[1:end-2],
        growth[2:end] - growth[1:end-1],
    ]
    anchor_counts = [0, 1, 2, 0, 1, 2, 2]
    for code in 1:7
        transformed = apply_tcode(levels, code)
        @test isapprox(transformed, expected[code]; rtol=2e-12, atol=2e-12)
        n = anchor_counts[code]
        anchors = n == 0 ? nothing : levels[1:n]
        restored = inverse_tcode(transformed, code; x_prev=anchors)
        target = n == 0 ? levels : levels[n+1:end]
        @test isapprox(restored, target; rtol=2e-12, atol=2e-12)
    end
end

@testset "ordinary least squares and HC0" begin
    x = [-2.0, -1.0, 0.0, 1.0, 2.0]
    y = [0.0, 0.0, 2.0, 3.0, 5.0]
    X = hcat(ones(length(x)), x)

    ols = estimate_reg(y, X; cov_type=:ols, varnames=["intercept", "x"])
    @test coef(ols) ≈ [2.0, 1.3] atol=1e-12 rtol=1e-12
    @test residuals(ols) ≈ [0.6, -0.7, 0.0, -0.3, 0.4] atol=1e-12 rtol=1e-12
    @test vcov(ols) ≈ [0.07333333333333335 0.0; 0.0 0.036666666666666674] atol=1e-12 rtol=1e-12
    @test nobs(ols) == 5

    hc0 = estimate_reg(y, X; cov_type=:hc0, varnames=["intercept", "x"])
    @test vcov(hc0) ≈ [0.044 -0.016; -0.016 0.0266] atol=1e-12 rtol=1e-12
end
