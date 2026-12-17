# Standalone public-API check. Run from finstack-quant with the pinned Julia environment.
# Rscript reads the independent Quant JSON via jsonlite and evaluates a hand-derived F tail.
using MacroEconometricModels
using LinearAlgebra

const TOL = 2e-10
@assert VERSION == v"1.13.5"
@assert pkgversion(MacroEconometricModels) == v"2.1.0"
println("Julia ", VERSION, ", MacroEconometricModels ", pkgversion(MacroEconometricModels), ", abs tol=", TOL)
rowmajor(m) = vec(permutedims(m, reverse(1:ndims(m))))
function check(label, actual, target)
    @assert size(actual) == size(target) (label, size(actual), size(target))
    err = maximum(abs.(actual .- target))
    println(label, " max_abs=", err)
    @assert err <= TOL label
end

# Original hand fixture in the VAR integration test. The centred lag Gram is 6I.
X = Float64[10 19; 11 20; 10 21; 11 19; 9 20; 9 19; 11 21; 9 21; 10 19]
m = estimate_var(X, 1; varnames=["growth", "rate"])
println("Hand VAR(1), n=",effective_nobs(m),", df=",dof_residual(m))
check("coefficients",m.B', [100 -2 -1;130 3 -2] ./ 6)
check("ML covariance",m.Sigma,[31 4;4 23] ./ 48)
check("Sigma vs U'U/n",m.Sigma,m.U'*m.U / effective_nobs(m))
println("Sigma raw ",m.Sigma,", max_abs vs U'U/df = ",
        maximum(abs.(m.Sigma .- m.U'*m.U / dof_residual(m))))
check("slope variance (vcov uses df)",[vcov(m)[2,2]],[31/180])
check("forecast", forecast(m,2;ci_method=:none).forecast,[10+1/6 20+1/3;10-1/9 20-1/36])
A = [-2 -1;3 -2] ./ 6
L = [31 0;4 sqrt(697)] ./ sqrt(31*48)
r = irf(m,3; method=:cholesky,ci_method=:none).values
@assert size(r) == (3,2,2)
check("impact",r[1,:,:],L)
check("response step 1",r[2,:,:],A*L)
check("response step 2",r[3,:,:],A*A*L)
v = fevd(m,2;method=:cholesky).proportions
check("FEVD step 1",v[:,:,1],[1 0;16/713 697/713])
check("FEVD step 2 first response",[v[1,2,2]],[697/39649])
g = test_granger(m,1,2)
# For the common lag design, Wald_ML = F * p * (n/df_resid).
quant_F = 45/23
quant_p = readchomp(Cmd(["Rscript","--vanilla","-e","cat(sprintf('%.16g',pf(45/23,1,5,lower.tail=FALSE)))"]))
println("Granger 1->2 Julia Wald chi2=",g.statistic,", p=",g.pvalue,
        " | Quant classical F=",quant_F,", p=",quant_p)
check("Granger after scale conversion",[g.statistic],[quant_F*8/5])

# Use the R QR fixture with an intercept, not the through-origin example.
# Read numeric columns at binary64 round-trip precision via the existing R environment.
reader = raw"""
suite <- jsonlite::read_json(commandArgs(TRUE)[1])
case <- suite$cases[[1]]
fit <- case$fit
stopifnot(fit$spec$intercept, fit$spec$lags==2, fit$spec$horizon==4)
emit <- function(id, v) cat(id, sprintf("%.17g", unlist(v, use.names=FALSE)), "\n")
emit("x", case$x)
for (field in setdiff(names(fit), c("spec","granger","stable"))) emit(field,fit[[field]])
emit("orders",case$selection[c("aic","hq","bic")])
for (row in case$selection$scores) emit(paste0("score",row$lags), row[c("aic","hq","bic")])
for (row in fit$granger) emit(paste0("g", row$cause+1, row$response+1), row[c("statistic","p_value")])
"""
path = isempty(ARGS) ? "finstack-quant/econ/tests/golden/var.json" : only(ARGS)
fields = Dict{String,Vector{Float64}}()
for line in split(readchomp(Cmd(["Rscript","--vanilla","-e",reader,path])), '\n')
    parts = split(line)
    fields[parts[1]] = parse.(Float64,parts[2:end])
end
Y = permutedims(reshape(fields["x"],3,:))
model = estimate_var(Y,2;varnames=["output","prices","policy"])
n = effective_nobs(model)
df = dof_residual(model)
@assert n == only(fields["n_obs"]) == 18 && df == 11
println("R three-variable VAR(2), n=",n,", df=",df)
check("coefficient rows",vec(model.B),fields["coefficients"])
check("innovations",rowmajor(model.U),fields["innovations"])
check("fitted (Y-U)",rowmajor(Y[3:end,:] - model.U),fields["fitted"])
check("ML covariance",rowmajor(model.Sigma),fields["covariance"])
check("companion radius",[maximum(abs.(eigvals(companion_matrix(model.B,3,2))))],fields["spectral_radius"])
@assert is_stationary(model)
check("point forecasts",rowmajor(forecast(model,4;ci_method=:none).forecast),fields["forecasts"])
responses = irf(model,5;method=:cholesky,ci_method=:none).values
check("IRF impact through step 4",rowmajor(responses),fields["irf"])
decomp = fevd(model,4;method=:cholesky).proportions
check("FEVD steps 1 to 4",rowmajor(permutedims(decomp,(3,1,2))),fields["fevd"])
covs = [sum(responses[t,:,:]*responses[t,:,:]' for t in 1:h) for h in 1:4]
check("forecast covariance derived from public IRFs",vcat(rowmajor.(covs)...),fields["forecast_covariance"])
analytic = forecast(model,4;ci_method=:analytic,conf_level=0.95)
widths = (analytic.ci_upper - analytic.ci_lower) / 2
target_widths = 1.959963984540054 .* sqrt.(vcat(diag.(covs)...))
check("analytic 95% half-widths",rowmajor(widths),target_widths)
hist = historical_decomposition(model;method=:cholesky)
check("shocks",rowmajor(hist.shocks),fields["shocks"])
check("history",rowmajor(hist.contributions),fields["history"])
check("combined initial and deterministic",rowmajor(hist.initial_conditions),fields["initial"] + fields["deterministic"])
for p in 1:2
    reduced = estimate_var(Y[3-p:end,:],p)
    check("common-window scores lag $p",[reduced.aic,reduced.hqic,reduced.bic],fields["score$p"])
end
orders = [select_lag_order(Y,2;criterion=c) for c in (:aic,:hqic,:bic)]
println("selected orders AIC/HQ/BIC = ",orders)
check("selected lags",orders,fields["orders"])
for i in 1:3, j in 1:3
    i == j && continue
    test = test_granger(model,i,j)
    target = fields["g$i$j"]
    @assert test.df == 2
    check("Wald to F scale $i->$j",[test.statistic*df/(test.df*n)],[target[1]])
end
println("PASS. Intercept included in both models. No through-origin fit assumed.")
