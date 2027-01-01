# Econ inventory reconciliation · 2026-12-30

The [remediation record](REMEDIATION.md) covers regressions and
statistical support on the existing interfaces. Its checks do not add
rows to the Julia comparison counts.

**Release qualification remains open.** The [external comparisons](../../../../goldens/data/econ/julia/README.md)
cover specific inputs and conventions within the rows below.
This reconciliation compares the [frozen CSV](../../../../docs/plans/complete/ECON-2026-12-13-COVERAGE.csv)
for [MacroEconometricModels.jl v2.1.0](https://github.com/FriedmanJP/MacroEconometricModels.jl/tree/6df1a43128650bef96b84d5391a6262bd93b30b9)
with the [Quant 0.11.0 development evidence](EVIDENCE.md). It measures
which source rows have a documented comparison or example. A row can
contain many methods, options and dispatch paths. A citation establishes
neither completeness nor statistical equivalence.

## Counts by lead stage

| Stage | CSV rows | Partial evidence | No cited case |
| --- | ---: | ---: | ---: |
| 8 · Empirical methods | 57 | 57 | 0 |
| 9 · Time series and shocks | 83 | 83 | 0 |
| 10 · Latent states and simulation | 46 | 46 | 0 |
| 11 · Input–output economics | 23 | 23 | 0 |
| 12 · Structural macroeconomics | 54 | 54 | 0 |
| 13 · Shared capabilities | 75 | 75 | 0 |
| **Total** | **338** | **338** | **0** |

The [22 operations](EVIDENCE.md#case-map) cite 49 distinct IDs. The
[policy notebook](../../../../finstack-quant-py/examples/notebooks/08_econometrics/quantitative_researchers/policy_effects.ipynb)
adds D174 and D177 and also exercises D161. The [vintage study](EVIDENCE.md#forecast-vintages)
adds D078 and D109. The [installation and replay guide](../../examples/README.md)
adds D188, D189, D191 and D192. The [29 December inference controls](2026-12-29-inference.md)
add E110. The [empirical evidence map](2026-12-29-empirical.md) adds
25 manual pages and 15 export groups. The [time-series controls](2026-12-29-time-series.md)
add D036, D038, D039, E098 and E100. The [time-series and structural checks](2026-12-29-stage9.md)
add 40 manual pages and 26 export groups. The [latent model checks](2026-12-29-stage10.md)
add 25 manual pages, 15 export groups and one public group. The
[production network studies](2026-12-29-production.md) add seven manual pages,
six export groups and two file extensions. The [structural studies](2026-12-30-structural.md)
add 28 manual pages and 22 export groups. The [shared workflow studies](2026-12-30-shared.md)
and [API reconciliation](2026-12-30-coverage.md) add 33 manual pages,
12 export groups, three extension comparisons, 13 dataset records and
two resources. X001–X003 compare solver problem classes and document
unavailable backends. A001–A013 cite provenance and loader scope.
P001 covers seasonal adjustment and selected serialization examples.
The [combined replay](2026-12-29-stage8-10.md) covers the expanded Julia
studies, R package comparisons and the shared Chrome suite. Differences
between estimators, untested variants and release qualification remain open. No cited case means that the
evidence record gives no explicit mapping for that ID. Related code
can exist elsewhere.

## Assignment by milestone

Each ID appears in one column under its CSV `lead`. Ranges are inclusive.
The `also` field and repeated cases do not add rows. For example, E031
links linear equilibrium and Bellman tests but belongs to S12.2. E107
belongs to S8.1 even when used in S8.2. D001 stays in S8.1 for prediction.

| Lead and topic | Rows | Partial evidence IDs | IDs without a cited case |
| --- | ---: | --- | --- |
| S8.1 · Linear inference | 13 | D001–D005, E048, E052, E077, E087, E089, E107, E110, E117 | — |
| S8.2 · IV and systems | 4 | D006–D007, E111, E115 | — |
| S8.3 · Moment estimation | 4 | D008–D009, E040, E081 | — |
| S8.4 · Static panels | 4 | D010–D012, E083 | — |
| S8.5 · Dynamic panels | 4 | D013–D014, E042, E119 | — |
| S8.6 · Limited outcomes | 12 | D015–D022, E105–E106, E113, E116 | — |
| S8.7 · Quantile and robust fits | 6 | D023–D025, E108, E112, E114 | — |
| S8.8 · Smoothing and cutoffs | 7 | D026–D030, E096, E109 | — |
| S8.9 · Adoption and event studies | 3 | D031–D032, E084 | — |
| S9.1 · Filters and dependence | 11 | D033–D039, E078, E097–E098, E100 | — |
| S9.2 · Persistence and breaks | 12 | D040–D046, E041, E043, E045, E049, E051 | — |
| S9.3 · Cointegration and distributed lags | 11 | D047–D053, E046, E050, E079, E118 | — |
| S9.4 · VAR and conditional forecasts | 6 | D054–D055, E011, E053, E055, E074 | — |
| S9.5 · VECM and Johansen tests | 6 | D056–D058, E044, E054, E056 | — |
| S9.6 · Shock identification and accounting | 12 | D059–D066, E012, E060–E062 | — |
| S9.7 · Statistical identification | 6 | D067–D069, E088, E090–E091 | — |
| S9.8 · Projections and panel VAR | 14 | D070–D077, E039, E047, E069, E076, E080, E082 | — |
| S9.9 · Forecast evaluation | 5 | D078–D081, E120 | — |
| S10.1 · Linear states | 4 | D082–D083, E072, E086 | — |
| S10.2 · ARIMA and fractional dynamics | 4 | D084–D086, E085 | — |
| S10.3 · Seasonal adjustment | 3 | D087, E099, P001 | — |
| S10.4 · Regime switching | 4 | D088–D090, E095 | — |
| S10.5 · Conditional volatility | 8 | D091–D096, E092, E094 | — |
| S10.6 · Posterior simulation | 2 | D097, E093 | — |
| S10.7 · Bayesian and mixed-frequency VAR | 6 | D098–D100, E013, E057, E059 | — |
| S10.8 · Factor models | 10 | D101–D105, E014, E066, E068, E070, E121 | — |
| S10.9 · Nowcasting | 5 | D106–D109, E015 | — |
| S11.1 · Sector accounts | 5 | D110–D112, E001, E003 | — |
| S11.2 · Balancing and decomposition | 3 | D113–D114, E002 | — |
| S11.3 · Multi-region accounts | 4 | D115–D116, E004, E006 | — |
| S11.4 · Value chains | 2 | D117, E005 | — |
| S11.5 · Data adapters | 4 | D118, E009, X004–X005 | — |
| S11.6 · Nonlinear equilibrium | 2 | D119, E007 | — |
| S11.7 · Network aggregation | 3 | D120–D121, E008 | — |
| S12.1 · Model specification | 7 | D122–D123, E017, E019, E021, E026, E124 | — |
| S12.2 · Linear dynamics | 5 | D124–D125, E029, E031–E032 | — |
| S12.3 · Higher orders | 3 | D126–D127, E020 | — |
| S12.4 · Constrained transitions | 3 | D128–D129, E033 | — |
| S12.5 · Discrete decisions | 4 | D130–D132, E025 | — |
| S12.6 · Structural estimation | 8 | D133–D136, E027, E030, E034, E058 | — |
| S12.7 · Heterogeneous agents | 8 | D137–D140, E022, E024, E028, E035 | — |
| S12.8 · Generations and continuous time | 4 | D141–D143, E036 | — |
| S12.9 · Information and attention | 8 | D144–D148, E018, E023, E038 | — |
| S12.10 · Policy rules | 4 | D149–D151, E037 | — |
| S13.1 · Samples and transforms | 9 | D152–D158, E016, E102 | — |
| S13.2 · Reporting and prediction | 12 | D159–D163, E010, E063, E065, E067, E071, E075, E101 | — |
| S13.3 · Numerical qualification | 6 | D164–D165, E073, X001–X003 | — |
| S13.4 · Simulation and resampling | 4 | D166–D168, E104 | — |
| S13.5 · Data and citations | 21 | A001–A013, D169–D173, E103, M001–M002 | — |
| S13.6 · Persistence | 3 | D174–D175, E064 | — |
| S13.7 · Publication figures | 4 | D176–D178, E122 | — |
| S13.8 · API and release reconciliation | 16 | D179–D193, E123 | — |

## Boundaries of the evidence

- S11 uses synthetic accounts. The [Julia study](../../../../goldens/data/econ/julia/io.md) compares
  selected conventions. [Provider evidence](providers.md) distinguishes
  offline layout tests from verified imports of full releases.
- The [monetary policy study](2026-12-30-structural.md) starts from
  declared equations. The [preset register](structural_presets.md) records
  separate Julia checks and limits on full calibration replication.
- The [study archive](archive.md) and [Julia exchange](../../../../goldens/data/econ/julia/shared.md)
  distinguish native replay of an embedded Quant archive from reconstruction
  of Julia objects. Arbitrary JLD2 model reconstruction remains open.
- The [isolated solver study](../../../../goldens/data/econ/julia/optional/README.md) exercises all
  three Julia solver extensions. The two bounded root discrepancies
  remain open.
- The [publication consumer](publication.md) renders Quant exhibits in
  Python, including data emitted by Rust and WASM. [Direct model adapters](exhibits.md)
  cover a subset of the upstream dispatches.

## Integrity check

Expanding the milestone ranges gives 338 distinct IDs across all 52 leads,
with no duplicate, unknown or missing ID. The CSV contains 193 manual pages
(D), 124 export groups (E) listing 1,577 names, one group of three additional
public names (P), five extensions (X), 13 datasets (A) and two resources (M).
Those categories overlap in subject. The totals above count CSV rows once.
All source links use the pinned revision and the CSV retains its original
`planned` states.

The [live public API check](../../../../goldens/data/econ/julia/inventory_check.jl) resolved 1,580 defined
public names, excluding the module itself. The 1,577 exports match the
CSV total. The three additional public names were `X13`, `serial_construct`
and `serial_fields`. Sorting the public names as strings, appending a line
feed to each and hashing the UTF-8 bytes gave SHA-256
`802f26826240e82272e5862e969077a71d25b65f7184423fb87e5e2a88ca5efd`.
The same procedure on just the exports gave
`7cf6cd08ed75a5c2a0b52404ce58afa0852b302f1a44231e5159b09da3c8f536`.

The [dispatch inventory](2026-12-30-coverage.md) resolves declaration groups
and fingerprints methods. Option-level comparisons, optional integrations
and release qualification remain open under the
[stage 13.8 criteria](../../../../docs/plans/partial/ECON-2026-12-13-13-SHARED.md#138-close-the-inventory-and-repeat-the-release).
This dated check uses the existing index. Its SHA-256 digest is
`02ce86d464c772f8c350865b0f1b06fa659c9ab83a0a1407a24639c020cb8c2a`.
