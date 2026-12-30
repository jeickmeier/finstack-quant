# Public API comparison against Quant's own hand calculations in
# finstack-quant/econ/tests/macro_econ/structural.rs and inventory in
# tests/macro_econ/bellman.rs.
using MacroEconometricModels
using SparseArrays: sparse
using Random: Xoshiro

const M = MacroEconometricModels
const TOL = 1e-12
@assert VERSION == v"1.13.5"
@assert pkgversion(M) == v"2.1.0"
println("Julia ", VERSION, ", MacroEconometricModels ", pkgversion(M), ", abs tol=", TOL)

function check(label, actual, expected; atol=TOL)
    @assert size(actual) == size(expected) (label, size(actual), size(expected))
    discrepancy = maximum(abs.(actual .- expected))
    println(label, " max_abs=", discrepancy, " tolerance=", atol)
    @assert discrepancy < atol label
end

function dynamics(model, guess, steady, F, D, impulses, draws, path)
    ss = M.steady_state(model; initial_guess=guess, tol=TOL)
    @assert ss.converged && ss.residual_norm <= TOL
    check("steady levels", ss.values, steady)
    sol = M.solve(model, M.Perturbation(order=1, method=:gensys); ss=ss)
    check("transition", sol.G1, F)
    check("impact", sol.impact, D)
    @assert M.is_stable(sol) && M.is_determined(sol)
    # Both hosts count impact as the first response period.
    response = M.irf(sol, size(impulses, 1); shock_size=1.0)
    check("responses (period, variable, shock)", response.values, impulses)
    levels = M.simulate(sol, size(draws, 1); shock_draws=draws)
    check("simulated levels", levels, path)
end

println("Demand")
eq = @model QuantDemand begin
    @parameters begin
        persistence = 0.8
        autonomous = 2.0
    end
    @variables production
    @shocks spending ~ Normal(0, 1.0)
    @equations begin
        :demand => production[t] = autonomous + persistence * production[t - 1] + 0.3 * spending[t]
    end
end
dynamics(eq, [8.0], [10.0], [0.8;;], [0.3;;], reshape([0.3, 0.24, 0.192], 3, 1, 1),
         [1.0; 0.0; 0.0;;], [10.3; 10.24; 10.192;;])

println("Spending multiplier")
goods = @model QuantGoods begin
    @parameters begin
        propensity = 0.5
        persistence = 0.25
    end
    @variables production, consumption
    @shocks government, preference
    @equations begin
        :goods => production[t] - consumption[t] = 2.0 + government[t]
        :spending => consumption[t] = propensity * production[t] + persistence * consumption[t-1] + 2.0 * preference[t]
    end
end
# Julia starts at steady state. The additional preference draw -1 takes
# (6,4) to Quant's initial (2,0). Check the initial pair and all three dates.
spending = cat([2.0 1.0; 0.5 0.5; 0.25 0.25], [4.0 4.0; 2.0 2.0; 1.0 1.0]; dims=3)
dynamics(goods, [5.0, 3.0], [6.0, 4.0], [0.0 0.5; 0.0 0.5], [2.0 4.0; 1.0 4.0],
         spending, [0.0 -1.0; 0.0 0.0; 1.0 0.0; 0.0 1.0],
         [2.0 0.0; 4.0 2.0; 7.0 4.0; 10.0 8.0])

println("Three production stages")
supply_chain = @model QuantProduction begin
    @parameters begin
        throughput = 0.5
        yield_rate = 0.25
    end
    @variables finished, intermediate, raw
    @shocks supply
    @equations begin
        :final_output => finished[t] = throughput * intermediate[t-1]
        :semi_finished => intermediate[t] = yield_rate * raw[t-1]
        :material => raw[t] = 4.0 * supply[t]
    end
end
production = reshape([0.0 0.0 4.0; 0.0 1.0 0.0; 0.5 0.0 0.0; 0.0 0.0 0.0], 4, 3, 1)
dynamics(supply_chain, ones(3), zeros(3), [0.0 0.5 0.0; 0.0 0.0 0.25; 0.0 0.0 0.0],
         [0.0; 0.0; 4.0;;], production, [-2.0; 0.0;;], [0.0 0.0 -8.0; 0.0 -2.0 0.0])

