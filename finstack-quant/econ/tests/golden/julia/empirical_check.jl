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

    @testset "8.2 SUR and 3SLS" begin
        x = Float64[-3,-2,-1,0,1,2,3,4]
        w = Float64[1,-1,2,4,3,0,2,5]
        y = Float64[1,3,5,4,7,4,8,9]
        v = Float64[3,1,4,6,5,1,8,8]
        a = Float64[-4,-1,-2,1,3,1,3,5]
        b = Float64[0,1,2,3,5,1,0,4]
        d = Float64[2,-1,0,4,2,0,1,6]
        X = hcat(ones(8), x)
        W = hcat(ones(8), w)
        eqs = [(y, X), (v, W)]
        names = ["demand", "supply"]
        Z = hcat(ones(8), a, b)
        blocks = [Z, hcat(ones(8), b, d)]
        equal = ([0. 1. 0. -1.], [0.])
        both = ([0. 1. 0. -1.; 1. 0. 1. 0.], [0.5, 7.])
        iteration = (iterate=true, tol=1e-12, max_iter=1000)
        sur = M.estimate_sur(eqs; eqnames=names)
        identical = M.estimate_sur([(y, X), (v, X)]; eqnames=names)
        restricted = M.estimate_sur(eqs; eqnames=names, restrict=equal)
        iterated = M.estimate_sur(eqs; eqnames=names, iteration...)
        affine = M.estimate_sur(eqs; eqnames=names, restrict=both, iteration...)
        common = M.estimate_3sls(eqs, Z; eqnames=names)
        distinct = M.estimate_3sls(eqs, blocks; eqnames=names, instruments=:perequation)

        # Offline systems.R outputs in equation order. The last two columns
        # use final structural residuals in R. Julia may retain the pilot.
        for (design, fit, demand, supply, covariance, sigma, r2, ll) in (
            (:sur, sur,
             [4.673413687429754, 0.9031726251404899], [2.3179422846744568, 1.0910288576627709],
             [0.19299475770429597 -0.016569872551449007 0.065218483986274722 -0.0033721565339537123;
              -0.016569872551449007 0.033139745102898015 -0.013488626135814858 0.0067443130679074289;
              0.065218483986274736 -0.013488626135814853 0.4901538596236884 -0.12705237624041565;
              -0.003372156533953714 0.0067443130679074271 -0.12705237624041565 0.063526188120207827],
             [1.4776785714285716 0.46779336734693855;
              0.46779336734693855 1.8883928571428572],
             0.68978148726718835, -26.341974654650791),
            (:identical, identical,
             [4.642857142857145, 0.96428571428571419], [4.142857142857145, 0.71428571428571408],
             [0.19350552721088446 -0.017591411564625861 0.18941326530612254 -0.017219387755102043;
              -0.017591411564625861 0.035182823129251709 -0.017219387755102046 0.034438775510204078;
              0.18941326530612254 -0.017219387755102043 0.53316326530612235 -0.048469387755102032;
              -0.01721938775510205 0.034438775510204078 -0.048469387755102032 0.09693877551020405],
             [1.4776785714285716 1.4464285714285716;
              1.4464285714285716 4.0714285714285712],
             0.63016724518775646, -28.171571914595312),
            (:restricted, restricted,
             [4.6436066006681722, 0.9627867986636538], [2.5744264026726915, 0.9627867986636538],
             [0.19090068043517186 -0.012381718013200784 0.083237606944768894 -0.012381718013200784;
              -0.012381718013200786 0.024763436026401572 -0.049526872052803143 0.024763436026401572;
              0.083237606944768894 -0.04952687205280315 0.33510285124846345 -0.04952687205280315;
              -0.012381718013200788 0.024763436026401575 -0.04952687205280315 0.024763436026401575],
             [1.4776785714285716 0.46779336734693855;
              0.46779336734693855 1.8883928571428572],
             0.68262664043087862, -26.539850721786351),
            (:iterated, iterated,
             [4.6934094300868985, 0.86318113982620048], [2.4316359375634895, 1.0341820312182548],
             [0.19929576610004487 -0.015755337186388645 0.10112344324908681 -0.0048386536803516813;
              -0.015755337186388638 0.031510674372777284 -0.019354614721406749 0.0096773073607033747;
              0.10112344324908684 -0.019354614721406753 0.48732538239134554 -0.12107757242196165;
              -0.0048386536803516787 0.0096773073607033765 -0.12107757242196165 0.060538786210980841],
             [1.531344780054805 0.73156908710706814;
              0.73156908710706814 1.961361900379379],
             0.67948945822343521, -26.317180490200386),
            (:common, common,
             [4.6778778629000755, 0.89424427419985208], [2.8237901812554242, 0.83810490937228777],
             [0.19527606509173831 -0.018389932486235331 0.08345562337306639 -0.0071090244437170989;
              -0.018389932486235331 0.036779864972470648 -0.028436097774868382 0.014218048887434193;
              0.083455623373066376 -0.028436097774868385 0.74694130822616733 -0.24776680374079812;
              -0.0071090244437171006 0.014218048887434193 -0.24776680374079812 0.12388340187039906],
             [1.4886487907889649 0.55390059588505736;
              0.55390059588505736 2.0112616059565682],
             0.66202840591060919, nothing),
            (:distinct, distinct,
             [4.6775321586072112, 0.89493568278557978], [2.6209690253054005, 0.93951548734729984],
             [0.19510823768792679 -0.018054277678612288 0.074368261981749326 -0.0037756457777306136;
              -0.018054277678612302 0.036108555357224577 -0.015102583110922416 0.0075512915554612073;
              0.074368261981749298 -0.015102583110922415 0.5530785190381341 -0.15286235600770295;
              -0.0037756457777306058 0.0075512915554612082 -0.15286235600770295 0.076431178003851477],
             [1.4886487907889649 0.53453576341030462;
              0.53453576341030462 1.9788304561818248],
             0.67410252851548924, nothing),
        )
            @testset "$design" begin
                @test fit.nobs == 8 && fit.eqnames == names
                @test fit.betas[1] ≈ demand atol=2e-10 rtol=0
                @test fit.betas[2] ≈ supply atol=2e-10 rtol=0
                @test fit.vcov_mat ≈ covariance atol=2e-10 rtol=0
                @test fit.Sigma ≈ sigma atol=2e-10 rtol=0
                if design in (:identical, :iterated)
                    @test fit.mcelroy_r2 ≈ r2 atol=2e-10 rtol=0
                    @test fit.loglik ≈ ll atol=2e-10 rtol=0
                else
                    println((design=design, julia_r2=fit.mcelroy_r2, reference_r2=r2,
                             julia_ll=fit isa M.SURModel ? fit.loglik : nothing, reference_ll=ll))
                end
            end
        end

        @test common.n_instruments == distinct.n_instruments == [3, 3]
        @test common.residuals[2] ≈ [
            -0.6618950906277119, -0.9856852718831366, -0.5, -0.17620981874457531,
            -0.3381049093722872, -1.8237901812554242, 3.5, 0.9856852718831366,
        ] atol=2e-10 rtol=0
        @test distinct.residuals[2] ≈ [
            -0.5604845126527005, -0.6814535379581006, -0.5, -0.3790309746945999,
            -0.4395154873473004, -1.6209690253054006, 3.5, 0.6814535379581006,
        ] atol=2e-10 rtol=0

        # Julia restricts once after unrestricted convergence. The R affine
        # solve restricts every update. Compare the unrestricted weight only.
        @test affine.restricted && affine.iterated
        @test affine.Sigma ≈ [
            1.5313447800559283 0.7315690871101679;
            0.7315690871101679 1.9613619003809015
        ] atol=2e-10 rtol=0
        println((design=:affine, updates=affine.iterations, reference_updates=103,
                 julia_betas=affine.betas, reference_betas=[
                     [4.262544236043915, 1.1747521319093117], [2.7374557639560844, 0.6747521319093118]],
                 julia_r2=affine.mcelroy_r2, reference_r2=0.6081415463429698,
                 julia_ll=affine.loglik, reference_ll=-29.127022560980382))
        # Quant rejects this iteration budget. Julia warns and returns
        # the first update, which can be checked against the R single fit.
        limited = M.estimate_sur(eqs; iterate=true, tol=1e-12, max_iter=1)
        @test limited.iterated && limited.iterations == 1
        @test limited.betas[1] ≈ [4.673413687429754, 0.9031726251404899] atol=2e-10 rtol=0
        @test limited.betas[2] ≈ [2.3179422846744568, 1.0910288576627709] atol=2e-10 rtol=0
        @test_throws ArgumentError M.estimate_sur([(y, X), (v[1:7], W[1:7, :])])
        @test_throws ArgumentError M.estimate_sur(eqs; restrict=([0. 1. -1.], [0.]))
        @test_throws ArgumentError M.estimate_3sls(eqs, ones(8, 1))
        @test_throws ArgumentError M.estimate_3sls(eqs, Z; instruments=:perequation)
        orthogonal = hcat(ones(8), [1,-2,1,0,0,0,0,0])
        @test_throws M.IdentificationError M.estimate_3sls(eqs, orthogonal)
        @test_throws M.IdentificationError M.estimate_3sls(eqs, ones(8, 2))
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

    @testset "8.5 dynamic panels" begin
        panel = M.xtset(DataFrame(id=repeat(1:12; inner=5), time=repeat(1:5, 12),
            y=Float64[2,3,7,5,8, 4,7,9,6,1, 9,4,1,8,5, 3,3,0,1,4, 1,5,2,3,2, 7,1,4,9,8,
                      2,5,2,3,8, 1,9,7,8,2, 5,7,3,8,0, 3,4,2,6,8, 0,2,3,5,1, 9,3,5,0,7]), :id, :time)
        for (collapse, instruments, slope, error) in (
            (false, 6, -0.04725196370365916, 0.37856639423755434),
            (true, 3, -0.008790104888134493, 0.20246323341833705),
        )
            options = (collapse=collapse, min_lag_endo=2, max_lag_endo=4)
            fit = M.estimate_panel_reg(panel, :y, Symbol[]; model=:ab, options...)
            @test fit.n_obs == 36 && fit.n_groups == 12
            @test fit.dynamic_diagnostics.n_instruments == instruments
            @test fit.beta[1] ≈ slope atol=1e-10 rtol=0
            @test M.stderror(fit)[1] ≈ error atol=1e-8 rtol=0
            # The system instruments differ. Report these estimates separately.
            system = M.estimate_panel_reg(panel, :y, Symbol[]; model=:bb, options...)
            @test system.n_obs == 72 && system.n_groups == 12
            println((collapse=collapse, ab_hansen=fit.dynamic_diagnostics.hansen,
                     system_instruments=system.dynamic_diagnostics.n_instruments,
                     system_slope=system.beta))
        end
    end

    @testset "8.5 panel ARDL" begin
        id = repeat(1:3; inner=10)
        time = repeat(1:10, 3)
        x = repeat(Float64[1,4,2,3,7,6,5,10,9,8], 3, 1)
        y = Float64[1,2,5,2,3,6,7,7,11,10, 2,6,5,4,8,12,11,14,18,17, 2,1,0,2,4,4,6,7,6,4]
        options = (p=1, q=1, trend=:constant, max_iter=200, tol=1e-8)
        for (method, slope, variance) in (
            (:mg, 1.2798997775502625, 0.1429704917438444),
            (:dfe, 1.3422395727361316, 0.2186229249674656),
        )
            fit = M.estimate_pmg(y, x, id, time; method=method, options...)
            @test fit.converged && fit.T_i == [9, 9, 9]
            @test fit.theta[1] ≈ slope atol=1e-10 rtol=0
            @test fit.theta_vcov[1, 1] ≈ variance atol=1e-10 rtol=0
            if method == :mg
                @test fit.loglik ≈ -33.62866779757363 atol=1e-10 rtol=0
            end
            println((method=method, loglik=fit.loglik))
        end
        # Preserve the failed convergence report on this multimodal profile.
        pooled = M.estimate_pmg(y, x, id, time; method=:pmg, options...)
        @test !pooled.converged && pooled.iters == 200
        println((pmg_converged=pooled.converged, theta=pooled.theta, loglik=pooled.loglik))
    end

    @testset "8.6 conditional logit and attention" begin
        panel = M.xtset(DataFrame(id=repeat(1:5; inner=2), time=repeat(0:1, 5),
            x=repeat([0., 1.], 5), y=[0.,1.,0.,1.,0.,1.,1.,0.,0.,0.]), :id, :time)
        fit = M.estimate_panel_logit(panel, :y, [:x]; model=:fe, cov_type=:ols)
        @test fit.converged && fit.n_obs == 8 && fit.n_groups == 4
        # The package floors the score tolerance at 1e-5. Keep the Rust criterion.
        matches_reference = isapprox(fit.beta[1], 1.0986122886681098; atol=1e-6, rtol=0)
        println((conditional_slope=fit.beta[1], matches_reference=matches_reference, loglik=fit.loglik))
        @test M.stderror(fit)[1] ≈ 1.1547005383792515 atol=1e-5 rtol=0
        @test fit.loglik ≈ -2.249340578475233 atol=1e-8 rtol=0
        payoffs = [1.0986122886681098 0.; 0. 1.0986122886681098]
        for options in ((omega=1.,), (capacity=0.130812035941137,))
            policy = M.solve_ri_discrete(payoffs, [0.5, 0.5]; units=:nats, options...)
            @test policy.converged && policy.consideration_set == [1, 2]
            @test policy.omega ≈ 1. atol=1e-9 rtol=0
            @test policy.mutual_info_nats ≈ 0.130812035941137 atol=1e-9 rtol=0
            @test policy.uncond_probs ≈ [0.5, 0.5] atol=1e-9 rtol=0
            @test policy.cond_probs ≈ [0.75 0.25; 0.25 0.75] atol=1e-9 rtol=0
        end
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
