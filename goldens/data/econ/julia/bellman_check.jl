# Run from the Quant workspace root with the pinned Julia environment.
# Only the three grid nodes and three endpoint/midpoint controls are used.
# The continuation stock 1−a is always on the state grid.
using MacroEconometricModels
const M = MacroEconometricModels
const TOL = 1e-12
@assert VERSION == v"1.13.5" && pkgversion(M) == v"2.1.0"
println("Julia ", VERSION, ", MacroEconometricModels ", pkgversion(M))

# The baseline rule gives the model a steady state and a single lagged
# variable. The optimization below supplies its own objective and law of
# motion. Neither depends on a stochastic shock.
stock_model = @model QuantStock begin
    @parameters begin
        baseline_rate = 0.5
    end
    @variables stock, sale
    @shocks demand
    @equations begin
        :inventory => stock[t] = 1.0 - sale[t]
        :baseline => sale[t] = baseline_rate * stock[t-1] + demand[t]
    end
end
ss = M.steady_state(stock_model; initial_guess=[0.7, 0.3], tol=TOL)
@assert ss.converged
const GRID = [0.0, 0.5, 1.0]

function compare(name, benefit, penalty, target, choices, stocks, howard)
    # Incoming inventory is lagged stock. Current stock is already 1−sale.
    reward(y, lag, shock, params) = benefit * lag[1] - penalty * abs(lag[1] - y[2])
    solution = M.vfi_solver(stock_model; ss=ss, utility=reward, beta=0.5,
        transition=(x,a,shock,params)->[1.0-a[1]], controls=[:sale],
        state_bounds=[0.0 1.0], control_bounds=(x,params)->([0.0],[1.0]),
        grid=:tensor, degree=2, n_grid=3, optimizer=:grid1d, n_choice=3, n_quad=3,
        tol=TOL, max_iter=100, howard_steps=howard, threaded=false)
    @assert solution.converged
    @assert maximum(abs.(vec(M.physical_nodes(solution)) .- GRID)) <= TOL
    v = [M.evaluate_value(solution, [s]) for s in GRID]
    levels = [M.evaluate_policy(solution, [s]) for s in GRID]
    a = last.(levels)
    @assert maximum(abs.(first.(levels) .- stocks)) <= TOL
    @assert maximum(abs.(a .- choices)) <= TOL
    @assert maximum(abs.(v .- target)) <= 2*TOL
    # Machine-readable lines also allow a direct comparison with the web facade.
    println(join(["VFI", name, howard, solution.iterations, v..., a...], ','))
end

for howard in (0, 5)
    # Stock-matching reward reproduces the two-state inventory optimum
    # at x=0 and x=1. The new half-stock state optimally sells half.
    compare("inventory", 2.0, 2.0, [1.3333333333333333, 2.0, 2.6666666666666665],
            GRID, [1.0, 0.5, 0.0], howard)
    # With a high stock benefit the future loss from selling dominates the
    # immediate incentive to sell x. The optimal action is zero everywhere.
    compare("reserve", 4.0, 1.0, [3.0, 4.5, 6.0], zeros(3), ones(3), howard)
end
