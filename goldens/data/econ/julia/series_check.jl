# Stage 9. Independent references and matched samples are listed in series.md.
# All tolerances are absolute.
using Test
using DataFrames: DataFrame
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

@testset "9.1 consecutive calendar kernels" begin
    z = Float64[1 4; 3 0; 5 2; 8 1; 2 6; 9 3; 4 5]
    for (kernel, target) in (
        (:tukey_hanning, [4.5792793627735096 2.3527766717591012;
                          2.3527766717591021 3.5397392275788606]),
        (:quadratic_spectral, [4.3150163945382234 2.5234871175708831;
                               2.5234871175708835 2.8598788319819684]),
    )
        fit = M.lrcov(z; kernel=kernel, bandwidth=3, prewhiten=false, demean=true)
        check_series(fit, target, 1e-13)
    end
end

@testset "9.1 spectral units and phase order" begin
    sine = Float64[0, 1, 0, -1]
    cosine = Float64[1, 0, -1, 0]
    p = M.periodogram(sine; window=:rectangular)
    check_series(p.freq, [0.0, 1.5707963267948966, 3.141592653589793], 2e-12)
    check_series(p.density, [0.0, 0.15915494309189535, 0.0], 2e-12)
    for (x, y, phase) in ((cosine, sine, -1.5707963267948966),
                          (sine, cosine, 1.5707963267948966))
        pair = @test_logs (:warn, r"Squared coherence") M.cross_spectrum(
            x, y; window=:rectangular, segment_length=4, overlap=0.0)
        @test pair.phase[2] ≈ phase atol=2e-12 rtol=0
        check_series(pair.coherence, [0.0, 1.0, 0.0], 2e-12)
        check_series(pair.gain, [0.0, 1.0, 0.0], 2e-12)
    end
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

@testset "9.7 invertible, reciprocal and mixed shocks" begin
    y = reshape(Float64[1, 0, -1, 0, 1, 0, -1, 0], 8, 1)
    reps = M.blaschke_representations([[0.5;;]], [1.0;;]; tol=1e-6)
    @test length(reps) == 2
    @test reps[1].regime == :fundamental
    @test reps[2].regime == :purely_nonfundamental
    @test only(reps[2].Theta) ≈ 2.0 atol=1e-9 rtol=0
    @test only(reps[2].Sigma) ≈ 0.25 atol=1e-9 rtol=0
    for (ma, impact, target) in (
        ([0.5;;], [1.0;;], [-0.5, -0.75, 0.375, 0.8125, -0.40625, -0.796875]),
        ([2.0;;], [0.5;;], [-0.8125, -0.375, 0.75, 0.5, -1.0, 0.0]),
    )
        filtered = M.ssvarma_filter_shocks(y, [ma], impact; tol=1e-6)
        check_series(filtered.shocks[2:7, 1], target, 1e-9)
    end
    u = Float64[0 1; -0.5 0.25; 0 0; 2 1; -2.5 -0.75; 1.5 -0.25]
    ma = [Float64[2 0.5; 0 0.25]]
    C = Float64[1 0; 0 1]
    @test M.fundamentalness_regime(ma, C; tol=1e-6).regime == :mixed_nonfundamental
    @test length(M.blaschke_representations(ma, C; tol=1e-6)) == 4
    check_series(M.ssvarma_filter_shocks(u, ma, C; tol=1e-6).shocks,
                 Float64[0 1; -1 0; 2 0; -2 1; 1 -1; 0 0], 1e-9)
    flips = M.blaschke_representations([Float64[0 -0.5; 0.5 0]], C; tol=1e-6)
    @test length(flips) == 2
    @test flips[2].n_nonfundamental == 2
    @test flips[2].Theta[2, 1, 1] ≈ 2.0 atol=1e-9 rtol=0
    @test flips[2].Sigma[1, 1] ≈ 0.25 atol=1e-9 rtol=0
    @test_throws M.IdentificationError M.blaschke_representations([[1.0000001;;]], [1.0;;]; tol=1e-6)
end

@testset "9.7 sufficient information by shock" begin
    u = Float64[1 -1; -1 2; 0 1; 2 0; -2 -2; 1 -1; -1 2; 2 -1; -2 1; 1 -2; 0 0; -1 1]
    f = reshape(Float64[2, 1, 0, -2, -1, 0, 1, 2, 3, -2, 0, 1], 12, 1)
    for (j, stat, prob) in (
        (1, 0.156441717791412, 0.858090040947299),
        (2, 0.0817889945541744, 0.922333883038497),
    )
        fit = M.test_sufficient_information(u[:, [j]], f; r_max=1, p_f=2)
        @test only(fit.f_statistics) ≈ stat atol=1e-9 rtol=0
        @test only(fit.f_pvalues) ≈ prob atol=1e-9 rtol=0
    end
end

@testset "9.8 complete local projections with one lag" begin
    x = Float64[-1, 2, 0, 1, -2, 3, -1, 2, 1, -3, 0, 1, -1, 2, 0, -2, 3, -1, 1, 2]
    y = Float64[2, 7, 3, 7, -1, 6, 2, 8, 4, -1, 3, 4, 1, 6, 2, -2, 10, 2, 5, 8]
    fit = M.estimate_lp(hcat(y, x), 2, 2; lags=1, response_vars=[1], cov_type=:white)
    @test fit.T_eff == [19, 18, 17]
    check_series([b[2, 1] for b in fit.B],
                 [1.8530384147772123, -1.1475261668319849, 0.5231108725472652], 2e-9)
    check_series([v[2, 2] for v in fit.vcov],
                 [0.038020405529936074, 0.24436552140748047, 0.12935066117756946], 2e-9)
end

@testset "9.8 heterogeneous panel causality" begin
    reader = raw"""
        panel <- jsonlite::read_json(commandArgs(TRUE)[1], simplifyVector=TRUE)
        cat(panel$entities, "\n", panel$periods, "\n", panel$values[,1], "\n", panel$values[,2])
    """
    fixture = "finstack-quant/econ/tests/data/panel_var.json"
    data = readchomp(Cmd(["Rscript", "--vanilla", "-e", reader, fixture]))
    unit, date, a, b = [parse.(Int, split(line)) for line in split(data, '\n')]
    pd = M.xtset(DataFrame(; unit, date, a, b), :unit, :date)
    fit = M.test_dh_causality(pd, :a, :b; lags=1, n_boot=0, seed=37)
    @test fit.N == 8
    @test fit.n_skipped == 0
    @test fit.W_i[1] ≈ 1.1049921787038524 atol=2e-9 rtol=0
    @test fit.Wbar ≈ 3.286344034453574 atol=2e-9 rtol=0
    @test fit.Zbar ≈ 4.572688068907148 atol=2e-9 rtol=0
    @test fit.Ztilde ≈ 1.506377555607358 atol=2e-9 rtol=0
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
