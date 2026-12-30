# Stage 13. See shared.md for the independent inputs, units and reference calculations.
using MacroEconometricModels
using DataFrames: DataFrame
using Dates: Date
using Random: Xoshiro
using Test
using TOML

include("dispatch.jl")
const M = MacroEconometricModels
@assert VERSION == v"1.13.5" && pkgversion(M) == v"2.1.0"
@assert pkgversion(M.JLD2) == v"0.6.7"
println("Julia ", VERSION, ", MacroEconometricModels ", pkgversion(M), ", JLD2 ", pkgversion(M.JLD2))

function check(label, actual, expected; atol=2e-12)
    @assert size(actual) == size(expected) (label, size(actual), size(expected))
    error = maximum(abs.(actual .- expected))
    println(label, " max_abs=", error, " tolerance=", atol)
    @test error <= atol
end

@testset "Gap-aware panel and repair" begin
    frame = DataFrame(id=["b","a","a","b","b","a","a"], t=[1,2,1,3,4,3,4],
                      index=[10.,2.,1.,40.,80.,4.,8.])
    panel = M.xtset(frame, :id, :t)
    @test panel.group_id == [1,1,1,1,2,2,2]
    @test panel.time_id == [1,2,3,4,1,3,4]
    @test !panel.balanced
    @test isequal(M.panel_lag(panel, :index), [NaN,1.,2.,4.,NaN,NaN,40.])
    @test isequal(M.panel_lead(panel, :index), [2.,4.,8.,NaN,NaN,80.,NaN])
    @test isequal(M.panel_diff(panel, :index), [NaN,1.,2.,4.,NaN,NaN,40.])
    frame.index[2] = NaN
    gap = M.xtset(frame, :id, :t)
    check("within-unit repair", M.to_matrix(M.fix(gap; method=:interpolate)),
          [1.;2.5;4.;8.;10.;40.;80.;;])
    @test M.dropna(gap).time_id == [1,3,4,1,3,4]
end

@testset "Two units, seven transformations and two future periods" begin
    levels = [100.,110.,121.,145.2,8.,4.,3.,6.]
    panel = M.xtset(DataFrame(id=["a","a","a","a","b","b","b","b"], t=[1,2,3,4,1,2,3,4],
                              index=levels), :id, :t)
    applied = (
        levels,
        [10.,11.,24.2,-4.,-1.,3.],
        [1.,13.2,3.,4.],
        [4.605170185988092,4.700480365792417,4.795790545596741,4.978112102390695,
         2.0794415416798357,1.3862943611198906,1.0986122886681098,1.791759469228055],
        [0.09531017980432477,0.09531017980432477,0.182321556793954,
         -0.6931471805599452,-0.2876820724517808,0.6931471805599452],
        [0.,0.08701137698962924,0.4054651081081644,0.980829253011726],
        [0.,0.1,0.25,1.25])
    future = (
        ([145.2,217.8], [9.,18.]), ([0.,72.6], [3.,9.]), ([-24.2,72.6], [0.,6.]),
        ([4.978112102390695,5.38357721049886], [2.1972245773362196,2.8903717578961645]),
        ([0.,0.4054651081081644], [0.4054651081081644,0.6931471805599453]),
        ([-0.182321556793954,0.4054651081081644], [-0.2876820724517809,0.2876820724517809]),
        ([-0.2,0.5], [-0.5,0.5]))
    anchors = (nothing, Dict(1=>[100.;;],2=>[8.;;]), Dict(1=>[100.;110.;;],2=>[8.;4.;;]))
    dates = ([1,2,3,4,1,2,3,4], [2,3,4,2,3,4], [3,4,3,4])
    retained = (levels, [110.,121.,145.2,4.,3.,6.], [121.,145.2,3.,6.])
    for (code, index) in enumerate((1,2,3,1,2,3,3))
        series = M.apply_tcode(panel, [code])
        @test series.time_id == dates[index]
        check("code $code in sample", vec(M.to_matrix(series)), applied[code])
        restored = M.inverse_tcode(series; x_prev=anchors[index])
        check("code $code inverse", vec(M.to_matrix(restored)), retained[index])
        for (unit, history, target) in ((1,(nothing,[145.2],[121.,145.2]),[145.2,217.8]),
                                        (2,(nothing,[6.],[3.,6.]),[9.,18.]))
            path = M.inverse_tcode(future[code][unit], code; x_prev=history[index])
            check("unit $unit code $code forecast", path, target)
        end
    end
    @test_throws ArgumentError M.inverse_tcode([0.],7)
    @test_throws ArgumentError M.apply_tcode([1.,2.],8)
    @test_throws M.DataValidationError M.apply_tcode([0.,1.,2.],7)
    @test_throws M.DataValidationError M.apply_tcode([-1.,1.],4)
