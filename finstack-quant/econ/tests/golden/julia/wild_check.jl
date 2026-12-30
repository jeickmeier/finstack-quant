using Test
using MacroEconometricModels
@assert pkgversion(MacroEconometricModels) == v"2.1.0"

x = [1., 2., 3., 4., 5., 6., 7., 8.]
y = [1., 4., 3., 8., 9., 8., 10., 13.]
groups = [4, -1, 4, 3, 0, -1, 3, 0]
model = estimate_reg(y, hcat(ones(8), x); cov_type=:cluster, clusters=groups,
                     varnames=["intercept", "x"])
println((estimates=coef(model), covariance=vcov(model)))

@testset "8.1 wild cluster bootstrap" begin
    @test coef(model)[2] ≈ 1.5476190476190479 atol=2e-12 rtol=0
    @test stderror(model)[2] ≈ 0.21914486395847158 atol=2e-12 rtol=0
    # Fixed R statistics from ../wild.json. Julia uses the plus-one rule
    # even in enumeration. Both tail columns were tabulated offline.
    for (null, statistic, restricted, unrestricted) in (
        (0., 7.0620822211572571, 0.17647058823529413, 0.058823529411764705),
        (1., 2.4988906321017996, 0.17647058823529413, 0.17647058823529413),
        (1.5, 0.21729483757407067, 0.8823529411764706, 0.7647058823529411),
        (1.7, -0.69534348023702064, 0.5294117647058824, 0.6470588235294118),
        (2., -2.0643009569536583, 0.17647058823529413, 0.17647058823529413),
    )
        for (impose, tail) in ((true, restricted), (false, unrestricted))
            result = wild_cluster_bootstrap(model, 2, null; clusters=groups,
                imposenull=impose, n_boot=16, enumerate=true, conf_level=0.9)
            @test result.enumerated && result.n_clusters == 4 && result.n_boot == 16
            @test length(result.t_boot) == 16 && all(isfinite, result.t_boot)
            @test result.t_stat ≈ statistic atol=2e-12 rtol=0
            @test result.p_value == tail
            if impose
                @test isnan(result.ci_lower) && isnan(result.ci_upper)
            else
                @test isfinite(result.ci_lower) && isfinite(result.ci_upper)
            end
            println((restricted=impose, null=null, p=result.p_value,
                     lower=result.ci_lower, upper=result.ci_upper))
        end
    end
    @test_throws ArgumentError wild_cluster_bootstrap(model, 2, 0.; clusters=groups,
        n_boot=15, enumerate=true)
    @test_throws ArgumentError wild_cluster_bootstrap(model, 2, 0.; clusters=groups,
        weights=:webb, n_boot=16, enumerate=true)
    webb = (clusters=groups, weights=:webb, n_boot=31, seed=42, ci=false)
    draws = wild_cluster_bootstrap(model, 2, 0.; webb...)
    @test !draws.enumerated && draws.n_boot == 31
    @test draws.t_boot == wild_cluster_bootstrap(model, 2, 0.; webb...).t_boot
end
