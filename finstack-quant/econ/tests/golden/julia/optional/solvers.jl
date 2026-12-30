# External tests only. No backend dependency is introduced in Quant.
using Test, SHA
using MacroEconometricModels
const M = MacroEconometricModels
square = @model OptionalSquare begin
    @parameters begin
        area = 4.0
    end
    @variables x
    @shocks e
    @equations begin
        :production => x[t]^2 = area + e[t]
    end
end
scalar = @model OptionalPath begin
    @parameters begin
        persistence = 0.5
    end
    @variables x
    @shocks e
    @equations begin
        :law => x[t] = persistence * x[t-1] + e[t]
    end
end
floor_x = [M.variable_bound(:x; lower=-1., target_eq=:law)]
positive = [M.variable_bound(:x; lower=0., target_eq=:production)]
ss = M.steady_state(scalar; initial_guess=[0.], tol=1e-10)

@testset "Pinned versions and unloaded extensions" begin
    @test VERSION == v"1.13.5"
    @test pkgversion(M) == v"2.1.0"
    println("Optional manifest SHA-256 ", bytes2hex(open(sha256, joinpath(dirname(Base.active_project()), "Manifest.toml"))))
    for (solver, constraints) in ((:nonlinearsolve, nothing), (:ipopt, positive), (:path, positive))
        @test_throws "not loaded" M.steady_state(square; solver, constraints, initial_guess=[0.01])
    end
    @test_throws "not loaded" M.transition(scalar, [-2.;0.;0.;;]; ss, solver=:nonlinearsolve)
    for solver in (:ipopt, :path)
        @test_throws "not loaded" M.transition(scalar, [-2.;0.;0.;;]; ss, solver, constraints=floor_x)
    end
end

import JuMP, Ipopt, NonlinearSolve, PATHSolver
@testset "Loaded optional packages" begin
    @test pkgversion(JuMP) == v"1.33.0"
    @test pkgversion(Ipopt) == v"1.17.3"
    @test pkgversion(NonlinearSolve) == v"4.34.2"
    @test pkgversion(PATHSolver) == v"1.7.9"
    for ext in (:MacroEconometricModelsIpoptExt, :MacroEconometricModelsNonlinearSolveExt,
                :MacroEconometricModelsPATHExt)
        @test !isnothing(Base.get_extension(M, ext))
    end
end

# Program specifications are the original Quant controls, solved by the external backends.
@testset "Ipopt scalar quadratic" begin
    for limit in (100, 1)
        problem = JuMP.Model(Ipopt.Optimizer)
        JuMP.set_silent(problem)
        JuMP.set_attribute(problem, "tol", 1e-10)
        JuMP.set_attribute(problem, "max_iter", limit)
        JuMP.set_attribute(problem, "bound_relax_factor", 0.0)
        JuMP.@variable(problem, x >= 0, start=1.)
        JuMP.@objective(problem, Min, 0.5 * (x + 2)^2)
        JuMP.optimize!(problem)
        if limit == 1
            @test JuMP.termination_status(problem) == JuMP.MOI.ITERATION_LIMIT
        else
            @test JuMP.termination_status(problem) == JuMP.MOI.LOCALLY_SOLVED
            @test isapprox(JuMP.value(x), 0.; atol=1e-8, rtol=0)
            @test isapprox(JuMP.dual(JuMP.LowerBoundRef(x)), 2.; atol=1e-8, rtol=0)
            @test isapprox(JuMP.objective_value(problem), 2.; atol=1e-8, rtol=0)
        end
    end
end

@testset "PATH linear complementarity" begin
    problem = JuMP.Model(PATHSolver.Optimizer)
    JuMP.set_silent(problem)
    JuMP.set_attribute(problem, "convergence_tolerance", 1e-10)
    JuMP.@variable(problem, x[1:3] >= -1)
    JuMP.@constraint(problem, x[1] + 2 ⟂ x[1])
    JuMP.@constraint(problem, x[2] - 0.5*x[1] ⟂ x[2])
    JuMP.@constraint(problem, x[3] - 0.5*x[2] ⟂ x[3])
    JuMP.optimize!(problem)
    @test JuMP.termination_status(problem) == JuMP.MOI.LOCALLY_SOLVED
    @test all(isapprox.(JuMP.value.(x), [-1., -0.5, -0.25]; atol=1e-11, rtol=0))
end

@testset "NonlinearSolve steady-state and path" begin
    for algorithm in (nothing, NonlinearSolve.NewtonRaphson(), NonlinearSolve.TrustRegion())
        result = M.steady_state(square; solver=:nonlinearsolve, initial_guess=[0.01], algorithm, tol=1e-10)
        @test result.converged
        @test result.residual_norm <= 1e-10
        @test isapprox(only(result.values), 2.; atol=3e-11, rtol=0)
        @test isapprox(only(M.linearize(square; ss=result).Gamma0), 4.; atol=6e-11, rtol=0)
    end
    path = M.transition(scalar, [-2.; 0.; 0.;;]; ss, solver=:nonlinearsolve, tol=1e-10)
    @test path.converged
    @test size(path.path) == (3, 1)
    @test all(isapprox.(path.path, [-2.; -1.; -0.5;;]; atol=1e-11, rtol=0))
    @test_throws ArgumentError M.transition(scalar, [-2.; 0.; 0.;;]; ss, solver=:nonlinearsolve, sparsity=:bad)
end

@testset "Loaded solver option checks" begin
    for solver in (:ipopt, :path)
        @test_throws ArgumentError M.steady_state(square; solver, initial_guess=[0.01])
        @test_throws ArgumentError M.transition(scalar, [-2.; 0.; 0.;;]; solver, ss)
        slack = M.transition(scalar, [2.; 0.; 0.;;]; ss, solver, constraints=floor_x, tol=1e-10)
        @test slack.converged
        @test size(slack.path) == (3, 1)
        @test all(isapprox.(slack.path, [2.; 1.; 0.5;;]; atol=1e-11, rtol=0))
    end
    # An equality at -2 cannot also satisfy the lower bound at -1.
    infeasible = M.transition(scalar, [-2.; 0.; 0.;;]; ss, solver=:ipopt, constraints=floor_x, tol=1e-10)
    @test !infeasible.converged
    # The mixed-complementarity model releases that equality on the first date.
    binding = M.transition(scalar, [-2.; 0.; 0.;;]; ss, solver=:path, constraints=floor_x, tol=1e-10)
    @test binding.converged
    @test size(binding.path) == (3, 1)
    @test all(isapprox.(binding.path, [-1.; -0.5; -0.25;;]; atol=1e-11, rtol=0))
end

# Preserve both criteria from tests/structural/model.rs, irrespective of
# the package's convergence flag. Each failing solver remains visible.
@testset "Bounded square-root controls" begin
    @testset "$solver" for solver in (:ipopt, :path)
        result = M.steady_state(square; solver, constraints=positive, initial_guess=[0.01], tol=1e-10)
        println(solver, " converged=", result.converged, " root=", result.values,
                " reported residual=", result.residual_norm)
        @test result.converged
        @test result.residual_norm <= 1e-10
        @test isapprox(only(result.values), 2.; atol=3e-11, rtol=0)
    end
end