end

const calendar = [Date(2021,1,1),Date(2021,2,1),Date(2021,3,1),Date(2021,4,1)]
const descriptions = Dict("a"=>"index","b"=>"rate")
const dated = M.TimeSeriesData([100. 8.;110. 4.;121. 3.;145.2 6.]; varnames=["a","b"],
    tcode=[7,2], frequency=M.Monthly, dates=calendar, vardesc=descriptions)
@testset "Common dated sample" begin
    t = M.apply_tcode(dated)
    @test t.time_index == [3,4] && t.dates == calendar[3:4] && t.vardesc == descriptions
    check("aligned growth change and first difference", t.data, [0. -1.;0.1 3.])
    restored = M.inverse_tcode(t; x_prev=[100. 8.;110. 4.])
    check("common-window levels", restored.data, [121. 3.;145.2 6.])
    # Same interleaved quarterly panel and fourth-quarter holdout as shared/preparation.rs.
    frame = DataFrame(id=["a","b","a","b","a","b"], t=[1,1,2,2,3,3], value=[100.,4.,110.,8.,121.,16.])
    panel = M.xtset(frame,:id,:t; frequency=M.Quarterly)
    for (code, observed, next, anchors) in (
        (1,[121.,16.], [133.1,32.], (nothing,nothing)),
        (2,[11.,8.], [12.1,16.], ([121.],[16.])),
        (3,[1.,4.], [1.1,8.], ([110.,121.],[8.,16.])),
        (4,[4.795790545596741,2.772588722239781], [4.891100725401066,3.4657359027997265], (nothing,nothing)),
        (5,[0.09531017980432477,0.6931471805599453], [0.09531017980432477,0.6931471805599453], ([121.],[16.])),
        (6,[0.,0.], [0.,0.], ([110.,121.],[8.,16.])),
        (7,[0.,0.], [0.,0.], ([110.,121.],[8.,16.])))
        sample = M.apply_tcode(panel,[code])
        check("quarter 3 code $code",sample.data[sample.time_id .== 3,1],observed)
        check("quarter 4 code $code a",M.inverse_tcode([next[1]],code; x_prev=anchors[1]),[133.1])
        check("quarter 4 code $code b",M.inverse_tcode([next[2]],code; x_prev=anchors[2]),[32.])
    end
end

const design = [1. -2.;1. -1.;1. 0.;1. 1.;1. 2.]
const outcome = [0.,0.,2.,3.,5.]
const macro_sample = Float64[10 19;11 20;10 21;11 19;9 20;9 19;11 21;9 21;10 19]
const linear = M.estimate_reg(outcome, design; cov_type=:ols, varnames=["intercept","x"])
const system_fit = M.estimate_var(macro_sample, 1; varnames=["growth","rate"])