# Scope check only. The two inventory states and two actions are endpoints
# of unit intervals. At empty stock the only feasible sale is zero. The
# baseline rule locates the state variable for the public VFI interface.
# Override its decision law with the inventory reward and transition.
println("Inventory grid limits (no numerical Bellman comparison)")
stock_model = @model QuantStore begin
    @parameters begin
        base_rule = 0.5
    end
    @variables stock, sale
    @shocks demand ~ Normal(0, 1.0)
    @equations begin
        :inventory => stock[t] = 1 - sale[t]
        :baseline => sale[t] = base_rule * stock[t - 1] + demand[t]
    end
end
ss = M.steady_state(stock_model; initial_guess=[0.7,0.3], tol=1e-12)
for choices in (2, 3)
    expected = choices == 2 ? "n_choice must be ≥ 3, got 2" : "n_grid must be ≥ 3, got 2"
    try
        M.vfi_solver(stock_model; ss=ss, utility=(y,lag,shock,params)->2*y[2],
            beta=0.5, transition=(x,a,shock,params)->[1.0-a[1]],
            state_bounds=[0.0 1.0], control_bounds=(x,params)->([0.0],[x[1]]),
            controls=[:sale], degree=1, n_grid=2, grid=:tensor, optimizer=:grid1d,
            n_choice=choices, n_quad=3, tol=TOL, max_iter=100, howard_steps=0, threaded=false)
        error("Expected Julia to reject a two-point grid")
    catch err
        err isa ArgumentError && occursin(expected, err.msg) || rethrow()
        println("Observed Julia limit: ", err.msg)
    end
end

# Additional separately entered controls and conventions are in structural.md.
println("Positive root and constant-discount claims")
rootmodel = @model QuantPositive begin
    @parameters begin
        surface = 4.0
    end
    @variables x
    @shocks u
    @equations begin
        :positive => x[t]^2 = surface + u[t]
    end
end
rootfit = M.steady_state(rootmodel; initial_guess=[1.9], tol=1e-13)
@assert rootfit.converged && rootfit.residual_norm <= TOL
check("positive root", rootfit.values, [2.0])
check("residual derivative", M.linearize(rootmodel; ss=rootfit).Gamma0, [4.0;;])

claims = @model QuantDiscount begin
    @parameters begin
        discount = 0.98
    end
    @variables short_bond, long_bond
    @equations begin
        :short => short_bond[t] = discount
        :long => long_bond[t] = discount * 𝔼[short_bond[t+1]]
    end
end
curve = M.steady_state(claims; initial_guess=[1.0,1.0], tol=TOL)
@assert curve.converged
check("constant-discount curve", curve.values, [0.98,0.9604])

println("New Keynesian monetary rule")
nk = @model QuantFloor linear=true begin
    @parameters begin
        response = 1.5
        floor_rate = -0.005
    end
    @variables natural, gap, inflation, rate
    @shocks demand, policy
    @equations begin
        :process => natural[t] = 0.5 * natural[t-1] + 0.01 * demand[t]
        :spending => gap[t] = 𝔼[gap[t+1]] - rate[t] + 𝔼[inflation[t+1]] + natural[t]
        :pricing => inflation[t] = 0.96 * 𝔼[inflation[t+1]] + 0.13 * gap[t]
        :policy_rule => rate[t] = response * inflation[t] + 0.25 * gap[t] + 0.0025 * policy[t]
    end
    @constraints begin
        :floor => (rate[t] >= floor_rate) ⟂ :policy_rule
    end
end
const NK_DEMAND = [0.01 0.01 0.0025 0.00625;
                   0.005 0.005 0.00125 0.003125;
                   0.0025 0.0025 0.000625 0.0015625]
const NK_POLICY = [0. -0.0017301038062283738 -0.0002249134948096886 0.0017301038062283738;
                   0. 0. 0. 0.;
                   0. 0. 0. 0.]
