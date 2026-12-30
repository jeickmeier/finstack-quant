# Stage 13. See shared.md for the independent inputs, units and reference calculations.
using MacroEconometricModels
using DataFrames: DataFrame
using Dates: Date
using Random: Xoshiro
using Test
using TOML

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
    @test M.nobs(linear) == 5 && M.dof(linear) == 2 && M.dof_residual(linear) == 3
    @test M.coefnames(linear) == ["intercept","x"]
    @test M.modelmatrix(linear) == design && M.response(linear) == outcome
    @test isnothing(M.weights(linear))
    check("fitted", M.fitted(linear), [-0.6,0.7,2.,3.3,4.6])
    check("residuals", M.residuals(linear), [0.6,-0.7,0.,-0.3,0.4])
    check("fit criteria", [M.loglikelihood(linear),M.aic(linear),M.bic(linear),M.r2(linear)],
          [-3.309373334448933,12.618746668897867,11.447060406200166,0.9388888888888889])
    @test_throws MethodError M.nullloglikelihood(linear)
    @test_throws ArgumentError M.predict(linear, [1.;;])
    @test M.default_ci_level(linear) == 0.90 && M.default_ci_level(system_fit) == 0.68
    default = M.coef_table(linear)
    changed = M.coef_table(linear; conf_level=0.95)
    check("90% lower", default.ci_lower, [1.3627061691867981,0.8493652106236329])
    check("90% upper", default.ci_upper, [2.6372938308132015,1.7506347893763676])
    check("95% lower", changed.ci_lower, [1.1381894665061101,0.6906079276684743])
    check("95% upper", changed.ci_upper, [2.86181053349389,1.9093920723315261])
    robust = M.estimate_reg(outcome,design; cov_type=:hc0, varnames=["intercept","x"])
    check("HC0 95% lower",M.coef_table(robust; conf_level=0.95).ci_lower,[1.332444431238408,0.780958715198906])
    check("HC0 90% upper",M.coef_table(robust).ci_upper,[2.493645678676051,1.683821960727335])
    tab = M.coef_table(system_fit)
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

@testset "Escaping, citations and scoped display" begin
    labels = ["intercept","r, \"α\"\n<real>"]
    fit = M.estimate_reg(outcome, design; cov_type=:ols, varnames=labels)
    mktempdir() do dir
        path = joinpath(dir,"table.csv")
        M.write_csv(fit,path)
        csv = read(path,String)
        @test startswith(csv,"term,estimate,std_error,stat,p_value,ci_lower,ci_upper")
        @test occursin("\"r, \"\"α\"\"\n<real>\",",csv)
    end
    before = M.get_display_backend()
    html = @async M.with_display_backend(:html) do
        yield()
        sprint(io -> M.report(io,fit))
    end
    latex = @async M.with_display_backend(:latex) do
        yield()
        sprint(io -> M.report(io,linear; conf_level=0.95))
    end
    @test occursin("&lt;real&gt;",fetch(html)) && occursin("90% CI Low",fetch(html))
    @test occursin("95\\% CI Low",fetch(latex)) && occursin("0.6906",fetch(latex))
    @test_throws ArgumentError M.with_display_backend(:html) do
        M.predict(linear,[1.;;])
    end
    @test M.get_display_backend() == before
    @test occursin("90% CI Low",sprint(io -> M.report(io,linear)))
    @test_throws MethodError M.report(IOBuffer(),linear; repro=true)
    @test occursin("10.2307/1913610",sprint(io -> M.refs(io,:newey_west)))
    @test_throws ArgumentError M.refs(IOBuffer(),:missing_stage13)
end