@testset "Public estimation views" begin
    @test observe(:ols, M.nobs, linear) == 5 && observe(:ols, M.dof, linear) == 2 && observe(:ols, M.dof_residual, linear) == 3
    @test observe(:ols, M.coefnames, linear) == ["intercept","x"]
    @test observe(:ols, M.modelmatrix, linear) == design && observe(:ols, M.response, linear) == outcome
    @test isnothing(observe(:ols, M.weights, linear))
    check("fitted", observe(:ols, M.fitted, linear), [-0.6,0.7,2.,3.3,4.6])
    check("residuals", observe(:ols, M.residuals, linear), [0.6,-0.7,0.,-0.3,0.4])
    check("fit criteria", [observe(:ols, M.loglikelihood, linear), observe(:ols, M.aic, linear),
                           observe(:ols, M.bic, linear), observe(:ols, M.r2, linear)],
          [-3.309373334448933,12.618746668897867,11.447060406200166,0.9388888888888889])
    @test_throws MethodError observe(:missing_null, M.nullloglikelihood, linear)
    @test_throws ArgumentError observe(:invalid_design, M.predict, linear, [1.;;])
    @test observe(:ols, M.default_ci_level, linear) == 0.90 && observe(:var, M.default_ci_level, system_fit) == 0.68
    default = observe(:ols, M.coef_table, linear)
    changed = observe(:ols, M.coef_table, linear; conf_level=0.95)
    check("90% lower", default.ci_lower, [1.3627061691867981,0.8493652106236329])
    check("90% upper", default.ci_upper, [2.6372938308132015,1.7506347893763676])
    check("95% lower", changed.ci_lower, [1.1381894665061101,0.6906079276684743])
    check("95% upper", changed.ci_upper, [2.86181053349389,1.9093920723315261])
    robust = M.estimate_reg(outcome,design; cov_type=:hc0, varnames=["intercept","x"])
    check("HC0 95% lower",observe(:hc0, M.coef_table, robust; conf_level=0.95).ci_lower,[1.332444431238408,0.780958715198906])
    check("HC0 90% upper",observe(:hc0, M.coef_table, robust).ci_upper,[2.493645678676051,1.683821960727335])
    tab = observe(:var, M.coef_table, system_fit)
    @test tab.equation == ["growth","growth","growth","rate","rate","rate"]
    @test tab.term == ["(Intercept)","L1.growth","L1.rate","(Intercept)","L1.growth","L1.rate"]
    check("equation estimates", tab.estimate,
          [16.666666666666668,-0.3333333333333333,-0.16666666666666666,
           21.666666666666668,0.5,-0.3333333333333333]; atol=2e-10)
    check("68% ML-scaled lower", tab.ci_lower,
          [8.56389426639566,-0.6954288613147104,-0.5287621946480439,
           14.68728881029189,0.1881065658710839,-0.6452267674622463]; atol=2e-10)
    check("68% ML-scaled upper", tab.ci_upper,
          [24.76943906693771,0.0287621946480433,0.1954288613147085,
           28.64604452304132,0.8118934341289166,-0.0214398992044148]; atol=2e-10)
end

@testset "Exposure and grouped quantile reporting" begin
    poisson = M.estimate_poisson([0.,1.,2.,5.], ones(4,1); exposure=[2.,2.,2.,2.], cov_type=:mle)
    @test poisson.converged
    check("Poisson log rate", observe(:poisson, M.coef, poisson), [0.]; atol=1e-10)
    check("Poisson rate error", observe(:poisson, M.stderror, poisson), [0.3535533905932738]; atol=1e-10)
    check("Poisson counts", observe(:poisson, M.fitted, poisson), [2.,2.,2.,2.]; atol=1e-10)
    @test observe(:poisson, M.default_ci_level, poisson) == 0.9
    grouped = M.estimate_qreg([0.,2.,1.,4.,2.,8.,3.,15.,4.,19.],
        [1. 0.;1. 1.;1. 0.;1. 1.;1. 0.;1. 1.;1. 0.;1. 1.;1. 0.;1. 1.], [0.25,0.75])
    check("group coefficients", observe(:quantile, M.coef, grouped), [1. 3.;3. 12.]; atol=1e-10)
    check("group predictions", observe(:quantile, M.predict, grouped, [1. 0.;1. 1.]),
          [1. 3.;4. 15.]; atol=1e-10)
    @test observe(:quantile, M.default_ci_level, grouped) == 0.9
    for (case, fit) in ((:poisson, poisson), (:quantile, grouped))
        text = sprint(io -> observe(case, M.report, io,fit; conf_level=0.9))
        @test !isempty(strip(text))
        view = observe(case, M.plot_result, fit)
        @test !isempty(view.spec.panels)
    end
end

