# Progress — M2 gen3 iter1 Challenger 2 (performance)

Last visited: 2026-12-07T22:51Z

- [x] Pre-run baseline integrity: 172 dirs / 688 files / sha f9ffe12f...3f43c (match)
- [x] Bench sources: pde_solvers.rs / tree_pricing.rs untracked (M0), mtimes 01:06Z / 02:20Z < pre-opt freeze 02:39Z; no git diff possible, sha recorded
- [~] pde_solvers run 1 (default 10 samples/1s) done — noisy (concurrent clippy on 2 vCPU); re-running on idle CPU with longer measurement
- [ ] tree_pricing run
- [ ] post-run integrity
- [ ] price sanity (mktemp copies HEAD vs working pde/trees)
