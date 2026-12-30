# Stage 9. Inputs and independent fixed targets are shared with the Rust
# integration cases listed in series.md. All tolerances are absolute.
using Test
import MacroEconometricModels as M

@assert VERSION == v"1.13.5" && pkgversion(M) == v"2.1.0"

function check_series(actual, target, tolerance)
    @test size(actual) == size(target)
    @test all(isapprox.(actual, target; atol=tolerance, rtol=0))
end

@testset "9.1 trend and cycle endpoints" begin
    impulse = Float64[1, 2, 10, 4, 5]
    @test_throws ArgumentError M.filter_hp(impulse; lambda=-1)
    hp = M.filter_hp(impulse; lambda=1)
    check_series(hp.trend, [1.291666666666667, 3.75, 5.916666666666666,
                            5.75, 5.291666666666666], 2e-13)
    check_series(hp.cycle, [-0.2916666666666666, -1.75, 4.083333333333334,
                            -1.75, -0.2916666666666666], 2e-13)
    boosted = M.filter_boosted_hp(impulse; lambda=1, stopping=:fixed, max_iter=2)
    @test_throws ArgumentError M.filter_boosted_hp(impulse; stopping=:fixed, max_iter=0)
    @test boosted.iterations == 2
    check_series(boosted.trend, [0.8177083333333334, 3.8229166666666665,
                                 6.71875, 5.822916666666666, 4.817708333333333], 2e-13)
    check_series(boosted.cycle, [0.1822916666666666, -1.8229166666666665,
                                 3.28125, -1.8229166666666665, 0.1822916666666666], 2e-13)

    levels = Float64[1, 2, 3, 5, 8, 4, 2, 7]
    ham = M.filter_hamilton(levels; h=2, p=2)
    @test ham.valid_range == 4:8
    check_series(ham.beta, [8.079541108986616, -0.9701720841300191, 0.3655831739961758], 2e-12)
    check_series(ham.cycle, [-1.5047801147227544, 2.0998087954110916, -0.3254302103250483,
                             -0.1460803059273433, -0.1235181644359461], 2e-12)
    bk = M.filter_baxter_king(levels; pl=3, pu=8, K=2)
    @test_throws ArgumentError M.filter_baxter_king(levels; pl=1, pu=8, K=2)
    @test bk.valid_range == 3:6
    check_series(bk.cycle, [-0.779466588262586, 1.1928518785301243,
                            2.6386683081342284, -0.9954136145843975], 2e-13)
end

@testset "9.2 fixed-order root statistics" begin
    y = Float64[2, 1, 3, 2, 4, 5, 3, 4, 2, 5, 4, 7, 8, 8, 3, 6, 2, 1, 3, 1, 3, 6, 4, 2]
    adf = M.test_adf(y; trend=:constant, lags=1)
    @test (adf.lags, adf.nobs) == (1, 22)
    @test adf.statistic ≈ -2.332752699204124 atol=2e-12 rtol=0
    kpss = M.test_kpss(y; trend=:trend, bandwidth=2)
    @test (kpss.bandwidth, kpss.nobs) == (2, 24)
    @test kpss.statistic ≈ 0.1318078942850803 atol=2e-12 rtol=0
end

@testset "9.3 Engle–Granger residual test" begin
    pair = Float64[3 2; 8 4; 8 3; 10 5; 10 6; 19 9; 18 8; 12 7;
                   21 10; 28 13; 19 11; 22 12; 30 15; 30 14; 33 16; 35 18]
    fit = M.test_engle_granger(pair; trend=:constant, lags=0)
    @test (fit.lags, fit.nobs) == (0, 16)
    @test fit.statistic ≈ -3.959161714976153 atol=2e-8 rtol=0
end

@testset "9.4–9.5 quarterly levels at the 2024Q4 origin" begin
    cyclical = Float64[1 2; 2 0; 3 -1; 2 1; 0 3; -1 1; -2 0; -1 1;
                       1 -2; 3 -1; 2 2; 0 3; 1 2; -1 1; -3 -1; -2 -3;
                       1 -1; 2 1; 3 3; 0 2; -2 0; -1 1; 0 -2; 2 -1]
    linked = Float64[1 3; 3 2; 2 4; 2 2; 5 3; 7 6; 6 7; 8 7;
                     6 6; 5 4; 7 5; 9 8; 11 10; 10 11; 8 8; 9 7;
                     12 11; 11 12; 14 12; 15 14; 13 14; 16 14; 16 17; 18 17]
    @test M.select_lag_order(cyclical, 2; criterion=:bic) == 2
    @test M.select_lag_order(linked, 2; criterion=:bic) == 2
    varfit = M.estimate_var(cyclical, 2; varnames=["output", "orders"])
    @test M.effective_nobs(varfit) == 22
    check_series(M.forecast(varfit, 2; ci_method=:none).forecast,
                 [2.4788066939277309 1.2867173774738274;
                  1.2595955155905261 2.4014352132464230], 1e-9)
    # Johansen case III includes an unrestricted constant in differences.
    vecm = M.estimate_vecm(linked, 2; rank=1, deterministic=3, method=:johansen)
    @test vecm.rank == 1
    check_series(M.forecast(vecm, 2; ci_method=:none).levels,
                 [18.399426470280858 18.322682237771840;
                  18.960863116141898 18.421903360736991], 1e-9)
end

@testset "9.6 estimated recursive impact and variance shares" begin
    y = Float64[1 3; 2 1; 3 2; 0 -2; 1 -1; -2 3; -1 0; 2 4;
                0 1; -1 -2; 4 2; -2 1; 0 -1; 1 3; 3 -1; -3 2]
    fit = M.estimate_var(y, 1)
    response = M.irf(fit, 3; method=:cholesky, ci_method=:none)
    check_series(response.values[1, :, :],
                 [1.8871286822934503 0.0; 0.21678997989956955 1.6800430746787367], 1e-11)
    shares = M.fevd(fit, 2; method=:cholesky).proportions
    @test size(shares) == (2, 2, 2)
    check_series(shares[:, :, 1], [1.0 0.0; 0.01637818338143242 0.9836218166185676], 1e-11)
    check_series(shares[:, :, 2], [0.9991879306866206 0.0008120693133794762;
                                   0.01653996823661603 0.983460031763384], 1e-11)
end

@testset "9.9 matched six-origin point scores" begin
    actual = Float64[10, 12, 11, 14, 15, 13]
    small = Float64[9, 14, 10, 12, 14, 14]
    result = M.forecast_evaluate(actual, small; seasonal_period=1, insample=Float64[5, 7])
    @test result.n == 6
    @test result.metrics[2:7] == ["MAE", "RMSE", "MAPE", "sMAPE", "MASE", "U1"]
    check_series(result.values[1, 2:7],
                 [1.3333333333333333, 1.4142135623730951, 10.733710733710733,
                  10.853885869009886, 0.6666666666666666, 0.05667801579868782], 2e-12)
    check_series(result.decomp[1, :],
                 [0.055555555555555566, 0.053334043989697155, 0.8911104004547474], 2e-12)
end