@testset "Escaping, citations and scoped display" begin
    labels = ["intercept","r, \"α\"\n<real>"]
    fit = M.estimate_reg(outcome, design; cov_type=:ols, varnames=labels)
    mktempdir() do dir
        path = joinpath(dir,"table.csv")
        observe(:csv, M.write_csv, fit,path)
        csv = read(path,String)
        @test startswith(csv,"term,estimate,std_error,stat,p_value,ci_lower,ci_upper")
        @test occursin("\"r, \"\"α\"\"\n<real>\",",csv)
    end
    before = observe(:display, M.get_display_backend)
    html = @async M.with_display_backend(:html) do
        yield()
        sprint(io -> observe(:display, M.report, io,fit))
    end
    latex = @async M.with_display_backend(:latex) do
        yield()
        sprint(io -> observe(:display, M.report, io,linear; conf_level=0.95))
    end
    @test occursin("&lt;real&gt;",fetch(html)) && occursin("90% CI Low",fetch(html))
    @test occursin("95\\% CI Low",fetch(latex)) && occursin("0.6906",fetch(latex))
    @test_throws ArgumentError M.with_display_backend(:html) do
        observe(:invalid_design, M.predict, linear,[1.;;])
    end
    @test observe(:display, M.get_display_backend) == before
    @test occursin("90% CI Low",sprint(io -> observe(:display, M.report, io,linear)))
    @test_throws MethodError observe(:repro_option, M.report, IOBuffer(),linear; repro=true)
    @test occursin("10.2307/1913610",sprint(io -> M.refs(io,:newey_west)))
    @test_throws ArgumentError M.refs(IOBuffer(),:missing_stage13)
end

@testset "Independent inverse and square root controls" begin
    diagonal = [4. 0.; 0. 1.]
    check("diagonal inverse", observe(:diagonal, M.robust_inv, diagonal), [0.25 0.; 0. 1.])
    check("diagonal factor", observe(:diagonal, M.safe_cholesky, diagonal), [2. 0.; 0. 1.])
    matrix = [4. 2.; 2. 2.]
    check("regular inverse", observe(:spd, M.robust_inv, matrix; rcond_tol=1e-12, silent=true),
          [0.5 -0.5; -0.5 1.])
    factor, jitter = observe(:spd, M.safe_cholesky_jitter, matrix; rel_jitter=1e-8, silent=true)
    check("regular factor", factor, [2. 0.; 1. 1.])
    @test jitter == 0.0
end

@testset "Bound transforms and population references" begin
    map = M.ParameterTransform([-Inf,1.,-Inf,-4.], [Inf,Inf,3.,4.])
    check("free and bounded", M.to_constrained(map,[0.25,0.,0.,0.]), [0.25,2.,2.,0.])
    check("to free", M.to_unconstrained(map,[0.25,2.,2.,0.]), [0.25,0.,0.,0.])
    check("Jacobian", M.transform_jacobian(map,[0.25,0.,0.,0.]),
          [1. 0. 0. 0.;0. 1. 0. 0.;0. 0. -1. 0.;0. 0. 0. 2.])
    check("log absolute Jacobian", M.log_jacobian(map,[0.25,0.,0.,0.]), 0.6931471805599453)
    @test_throws ArgumentError M.ParameterTransform([1.],[1.])
    check("stationary variance", observe(:scalar, M.true_lyapunov_gamma0, [0.5;;],[3.;;]), [4.;;])
    check("spectrum", observe(:scalar, M.true_arma_spectrum, [0.5],Float64[],1.,[0.,pi]),
          [0.6366197723675814,0.0707355302630646])
    A = [0.5 0.25;0. 0.25]
    B = [1. 0.;0.5 1.]
    check("joint covariance", observe(:vector, M.true_lyapunov_gamma0, A,[1. 0.5;0.5 1.25]),
          [1.6666666666666667 0.6666666666666667;0.6666666666666667 1.3333333333333333])
    check("shock propagation", observe(:vector, M.true_var_irf, [A],B,2),
          [1. 0.5;0.625 0.125;0.34375 0.03125;;;0. 1.;0.25 0.25;0.1875 0.0625])
    check("historical contributions", observe(:vector, M.true_var_hd, [A],B,[1. -1.;0. 2.;-1. 0.5]; c=[0.1,0.2]),
          [1. 0.5;0.625 0.125;-0.65625 -0.46875;;;0. -1.;-0.25 1.75;0.3125 0.9375])
    check("variance shares", observe(:vector, M.true_var_fevd, [A],B,2),
          [1. 0.2;0.956989247311828 0.2;0.939209726443769 0.2;;;
           0. 0.8;0.04301075268817205 0.8;0.060790273556231 0.8])
end