for method in (:gensys, :klein, :blanchard_kahn)
    monetary = M.solve(nk; method=method)
    @assert monetary.eu == [1,1] && M.is_stable(monetary)
    check("$method transition", monetary.G1, [0.5 0. 0. 0.; 0.5 0. 0. 0.;
                                             0.125 0. 0. 0.; 0.3125 0. 0. 0.])
    paths = M.irf(monetary, 3; shock_size=1.0)
    check("$method demand", paths.values[:,:,1], NK_DEMAND)
    check("$method policy", paths.values[:,:,2], NK_POLICY)
    stronger = M.solve(M.update_params(nk, :response => 2.0); method=method)
    @assert stronger.eu == [1,1] && M.is_stable(stronger)
    check("$method stronger response", stronger.impact,
          [0.01 0.; 0.008888888888888889 -0.0016556291390728477;
           0.0022222222222222222 -0.00021523178807947023; 0.006666666666666667 0.0016556291390728477])
end
monetary_solution = M.solve(nk; method=:gensys)
check("three-period variance shares", M.fevd(monetary_solution,3).proportions[:,:,3],
      [1. 0.; 0.9777027226647923 0.02229727733520779;
       0.9938711108668218 0.006128889133178108; 0.9448377210868046 0.05516227891319535])
observed = M.to_abcd(monetary_solution, [:natural,:rate])
@assert M.is_invertible(observed)
check("minimal state", observed.A, [0.5;;])
check("state innovations", observed.B, [0.01 0.])
check("signal loadings", observed.C, [0.5;0.3125;;])
check("signal innovations", observed.D, [0.01 0.;0.00625 0.0017301038062283738])
check("recoverability R squared", M.shock_recoverability(observed; max_lead=2).r2_matrix, ones(3,2))

println("Occasionally binding policy floor")
bound = M.occbin_solve(nk, [-1. 0.; 0. 0.; 0. 0.; 0. 0.; 0. 0.; 0. 0.])
@assert bound.converged && bound.regime_history == [1;0;0;0;0;0;;]
check("negative demand with floor", bound.piecewise_path,
      [-0.01 -0.01125 -0.0026625 -0.005;
       -0.005 -0.005 -0.00125 -0.003125;
       -0.0025 -0.0025 -0.000625 -0.0015625;
       -0.00125 -0.00125 -0.0003125 -0.00078125;
       -0.000625 -0.000625 -0.00015625 -0.000390625;
       -0.0003125 -0.0003125 -0.000078125 -0.0001953125])
slack = M.occbin_solve(nk, [1. 0.; 0. 0.; 0. 0.])
@assert slack.converged && slack.regime_history == zeros(Int,3,1)
check("positive demand with floor", slack.piecewise_path, NK_DEMAND)

println("Higher-order perturbation")
ar = @model QuantAR begin
    @parameters begin
        persistence = 0.8
    end
    @variables x
    @shocks u
    @equations begin
        :dynamics => x[t] = persistence*x[t-1] + 0.3*u[t]
    end
end
for order in (2,3)
    approx = M.solve(ar, M.Perturbation(order=order))
    check("order $order quadratic coefficients", approx.hxx, zeros(1,4))
    check("order $order risk correction", approx.hσσ, [0.0])
    if order == 3
        check("cubic coefficients", approx.hxxx, zeros(1,8))
    end
    check("order $order impulses", M.irf(approx,3).values[:,1,1], [0.3,0.24,0.192])
    check("order $order autocovariances", M.analytical_moments(approx; lags=2), [0.25,0.2,0.16])
end

println("Sovereign schedule in a no-default region")
sovereign = M.EndogenousPricingBlock(; n_b=7,n_y=5,b_min=-0.01,b_max=0.01,beta=0.90,
    rho_y=0.5,sigma_y=0.01,default_cost=M.ProportionalCost(; loss_fraction=0.50),
    lender=M.RiskNeutralLender(; r_f=0.04),delta=1.0,coupon=0.,mode=:discrete)
schedule = M.solve(sovereign; tol=1e-13,max_iter=1000,threaded=false)
@assert schedule.converged && !any(schedule.default_policy)
check("default-free price", schedule.q, fill(0.9615384615384616,7,5))

println("Measurement and identification")
reporting = @observe QuantReport begin
    naturalobs[t] ~ natural[t] + Normal(0, 0.001)
    rateobs[t] ~ rate[t] + Normal(0, 0.001)
end
record = M.TimeSeriesData([0.01 0.00625;0.005 0.003125;0.0025 0.0015625];
                          varnames=["naturalobs","rateobs"])
