# Public API comparison against Quant's own hand calculations in
# finstack-quant/econ/tests/macro_econ/structural.rs and inventory in
# tests/macro_econ/bellman.rs.
using MacroEconometricModels
using LinearAlgebra

const M = MacroEconometricModels
const TOL = 1e-12
@assert VERSION == v"1.13.5"
@assert pkgversion(M) == v"2.1.0"
println("Julia ", VERSION, ", MacroEconometricModels ", pkgversion(M), ", abs tol=", TOL)

function check(label, actual, expected)
    @assert size(actual) == size(expected) (label, size(actual), size(expected))
    discrepancy = maximum(abs.(actual .- expected))
    println(label, " max_abs=", discrepancy)
    @assert discrepancy < TOL label
end

function dynamics(model, guess, steady, F, D, radius, impulses, draws, path)
    ss = M.steady_state(model; initial_guess=guess, tol=TOL)
    @assert ss.converged && ss.residual_norm <= TOL
    check("steady levels", ss.values, steady)
    sol = M.solve(model, M.Perturbation(order=1, method=:gensys); ss=ss)
    check("transition", sol.G1, F)
    check("impact", sol.impact, D)
    check("spectral radius", [maximum(abs, eigvals(sol.G1))], [radius])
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
dynamics(eq, [8.0], [10.0], [0.8;;], [0.3;;], 0.8, reshape([0.3, 0.24, 0.192], 3, 1, 1),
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
dynamics(goods, [5.0, 3.0], [6.0, 4.0], [0.0 0.5; 0.0 0.5], [2.0 4.0; 1.0 4.0], 0.5,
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
         [0.0; 0.0; 4.0;;], 0.0, production, [-2.0; 0.0;;], [0.0 0.0 -8.0; 0.0 -2.0 0.0])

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