@testset "Seeded designs with external draw arithmetic" begin
    cross = observe(:cross_section, M.dgp_cross_section, Xoshiro(13); kind=:ols, beta=[1.,0.5], N=6)
    check("OLS response", cross.y,
          [1.4489182633998063,0.7936441487842685,0.6121210744206481,
           1.6586633546137182,2.4642179179036687,-0.9370765952745461])
    ar = observe(:arima, M.dgp_arima, Xoshiro(13); phi=[0.5], T=6, burn=2)
    check("AR path", ar.y,
          [-1.5831127577260904,-2.620684361234075,-0.21265004969290913,
           1.4609309724113744,1.9401939849771934,0.5538552481910892])
    system = observe(:vector_simulation, M.dgp_var, Xoshiro(13); A=[[0.5 0.;0. -0.25]],
                     B0=[1. 0.;0. 1.], c=[0.,0.], T=6, burn=2)
    check("VAR path", system.Y,
          [-0.2875076618599962 0.5232848064563523; -1.6170199378780752 -0.7592499314137358;
           -2.637637951310067 -0.2014478641765607; -0.2211268447309052 -0.0262644113718324;
           1.4566925748923763 0.7210626238088549; 1.9380747862176944 2.7076638024428257])
    check("first retained VAR innovation", system.eps[1,:], [-0.12317655939546686,0.7011938615132735])
end

function check_var(label, fit)
    check(label, observe(:var, M.forecast, fit,2; ci_method=:none).forecast,
          [10.166666666666666 20.333333333333332;9.88888888888889 19.97222222222222]; atol=2e-10)
end

function check_linear(label, fit)
    check(label, observe(:prediction, M.predict, fit,[1. -3.;1. 3.]), [-1.9,5.9])
end

@testset "Manifest fields and interchange" begin
    capture(seed, data) = observe(:manifest, M.capture_manifest; seed, data, spec="growth-rate-lag-one")
    a = capture(13, macro_sample)
    b = capture(14, macro_sample)
    @test observe(:manifest, M.diff_manifests, a,b) == Dict("seed"=>(13,14))
    changed = copy(macro_sample)
    changed[1,1] = 12.
    @test Set(keys(observe(:manifest, M.diff_manifests, a,capture(13,changed)))) == Set(["data_sha256"])
    mktempdir() do dir
        toml = joinpath(dir,"study.toml")
        json = joinpath(dir,"study.json")
        observe(:manifest, M.export_manifest, a,toml)
        observe(:manifest, M.export_manifest, a,json)
        @test TOML.parsefile(toml)["seed"] == 13
        @test occursin(a.data_sha256,read(json,String))
    end
end

