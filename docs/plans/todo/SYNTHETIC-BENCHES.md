# Synthetic benches: spec and implementation plan

**Split from the [goldens harness plan](GOLDENS-CONSOLIDATION.md) on 2026-12-29 · Inventoried on `master` at `7ce6581067` · Implementation has not started.**

Benches measure speed and memory on synthetic data and assert nothing about
results. Correctness checks that benches make today move to goldens or crate
tests, or are deleted.

## Spec

### Problem

Most bench files check results against prepared data before timing. Those
"controls" were computed offline with QuantLib, NumPy or Decimal, but no
in-tree script regenerates them. The ledger tags them `regression_pin`, though
their READMEs describe an independent basis. Examples are
[models/benches/support](../../../finstack-quant/models/benches/support/README.md)
and [core/benches/data](../../../finstack-quant/core/benches/data/README.md).

### Rules

1. A bench is a Criterion target that measures time or memory on deterministic
   input built in code, at sizes chosen to expose scaling.
2. It makes no assertion about results. It may check a shape precondition, such
   as a non-empty result, so that a failed setup is not timed as work.
3. It reads no data file from anywhere. That includes files outside `benches/`,
   such as `examples/`, `tests/data/` and `tests/performance/`.
4. `benches/` directories hold only `.rs` and `.md` files.

### Enforcement

[check_fixture_origins.py](../../../scripts/checks/check_fixture_origins.py)
rejects any file other than `.rs` or `.md` under `benches/`, and any
`include_str!`, `include_bytes!` or file read in a bench source. Crates not yet
converted are on a list that may only shrink. The last slice deletes it.

## Inventory

- 21 bench directories, 147 Rust files and 167 data files.
- Data files by crate: factor 55, core 34, cashflows 31, features 15, models 14,
  analytics 13, valuations 2, curve_fit 2, calibration 1.
- Ledger tags: 118 `regression_pin`, 18 `inputs`, 31 unledgered.
- 134 of the 147 bench files contain an assertion.
- Benches in calibration, valuations, equity, fx, exotics and econ also read
  files outside their own `benches/` directory.
- The econ benches that read golden fixtures are converted in slice 7 of the
  goldens plan.

## Implementation slices

Each slice passes `mise run slice-gate` before commit.

### 1 · Rules and audit

**After** goldens slice 2

- Add the bench rules to ADR 0051, [INVARIANTS.md §6](../../../INVARIANTS.md#6-test-discipline)
  and the [invariant map](../../decisions/INVARIANT_MAP.md#6-test-discipline).
- Add the checker rules with the list of unconverted crates.
- Add a `--benches` flag to `rust-lint-crate`, which skips benches today.
- Classify every checked control in a table in this plan:
  - **Reproduce:** a generator using the documented tool can recompute it.
  - **Pin:** it guards behavior and has no independent basis.
  - **Covered:** an existing test or golden already checks it. Name the test.
  - **Delete:** none of these.

**Accept when** every control has a class and `scripts/tests` passes.

### 2–5 · Convert the benches

**After** 1 · independent of each other

- **2:** core, curve_fit.
- **3:** cashflows, analytics, features, factor.
- **4:** models, calibration, econ.
- **5:** the valuations family, portfolio, scenarios, statements, attribution.

For each bench:

1. Replace file inputs with deterministic builders in `benches/support/`, at a
   small, a medium and a large size. Keep Criterion ids where the workload is
   unchanged.
2. Remove result assertions and act on the audit class:
   - **Reproduce:** commit the generator and data to the goldens harness as
     `external_generator`, and add a golden with the same bound.
   - **Pin:** add an ordinary crate test.
   - **Covered** or **Delete:** list it in the commit message.
3. Delete the data files, ledger entries and data READMEs, and rewrite the bench
   README to describe workloads and sizes.

**Accept when:**

- `rust-lint-crate -- <package> --benches` passes for each crate;
- every target runs once with
  `mise run rust-bench-crate -- <package> <bench> --test`;
- the crate is off the unconverted list;
- every removed check is accounted for.

### 6 · Memory measurement

**After** 2–5

- Add heap measurement for the large cases with [`dhat`](https://docs.rs/dhat),
  in a separate bench target per crate so that its allocator does not affect
  Criterion timings.
- Report peak bytes and allocation count per case, and document in each bench
  README how to compare two runs.
- Delete the unconverted list.

**Accept when** one target per crate group reports peak heap for its large
cases, and `mise run all` passes.

## Risks

| Risk | Mitigation |
| --- | --- |
| A control cannot be reproduced and evidence is lost | Slice 1 classifies each one first, and deletions are listed |
| New input makes old timings incomparable | Keep ids only for unchanged workloads, and rename the rest |
| A bench silently times a failed calculation | Shape preconditions stay allowed |

## Decisions

Settled with the maintainer on 2026-12-29, as part of the goldens plan:

1. Independent controls are reproduced by an in-tree generator and kept as
   goldens, or deleted if they cannot be reproduced.
2. Memory measurement uses `dhat` in dedicated bench targets.
