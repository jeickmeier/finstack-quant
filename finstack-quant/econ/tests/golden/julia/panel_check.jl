# Optional external benchmark, only against synthetic Finstack Quant fixtures.
# No installation or package management takes place here. Fixture values
# below come from our R 4.6.1 and linearmodels 7.0 checks, guarded by SHA256.
# Public API references: docs/src/data/panel_data.md and
# docs/src/regression/{static_panel,panel_iv}.md at the revision below.
using SHA, TOML
import MacroEconometricModels as M
@assert VERSION == v"1.13.5"
manifest = TOML.parsefile(joinpath(dirname(Base.active_project()), "Manifest.toml"))
pin = only(manifest["deps"]["MacroEconometricModels"])
@assert pin["repo-rev"] == "6df1a43128650bef96b84d5391a6262bd93b30b9"
@assert pkgversion(M) == v"2.1.0"
using DataFrames: DataFrame as DF
gold = "finstack-quant/econ/tests/golden"
@assert bytes2hex(sha256(read(joinpath(gold, "panel.json")))) == "68ea411af1fd9763571c5ec31c49238a5b4f386c541872d669c8cd2986501021"
@assert bytes2hex(sha256(read(joinpath(gold, "iv.json")))) == "289dcbd27d249b8a56bcb1913921dc7925d834451ad0f9440efd053b55396a23"

function check(name, actual, expected)
    @assert size(actual) == size(expected) name
    err = maximum(abs.(actual .- expected))
    @assert all(abs.(actual .- expected) .<= 1e-10 .+ 1e-10 .* abs.(expected)) (name, err)
    println("  ", name, ": max abs error ", err)
end

function within(values, group)
    return [values[i] - sum(values[group .== g])/count(==(g), group) for (i,g) in enumerate(group)]
end

function compare_panel(label, dates, twoway, keep, rank, beta, resid, classical, cr0, cr1)
    unit = [7,2,5,1,1,2,1,2,6,5,1,3,4,4,3,6,4,5]
    x = [5,7,7,2,6,5,4,1,1,6,6,7,1,3,4,3,5,9]
    w = [6,2,0,5,9,0,1,7,8,8,3,7,4,1,6,7,5,5]
    y = [9,4,2,3,4,9,8,8,-3,7,5,1,6,9,4,1,3,5]
    frame = DF(unit=unit, date=dates, x=x, w=w, y=y)
    ordered = sortperm([(unit[i],dates[i]) for i in keep])
    groups = twoway ? [unit, dates] : [unit]
    absorbed = M.absorb_fe(Float64.(y), Float64.(hcat(x, w)), groups;
        drop_singletons=true, tol=1e-12, max_iter=10000, accel=false)
    @assert findall(absorbed.keep_mask) == keep
    @assert absorbed.n_absorbed == rank - length(beta)
    println(label, " retained ", length(keep), " rank ", rank)
    @assert absorbed.converged

    # Give the one-way fit the retained sample explicitly. In this pin,
    # drop_singletons=true leaves the one-way singleton in the raw fit.
    raw = M.xtset(frame, :unit, :date)
    if !twoway
        one = M.estimate_panel_reg(raw, :y, [:x,:w]; model=:fe, twoway=false,
                                    drop_singletons=true, cov_type=:ols)
        @assert M.nobs(one) == length(unit)
        println("  raw entity-only n=", M.nobs(one), ", retained n=", length(keep))
    end
    pd = twoway ? raw : M.xtset(frame[keep,:], :unit, :date)
    n = length(keep)
    g = length(unique(unit[keep]))
    u = within(y[keep] - hcat(x[keep],w[keep]) * beta, unit[keep])
    for cov in (:ols, :cluster)
        fit = M.estimate_panel_reg(pd, :y, [:x,:w]; model=:fe, twoway=twoway,
                hdfe_tol=1e-12, hdfe_maxiter=10000, hdfe_accel=false,
                drop_singletons=true, collinearity=:error, cov_type=cov)
        @assert M.nobs(fit) == n
        @assert M.dof_residual(fit) == n - rank
        check("slopes", fit.beta, beta)
        check("fully absorbed residuals", absorbed.y - absorbed.X * fit.beta, resid)
        check("reported residuals versus entity centering", fit.residuals, u[ordered])
        if cov == :ols
            println("  reported versus fully absorbed residual max gap ",
                    maximum(abs.(fit.residuals - resid[ordered])))
            factor = (n - rank) / (n - length(beta))
            println("  classical factor versus explicit-dummy R fit ", factor)
            check("classical after divisor alignment", fit.vcov_mat ./ factor, classical)
        else
            factor = g/(g-1) * (n-1)/(n-rank+g)
            println("  cluster factor versus CR0 ", factor)
            check("cluster after removing scale", fit.vcov_mat ./ factor, cr0)
            check("cluster after full-rank scaling", fit.vcov_mat .* ((n-rank+g)/(n-rank)), cr1)
        end
    end
