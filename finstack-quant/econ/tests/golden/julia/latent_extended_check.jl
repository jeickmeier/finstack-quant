# Stage 10. See latent_extended.md for the independent controls and units.
using Test
import MacroEconometricModels as M

@assert VERSION == v"1.13.5" && pkgversion(M) == v"2.1.0"

@testset "10.1 stabilizing prediction, filtering and innovation gain" begin
    for (cross, predicted, filtered, gain, root) in (
        (nothing, 1.0, 0.75, 0.25, 0.75),
        ([0.5;;], 0.4253905296791061, 0.3725623627379128,
         0.1241874542459709, 0.7298437881283576),
    )
        fit = M.steady_state_kalman([1.0;;], [3.0;;], [1.0;;], [0.25;;]; G=cross)
        @test only(fit.P_pred) ≈ predicted atol=2e-11 rtol=0
        @test only(fit.P_filt) ≈ filtered atol=2e-11 rtol=0
        @test only(fit.K_gain) ≈ gain atol=2e-11 rtol=0
        @test only(fit.closed_loop_eigs) ≈ root atol=2e-11 rtol=0
    end
end

@testset "10.2 low-frequency memory estimates" begin
    y = Float64[2, -1, 4, 3, 1, -2, 3, 1, 0, 2, -3, -1]
    # Julia counts retained frequencies. Quant specifies the last bin.
    for (count, trim, d, se, p) in (
        (5, 0, -0.09788967697752664, 0.6036562875780933, 0.8711788493349391),
        (4, 1, -0.18874734595199774, 1.2788788584013735, 0.8826678192312285),
    )
        gph = M.test_gph(y; m=count, trim=trim)
        @test (gph.n, gph.m, gph.trim) == (12, count, trim)
        @test gph.d ≈ d atol=2e-12 rtol=0
        @test gph.se ≈ se atol=2e-12 rtol=0
        @test gph.pval ≈ p atol=2e-12 rtol=0
    end
    lw = M.test_local_whittle(y; m=5)
    @test (lw.n, lw.m) == (12, 5)
    @test lw.d ≈ -0.14825420943305118 atol=1e-7 rtol=0
    @test lw.pval ≈ 0.5073222406914124 atol=4e-7 rtol=0
    @test_throws ArgumentError M.test_gph(y; m=1)
end

@testset "10.3 quarterly X-11 regression and method selection" begin
    y = Float64[12,15,17,14,14,17,20,16,15,19,22,18,17,20,24,19,18,23,26,21,20,25,28,23]
    for (scale, variance) in ((:none, 3.9), (:log, 0.011179778790455785))
        fit = M.filter_x13(y; frequency=4, start=(2018,1), method=:x11,
                           model=(0,0,0,0,1,0), transform=scale, outliers=false)
        @test (fit.method, fit.transform, fit.frequency) == (:x11, scale, 4)
        @test fit.arima_order == (0,0,0,0,1,0)
        @test fit.n_outliers == 0
        @test fit.sigma2 ≈ variance atol=2e-12 rtol=0
        for series in (fit.trend, fit.seasonal, fit.irregular, fit.adjusted)
            @test length(series) == 24
            @test all(isfinite, series)
        end
        println((scale=scale, adjusted=fit.adjusted, trend=fit.trend))
    end
    @test_throws ArgumentError M.filter_x13(y; frequency=6)
end

@testset "10.4 threshold with a tied external driver" begin
    fit = M.estimate_threshold(Float64[1,2,1,2,9,8,9,8], ones(8,1),
                               Float64[1,1,2,2,3,3,4,4]; trim=0.2, linearity=false)
    @test (fit.n1, fit.n2, fit.gamma) == (4, 4, 2.0)
    @test only(fit.beta1) ≈ 1.5 atol=1e-12 rtol=0
    @test only(fit.beta2) ≈ 8.5 atol=1e-12 rtol=0
    @test fit.ssr ≈ 2.0 atol=1e-11 rtol=0
end

@testset "10.5 joint Engle–Ng sign and size bias" begin
    signs = M.test_sign_bias([-2., 1., 4., -0.5, 3., 2.5, -7., 3.8, 8., -6., 9., -14.])
    @test signs.dof == 3
    @test signs.joint_statistic ≈ 5.196658832370501 atol=2e-12 rtol=0
end

