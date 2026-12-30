# Observe the public interface only. Keep discrete tail and interval
# conventions separate from the independent R results in ../wild.json.
using MacroEconometricModels
@assert pkgversion(MacroEconometricModels) == v"2.1.0"

x = [1., 2., 3., 4., 5., 6., 7., 8.]
y = [1., 4., 3., 8., 9., 8., 10., 13.]
groups = [4, -1, 4, 3, 0, -1, 3, 0]
model = estimate_reg(y, hcat(ones(8), x); cov_type=:cluster, clusters=groups,
                     varnames=["intercept", "x"])
println((estimates=coef(model), covariance=vcov(model)))
for restricted in (true, false), null in (0., 1., 1.5, 1.7, 2.)
    result = wild_cluster_bootstrap(model, 2, null; clusters=groups,
                                    imposenull=restricted, n_boot=16)
    println((restricted=restricted, null=null, result=result))
end