@testset "JLD2 model workflow" begin
    @test M.SERIALIZATION_FORMAT_VERSION == 2
    fields = observe(:rebuild, M.serial_fields, M.VARModel)
    @test fields == (:Y,:p,:B,:U,:Sigma,:aic,:bic,:hqic,:varnames,:dates)
    named = NamedTuple{fields}(map(name -> getproperty(system_fit,name), fields))
    check_var("public VAR constructor", observe(:rebuild, M.serial_construct, M.VARModel,named))
    @test_throws MethodError observe(:rebuild, M.serial_construct, typeof(system_fit),named)
    @test observe(:rebuild, M.serial_fields, M.Economy) == (:name,:blocks,:ir)
    mktempdir() do dir
        single = joinpath(dir,"system.jld2")
        observe(:bundle, M.save_model, system_fit,single; note="macro-study", compress=true)
        info = observe(:bundle, M.model_info, single)
        @test info["format_version"] == 2 && !info["bundle"]
        @test info["note"] == "macro-study" && info["type"] == "VARModel"
        @test occursin(r"^[0-9a-f]{64}$",info["payload_sha256"])
        check_var("compressed VAR", observe(:bundle, M.load_model, single))
        header, payload = M.JLD2.jldopen(single,"r") do file
            file["header"], file["payload"]
        end
        @test Set(keys(payload)) == Set(string.(fields))
        for mode in (:plain,:modified,:unknown)
            file = joinpath(dir,"$mode.jld2")
            h, v = copy(header), copy(payload)
            mode == :modified && (v["p"] = 2)
            mode == :unknown && (h["format_version"] = 999)
            M.JLD2.jldopen(file,"w") do io
                io["header"] = h
                io["payload"] = v
            end
            if mode == :plain
                check_var("JLD2 group rewrite", observe(:bundle, M.load_model, file))
            else
                @test_throws M.SerializationError observe(:damaged, M.load_model, file)
            end
        end
        truncated = joinpath(dir,"truncated.jld2")
        write(truncated,read(single,32))
        @test_throws EOFError observe(:truncated, M.load_model, truncated)
        bundle = joinpath(dir,"study.jld2")
        draws = M.estimate_bvar(macro_sample,1; n_draws=12, seed=13)
        observe(:bundle, M.save_model, Dict("posterior"=>draws,"ols"=>linear,"dates"=>dated,"var"=>system_fit),bundle)
        @test observe(:bundle, M.model_info, bundle)["bundle"]
        @test observe(:bundle, M.list_bundle_keys, bundle) == ["dates","ols","posterior","var"]
        check_linear("selective OLS", observe(:bundle, M.load_model, bundle,"ols"))
        @test_throws M.SerializationError observe(:absent, M.load_model, bundle,"absent")
        @test_throws M.SerializationError observe(:invalid_type, M.save_model, sin,bundle)
        models = observe(:bundle, M.load_model, bundle)
        check_var("VAR after rejected replacement",models["var"])
        @test models["dates"].dates == calendar && models["dates"].vardesc == descriptions
        @test models["dates"].frequency == M.Monthly && models["dates"].tcode == [7,2]
        check("reloaded levels",models["dates"].data,[100. 8.;110. 4.;121. 3.;145.2 6.])
        posterior = models["posterior"]
        @test observe(:posterior, M.manifest, posterior).seed == 13 && posterior.n_draws == 12
        @test size(posterior.B_draws) == (12,3,2) && size(posterior.Sigma_draws) == (12,2,2)
        @test observe(:posterior, M.reproduce, posterior).matched
        @test occursin("trial.jld2",observe(:posterior, M.repro_script, posterior; path="trial.jld2"))
    end
end

@testset "Impulse coordinates, selectors and publication formats" begin
    result = M.irf(system_fit,2; ci_method=:none)
    @test !observe(:irf, M.has_uncertainty, result) && isnothing(observe(:irf, M.uncertainty_bounds, result))
    points = observe(:irf, M.long_table, result)
    @test points.horizon == [0,0,0,0,1,1,1,1]
    @test points.variable == ["growth","growth","rate","rate","growth","growth","rate","rate"]
    @test points.shock == ["growth","rate","growth","rate","growth","rate","growth","rate"]
    @test all(ismissing,points.lower) && all(ismissing,points.upper)
    check("impulse table",points.value,
          [0.8036375634160796,0.,0.1036951694730425,0.6844077574769472,
           -0.2851617160508669,-0.1140679595794912,0.3672537252170257,-0.2281359191589824]; atol=2e-10)
    check("negative growth response",observe(:irf, M.point_estimate, result)[:,1,2], [0.,-0.1140679595794912]; atol=2e-10)
    plot = observe(:selection, M.plot_result, result; var="growth", shock="rate", title="Impulse")
    @test startswith(plot.html,"<!DOCTYPE html>") && !occursin("cdn.",plot.html)
    @test length(plot.spec.panels) == 1
    @test length(observe(:selection, M.plot_result, result; share_y=:row).spec.panels) == 4
    @test_throws ArgumentError observe(:bad_selector, M.plot_result, result; var="missing")
    svg = observe(:render, M.render_svg, plot; width=480, height=320)
    @test occursin("<svg",svg) && !occursin("<script",svg)
    @test observe(:render, M.render_png, plot; dpi=96, width=480, height=320)[1:8] == UInt8[137,80,78,71,13,10,26,10]
    @test String(observe(:render, M.render_pdf, plot; width=480, height=320)[1:5]) == "%PDF-"
end

shock_model = @model SharedShock linear=true begin
    @parameters begin
        persistence = 0.5
        innovation = 0.25
    end
    @variables price
    @shocks update ~ Normal(0, innovation)
    @equations begin
        :persistence => price[t] = persistence * price[t - 1] + update[t]
    end
end