@testset "Bound transforms and population references" begin
    map = M.ParameterTransform([-Inf,1.,-Inf,-4.], [Inf,Inf,3.,4.])
    check("free and bounded", M.to_constrained(map,[0.25,0.,0.,0.]), [0.25,2.,2.,0.])
    check("to free", M.to_unconstrained(map,[0.25,2.,2.,0.]), [0.25,0.,0.,0.])
    check("Jacobian", M.transform_jacobian(map,[0.25,0.,0.,0.]),
          [1. 0. 0. 0.;0. 1. 0. 0.;0. 0. -1. 0.;0. 0. 0. 2.])
    check("log absolute Jacobian", M.log_jacobian(map,[0.25,0.,0.,0.]), 0.6931471805599453)
    @test_throws ArgumentError M.ParameterTransform([1.],[1.])
    check("stationary variance", M.true_lyapunov_gamma0([0.5;;],[3.;;]), [4.;;])
    check("spectrum", M.true_arma_spectrum([0.5],Float64[],1.,[0.,pi]),
          [0.6366197723675814,0.0707355302630646])
    A = [0.5 0.25;0. 0.25]
    B = [1. 0.;0.5 1.]
    check("joint covariance", M.true_lyapunov_gamma0(A,[1. 0.5;0.5 1.25]),
          [1.6666666666666667 0.6666666666666667;0.6666666666666667 1.3333333333333333])
    check("shock propagation", M.true_var_irf([A],B,2),
          [1. 0.5;0.625 0.125;0.34375 0.03125;;;0. 1.;0.25 0.25;0.1875 0.0625])
    check("historical contributions", M.true_var_hd([A],B,[1. -1.;0. 2.;-1. 0.5]; c=[0.1,0.2]),
          [1. 0.5;0.625 0.125;-0.65625 -0.46875;;;0. -1.;-0.25 1.75;0.3125 0.9375])
    check("variance shares", M.true_var_fevd([A],B,2),
          [1. 0.2;0.956989247311828 0.2;0.939209726443769 0.2;;;
           0. 0.8;0.04301075268817205 0.8;0.060790273556231 0.8])
end

@testset "Seeded designs with external draw arithmetic" begin
    cross = M.dgp_cross_section(Xoshiro(13); kind=:ols, beta=[1.,0.5], N=6)
    check("OLS response", cross.y,
          [1.4489182633998063,0.7936441487842685,0.6121210744206481,
           1.6586633546137182,2.4642179179036687,-0.9370765952745461])
    ar = M.dgp_arima(Xoshiro(13); phi=[0.5], T=6, burn=2)
    check("AR path", ar.y,
          [-1.5831127577260904,-2.620684361234075,-0.21265004969290913,
           1.4609309724113744,1.9401939849771934,0.5538552481910892])
    system = M.dgp_var(Xoshiro(13); A=[[0.5 0.;0. -0.25]], B0=[1. 0.;0. 1.], c=[0.,0.], T=6, burn=2)
    check("VAR path", system.Y,
          [-0.2875076618599962 0.5232848064563523; -1.6170199378780752 -0.7592499314137358;
           -2.637637951310067 -0.2014478641765607; -0.2211268447309052 -0.0262644113718324;
           1.4566925748923763 0.7210626238088549; 1.9380747862176944 2.7076638024428257])
    check("first retained VAR innovation", system.eps[1,:], [-0.12317655939546686,0.7011938615132735])
end

function check_var(label, fit)
    check(label, M.forecast(fit,2; ci_method=:none).forecast,
          [10.166666666666666 20.333333333333332;9.88888888888889 19.97222222222222]; atol=2e-10)
end

function check_linear(label, fit)
    check(label, M.predict(fit,[1. -3.;1. 3.]), [-1.9,5.9])
end

@testset "Manifest fields and interchange" begin
    capture(seed, data) = M.capture_manifest(; seed, data, spec="growth-rate-lag-one")
    a = capture(13, macro_sample)
    b = capture(14, macro_sample)
    @test M.diff_manifests(a,b) == Dict("seed"=>(13,14))
    changed = copy(macro_sample)
    changed[1,1] = 12.
    @test Set(keys(M.diff_manifests(a,capture(13,changed)))) == Set(["data_sha256"])
    mktempdir() do dir
        toml = joinpath(dir,"study.toml")
        json = joinpath(dir,"study.json")
        M.export_manifest(a,toml)
        M.export_manifest(a,json)
        @test TOML.parsefile(toml)["seed"] == 13
        @test occursin(a.data_sha256,read(json,String))
    end
