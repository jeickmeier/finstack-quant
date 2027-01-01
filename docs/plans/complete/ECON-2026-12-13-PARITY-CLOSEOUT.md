# Econ parity: completed delivery and comparison cases

**Status:** Complete for the cases listed below. No milestone or grouped
inventory row is marked fully equivalent by this closeout. The
[remaining validation plan](../todo/ECON-2026-12-31-VALIDATION.md) owns variant
coverage, unresolved differences and release-level qualification.

The [first release](ECON-2026-12-13-IMPLEMENTATION-PLAN.md) shipped the
shared Econ domain and the three policy studies. The
[release-build evidence](../../../finstack-quant/econ/tests/golden/EVIDENCE.md#release-builds--2026-12-14)
records local installed Rust, Python, Node and browser checks. The
[Julia comparison record](../../../finstack-quant/econ/tests/golden/julia/README.md)
pins the external revision, tested inputs, established agreements and
known differences. It does not replace the independent numerical
references or the host checks.

| Milestone | Closed work on the tested scope | Evidence |
| --- | --- | --- |
| 8.1 · Linear inference | Five-point OLS fit, classical and HC0 covariance and ordered residuals reproduced. Core linear-fit leverage and deletion diagnostics have independent R controls. | [Julia linear case](../../../finstack-quant/econ/tests/golden/julia/linear_transform_check.jl), [linear tests](../../../finstack-quant/econ/tests/regression/linear.rs) |
| 8.2, 8.4 · IV and panels | One-treatment 2SLS, supported Anderson–Rubin checks, fixed-effects and panel-IV cases compared after aligning retained rows and covariance conventions. | [IV cases](../../../finstack-quant/econ/tests/golden/julia/gmm_check.jl), [panel cases](../../../finstack-quant/econ/tests/golden/julia/panel_check.jl) |
| 8.3 · Linear GMM | Identity, two-stage and two-step linear fits have independent controls. The matched-weight Julia comparisons passed; alternate pilots and moment centering are not equivalent. | [GMM cases](../../../finstack-quant/econ/tests/golden/julia/gmm_check.jl), [GMM tests](../../../finstack-quant/econ/tests/causal/gmm.rs) |
| 8.5–8.7 · Existing extensions | The bounded dynamic panel, pooled logit, quantile, penalized and robust fits are delivered on their documented scope. Shipped engineering is distinct from Julia variant coverage. | [Method inventory](../../decisions/financial/econ/README.md), [investment research remediation](ECON-INVESTMENT-RESEARCH-REMEDIATION.md) |
| 8.8, 8.9 · Policy studies | Fixed-bandwidth sharp/fuzzy cutoff and balanced never-treated adoption cases exercised. Conventional effects and the documented controls passed; differing fuzzy corrections and event covariance rules remain explicit. | [Cutoff cases](../../../finstack-quant/econ/tests/golden/julia/rd_check.jl), [adoption cases](../../../finstack-quant/econ/tests/golden/julia/did_check.jl) |
| 9.1, 9.4, 9.6 · Series and shocks | Regular-series correlations and tested covariance kernels, VAR fits, and Cholesky responses and accounting checked on aligned inputs. Gap handling and Granger reference laws are documented differences. | [Correlogram cases](../../../finstack-quant/econ/tests/golden/julia/correlogram_check.jl), [VAR cases](../../../finstack-quant/econ/tests/golden/julia/var_check.jl) |
| 9.9, 10.1, 10.2, 10.9 · Forecasts and latent states | Fixed-parameter Kalman updates and the specified AR cases compared with aligned initialization. Dated vintage scoring, revision and news replay has a separate independent check. The ARMA initialization difference is recorded, not closed as equivalence. | [Latent cases](../../../finstack-quant/econ/tests/golden/julia/latent_check.jl), [vintage evidence](../../../finstack-quant/econ/tests/golden/EVIDENCE.md#forecast-vintages) |
| 11.1, 11.2 · Sector accounts | 23 aligned Leontief, price transmission, RAS/GRAS and polar decomposition checks passed. Concentration and household closure conventions are recorded separately. | [Sector cases](../../../finstack-quant/econ/tests/golden/julia/io_check.jl) |
| 12.2, 12.5 · Structural primitives | 18 targets for supplied linear systems reproduced; deterministic three-point Bellman controls matched optimal actions and values in the Julia and web checks. | [Linear cases](../../../finstack-quant/econ/tests/golden/julia/structural_check.jl), [Bellman cases](../../../finstack-quant/econ/tests/golden/julia/bellman_check.jl) |
| 13.1, 13.2, 13.6, 13.7 · Shared workflows | 14 transform/inverse checks passed. Saved Quant JSON fit reload, CSV result extraction and Python static figure exports were exercised. | [Transform cases](../../../finstack-quant/econ/tests/golden/julia/linear_transform_check.jl), [workflow evidence](../../../finstack-quant/econ/tests/golden/EVIDENCE.md#initial-development-runs--2026-12-13) |
| 13.8 · Baseline inventory | All 338 frozen rows assigned once to 52 leads. The pinned Julia API count reconciles to 1,577 exports and three additional public names. It does not establish case coverage. | [Inventory reconciliation](../../../finstack-quant/econ/tests/golden/INVENTORY.md#integrity-check) |