@testset "JLD2 structural reconstruction" begin
    mktempdir() do dir
        path = joinpath(dir,"shock.jld2")
        observe(:policy, M.save_model, shock_model,path; note="persistent price shock")
        loaded = observe(:policy, M.load_model, path)
        solution = M.solve(loaded,M.Perturbation(order=1,method=:gensys))
        check("structural response",M.irf(solution,3).values[:,1,1],[0.25,0.125,0.0625])
    end
end

SharedDispatch.verify()

# Opt in explicitly. This executable owns all Quant archive operations.
function quant_call(bridge, request)
    stream = IOBuffer()
    TOML.print(stream, request)
    seekstart(stream)
    TOML.parse(read(pipeline(Cmd([bridge]); stdin=stream), String))
end

function exchange_entries(ols_x, ols_y, predict, binary_x, binary_y, series, names)
    linear_spec = Dict("names"=>["x"], "intercept"=>true, "covariance"=>"hc0", "level"=>0.95)
    logit_spec = Dict("names"=>["x"], "intercept"=>true, "ridge"=>0.)
    series_spec = Dict("names"=>names, "lags"=>1, "intercept"=>true, "horizon"=>2)
    entry(key, model, data) = Dict("key"=>key, "input"=>Dict(model=>data), "functions"=>String[])
    [
        entry("ols", "regression", Dict("spec"=>linear_spec, "x"=>ols_x, "y"=>ols_y, "predict"=>predict)),
        entry("logit", "logit", Dict("spec"=>logit_spec, "x"=>binary_x, "y"=>binary_y,
                                     "predict"=>[0.,0.5,1.])),
        entry("var", "series", Dict("spec"=>series_spec, "x"=>vec(permutedims(series)))),
    ]
end

function julia_fits(entries)
    xmat(x) = hcat(ones(length(x)),x)
    ols = entries[1]["input"]["regression"]
    binary = entries[2]["input"]["logit"]
    series = entries[3]["input"]["series"]
    labels = ["intercept","x"]
    Dict(
        "ols"=>M.estimate_reg(ols["y"],xmat(ols["x"]); cov_type=:hc0, varnames=labels),
        "logit"=>M.estimate_logit(binary["y"],xmat(binary["x"]); cov_type=:ols, tol=1e-12, varnames=labels),
        "var"=>M.estimate_var(permutedims(reshape(series["x"],2,:)),series["spec"]["lags"];
                              varnames=series["spec"]["names"]),
    )
end

function julia_inputs(fits, predict)
    ols, binary, series = fits["ols"], fits["logit"], fits["var"]
    @test ols.cov_type == :hc0 && binary.cov_type == :ols && binary.converged
    @test series.p == 1
    for model in (ols,binary)
        @test M.coefnames(model) == ["intercept","x"]
        @test all(isone,M.modelmatrix(model)[:,1])
    end
    exchange_entries(M.modelmatrix(ols)[:,2], M.response(ols), predict,
                     M.modelmatrix(binary)[:,2], M.response(binary), series.Y, series.varnames)
end

function check_dual(fits, models, entries, controls)
    @test [model["entry"] for model in models] == entries
    ols, binary, series = fits["ols"], fits["logit"], fits["var"]
    predict = entries[1]["input"]["regression"]["predict"]
    @test julia_inputs(fits,predict) == entries
    julia = (
        (M.coef(ols), M.predict(ols,hcat([1.,1.],predict))),
        (M.coef(binary), M.predict(binary,[1. 0.;1. 0.5;1. 1.])),
        (vec(series.B), vec(permutedims(M.forecast(series,2; ci_method=:none).forecast))),
    )
    for (i,(key,atol)) in enumerate((("ols",2e-12),("logit",2e-12),("var",2e-10)))
        for (j,field) in enumerate(("coefficients","predictions"))
            check("JLD2 $key $field", julia[i][j], controls[i][j]; atol)
            check("Quant $key $field", models[i][field], controls[i][j]; atol)
            check("between hosts $key $field", julia[i][j], models[i][field]; atol)
        end
    end
end