end

# Rows below are the one-based equivalents of the R fixture row indices.
# Each reference ends in the classical, CR0 and CR1 covariance matrices.
compare_panel("disconnected", [210,2,40,-8,200,-8,2,10,200,42,10,2,40,100,-8,210,42,100], true,
    [2,3,4,6,7,8,10,11,12,13,14,15,17,18], 11, [-1.10646592283909,-0.665277591074067],
    [
        -0.9315768248420464, -2.0744723753192633, -2.072590401935746, 1.8849307702648186,
        1.119236456512974, -0.9533539454227714, 1.4878343863422507, 0.9533539454227722,
        -0.18765963167092659, 2.074472375319263, -0.5866379889770124, 0.18765963167092597,
        -1.4878343863422503, 0.5866379889770125
    ],
    [0.42638701389574885 0.20975490199710212; 0.20975490199710212 0.30947444556949527],
    [0.006641999389562093 0.004497527650561939; 0.004497527650561967 0.13618762982773128],
    [0.035977496693461335 0.0243616081072105; 0.024361608107210653 0.737682994900211])

compare_panel("connected", [210,2,10,-8,200,-8,2,10,200,2,10,2,10,100,-8,210,2,100], true,
    [2,3,4,6,7,8,10,11,12,13,14,15,17,18], 10, [-0.8479035279837442,-0.22919140477258423],
    [
        -1.9997976972671507, -2.032386028797355, -3.145288545267437, 2.303163838826289,
        1.1766014900036064, -0.3033661415591383, 2.315345981652021, 1.96868705526383,
        -0.8421247064411447, 0.3670651150926634, 0.28295995285466885, 0.8421247064411449,
        -0.6500250679473317, -0.2829599528546664
    ],
    [0.3951982738429041 0.12624389303315; 0.1262438930331498 0.16593872770456913],
    [0.03414491012959841 -0.026537607186973632; -0.026537607186973684 0.052627362274671186],
    [0.13871369740149353 -0.10780902919708038; -0.10780902919708059 0.2137986592408517])

compare_panel("entity_only", [210,2,40,-8,200,-8,2,10,200,42,10,2,40,100,-8,210,42,100], false,
    [2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18], 8, [-0.36895596109963563,-0.14420904678172905],
    [
        -2.1603264838493677, -3.4145578564207053, -2.850285379358227, 0.20237465216722797,
        1.813343500387902, 2.3107903557141367, 0.3469829834614655, -2.296851437708771,
        2.3701585567334926, 0.3371203714768588, -0.8744615349596822, -0.6417725576781179,
        2.6635122241759657, 0.8744615349596829, 2.296851437708772, -2.0217396664978455,
        1.0443992996872136
    ],
    [0.14991157719606985 0.018618050716286066; 0.01861805071628611 0.07084530986846531],
    [0.052292003906774936 0.018417661067768303; 0.018417661067768362 0.07659687661813766],
    [0.11155627500111986 0.039291010277905714; 0.03929101027790584 0.1634066701186937])

