# Offline qualification of public Julia presets. See ../structural_presets.md
# for independent derivations, excluded targets and the reproduction command.
using MacroEconometricModels
using SparseArrays: sparse

const M = MacroEconometricModels
const P = M.Presets
@assert VERSION == v"1.13.5" && pkgversion(M) == v"2.1.0"
const checked = Set{Symbol}()

function compare(name, actual, expected; atol=1e-10)
    @assert size(actual) == size(expected) (name, size(actual), size(expected))
    discrepancy = maximum(abs.(actual .- expected))
    println(name, " max_abs=", discrepancy, " tolerance=", atol)
    @assert discrepancy <= atol name
    push!(checked, name)
end

function stationary(economy)
    state = M.steady_state(economy)
    @assert state.converged && state.residual_norm <= 1e-9 economy.name
    return state.original
end

println("Balanced growth, preferences and capital")
compare(:smets_wouters_2007, stationary(P.smets_wouters_2007())[2:4],
        [1.5891364859933033, 0.8179822205381722, 0.43202637481051603])
compare(:caldara_ez_rbc, stationary(P.caldara_ez_rbc())[1:4],
        [2.754327473136523, 37.989253538152255, 3.704058811590329, 0.9497313384538064])
compare(:bansal_yaron_2004, stationary(P.bansal_yaron_2004())[[1, 3, 4, 7]],
        [0.0015, 0.00006084, 0.0015, -0.0030020026706730793])
compare(:rudebusch_swanson_2012, stationary(P.rudebusch_swanson_2012())[[5, 10, 11]],
        [0.8333333333333333, -0.01005033585350145, -0.015037877364540446])
compare(:basu_bundick_2017, stationary(P.basu_bundick_2017())[[9, 11, 12, 13]],
        [0.031036217303822867, 0.8333333333333333, 1.005, 1.0110663983903418])
compare(:blanchard_olg, stationary(P.blanchard_olg(; gamma=1.))[1:4],
        [5.44680738011323, 1.4050745704625436, 0.04166666666666667, 1.1781242629578252])

println("Search and matching")
for (name, target) in (
    (:dmp_shimer_2005, [0.07323085238947280, 0.07060916440473260, 0.03261920395316555,
        0.9641996795176306, 0.44542980026618734, 0.4619684176715623, 0.9593883515636927,
        0.4610704798253826, 0.9798696628508238]),
    (:dmp_hagedorn_manovskii_2008, [0.06843252706071867, 0.04856499086096264,
        0.03278808910966415, 0.7096770051743376, 0.47913018147893327, 0.6751383770159374,
        0.9643555620489455, 0.6220946909526451, 0.9728393457930075]))
    compare(name, stationary(getproperty(P, name)())[[1, 2, 3, 4, 5, 6, 7, 9, 11]], target)
end
compare(:cet_2016_sam, stationary(P.cet_2016_sam())[17:19], [1., 0., 0.0101010101010101])
jobs = P.hank_sam_gkn().blocks[2].process
compare(:hank_sam_gkn, M.discretize_process(jobs).stationary_dist,
        [0.07024793388429752, 0.9297520661157025])

println("Debt under the discrete no-default limit")
for (name, cost, price) in (
    (:arellano_2008, (; y_hat_fraction=0.5), 0.9615384615384615),
    (:hatchondo_martinez_2009, (; loss_fraction=0.5), 0.8722222222222222),
    (:chatterjee_eyigungor_2012, (; d0=0., d1=0.5), 0.8722222222222222))
    model = getproperty(P, name)(; cost..., n_b=9, n_y=5, b_min=-0.01, b_max=0.01,
        r_f=0.04, mode=:discrete, tol=1e-10, max_iter=1200)
    result = M.solve(model)
    @assert result.converged && result.residual <= 1e-10 name
    compare(name, result.q, fill(price, 9, 5))
end
compare(:hatchondo_martinez_2009,
        M.default_output(P.hatchondo_martinez_2009(; block_only=true).default_cost, 1.), 0.95)
compare(:chatterjee_eyigungor_2012,
        M.default_output(P.chatterjee_eyigungor_2012(; block_only=true).default_cost, 1.), 0.94261)

println("Equation blocks")
function transition(block, ss)
    paths = Dict(key => [value] for (key, value) in ss)
    return M.block_transition(block, paths, ss, Dict{Symbol,Float64}(), 1)
end
for (name, inputs, target) in (
    (:asset_market_block, Dict(:A=>3., :K=>1.), Dict(:asset_mkt=>2.)),
    (:bond_market_block, Dict(:A=>3.), Dict(:bond_mkt=>3.)),
    (:credit_market_block, Dict(:L=>2., :Z=>1., :rk=>0.36), Dict(:credit_mkt=>1.)),
    (:kt_wage_clearing_block, Dict(:w=>2., :C=>1.), Dict(:wage_mkt=>-0.4)),
    (:two_asset_market_block, Dict(:A=>3., :K=>1., :B=>5.), Dict(:bond_mkt=>3., :asset_mkt=>2.)),
    (:cobb_douglas_firm_block, Dict(:K=>1., :Z=>1.), Dict(:r=>0.335, :w=>0.64, :Y=>1.)),
    (:two_asset_firm_block, Dict(:K=>1., :Z=>1., :r_b=>0.05),
     Dict(:r_a=>0.335, :w=>0.64, :Y=>1., :tau=>0.1)))
    actual = transition(getproperty(P, name)(), inputs)
    @assert keys(actual) == keys(target) name
    for (key, value) in target
        compare(name, actual[key], [value]; atol=1e-12)
    end
end

