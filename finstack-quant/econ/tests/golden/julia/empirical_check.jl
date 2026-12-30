# Stage 8. These are independent targets shared with the Rust integration
# tests. See empirical.md for provenance, matched conventions and limits.
using Test
using LinearAlgebra: diag
using DataFrames: DataFrame
import MacroEconometricModels as M

@assert VERSION == v"1.13.5" && pkgversion(M) == v"2.1.0"

@testset "Stage 8 empirical controls" begin
    @testset "8.1 spatial and cluster covariance" begin
        x = Float64[1, 2, 3, 4, 5, 6, 7, 8]
        y = Float64[1, 4, 3, 8, 9, 8, 10, 13]
        X = hcat(ones(8), x)
        pairs = [1, 1, 2, 2, 3, 3, 4, 4]
        clustered = M.estimate_reg(y, X; cov_type=:cluster, clusters=pairs)
        @test M.vcov(clustered) ≈ [
            0.07408644674801121 -0.016806590361012105
           -0.01680659036101211  0.004028742596391877
        ] atol=2e-12 rtol=0

        fit = M.estimate_reg(y, X; cov_type=:ols)
        sites = hcat(x, zeros(8))
        for (radius, periods, lag, target) in (
            (0.5, nothing, 0, [0.5785501700680283 -0.08173894557823147;
                               -0.08173894557823147 0.01655801209372641]),
            (2.0, nothing, 0, [0.1829521987366378 -0.02639660775024301;
                               -0.02639660775024301 0.008605897716229364]),
            (3.0, pairs, 1, [0.21282997680364696 -0.03380427426072476;
                             -0.03380427426072476 0.00754355502594085]),
        )
            spatial = M.conley_se(fit; coords=sites, cutoff=radius, kernel=:bartlett,
                                  metric=:euclidean, time=periods, time_cutoff=lag)
            @test !spatial.adjusted
            @test spatial.vcov ≈ target atol=2e-12 rtol=0
        end
    end

    @testset "8.2 two endogenous columns and three excluded instruments" begin
        y = Float64[-21, 5, 8, -5, 7, 0, 22, -10, -3, -11, 2, -10, 5, 0, -12, 2]
        X = hcat(ones(16),
            [-8, -3, -3, -2, 3, 2, 9, -7, -8, -5, 2, -4, 0, 3, -6, -2],
            [2, -2, -6, 6, 4, 7, 0, 4, -6, 0, 0, 0, 4, 6, 3, 3])
        Z = hcat(ones(16),
            [-3, 4, -1, -1, -1, 1, 4, -2, -5, 1, 4, -3, -5, 3, -4, -2],
            [-4, -4, -5, 1, 2, 0, 5, -4, -1, -5, 0, 1, 3, -1, 1, 1],
            [3, -5, -5, 3, 5, 4, -2, 3, -3, 3, 0, -3, 1, 5, 1, 5])
        iv = M.estimate_iv(y, X, Z; endogenous=[2, 3], method=:tsls, cov_type=:ols)
        @test iv.beta ≈ [4.092062603937262, 1.939319097401649, -1.209309913533936] atol=2e-10 rtol=0
        @test diag(iv.vcov_mat) ≈ [2.25768343276167371, 0.08935169933622865, 0.14917614897701481] atol=2e-10 rtol=0
        @test iv.cragg_donald_f ≈ 8.196920275369141 atol=2e-10 rtol=0
        @test iv.sargan_stat ≈ 0.9677053506591246 atol=2e-10 rtol=0
        @test iv.sargan_pval ≈ 0.3252531252865842 atol=2e-10 rtol=0
        for (options, weight, coefficients, variances) in (
            ((method=:liml,), 1.064316339462894,
             [4.086448507747167, 1.933338237816458, -1.212654689091095],
             [1.96504933637142276, 0.08843856767067425, 0.14326199544709353]),
            ((method=:fuller, fuller_a=1.0), 0.9809830061295602,
             [4.0937055341947737, 1.9410671643243087, -1.2083336312684583],
             [1.8663869140786635, 0.0824140120352632, 0.1263192416101865]),
            ((method=:kclass, k=0.5), 0.5,
             [4.132785867587673, 1.982406026179157, -1.185391964888285],
             [1.54761606689807718, 0.06061153958015744, 0.07168460629017227]),
        )
            fit = M.estimate_iv(y, X, Z; endogenous=[2, 3], cov_type=:hc1, options...)
            @test fit.kclass_k ≈ weight atol=2e-10 rtol=0
            @test fit.beta ≈ coefficients atol=2e-10 rtol=0
            @test diag(fit.vcov_mat) ≈ variances atol=2e-10 rtol=0
        end
    end

    @testset "8.4 unbalanced panel with one internal gap" begin
        data = DataFrame(
            unit=[1,1,1,1,2,2,2,2,2,3,3,3,3,4,4,4,4,4,5,5,5,5],
            date=[1,2,4,5,1,2,3,4,5,2,3,4,5,1,2,3,4,5,1,2,3,4],
            x=[1,3,2,6,2,3,8,5,2,6,4,7,3,0,3,1,7,2,4,8,3,9],
            y=[5,6,9,11,9,12,16,14,8,5,3,6,1,7,12,9,16,10,18,21,15,24])
        panel = M.xtset(data, :unit, :date)
        between = M.estimate_panel_reg(panel, :y, [:x]; model=:between, cov_type=:ols)
        @test M.nobs(between) == 5
        @test between.beta ≈ [1.704868154158214] atol=2e-10 rtol=0
        within = M.estimate_panel_reg(panel, :y, [:x]; model=:fe, cov_type=:ols)
        @test M.nobs(within) == 22
        @test within.beta ≈ [1.212927756653993] atol=2e-10 rtol=0
        differences = M.estimate_panel_reg(panel, :y, [:x]; model=:fd, cov_type=:ols)
        @test M.nobs(differences) == 16
        # Julia includes a trend in levels. This target is the separate R
        # fit with an intercept in differences, documented in empirical.md.
        @test differences.beta ≈ [1.1550998948475288] atol=2e-10 rtol=0
    end

    @testset "8.6 Poisson exposure and invalid support" begin
        y = [0., 1., 2., 5.]
        X = ones(4, 1)
        plain = M.estimate_poisson(y, X; cov_type=:mle)
        @test plain.converged
        @test plain.beta ≈ [0.6931471805599453] atol=2e-5 rtol=0
        @test plain.vcov_mat[1, 1] ≈ 0.125 atol=2e-5 rtol=0
        robust = M.estimate_poisson(y, X; cov_type=:hc0)
        @test robust.converged
        @test robust.vcov_mat[1, 1] ≈ 0.21875 atol=2e-5 rtol=0
        doubled = M.estimate_poisson(y, X; exposure=[2., 2., 2., 2.], cov_type=:mle)
        @test doubled.converged
        @test doubled.beta ≈ [0.] atol=2e-5 rtol=0
        @test doubled.fitted ≈ [2., 2., 2., 2.] atol=2e-5 rtol=0
        @test_throws ArgumentError M.estimate_poisson(y, X; exposure=zeros(4))
    end

    @testset "8.1 BIC search and 8.7 fixed penalties" begin
        X = Float64[-1 -1; -1 1; 1 -1; 1 1; -1 -1; -1 1; 1 -1; 1 1]
        y = [6.5, 7.5, 10.5, 11.5, 8.5, 9.5, 12.5, 13.5]
        for method in (:best_subset, :forward, :backward, :bidirectional)
            search = M.select_variables(y, hcat(ones(8), X); method=method, criterion=:bic)
            @test search.selected == [1, 2]
            @test search.final.beta ≈ [10., 2.] atol=1e-10 rtol=0
        end
        for (alpha, slopes) in ((0., [1.6, 0.4]), (0.5, [1.6666666666666667, 0.3333333333333333]),
                                (1., [1.75, 0.25]))
            fit = M.estimate_elastic_net(y, X; lambda=0.25, alpha=alpha, standardize=true)
            @test fit.beta0 ≈ 10. atol=1e-10 rtol=0
            @test fit.beta ≈ slopes atol=1e-10 rtol=0
        end
    end

    @testset "8.8 quadratic cutoff with cubic pilot" begin
        x = [-4.5,-4,-3.5,-2.9,-2,-1.5,-1,-0.3,0,0.2,0.8,1.4,1.9,2.8,3.5,4,4.5]
        y = [-3,-2.2,-1.9,-0.2,-1.2,0.6,0.2,1.4,4,4.3,3.9,5.8,5,7.3,7,8.9,9]
        d = Float64[0,1,0,1,0,0,1,0,1,1,0,1,1,0,1,0,1]
        for (kernel, jump, se, corrected, ratio) in (
            (:uniform, 2.3189667265508502, 0.44367066070494021, 2.075547969407467, 2.6598435139514081),
            (:epanechnikov, 2.0697026642152898, 0.34185326876515776, 1.8597133349276671, 3.2716517910121956),
        )
            options = (cutoff=0., kernel=kernel, p=2, h=3.5, b=4.5, conf_level=0.95)
            sharp = M.estimate_rdd(y, x; options...)
            @test sharp.tau_conventional ≈ jump atol=2e-11 rtol=0
            @test sharp.se_conventional ≈ se atol=2e-11 rtol=0
            @test sharp.tau_bias_corrected ≈ corrected atol=2e-11 rtol=0
            fuzzy = M.estimate_rdd(y, x; fuzzy=d, options...)
            @test fuzzy.tau_conventional ≈ ratio atol=2e-11 rtol=0
        end
    end
end