@testset "10.6 seeded stochastic volatility paths" begin
    # Quant also supports this short record. Julia requires 20 observations.
    @test_throws ArgumentError M.estimate_sv([0.1, -0.4, 0., 0.95, -0.8]; seed=19)
    returns = parse.(Float64, readlines(joinpath(@__DIR__, "..", "conditional_variance_returns.txt")))
    @test length(returns) == 400
    for (dist, leverage) in ((:normal, false), (:normal, true), (:student_t, false))
        opts = (dist=dist, leverage=leverage, n_draws=24, burnin=8, seed=19)
        fit = M.estimate_sv(returns; opts...)
        replay = M.estimate_sv(returns; opts...)
        @test (fit.dist, fit.leverage) == (dist, leverage)
        @test size(fit.h_draws) == (24, 400)
        @test all(isfinite, fit.h_draws)
        @test fit.h_draws == replay.h_draws
        @test fit.phi_post == replay.phi_post
        @test fit.mu_post == replay.mu_post
        @test fit.sigma_eta_post == replay.sigma_eta_post
    end
end

@testset "10.7 Bayesian VAR direct and thinned Gibbs replay" begin
    y = Float64[2 1; 1 3; 3 4; -1 1; 1 -2; -1 0; 2 -1; 0 3; 2 1; -1 2; -2 1; 2 2]
    for (sampler, burnin, thin) in ((:direct, 0, 1), (:gibbs, 4, 3))
        opts = (prior=:diffuse, sampler=sampler, burnin=burnin, thin=thin, n_draws=4, seed=314)
        fit = M.estimate_bvar(y, 1; opts...)
        replay = M.estimate_bvar(y, 1; opts...)
        @test (fit.sampler, fit.prior, fit.p) == (sampler, :diffuse, 1)
        @test size(fit.B_draws) == (4, 3, 2)
        @test size(fit.Sigma_draws) == (4, 2, 2)
        @test all(isfinite, fit.B_draws)
        @test all(isfinite, fit.Sigma_draws)
        @test fit.B_draws == replay.B_draws
        @test fit.Sigma_draws == replay.Sigma_draws
    end
end

@testset "10.8 static factor reconstruction and rank selection" begin
    x = Float64[20 0 0 0 0 0 0; -20 0 0 0 0 0 0;
                0 5 0 0 0 0 0; 0 -5 0 0 0 0 0;
                0 0 4.9 0 0 0 0; 0 0 -4.9 0 0 0 0;
                0 0 0 4.8 0 0 0; 0 0 0 -4.8 0 0 0;
                0 0 0 0 4.7 0 0; 0 0 0 0 -4.7 0 0;
                0 0 0 0 0 4.6 0; 0 0 0 0 0 -4.6 0;
                0 0 0 0 0 0 4.5; 0 0 0 0 0 0 -4.5]
    rank = M.select_factors(x, 2; method=:bai_ng, standardize=false)
    @test (rank.r_IC1, rank.r_IC2, rank.r_IC3) == (1, 1, 1)
    pc = M.estimate_factors(x, 1; standardize=false)
    @test M.predict(pc)[1:2, 1] ≈ [20., -20.] atol=2e-12 rtol=0
    @test M.residuals(pc)[3:4, 2] ≈ [5., -5.] atol=2e-12 rtol=0
    @test M.r2(pc) ≈ [1., 0., 0., 0., 0., 0., 0.] atol=2e-12 rtol=0
end

@testset "10.9 bridge conventions at two publication cutoffs" begin
    # As-of archive from the vintage_bridge schema example. Julia fills the
    # missing target too. The fixed R controls explicitly include that row.
    for (cutoff, revision, orders, survey, expected) in (
        (500, 1.0, NaN, NaN, [12.755744282844226, 12.454020693429218,
            11.790228796716212, 12.816089000727221, 12.031607668248213, 12.152297104014215]),
        (520, 1.5, 3.0, 1.0, [12.745037633904161, 12.443789067170741,
            11.781042220357229, 12.805287347250838, 12.024473719537955, 12.202790213784008]),
    )
        panel = Float64[0 0 NaN; 2 1 NaN; 5 4 15; 2 1 NaN; 2 2 NaN; 1 -3 9;
                        -2 -6 NaN; 0 -5 NaN; 2 0 13; 1 1 NaN; 4 4 NaN; 4 1 13;
                        revision 2 NaN; 0 -3 NaN; 0 -6 12; -1 -5 NaN; 1 0 NaN; orders survey NaN]
        fit = M.estimate_nowcast_bridge(panel, 2, 1; lagM=0, lagQ=0, lagY=0)
        @test fit.n_equations == 3
        @test isnan(fit.data[18, 3])
        @test fit.X_sm[18, 3] == 12.0
        @test size(fit.Y_individual) == (6, 3)
        @test all(isapprox.(fit.Y_nowcast, expected; atol=2e-11, rtol=0))
        println((cutoff=cutoff, julia_bridge=fit.Y_nowcast))
    end
end
