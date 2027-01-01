# Econ validation against R and Python

**Status:** Open. Written on 31 December 2026 against `master` at `8b706f80f2`.

The Econ methods are implemented. This plan covers only the validation that is
still to do, including the decision records that say which conventions Econ uses.
It adds no methods. It deletes the Julia tooling and modules that are not
econometrics, and it changes a method only to fix a defect that a comparison
finds.

**R and Python packages are the references.** They are what econometricians use
and cite. The earlier
[parity plan](../complete/ECON-2026-12-13-PARITY.md) took its scope from
MacroEconometricModels.jl 2.1.0, a Julia package. That package only supplied the
list of methods. This plan makes no Julia comparisons and does not count an
existing one as evidence.

[Master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md) ·
[Econ crate plan](ECON-CRATE-SPLIT-2026-12-31.md) ·
[Scope inventory](../complete/ECON-2026-12-13-COVERAGE.csv) ·
[Evidence by inventory row](../../../finstack-quant/econ/tests/reference/INVENTORY.md) ·
[Latest replay](../../../finstack-quant/econ/tests/reference/2026-12-30-replay.md) ·
[Methodology follow-ups](../../decisions/financial/econ/FOLLOW_UPS.md)

## Where validation stands

All 338 inventory rows cite a case and all are still partial. Most independent
values come from base R worksheets written for this project. Those are real
checks, but they are not comparisons with an established package. This plan
closes that gap.

- **R:** `mise run econ-r-test` runs stages 8 to 13. On 30 December stages 8 and
  10 to 13 passed, including all 37 Census X-13 comparisons. Stage 9 fails on
  `exuber` and `svars`.
- **Python:** there is no runner. The `linearmodels`, `arch`, `statsmodels`,
  `rdrobust` and `pymrio` scripts are run by hand.
- **Outside the R runner:** the `fixest`, `did`, `gmm`, `quantreg` and `glmnet`
  scripts are also run by hand. Some have never run here, because the package was
  not installed.
