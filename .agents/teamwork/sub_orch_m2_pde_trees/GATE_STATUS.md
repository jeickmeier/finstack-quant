# Gate Status — Milestone M2 (`sub_orch_m2_pde_trees`)

| Iteration | Step a Explorers | Step b Worker | Forensic Auditor (Binary Veto) | Reviewer 1 (Primary) | Reviewer 2 (Secondary) | Challenger 1 (Numerical) | Challenger 2 (Perf/Bench) | Gate Verdict |
|---|---|---|---|---|---|---|---|---|
| **1** | DONE (3/3) | DONE (`effb4d61`, 21/21 faster) | IN_PROGRESS | IN_PROGRESS | IN_PROGRESS | IN_PROGRESS | IN_PROGRESS | PENDING |

## Target Benchmarks (`pre-opt` Baseline — 21 Cases)
- `pde_solvers`: 8 cases (`pde_1d_bs_american/{100x100,200x200}`, `pde_1d_bs_european/{100x100,200x200}`, `pde_1d_thomas_kernel/{200,1000}`, `pde_2d_heston_adi/{51x25x50,101x41x100}`)
- `tree_pricing`: 13 cases (`binomial_american_put/{200,500,1000}`, `hw1f_trinomial_calibrate_and_price/{50,100}`, `rates_credit_2f_tree/{calibrate_50,price_50,price_50_node_coupons,price_100,sample_paths_2048x50}`, `short_rate_tree/{ho_lee_100,bdt_100,bk_100}`)
