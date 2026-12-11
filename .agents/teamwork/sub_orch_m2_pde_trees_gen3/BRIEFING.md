# M2 gen3 BRIEFING
- Milestone M2: PDE & Tree solvers optimization (finstack-quant/models/src/pde/**, src/trees/**).
- Worker output reused: .agents/teamwork/m2_iter1_worker/handoff.md (21 files, 21/21 benches faster).
- Task: fresh verification wave iter1 (2 reviewers, 2 challengers, 1 auditor), strict gate, iterate on fail.
- Baseline guard: target/criterion/**/pre-opt: 172 dirs / 688 files, sha256 f9ffe12fb91ca39d0bc10918a65f0b43c1ce00d52f4c0e092b6921e3fd23f43c. Never --save-baseline pre-opt.
- Only challenger_2 runs Criterion.
- Note: no cron tool available in this agent's toolset; heartbeat is reactive (subagent messages wake me).
