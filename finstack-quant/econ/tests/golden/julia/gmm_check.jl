# Direct public-API checks on the original 16 observations used in the
# independent linearmodels 7.0 iv.json and gmm.json reference suites.
using LinearAlgebra
import MacroEconometricModels as MEM
println("Julia ", VERSION, " / MacroEconometricModels ", pkgversion(MEM))

x = Float64[1, 4, 2, 3, 6, 0, 2, 2, 1, 1, 3, 5, 0, 2, 6, 4]
d = Float64[2, 3, 5, 7, -2, 1, 4, 3, -1, 1, 4, 5, 6, 2, 7, -1]
y = Float64[5, 9, 17, 19, -6, 6, 11, 7, -4, 4, 15, 13, 18, 6, 23, -4]
z = Float64[1, 1, 3, 5, -3, 0, 4, 2, -3, 4, 1, 4, 4, 1, 6, -3]
w = Float64[4, 0, -2, 3, 2, 1, 3, 2, 1, 4, -2, 3, 1, 3, 1, 4]
n = length(y)
X, Z = hcat(ones(n), x, d), hcat(ones(n), x, z, w)
data = (; X, Z, y)
moments(b, rows) = rows.Z .* (rows.y - rows.X * b)
function compare(label, actual, expected; tol=1e-10)
    err = maximum(abs.(actual .- expected))
    ok = all(abs.(actual .- expected) .<= tol .* (1 .+ abs.(expected)))
    println(label, " max abs=", err, " pass=", ok)
    @assert ok "observed=$actual target=$expected"
end

restricted = MEM.estimate_reg(d, X[:, 1:2]; cov_type=:hc1)
first_stage = MEM.estimate_reg(d, Z; cov_type=:hc1)
compare("IV partial R2", 1-first_stage.ssr/restricted.ssr, 0.8677690603012485)
function wald(fit)
    b = fit.beta[3:4]
    dot(b, fit.vcov_mat[3:4,3:4] \ b)
end
compare("direct HC1 first-stage Wald", wald(first_stage), 120.15180649916876)
compare("direct HC1 AR Wald", wald(MEM.estimate_reg(y-1.5d, Z; cov_type=:hc1)), 116.74635573837924)

b_iv = [-0.07700754329861326, -0.09576306895779985, 3.13596020845664]
for (cov, expected, ar) in [
    (:ols, [0.8547473038946194 -0.1502858030686027 -0.08692018614433303;
      -0.1502858030686027 0.06066327764450861 -0.0031148872167764473;
      -0.08692018614433303 -0.0031148872167764473 0.033077135682911714], [58.830490027596014, 6.283934892152343e-7]),
    (:hc1, [0.8595981674862356 -0.1928272135649142 -0.0679858550574303;
      -0.1928272135649142 0.054386291048441934 0.014128330380075532;
      -0.0679858550574303 0.014128330380075532 0.020084371424354826], [116.74635573837924, 4.455033357974505e-26])]
    fit = MEM.estimate_iv(y, X, Z; endogenous=[3], method=:tsls, cov_type=cov)
    compare("IV $cov coefficients", fit.beta, b_iv)
    compare("IV $cov covariance", fit.vcov_mat, expected)
    compare("IV $cov residuals", fit.residuals, y-X*b_iv)
    compare("IV $cov first-stage F (classical)", fit.first_stage_f, 39.37515965377847)
    result = MEM.test_anderson_rubin(fit, 1.5; cov_type=cov)
    println("IV $cov AR law=", result.distribution, " df=", (result.df1, result.df2), " p=", result.p_value)
    # This version reports Wald/q for robust tests, even though the tail
    # uses Wald and the declared reference distribution is chi-square.
    scale = cov == :hc1 ? result.df1 : 1
    println("IV $cov AR raw=", result.statistic, " scale to fixture=", scale)
    compare("IV $cov AR statistic, matched units", scale*result.statistic, ar[1])
    compare("IV $cov AR relative tail", result.p_value / ar[2], 1.0)
end

# Match the declared weights explicitly rather than relying on optimizer defaults.
S, t = Z' * X / n, Z' * y / n
Wiv = inv(Z' * Z / n)
b0 = MEM.linear_gmm_solve(S, t, Wiv)
raw = moments(b0, data)
Wrob = inv(raw' * raw / n)
for (name, W, b_ref, v_ref, obj_ref) in [
    (:identity, Matrix{Float64}(I, 4, 4), [-2.460025514098575, 0.4452086826095467, 3.2181178709315255],
     [2.756781617556777 -0.6310914016400327 -0.12158769318093701;
      -0.6310914016400327 0.15275906641714002 0.02649190278692746;
      -0.12158769318093701 0.02649190278692746 0.019303437455478707], 0.6505621293467738),
    (:two_stage, Wiv, b_iv,
     [0.6984235110825668 -0.15667211102149287 -0.0552385072341621;
      -0.15667211102149287 0.0441888614768591 0.01147926843381136;
      -0.0552385072341621 0.01147926843381136 0.016318551782288287], 0.962160145846524),
    (:two_step, Wrob, [-0.5179165878022207, -0.015963222273589928, 3.1565271829409074],
     [0.6961163185847499 -0.16085969442341075 -0.050276486517684724;
      -0.16085969442341075 0.04541068659144602 0.010966086067637605;
      -0.050276486517684724 0.010966086067637605 0.014981796604961666], 0.2613166134680424)]
    b = MEM.linear_gmm_solve(S, t, W)
    G = moments(b, data)
    V = MEM.gmm_sandwich_vcov(S, W, G' * G / n) / n
    obj = MEM.gmm_objective(moments, b, data, W)
    compare("linear GMM $name coefficients", b, b_ref)
    compare("linear GMM $name covariance", V, v_ref)
    compare("linear GMM $name objective", obj, obj_ref)
    if name == :two_step
        compare("linear GMM Hansen J", n*obj, 4.181065815488679)
    end
end

# Reconcile the general optimizer's distinct weighting on this sample.
estimate(method) = MEM.estimate_gmm(moments, zeros(3), data; weighting=method, hac=false, tol=1e-10)
pilot = estimate(:identity)
general = estimate(:two_step)
@assert pilot.converged && general.converged
values0 = moments(pilot.theta, data)
centered = values0 .- sum(values0; dims=1) / n
Wgeneral = inv(centered' * centered / n)
bgeneral = MEM.linear_gmm_solve(S, t, Wgeneral)
compare("optimizer weight from identity pilot and centered moments", general.W, Wgeneral)
compare("optimizer coefficients vs matched linear solve", general.theta, bgeneral; tol=1e-8)
compare("optimizer J vs matched objective", general.J_stat, n*MEM.gmm_objective(moments, bgeneral, data, Wgeneral))
println("general two_step J=", general.J_stat, " p=", general.J_pvalue)