function exchange_case(bridge, dir, name, entries, controls; julia_first)
    file = joinpath(dir,name * ".jld2")
    if julia_first
        M.save_model(julia_fits(entries),file; note=name, compress=true)
        loaded = M.load_model(file)
        source = julia_inputs(loaded,entries[1]["input"]["regression"]["predict"])
        @test source == entries
    else
        source = entries
    end
    packed = quant_call(bridge,Dict("pack"=>Dict("name"=>name,"compress"=>true,"entries"=>source)))
    bytes = UInt8.(packed["bytes"])
    if !julia_first
        first = quant_call(bridge,Dict("read"=>Dict("bytes"=>Int.(bytes))))
        recovered = [model["entry"] for model in first["models"]]
        @test recovered == entries
        M.save_model(julia_fits(recovered),file; note=first["name"], compress=true)
    end

    # A standalone model must not be treated as a Quant archive, and a
    # wider element type must fail even when every number is a valid byte.
    invalid = joinpath(dir,name * "-invalid.jld2")
    cp(file,invalid)
    for wide in (false,true)
        if wide
            M.JLD2.jldopen(invalid,"a+") do io
                io["quant/fqs1"] = UInt16.(bytes)
            end
        end
        output = IOBuffer()
        cmd = pipeline(ignorestatus(Cmd([bridge,"decode"])); stdin=invalid, stderr=devnull, stdout=output)
        @test !success(run(cmd))
        @test isempty(take!(output))
    end

    # The extra group stores the original FQS1 archive as data. Julia's
    # model loader still checks its own v2 payload and reconstructs all fits.
    M.JLD2.jldopen(file,"a+") do io
        io["quant/fqs1"] = bytes
    end
    info = M.model_info(file)
    @test info["format_version"] == 2 && info["bundle"]
    @test M.list_bundle_keys(file) == ["logit","ols","var"]
    stored = M.JLD2.jldopen(file,"r") do io
        io["quant/fqs1"]
    end
    @test stored isa Vector{UInt8} && stored == bytes
    # Exercise both native conversions over raw streams, independently of
    # the TOML interface and Julia's in-process byte comparison.
    extracted = read(pipeline(Cmd([bridge,"decode"]); stdin=file))
    @test extracted == bytes
    portable = joinpath(dir,name * ".h5")
    run(pipeline(Cmd([bridge,"encode"]); stdin=IOBuffer(extracted), stdout=portable))
    M.JLD2.jldopen(portable,"r") do io
        @test io["quant/fqs1"] == bytes
    end
    replay = quant_call(bridge,Dict("read"=>Dict("bytes"=>Int.(extracted))))
    @test replay["name"] == info["note"] == name
    check_dual(M.load_model(file), replay["models"], entries, controls)
end

if haskey(ENV,"ECON_QUANT_BRIDGE")
    @testset "Opt-in Quant archive and JLD2 exchange" begin
        bridge = ENV["ECON_QUANT_BRIDGE"]
        mktempdir() do dir
            binary_x = [0.,0.,0.,0.,1.,1.,1.,1.]
            native = exchange_entries([-2.,-1.,0.,1.,2.], outcome, [-3.,3.],
                                      binary_x, [0.,1.,0.,0.,1.,0.,1.,1.],
                                      macro_sample, ["growth","rate"])
            exchange_case(bridge, dir, "quant-first", native, (
                ([2.,1.3], [-1.9,5.9]),
                ([-1.0986122886681098,2.1972245773362196], [0.25,0.5,0.75]),
                ([16.666666666666668,-0.3333333333333333,-0.16666666666666666,
                  21.666666666666668,0.5,-0.3333333333333333],
                 [10.166666666666666,20.333333333333332,9.88888888888889,19.97222222222222]),
            ); julia_first=false)
            foreign = exchange_entries([0.,1.,2.,3.,4.], [8.,4.,5.,2.,1.], [1.5,5.],
                                       binary_x, [1.,0.,1.,1.,0.,1.,0.,0.],
                                       macro_sample[:,[2,1]], ["rate","growth"])
            exchange_case(bridge, dir, "julia-first", foreign, (
                ([7.2,-1.6], [4.8,-0.8]),
                ([1.0986122886681098,-2.1972245773362196], [0.75,0.5,0.25]),
                ([21.666666666666668,-0.3333333333333333,0.5,
                  16.666666666666668,-0.16666666666666666,-0.3333333333333333],
                 [20.333333333333332,10.166666666666666,19.97222222222222,9.88888888888889]),
            ); julia_first=true)
        end
    end
else
    println("Host-assisted Quant archive exchange skipped. Set ECON_QUANT_BRIDGE to the native executable.")
end