- **CI:** the R workflow is started by hand. Both languages stay manual, by
  [decision D1](#decisions).

## Rules

1. **Use both languages where both have an established package.** One is enough
   when only one exists. Name the exact package version and options.
2. **Match the estimand first.** Align the sample, scaling, degrees of freedom,
   starting values and distribution before comparing numbers.
3. **Set the tolerance before the run**, with its reason. Never widen a tolerance
   or change an expected value to make a comparison pass.
4. **When R and Python disagree,** find the convention that explains it. Record
   which one Econ follows and why in its decision record. If neither explains
   Econ's result, treat it as a defect in Econ until shown otherwise.
5. **When no package covers a method,** use a published table or worked example
   and say so in the record. A base R worksheet alone does not close a row here.
6. **Call production code only.** Follow
   [ADR 0039](../../decisions/standards/0039-behavior-and-invariant-tests.md#tests-use-production-code).
   Generators never import `finstack_quant`.
7. **Store values as goldens** under `goldens/data/econ/`, by the
   [goldens rules](../../../goldens/README.md), and test them in Rust, Python and
   WASM. Write the dated record in `finstack-quant/econ/tests/reference/` with the
   [fields the parity plan lists](../complete/ECON-2026-12-13-PARITY.md#what-the-inventory-measures).
8. **New methods validate themselves.** Any plan that adds a method to `econ`
   names its R or Python reference before coding and ships its own comparison
   and decision record. This plan does not pick up that work later.

**Scope is fixed at one revision.** This plan covers the methods exported when
slice 2 finishes. Write that commit here when slice 2 lands. Methods added
after it follow rule 8 and do not keep this plan open.

## Slice 1 · Delete the Julia tooling

The [master roadmap](MASTER-IMPLEMENTATION-ROADMAP-2026-12-31.md) puts this
plan first. S1–S3 run in Wave 0, mapping and comparisons (S4–S6) start in
Wave 1, and host replays and the final count (S7–S8) follow in Wave 2. `econ`
stays one crate, so no source moves between crates. If a file does move,
update `coverage.json` in the same change. Dependent forecast and network work
needs passing evidence for the methods it uses. A recorded exception alone
cannot unlock that work.

Slice 2 removes public functions. Build and store the wheel for the
[AI skills baseline](AI-SKILLS-2026-12-31.md) before slice 2 lands.

Before deletion, trace each retained reference to independent evidence.
Preserve provenance and record gaps and discrepancies. Obtain approval for
any replacement value before changing it. Keep the fixed inventory intact.
Then remove Julia tooling before building the replacement runners.

**Delete**

- `goldens/data/econ/julia/`: 37 tracked files with the studies, runner, pinned
  environment, notes and recorded calls.
- `goldens/data/econ/2026-12-30-coverage.csv` and
  `finstack-quant/econ/tests/data/julia_shared_hosts.tsv`, which only the Julia
  checker reads.
- `.github/workflows/econ-julia.yml` and `scripts/tests/test_econ_julia.py`.
- `finstack-quant/econ/tests/reference/2026-12-30-coverage.md`, which only counts
  Julia methods.

**Edit**

- `mise-tasks.toml`: remove `econ-julia-test`.
- `goldens/fixtures.toml`: remove the two `econ_julia_*` generators and the
  `julia_shared_hosts.tsv` entry.
- `scripts/checks/check_fixture_origins.py`, `.gitleaks.toml`, the `exclude` list
  in `finstack-quant/econ/Cargo.toml`, and the workflow and test-data READMEs:
  remove the Julia entries.
- Test comments: a few Python, WASM and Rust tests name a Julia study as the
  source of a value. Confirm that each value has an independent derivation, then
  cite that. If one does not, replace it with an R, Python or published value.
- [ADR 0051](../../decisions/project/0051-goldens-harness.md): correct its mention
  of `julia/shared-cases.tsv`.

**Evidence records.** About 60 notes in `econ/tests/reference/` and
`goldens/data/econ/` mention Julia.

- Remove the Julia results, commands and links. Keep the R, Python, published and
  hand-derived values beside them.
- Before removing a Julia result, move any convention difference it found into the
  matching decision record. The R or Python comparison still has to settle it.
- Update the [inventory](../../../finstack-quant/econ/tests/reference/INVENTORY.md).
  A row that cited only Julia becomes "not compared".
- Leave the closed and partial plans as history. Add one line to each plan that
  links to a deleted file, saying that the Julia tooling was removed.

**Shipped code.** Delete `StudyContainer` in `econ/src/archive/jld2.rs`, the
`hdf5-pure` dependency and `examples/regression_exchange.rs`. They exist only to
exchange study files with Julia. Slice 2 deletes the rest of that module.

Many Rust files contain "julian", as in Julian day numbers. They are unrelated.

**Done when** `git grep -iE "julia\b|jld2|MacroEconometricModels"` finds only the
plans and the scope CSV, and `mise run all` passes.

## Slice 2 · Delete what is not econometrics

These came from the Julia feature list. None of them estimates anything. Apart
from one small function, noted below, their only users are their own tests,
benches and one notebook. Delete them before writing decision records or
validating anything, so that no effort goes into them.

| Delete | Lines | What it does | Use instead |
| --- | ---: | --- | --- |
| `econ/src/citations/` | 1,122 | Prints a bibliography for a fitted model | The references in the docs |
| `econ/src/datasets/` | 1,025 | Lists and checks 13 example datasets that Quant does not ship | The caller's own data |
| `econ/src/archive/` | 2,044 | Packs studies into a custom binary format and replays them | The JSON that every spec and result already supports |
| `econ/src/generators/`: `generate_sample`, `generate_batch` | 4,067 | Simulates data from known models | NumPy, SciPy or R |
| `econ/src/numerics/diagnostics.rs` and `types.rs`: `matrix_diagnostics` | 463 | Rank, condition number, inverse and Cholesky checks | NumPy, SciPy or R |
| `econ/src/expectations.rs`: `expectation` | 294 | Numerical integration of forecast moments | SciPy or R |

**Deleting `citations/` removes the lookup function only.** Citations in Rust docs
and docstrings, [docs/REFERENCES.md](../../REFERENCES.md) and the source notes on
goldens all stay. Only the links there to deleted evidence notes go.

**Move first**

- `normal_nodes` in `expectations.rs`. The sovereign default model calls it from
  `structural/defaults/grid.rs`. Move it there unchanged. That model's results
  must not change.
- The PCG64 random-number notes in `generators.md`. The `wild_cluster` tests in
  Python and WASM cite them. Move them to `2026-12-29-inference.md`, which those
  tests also cite, and update the comments.

**Remove with each item**

- its schemas, Python and WASM bindings, stubs, exports and parity ledger entries,
  then run `mise run gen-write`;
- its tests, benches and examples, including `examples/study.rs`,
  `archive_exchange.py` and the archive test inputs;
- its rows in [docs/CONTRACTS.md](../../CONTRACTS.md), the crate README and the
  econometrics notebook README;
- its evidence notes: `citations.md`, `datasets.md`, `archive.md`,
  `expectations.md`, `generators.md`, `generators_time.md` and
  `generators_vector.md`, and the matrix part of `numerics.md`;
- its checks in `goldens/data/econ/stage13_packages.R`: the `matrices` and
  `generators` groups, and the `integrate` checks in `numerics`;
- the `flate2`, `toml` and `tempfile` dependencies, which only the archive module
  uses. `sha2` stays, because the input-output reader uses it.

**Rewrite `replication.ipynb`.** It uses every item in the table. Keep the parts on
release dates, the linear fit, reports, charts and `bounded_regression`, and put
its few observations in the notebook. Drop the rest.

**Keep** `report` and `exhibit`, which supply the Python `.plot` charts, and
`prepare_sample` and `restore_sample`, which handle release dates and transforms.
Also keep `bounded_regression`, which is an estimator, with the `bounded.rs`,
`active.rs` and `search.rs` files it needs in `numerics/`, and `io_catalogue`,
which supports the input-output reader.

There is no compatibility layer. This is a breaking change to the public API in
all three languages.

**Done when** everything in the table is gone from Rust, Python and WASM, the
sovereign default tests pass with unchanged values, `mise run gen-check` is clean,
and `mise run all` passes.

## Slice 3 · One command per language

Do this before the comparisons, so that each one can be repeated.

- Add `mise run econ-python-test` with the same `--stage` choices as the R task.
  Move the existing Python package scripts under it. They already pin their
  versions in script headers or notes.
- Bring the manual R package scripts into `econ-r-test`: `panel_check.R`,
  `did_check.R`, `moments_check.R`, `quantile.R`, `regularization.R` and the
  optional package branches in `adoption.R` and `panel_errors.R`.
- A missing package must fail the run. Today some scripts print a message and
  continue.
- Pin the R package versions. The runner currently installs the newest release.
- Confirm that each candidate package in the tables below installs on R 4.6.1 or
  the pinned Python. Replace any that do not, and update the table.

**Done when** both commands run from a clean library, every script above is
included, and the only failures are the two in
[Known failures](#known-failures-to-settle).

## Slice 4 · Decision records

A passing comparison shows that a number is right for one convention. A decision
record says which convention Econ uses, and why. Both are needed before a method
counts as validated.

**What exists.** [40 econ records](../../decisions/financial/econ/README.md): 32
numbered and eight "expansion" files that each bundle several methods. Three are
accepted (004, 019 and 025). The others are drafts, or accepted only in part.

**What is missing.**

- About 170 of the 277 functions that `econ/src/lib.rs` exported before slice 2
  are not named in any record. A few are helpers that need none. Most are methods added on 29 and
  30 December: unit roots, cointegration, volatility, factor models, state space,
  seasonal adjustment, panel VAR and nearly all of the structural models.
- Econ is not in the
  [financial methodology catalogue](../../decisions/financial/README.md#coverage)
  and has no `coverage.json`. The catalogue lists both for every other scope.

**Work.**

1. List every exported function against its record. Mark the helpers that need
   none, with the reason.
2. Add Econ to the catalogue, with a `coverage.json` that maps each source file to
   its records.
3. Write the missing records from the
   [template](../../decisions/financial/governance/METHODOLOGY_TEMPLATE.md), as
   [ADR 0026](../../decisions/financial/governance/0026-methodology-decisions-and-inventory.md)
   requires. Use one record per real choice, not one per function. Continue the
   numbering from ECON-033.
4. Split the expansion files into numbered records.
5. Put every method, default and convention choice in the record: estimator,
   degrees of freedom, scaling, starting values, reference distribution, and what
   happens on failure. Name the R or Python package whose convention Econ follows,
   or say why it follows none.

Steps 1 and 2 come before slices 5 and 6. Draft each record **with** its
comparison in those slices, because the comparison often shows that a convention
was never chosen on purpose. Known examples are the staggered adoption weights,
the fuzzy cutoff correction, the GMM pilot weights and the Granger test
distribution.

Present the evidence by stage and obtain an explicit decision on each
methodology choice individually. Keep unresolved choices visible.

**Done when** every method exported at the fixed revision has a record or a
stated reason for none, the catalogue includes Econ, and each record is accepted
or lists what blocks it.

## Slice 5 · Methods with no package comparison yet

These have an established package but no recorded run against one, so they carry
the most risk. The packages are candidates until slice 3 confirms them.

| Milestone | Compare in R | Compare in Python |
| --- | --- | --- |
| 9.1 · Filters, long-run variance, spectra | `mFilter`, `sandwich`, `stats::spectrum` | `statsmodels` filters, `scipy.signal` |
| 10.1 · State space and components | `KFAS`, `dlm` | `statsmodels` `UnobservedComponents` |
| 10.4 · Thresholds and regime switching | `tsDyn`, `MSwM` | `statsmodels` `MarkovRegression`, `MarkovAutoregression` |
| 10.6 · Posterior simulation | `stochvol`, `coda` | `arviz` diagnostics |
| 10.7 · Bayesian VAR | `BVAR`, `bvarsv` | None confirmed |
| 11.2 · Balancing and decomposition | `mipfp` | None confirmed |
| 11.4 · Value chains | `decompr` | None confirmed |
| 11.6–11.7 · Network equilibrium and incidence | None confirmed. Use published examples. | None confirmed |
| 12.1–12.4 · Model solution and constraints | `gEcon` | `quantecon` |
| 12.5, 12.7 · Global solutions and households | None confirmed | `quantecon`, `sequence-jacobian` |
| 12.6 · Structural estimation | None confirmed | `statsmodels` state-space likelihood |
| 12.8–12.10 · Generations, information, policy | None confirmed. Use published examples. | None confirmed |

Dynare is the usual reference for the models in stage 12, but it runs in MATLAB or
Octave. Where R and Python have no equivalent, compare with published Dynare
output.

**Done when** each row has a passing package comparison, a published-example
comparison, or a recorded reason why neither exists.

## Slice 6 · Methods with partial package coverage

The middle column is what is already compared. The last two are what to add.

| Milestone | On record | Add in R | Add in Python |
| --- | --- | --- | --- |
| 8.1 · Inference and diagnostics | `fixest`, `sandwich` | `lmtest` (published values only so far), `conleyreg`, a wild cluster bootstrap package | `statsmodels`, `pyfixest` |
| 8.2 · IV and systems | `linearmodels`, `systemfit` | `ivreg`, `ivmodel` for LIML, Fuller and Anderson–Rubin sets | `linearmodels` LIML, SUR and 3SLS |
| 8.3 · Moments | `linearmodels` | Run the existing `gmm` script. Add iterated and continuously updated weights. | `statsmodels` GMM |
| 8.4 · Static panels | `fixest`. `plm` from published tables only. | `plm` for between, differences, random effects, Beck–Katz and Driscoll–Kraay | `linearmodels` |
| 8.5 · Dynamic panels | `plm` difference and system GMM | A pooled mean group package | `pydynpd` |
| 8.6 · Limited outcomes | `survival`, `MASS`, `nnet`. `sampleSelection` from published values only. | `sampleSelection`, `pscl` | `statsmodels` discrete models |
| 8.7 · Quantile and robust fits | `MASS`, saved `quantreg` fit, `glmnet` | `quantreg` inference, adaptive `glmnet` paths, `robustbase` S and MM | `statsmodels` `QuantReg`, `scikit-learn` |
| 8.8 · Smoothing and cutoffs | `rdrobust` with fixed bandwidths | `rdrobust` automatic bandwidths, `rddensity`, `KernSmooth` | `rdrobust` automatic bandwidths |
| 8.9 · Adoption and events | `did` | `HonestDiD` (never run here), `DIDmultiplegtDYN` | `differences` |
| 9.2 · Unit roots and breaks | `arch` values recorded without a script, `exuber` | `urca`, `uroot`, `strucchange`, `plm` panel roots | Script the `arch` runs, add `statsmodels` |
| 9.3 · Cointegration and distributed lags | `ARDL` | `midasr`, `nardl` | `statsmodels` `ARDL` and `coint` |
| 9.4 · VAR | `vars` | Conditional forecasts | `statsmodels` `VAR` |
| 9.5 · VECM | `urca` at rank zero | `urca` at rank one with restrictions, `vars` `SVEC` | `statsmodels` `VECM` |
| 9.6–9.7 · Shock identification | `svars` Cholesky | `vars` `SVAR`, more `svars` methods, a sign-restriction package | `statsmodels` `SVAR` |
| 9.8 · Projections and panel VAR | `panelvar` | `lpirfs`, `plm` panel causality | None confirmed |
| 9.9 · Forecast evaluation | `forecast`, `sandwich` | `MCS` | `arch` `MCS` and `SPA` |
| 10.2 · ARIMA and fractional | `statsmodels` `SARIMAX`, `fracdiff` | `forecast` for estimated models | More `SARIMAX` cases |
| 10.3 · Seasonal adjustment | Census X-13, six fixed profiles | `seasonal` for automatic selection and intervals | None needed |
| 10.5 · Volatility | `arch`, four matched recursions | `rugarch`, `rmgarch` for DCC and BEKK | `arch` full fits and forecasts |
| 10.8–10.9 · Factors and nowcasts | `statsmodels` `DynamicFactorMQ` and `VECM` | `dfms` | `statsmodels` news decomposition |
| 11.1, 11.3 · National and regional accounts | `leontief`, `pymrio` | None needed | More `pymrio` cases |
| 13.1–13.3, 13.5 · Preparation, reports, bounded fits, critical values | R `stats` | None needed | `scipy`, `statsmodels` |

Each comparison must cover, where the method has them:

- a well-behaved case, and one near a boundary such as weak instruments, few
  clusters or a near unit root;
- an unbalanced or gapped sample;
- the default options as well as explicit ones;
- standard errors and test probabilities, not only coefficients;
- a rejected input, such as rank loss or nonconvergence.

The [methodology follow-ups](../../decisions/financial/econ/FOLLOW_UPS.md) already
name boundary cases for 17 methods. Close them in the same pass.

**Done when** every "add" cell is compared, or replaced with a recorded reason.

## Known failures to settle

Both reproduce from clean CRAN source builds, and the
[existing analysis](../../../goldens/data/econ/stage9_packages.md#isolating-the-two-discrepancies)
traces each to the package's own numerics. Keep the independent targets and
tolerances.

| Package | Gap | Way to settle it |
| --- | --- | --- |
| `exuber` 2.0.0, last lag-one BSADF | 2.39e−10 against 2e−10 | Record it as a package limitation, and check the statistic with a second package or a published example |
| `svars` 1.3.12, two-regime variances | 8.31e−6 against 1e−6 | Same. Also compare a `statsmodels` or `vars` structural fit. |

The runner needs a way to report a recorded package limitation without hiding a
new failure.

## Slice 7 · Hosts, performance and release

Agreement between hosts is well covered: Python matched 2,247 WASM calls. What
remains:

- **Browser:** replay the full fixture sets. Discrete choice, limited outcomes and
  projections have only partial or Node-only runs.
- **Release builds:** the 30 December package checks used development builds.
  Repeat them with the release wheel and npm package.
- **Resources:** measure peak memory and time on production-size inputs, then set
  budgets. Cover the wild bootstrap, panel and draw-heavy methods.

## Slice 8 · Close

- Update the evidence for each inventory row: compared with a package, compared
  with a published result, or not compared, with the reason. A row whose only
  outside evidence is from Julia counts as not compared. Leave the CSV
  unchanged, because it is the fixed scope.
- Mark the rows for everything slice 2 deletes as removed, not as gaps.
- Publish one dated report with the packages, versions, passes, differences and
  remaining limits.
- Update the implementation and validation status in each
  [decision record](../../decisions/financial/econ/README.md).
- Run both reference commands and `mise run all --full`.

Close inventory accounting only when every row has a disposition, every
difference has an explanation and every retained method has an accepted
decision record. Publish counts totaling 338 across removed, uncompared,
discrepant, partially compared and fully compared rows. Record blocked
replays and named package limitations separately. Keep comparison evidence
by method, convention, case, version and host. A justified omission closes
the inventory entry but leaves that numerical claim unqualified. Qualify
only passing cases with independent evidence and the required host replays.

## Decisions

**D1 · Scheduled runs: decided 31 December 2026, no.** The R and Python
comparisons are run by hand. Do not add a scheduled CI job.

**D2 · `StudyContainer` and `citations`: decided 31 December 2026, delete.** The
maintainer also asked for other unnecessary boilerplate to go. Slice 2 applies
that to `datasets` and the rest of `archive`.

**D3 · Simulation and numerical helpers: decided 31 December 2026, delete.** This
covers `generate_sample`, `generate_batch`, `matrix_diagnostics` and
`expectation`. NumPy, SciPy and R already do this work.