# Independent auxiliary regression on supplied columns. Compare the observed
# cluster Wald statistic per restriction to package output, before and after
# centering. This describes behavior on these fixtures only.
function auxiliary(frame, controls, excluded, null)
    X = Float64.(Matrix(frame[:, vcat(controls, excluded)]))
    b = X \ (frame.y - null * frame.d)
    e = frame.y - null * frame.d - X * b
    scores = reduce(vcat, [sum(X[frame.unit .== u,:] .* e[frame.unit .== u], dims=1)
                           for u in unique(frame.unit)])
    n, k = size(X)
    g = size(scores, 1)
    q = length(excluded)
    A = scores / (X' * X)
    V = A' * A * (g/(g-1)) * ((n-1)/(n-k))
    idx = (k-q+1):k
    return b[idx]' * (V[idx,idx] \ b[idx]) / q
end

# Match two-way effects via three included time dummies in entity FE-IV.
function compare_iv()
    unit = repeat(0:3, inner=4)
    date = repeat(0:3, outer=4)
    frame = DF(unit=unit, date=date,
        x=[1,4,2,3,6,0,2,2,1,1,3,5,0,2,6,4], d=[2,3,5,7,-2,1,4,3,-1,1,4,5,6,2,7,-1],
        y=[5,9,17,19,-6,6,11,7,-4,4,15,13,18,6,23,-4], z=[1,1,3,5,-3,0,4,2,-3,4,1,4,4,1,6,-3],
        w=[4,0,-2,3,2,1,3,2,1,4,-2,3,1,3,1,4],
        t1=Int.(date .== 1), t2=Int.(date .== 2), t3=Int.(date .== 3))
    pd = M.xtset(frame, :unit, :date)
    fit = M.estimate_panel_iv(pd, :y, [:x, :t1, :t2, :t3], [:d], [:z, :w];
                              model=:fe, cov_type=:cluster)
    beta = [-0.012562573992187076,2.9826314991180167]
    resid = [
        -0.20934756529436083, -0.6598349493787943, 0.7744854155460672, 0.09469709912714208,
        0.5817546785640957, 2.0529411303139433, -2.4451197079104627, -0.18957610096752298,
        -0.7267160661763601, -0.19752267135537327, 1.3044164904202198, -0.38017775288849975,
        0.3543089529067629, -1.1955835095797775, 0.36621780194415976, 0.4750567547288389
    ]
    cr0 = [0.004874421391670074 0.0006403765029563406; 0.0006403765029563406 0.0006178739243456985]
    cr1 = [0.01392691826191451 0.0018296471513038486; 0.0018296471513038486 0.0017653540695591725]
    println("Panel IV n=", M.nobs(fit), " df=", M.dof_residual(fit), " all coefficients ", fit.beta)
    @assert M.nobs(fit) == 16 && M.dof_residual(fit) == 7
    check("IV beta", fit.beta[[1,5]], beta)
    check("IV residuals", fit.residuals, resid)
    V = fit.vcov_mat[[1,5],[1,5]]
    check("IV CR0", V ./ (4/3 * 15/11), cr0)
    check("IV CR1", V .* (11/7), cr1)
    println("  cluster factor versus CR0 ", V[1,1] / cr0[1,1])
    # Julia's partial F has two restrictions and denominator df 10 here.
    # Quant reports a cluster-robust Wald test in the panel IV workflow.
    partial = 2 * fit.first_stage_f / (10 + 2 * fit.first_stage_f)
    check("partial R squared implied by F", [partial], [0.9144493489541524])
    ar = M.test_anderson_rubin(fit, 1.5; cov_type=:cluster, clusters=pd.group_id)
    println("AR ", ar.statistic, " ", ar.distribution, " ", ar.df1, " ", ar.df2, " p=", ar.p_value)
    @assert ar.distribution == :chisq && ar.df1 == 2 && ar.df2 == 10
    raw_ar = auxiliary(frame, [:x,:t1,:t2,:t3], [:z,:w], 1.5)
    check("AR on supplied levels", [ar.statistic], [raw_ar])
    # chi-square(2) survival at 2 * the displayed statistic.
    @assert abs(ar.p_value / exp(-ar.statistic) - 1.0) <= 1e-9
    centered = copy(frame)
    for var in (:x,:t1,:t2,:t3,:d,:z,:w,:y)
        centered[!,var] = within(frame[!,var],unit)
    end
    cc = M.xtset(centered, :unit, :date)
    centeredfit = M.estimate_panel_iv(cc, :y, [:x,:t1,:t2,:t3], [:d], [:z,:w]; model=:fe, cov_type=:cluster)
    check("centered beta", centeredfit.beta[[1,5]], beta)
    ar2 = M.test_anderson_rubin(centeredfit, 1.5; cov_type=:cluster, clusters=cc.group_id)
    println("centered AR ", ar2.statistic)
    centered_ar = auxiliary(centered, [:x,:t1,:t2,:t3], [:z,:w], 1.5)
    check("AR on centered inputs", [ar2.statistic], [centered_ar])
    # The displayed statistic is per restriction. Undo that normalization
    # and adjust the effective parameter count for four absorbed entities.
    wald = 2 * ar2.statistic
    check("centered AR, CR0 scaling", [wald * (4/3) * (15/10)], [2452.163122970462])
    check("centered AR, full-rank CR1 scaling", [wald * 6/10], [735.6489368911385])
end

compare_iv()

# Hand case from econ/tests/causal/iv.rs, on the 12 retained rows.
function hand_iv()
    unit = repeat(0:3,inner=3)
    date = repeat(-1:1,outer=4)
    instrument = ifelse.(unit .< 2, date, .-date)
    noise = ifelse.(iseven.(unit), date, .-date)
    d = instrument + noise + 2*unit - 5*date
    z = instrument + unit + date
    y = 3*d + 2*noise + 8*unit + 3*date
    frame = DF(unit=unit, date=date, y=y, d=d, z=z, t1=Int.(date .== 0), t2=Int.(date .== 1))
    pd = M.xtset(frame, :unit, :date)
    fit = M.estimate_panel_iv(pd, :y, [:t1,:t2], [:d], [:z]; model=:fe, cov_type=:cluster)
    check("hand IV treatment slope", [fit.beta[end]], [3.0])
    check("hand IV CR0", [fit.vcov_mat[end,end] / ((4/3)*(11/9))], [1.0])
    check("hand IV CR1", [fit.vcov_mat[end,end] * 9/5], [(4/3)*(11/5)])
    check("hand IV partial R squared", [fit.first_stage_f / (9+fit.first_stage_f)], [0.5])
    ar = M.test_anderson_rubin(fit, 2.0; cov_type=:cluster, clusters=pd.group_id)
    check("hand AR on levels", [ar.statistic], [auxiliary(frame, [:t1,:t2], [:z], 2.0)])
    centered = copy(frame)
    for var in (:t1,:t2,:d,:z,:y)
        centered[!,var] = within(frame[!,var],unit)
    end
    cc = M.xtset(centered, :unit, :date)
    centeredfit = M.estimate_panel_iv(cc, :y, [:t1,:t2], [:d], [:z]; model=:fe, cov_type=:cluster)
    ar2 = M.test_anderson_rubin(centeredfit, 2.0; cov_type=:cluster, clusters=cc.group_id)
    println("hand AR on levels ", ar.statistic, " versus centered ", ar2.statistic)
    check("hand centered AR, CR0 scaling", [ar2.statistic * (4/3) * (11/9)], [4/9])
end
hand_iv()