println("Income distributions, asset clearing and terminal budgets")
for name in (:krusell_smith, :one_asset_hank, :two_asset_hank)
    income = getproperty(P, name)().blocks[2].income
    compare(name, income.stationary_dist,
            [0.015625, 0.09375, 0.234375, 0.3125, 0.234375, 0.09375, 0.015625])
end
compare(:hank_ri, P.hank_ri().blocks[2].income.stationary_dist,
        [0.0625, 0.25, 0.375, 0.25, 0.0625])
compare(:huggett, P.huggett().blocks[1].income.stationary_dist,
        [0.8695652173913043, 0.13043478260869565])
compare(:khan_thomas, P.khan_thomas().blocks[1].firm.productivity.stationary_dist,
        [0.25, 0.5, 0.25])
compare(:bewley_banks, P.bewley_banks().blocks[1].system.xi.stationary_dist,
        [0.25, 0.5, 0.25])
for (name, market) in ((:krusell_smith, :asset_mkt), (:one_asset_hank, :asset_mkt),
                       (:hank_ri, :asset_mkt), (:huggett, :bond_mkt),
                       (:bewley_banks, :credit_mkt), (:continuous_aiyagari, :asset_mkt))
    state = M.steady_state(getproperty(P, name)())
    @assert state.converged && state.residual_norm <= 1e-6 name
    compare(name, state.aggregates[market], 0.; atol=1e-6)
    if name == :continuous_aiyagari
        compare(name, state.aggregates[:L], 0.15)
    end
end
for name in (:continuous_aiyagari, :kmv_two_asset)
    model = getproperty(P, name)().blocks[2].model
    compare(name, M.ct_kfe(sparse(model.income.Q), 1, 1.), [0.5 0.5])
end
retirement = P.dcegm_retirement().blocks[2]
compare(:dcegm_retirement, M.dcegm_firm_wage(retirement.firm, 0.3), 0.64)
decisions = M.dcegm_solve(retirement.problem)
@assert decisions.converged
for choice in (1, 2)
    compare(:dcegm_retirement, first(M.dcegm_policy(decisions, 20, choice, 1, 8.)), 8.)
    compare(:dcegm_retirement, M.dcegm_choice_probabilities(decisions, 20, choice, 1, 8.), [1., 0.])
end
cohorts = P.lifecycle_olg().blocks[2].model
consumption, savings = M.lifecycle_policies(cohorts, 0., 1.; pension=1.)
compare(:lifecycle_olg, savings[:, :, 60], zeros(200, 5))
compare(:lifecycle_olg, consumption[[1, 200], 1, 60], [1., 61.60606060606061])

println("Attention and information")
for name in (:sims_2003, :luo_2008)
    filter = M.solve(getproperty(P, name)())
    @assert filter.converged name
    compare(name, filter.Sigma_prior, [1.680672268907563;;])
    compare(name, filter.Sigma_post, [0.8403361344537815;;])
end
allocation = M.solve(P.mackowiak_wiederholt_2009(;
    rho_idio=0., rho_agg=0., sigma_agg=1., sigma_idio=1.))
@assert allocation.converged
compare(:mackowiak_wiederholt_2009, allocation.block_capacities, [0., 1.]; atol=1e-8)
compare(:mackowiak_wiederholt_2009, allocation.idio_price_irf[1:3], [0.75, 0., 0.]; atol=1e-8)

function responses(solution)
    @assert solution.eu == [1, 1]
    return M.irf(solution, 3).values
end
nominal = responses(M.solve(P.mackowiak_wiederholt_2015(; capacity=Inf)))
compare(:mackowiak_wiederholt_2015, nominal[:, [2, 4, 5], 1],
        [0.005 0. 0.005; 0.004 0. -0.001; 0.0032 0. -0.0008])
woodford = P.woodford_2003(; rho=0., r=0., sigma=1.)
private = responses(M.solve(woodford, M.DispersedInfo(; ma_trunc=20, tol=1e-10)))
compare(:woodford_2003, private[1, :, 1], [1., 0.5, 0.5])
policy = responses(M.solve(P.afrouzi_yang_2021(; omega=0., rho_r=0., rho_m=0.)))
compare(:afrouzi_yang_2021, policy[1, [1, 2, 4], 1],
        [-0.007407407407407407, -0.0011111111111111111, 0.007407407407407407])
sticky = M.StickyInfo(; max_lag=40)
sipc = responses(M.solve(P.mankiw_reis_2002(), sticky))
compare(:mankiw_reis_2002, sipc[1, :, 1], [0.0003225806451612903, 0.00967741935483871, 0.01])
pervasive = responses(M.solve(P.mankiw_reis_2007(), sticky))
compare(:mankiw_reis_2007, pervasive[:, 6, 1], [0.01, 0.0085, 0.007225])
compare(:mankiw_reis_2007, pervasive[:, 7, 2], [0.005, 0.0025, 0.00125])
habit = responses(M.solve(P.trabandt_2007(), sticky))
compare(:trabandt_2007, habit[:, 4, 1], [0.01, 0.009, 0.0081])
compare(:trabandt_2007, habit[:, 5, 2], [0.0025, 0.00125, 0.000625])

flexible = P.mankiw_reis_2007(; lambda_p=1., lambda_w=1., lambda_c=1., rho_m=0., rho_r=0.)
compare(:mankiw_reis_2007, responses(M.solve(flexible, sticky))[1, 1:5, 2],
        [0., 0., -0.0033333333333333335, 0., 0.])
classical = P.trabandt_2007(; lambda_p=1., h=0., rho_m=0., rho_i=0.)
compare(:trabandt_2007, responses(M.solve(classical, sticky))[1, 1:3, 2],
        [0., -0.0016666666666666668, 0.])

published = Set(n for n in names(P) if getproperty(P, n) isa Function)
@assert checked == published setdiff(published, checked)
println("Numerical controls passed for ", length(checked), " preset constructors")