problem = M.EstimationProblem(nk, reporting, record; param_names=[:response],theta0=[1.5])
@assert M.identify(problem; n_lags=2).rank == 1
check("policy likelihood", M.smoother(problem; theta=[1.5]).log_likelihood, 26.277231963729104)
measurement = M.StateSpaceModel([1.;;],[0.01;;],[0.5;;],[0.09;;];
                                a1=[0.],P1=[0.12;;],init_mode=:explicit)
observations = M.estimate_statespace([0.2;NaN;-0.1;0.4;;], measurement)
check("missing-date likelihood", observations.loglik, -0.7537390281629566)
check("missing-date smoothed states", observations.smoothed_state,
      [0.18228196120360468;0.04563922407209408;-0.06818390102336951;0.3565908049488315;;])

println("Employment transitions and generations")
jobs = M.TwoStateEmployment(; f_ss=0.18,s_ss=0.02,rematch=false)
check("transition", M.evaluate_transition(jobs, Dict(:f=>0.18,:s=>0.02)), [0.82 0.18;0.02 0.98])
check("stationary employment", M.discretize_process(jobs).stationary_dist, [0.1,0.9]; atol=1e-11)
check("generator mass", M.ct_kfe(sparse([-2. 2.;1. -1.]),1,1.), [0.3333333333333333 0.6666666666666666])
cohorts = M.LifeCycleOLG(; J=4,J_retire=3,n_a=5,a_max=2.,survival=[1.,1.,1.,0.],
                          earnings=[1.,1.,0.,0.],grid_type=:linear)
consumption, assets = M.lifecycle_policies(cohorts,0.,1.; pension=1.)
check("terminal assets", assets[:,:,4], zeros(5,5))
check("terminal consumption", consumption[:,1,4], [1.,1.5,2.,2.5,3.])

println("Scalar Shannon channel")
for (bits, posterior) in ((0.,4.), (1.,1.))
    channel = M.RationalInattentionProblem([0.;;],[2.;;],[1.;;]; capacity=bits,units=:bits)
    attention = M.solve_ri_kalman(channel; tol=1e-14)
    @assert attention.converged
    check("$bits prior", attention.Sigma_prior, [4.;;])
    check("$bits posterior", attention.Sigma_post, [posterior;;])
    check("$bits loss", attention.expected_loss, posterior)
end
sims = M.Presets.sims_2003(; rho=0.,sigma=2.,capacity=1.)
tracking = M.solve_ri_kalman(M.extract_lqg_ri(sims).problem; tol=1e-13)
@assert tracking.converged
check("Sims one-bit posterior", tracking.Sigma_post, [1.;;])

println("Policy projections")
menu = M.PolicyCausalEffects(outcomes=[:gap], instruments=[:rate], Theta_x=[[1.;1.;;]],
                            Theta_z=[[1.;1.;;]], shock_labels=["shift"], source=:var)
criterion = M.policy_loss([:gap],2; lambda=[1.])
outlook = M.policy_forecast([:gap],[[1.,2.]]; sd=[[0.1,0.1]],rng=Xoshiro(7))
announced = [:rate=>[0.,0.]]
shift = M.opp(outlook,menu,criterion; instrument_path=announced)
check("optimal shift", shift.delta, [-1.5])
check("optimal path", shift.Y_opp[1], [-0.5,0.5])
check("optimal half-squared loss", shift.loss_opp, 0.25)
limited = M.constrained_opp(outlook,menu,criterion,[M.zlb_constraint(; floor=-1.)];
                            instrument_path=announced)
check("bounded shift", limited.result.delta, [-1.])
check("bounded half-squared loss", limited.result.loss_opp, 0.5)

# Require the register to cover the entire pinned public constructor surface.
function check_presets()
    register = read("finstack-quant/econ/tests/reference/structural_presets.md", String)
    listed = [Symbol(row.captures[1]) for row in eachmatch(r"(?m)^\| `([a-z0-9_]+)` \|", register)]
    published = [n for n in names(M.Presets) if getproperty(M.Presets,n) isa Function]
    @assert sort(listed) == sort(published)
    for name in published
        expected = endswith(string(name), "_block") ? M.EquationBlock : M.Economy
        @assert getproperty(M.Presets,name)() isa expected name
    end
    println("Registered preset constructors ", length(published))
end
check_presets()