end

@testset "JLD2 model workflow" begin
    @test M.SERIALIZATION_FORMAT_VERSION == 2
    fields = M.serial_fields(M.VARModel)
    @test fields == (:Y,:p,:B,:U,:Sigma,:aic,:bic,:hqic,:varnames,:dates)
    named = NamedTuple{fields}(map(name -> getproperty(system_fit,name), fields))
    check_var("public VAR constructor", M.serial_construct(M.VARModel,named))
    @test_throws MethodError M.serial_construct(typeof(system_fit),named)
    @test M.serial_fields(M.Economy) == (:name,:blocks,:ir)
    mktempdir() do dir
        single = joinpath(dir,"system.jld2")
        M.save_model(system_fit,single; note="macro-study", compress=true)
        info = M.model_info(single)
        @test info["format_version"] == 2 && !info["bundle"]
        @test info["note"] == "macro-study" && info["type"] == "VARModel"
        @test occursin(r"^[0-9a-f]{64}$",info["payload_sha256"])
        check_var("compressed VAR", M.load_model(single))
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
                check_var("JLD2 group rewrite", M.load_model(file))
            else
                @test_throws M.SerializationError M.load_model(file)
            end
        end
        truncated = joinpath(dir,"truncated.jld2")
        write(truncated,read(single,32))
        @test_throws EOFError M.load_model(truncated)
        bundle = joinpath(dir,"study.jld2")
        draws = M.estimate_bvar(macro_sample,1; n_draws=12, seed=13)
        M.save_model(Dict("posterior"=>draws,"ols"=>linear,"dates"=>dated,"var"=>system_fit),bundle)
        @test M.model_info(bundle)["bundle"]
        @test M.list_bundle_keys(bundle) == ["dates","ols","posterior","var"]
        check_linear("selective OLS", M.load_model(bundle,"ols"))
        @test_throws M.SerializationError M.load_model(bundle,"absent")
        @test_throws M.SerializationError M.save_model(sin,bundle)
        models = M.load_model(bundle)
        check_var("VAR after rejected replacement",models["var"])
        @test models["dates"].dates == calendar && models["dates"].vardesc == descriptions
        @test models["dates"].frequency == M.Monthly && models["dates"].tcode == [7,2]
        check("reloaded levels",models["dates"].data,[100. 8.;110. 4.;121. 3.;145.2 6.])
        posterior = models["posterior"]
        @test M.manifest(posterior).seed == 13 && posterior.n_draws == 12
        @test size(posterior.B_draws) == (12,3,2) && size(posterior.Sigma_draws) == (12,2,2)
        @test M.reproduce(posterior).matched
        @test occursin("trial.jld2",M.repro_script(posterior; path="trial.jld2"))
    end
end

