# Optional Julia numerical backends · 30 December 2026

Run this comparison separately from the 19 studies in the [ordinary
Julia suite](../README.md#reproduction). Stage 13.3 compares the separate Julia extensions X001–X003 with the
[positive root](../../../../../finstack-quant/econ/tests/structural/model.rs) and [constrained
problems](../../../../../finstack-quant/econ/tests/structural/constraints.rs) already exercised through
Quant 0.11.0. No Julia package enters a Quant build. The numerical
[solver choices](../../../../../finstack-quant/econ/tests/reference/numerics.md) still differ, including in the browser.

On 30 December 2026, the initial installation run and an offline
replay each passed **54 of 58 assertions**. Both returned a nonzero exit code. The four failures
come from two root comparisons and their residuals, reported below.

## Reproduction

From the workspace root, install Julia 1.13.5 with mise and provision the
[ordinary project](../README.md). The following first command copies its
project and manifest under `target/econ-julia/optional`, adds four pinned
packages there and runs the tests. The second runs the checks offline.
Only run the first command again to reset the optional project files.

```sh
bash goldens/data/econ/julia/optional/run.sh --install
bash goldens/data/econ/julia/optional/run.sh
```

The [runner](run.sh) requests preservation of all versions from the
frozen manifest and prints the resolved optional manifest's SHA-256.
The frozen manifest and ordinary Julia suite remain unchanged.
On macOS arm64 with one Julia thread and one OpenBLAS thread, the
optional manifest hash was
`9c38485efec784400d39fa7bd376efea14185efbc518bfca49d94fb5ec2ad09c`.
Transitive packages introduced by the optional dependencies can change
with the registry. Compare hashes before combining results.

| Scope | Tested version |
| --- | --- |
| [MacroEconometricModels](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9) | 2.1.0 |
| X001 | JuMP 1.33.0, Ipopt 1.17.3, Ipopt_jll 300.1400.2001+0 |
| X002 | NonlinearSolve 4.34.2 |
| X003 | JuMP 1.33.0, PATHSolver 1.7.9 |

The PATH binary is proprietary. The [JuMP wrapper documentation](https://jump.dev/JuMP.jl/stable/packages/PATHSolver/#License)
describes a key-free size limit of 300 variables and 2,000 nonzeros.
The runner unsets the inherited key for this process. The largest
complementarity problem here has three variables and five nonzeros.
No key or third-party binary is committed.

## Cases and findings

The [study](solvers.jl) first checks that a steady state and a transition
for each backend fail with an unloaded-extension message. It then imports
the optional packages and verifies each extension is active. Ipopt and
PATH require explicit constraints on the tested Julia API. A request for
either solver on an unconstrained model raised `ArgumentError` even after
import. All numerical tolerances below are absolute.

### A nonlinear steady state

The equation is x² = 4, starting at 0.01. The positive solution is 2
and the residual derivative is 4. Quant tests Newton and trust region
in a positive domain. Julia receives an explicit nonnegative bound for
Ipopt and PATH. NonlinearSolve uses the positive starting value without
a bound. The declared residual tolerance is 1e−10. The independent
root and derivative comparisons allow 3e−11 and 6e−11 respectively.

| Julia selector | Reported root | Reported residual norm | Result |
| --- | ---: | ---: | --- |
| NonlinearSolve, default, NewtonRaphson and TrustRegion requests | 2 | 0 | Passed, including the linearized derivative |
| Ipopt | 2.000000000039155 | 1.5661960617308068e−10 | Failed root and residual |
| PATH | 2.0000000001981686 | 7.926743705866102e−10 | Failed root and residual |

All three selectors reported convergence. The bounded runs exceed
both fixed limits. Their failures remain visible in the exit status.
A successful call with an algorithm option verifies that request and its
output only. It does not by itself identify the internal routine used.

### Three dates with a lower bound

The initial level is zero. Each level equals half the preceding level
plus the current innovation. Only the first innovation is nonzero.
With +2 and a lower bound of −1, the path is 2, 1, 0.5, which both
Ipopt and PATH reproduced. With −2, the unbounded solution is
−2, −1, −0.5. NonlinearSolve reproduced it and rejected an invalid
sparsity option. Each path comparison uses 1e−11 per date.

For −2 and a floor of −1, the equality and lower bound conflict in
the first period. The Ipopt extension reported local infeasibility.
PATH instead solves the complementarity problem. The lower bound
binds on the first date and subsequent dates follow the original law.
Both the Julia extension and the separate JuMP linear complementarity
model returned −1, −0.5, −0.25 exactly. The direct PATH problem sets
`convergence_tolerance` to 1e−10. Julia warned that the short paths
do not return to zero within three dates. With lagged terms only, the
three fixed targets do not depend on a terminal lead.

### Direct Ipopt control

Minimizing ½(x + 2)² for x ≥ 0 gives x = 0 with objective 2 and
lower multiplier 2. JuMP starts at 1 with no relaxation of the bound,
tolerance 1e−10 and a 100-iteration budget. Ipopt returned
4.545455325257414e−12, 2.000000000009091 and 2.0000000000045457,
respectively, all within Quant's 1e−8 limits. Limiting the same
problem to one iteration returned `ITERATION_LIMIT`.
