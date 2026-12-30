# Run in the isolated Julia environment from its root. Only public calls.
# Inputs are independent examples from Quant's synthetic reference cases.
import MacroEconometricModels as M
using LinearAlgebra
@assert VERSION == v"1.13.5" && pkgversion(M) == v"2.1.0"
BLAS.set_num_threads(1)
println("Julia ", VERSION, " MacroEconometricModels ", pkgversion(M))
emit(label, field, values) = println(label, '\t', field, '\t', join(values, ','))
rows(A) = vec(permutedims(A))
blocks(A) = vec(permutedims(A, (2,1,3)))
function attempt(f, label)
    try
        f()
    catch ex
        label == "drift" && !(ex isa InterruptException) || rethrow()
        println(label, "\terror\t", first(split(sprint(showerror, ex), '\n')))
    end
end

function report_states(label, data, Z, H, T, Q, d, c, a, P)
    attempt(label) do
        model = M.StateSpaceModel(Z,H,T,Q; d=d,c=c,a1=a,P1=P,init_mode=:explicit)
        fit = M.estimate_statespace(data,model)
        emit(label,"log_likelihood",[fit.loglik])
        emit(label,"filtered_mean",rows(fit.filtered_state))
        emit(label,"filtered_covariance",blocks(fit.filtered_cov))
        emit(label,"smoothed_mean",rows(fit.smoothed_state))
        emit(label,"smoothed_covariance",blocks(fit.smoothed_cov))
        fc = M.forecast(fit,2)
        if label == "ragged_same_prior"
            @assert isapprox(fit.loglik, -12.201391294296446; atol=1e-11)
            @assert isapprox(rows(fc.mean), [0.754858305165398, -0.767582093332429, 1.526681661220171,
                0.809431004000992, -0.851043196408057, 1.674344931211403]; atol=1e-11)
        end
        emit(label,"forecast_mean",rows(fc.mean))
        emit(label,"forecast_covariance",blocks(fc.obs_cov))
    end
end

# Test identical numeric arguments and identical first observation priors separately.
for (label, data, Z, H, T, Q, d, c, a, P) in (
    ("level", [4.,NaN,-2.], [1.;;], [3.;;], [1.;;], [.25;;], [0.], [0.], [0.], [1.;;]),
    ("ragged", [2. NaN 3.; NaN NaN NaN; .5 -1. 2.; NaN .25 NaN; 1. .5 NaN],
     [1. .5; -.25 1.; 1. -1.], [2. .2 .3; .2 1. -.1; .3 -.1 1.5],
     [.8 .25; -.1 .6], [.3 -.05; -.05 .1], [.5,-.5,1.], [.2,-.1], [1.,-.5], [2. .3; .3 1.]))
    report_states(label*"_raw",data,Z,H,T,Q,d,c,a,P)
    # Both example transitions are nonsingular, and P-Q is positive definite.
    # Supply pre-transition moments to match Quant's first-date prior (a,P).
    pre_a = T \ (a-c)
    pre_P = Matrix(Symmetric((T \ (P-Q)) / T'))
    @assert T*pre_a+c ≈ a && T*pre_P*T'+Q ≈ P && isposdef(pre_P)
    report_states(label*"_same_prior",data,Z,H,T,Q,d,c,pre_a,pre_P)
end

function report_arima(f, label, intercept)
    attempt(label) do
        fit = f()
        println(label, "\tstatus\t",fit.method,",",fit.converged,",",fit.iterations)
        ar = fit isa M.MAModel ? Float64[] : fit.phi
        ma = fit isa M.ARModel ? Float64[] : fit.theta
        emit(label,"coefficients",vcat(intercept ? [fit.c] : Float64[],ar,ma))
        emit(label,"innovations",fit.residuals)
        emit(label,"variance",[fit.sigma2])
        emit(label,"aic",[fit.aic])
        emit(label,"bic",[fit.bic])
        fc = M.forecast(fit,3)
        if label == "drift_long"
            @assert isapprox(fc.forecast, [27.,29.,31.]; atol=1e-11)
            @assert isapprox(fc.se.^2, [.5,1.,1.5]; atol=1e-11)
        end
        emit(label,"forecasts",fc.forecast)
        emit(label,"forecast_variance",fc.se.^2)
    end
end
y = [2.,2.8,1.8,-.1,-2.5,-1.,-2.1,-1.9,.1,3.4,.9,-1.3,-1.1,1.5,.5,.9,
     -1.2,-1.4,.3,-.4,.4,3.6,1.,-.3,1.8,.7,-2.,.2,.9,1.4,-.9,.8]
report_arima("ar",false) do
    M.estimate_ar([2.,2.,0.,0.,0.,0.,0.,0.,0.,4.],1; method=:ols,include_intercept=false)
end
report_arima("arma",false) do
    M.estimate_arma(y,1,1; method=:css,include_intercept=false,max_iter=500)
end
report_arima("ma",true) do
    M.estimate_ma(y,1; method=:css,include_intercept=true,max_iter=500)
end
report_arima("integrated",false) do
    levels = [12.,14.,16.8,18.6,18.5,16.,15.,12.9,11.,11.1,14.5,15.4,14.1,13.,14.5,15.,
              15.899999999999999,14.7,13.299999999999999,13.6,13.2,13.6,17.2,18.2,17.9,19.7,20.4,18.4,18.599999999999998,19.5,
              20.9,20.,20.799999999999997]
    M.estimate_arima(levels,1,1,1; method=:css,include_intercept=false,max_iter=500)
end
report_arima("drift",true) do
    M.estimate_arima([1.,3.,4.,7.,9.],0,1,0; method=:css,include_intercept=true,max_iter=500)
end
report_arima("drift_long",true) do
    M.estimate_arima([1.,3.,4.,7.,9.,11.,12.,15.,17.,19.,20.,23.,25.],0,1,0; method=:css,include_intercept=true,max_iter=500)
end
# A zero starting observation with zero constant makes the initial residual zero.
report_arima("arma_zero",false) do
    M.estimate_arma(vcat(0.,y[2:end]),1,1; method=:css,include_intercept=false,max_iter=500)
end