@testset "Impulse coordinates, selectors and publication formats" begin
    result = M.irf(system_fit,2; ci_method=:none)
    @test !M.has_uncertainty(result) && isnothing(M.uncertainty_bounds(result))
    points = M.long_table(result)
    @test points.horizon == [0,0,0,0,1,1,1,1]
    @test points.variable == ["growth","growth","rate","rate","growth","growth","rate","rate"]
    @test points.shock == ["growth","rate","growth","rate","growth","rate","growth","rate"]
    @test all(ismissing,points.lower) && all(ismissing,points.upper)
    check("impulse table",points.value,
          [0.8036375634160796,0.,0.1036951694730425,0.6844077574769472,
           -0.2851617160508669,-0.1140679595794912,0.3672537252170257,-0.2281359191589824]; atol=2e-10)
    check("negative growth response",M.point_estimate(result)[:,1,2], [0.,-0.1140679595794912]; atol=2e-10)
    plot = M.plot_result(result; var="growth", shock="rate", title="Impulse")
    @test startswith(plot.html,"<!DOCTYPE html>") && !occursin("cdn.",plot.html)
    @test length(plot.spec.panels) == 1
    @test length(M.plot_result(result; share_y=:row).spec.panels) == 4
    @test_throws ArgumentError M.plot_result(result; var="missing")
    svg = M.render_svg(plot; width=480, height=320)
    @test occursin("<svg",svg) && !occursin("<script",svg)
    @test M.render_png(plot; dpi=96, width=480, height=320)[1:8] == UInt8[137,80,78,71,13,10,26,10]
    @test String(M.render_pdf(plot; width=480, height=320)[1:5]) == "%PDF-"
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
        M.save_model(shock_model,path; note="persistent price shock")
        loaded = M.load_model(path)
        solution = M.solve(loaded,M.Perturbation(order=1,method=:gensys))
        check("structural response",M.irf(solution,3).values[:,1,1],[0.25,0.125,0.0625])
    end
end

# Opt in explicitly. This executable owns all Quant archive operations.
function quant_roundtrip(executable, source, x, y, predict)
    @assert source in ("quant-five","julia-five")
    @assert all(isfinite,x) && all(isfinite,y) && all(isfinite,predict)
    request = """{"source":"$source","x":$x,"y":$y,"predict":$predict}"""
    response = TOML.parse(read(pipeline(Cmd([executable]); stdin=IOBuffer(request)), String))
    @test response["source"] == source
    @test response["x"] == x && response["y"] == y && response["predict"] == predict
    return response
end

function julia_roundtrip(file, source, x, y)
    fit = M.estimate_reg(y,hcat(ones(length(x)),x); cov_type=:hc0, varnames=["intercept","x"])
    M.save_model(fit,file; note=source, compress=true)
    @test M.model_info(file)["note"] == source
    return M.load_model(file)
end

if haskey(ENV,"ECON_QUANT_BRIDGE")
    @testset "Opt-in Quant archive and JLD2 exchange" begin
        bridge = ENV["ECON_QUANT_BRIDGE"]
        mktempdir() do dir
            q = quant_roundtrip(bridge,"quant-five",[-2.,-1.,0.,1.,2.],outcome,[-3.,3.])
            check("native first coefficients", q["coefficients"], [2.,1.3])
            check("native first predictions", q["predictions"], [-1.9,5.9])
            j = julia_roundtrip(joinpath(dir,"from-quant.jld2"),q["source"],q["x"],q["y"])
            check("JLD2 from Quant coefficients",M.coef(j),[2.,1.3])
            check("JLD2 from Quant predictions",M.predict(j,hcat([1.,1.],q["predict"])),[-1.9,5.9])

            file = joinpath(dir,"from-julia.jld2")
            fit = julia_roundtrip(file,"julia-five",[0.,1.,2.,3.,4.],[8.,4.,5.,2.,1.])
            check("JLD2 first coefficients",M.coef(fit),[7.2,-1.6])
            check("JLD2 first predictions",M.predict(fit,[1. 1.5;1. 5.]),[4.8,-0.8])
            @test M.coefnames(fit) == ["intercept","x"]
            @test M.modelmatrix(fit)[:,1] == ones(5)
            response = quant_roundtrip(bridge,M.model_info(file)["note"],M.modelmatrix(fit)[:,2],
                                       M.response(fit),[1.5,5.])
            check("Quant from JLD2 coefficients",response["coefficients"],[7.2,-1.6])
            check("Quant from JLD2 predictions",response["predictions"],[4.8,-0.8])
        end
    end
else
    println("Host-assisted Quant archive exchange skipped. Set ECON_QUANT_BRIDGE to the native executable.")
end
