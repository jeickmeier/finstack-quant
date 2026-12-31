# Stage 11 · Input-output economics and production networks

Historical stage plan · 13 December 2026 ·
[Remaining validation](../todo/ECON-2026-12-31-VALIDATION.md) ·
[Verified comparisons](../complete/ECON-2026-12-13-PARITY-CLOSEOUT.md) ·
[Julia v2.1.0 workflow inventory](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/v2.1.0/docs/src/api/io.md)

**Research outcome.** Trace a change in final demand through production,
value-added trade and emissions. Then explain how substitution, factor
supply and markups change the response to a productivity shock.

## Delivery order

Start after stage 7. Complete 11.1–11.3 in order. Then 11.4, 11.5 and
11.6 can proceed in parallel. Finish 11.7 after all three.

The twelve manual workflows share one
labelled table in `finstack-quant/econ/src/io/`. Implement the mathematics
from the references below. Use independently constructed examples throughout.
Ship each slice through Rust, Python and WASM together. Publish labelled
table exports, persistable specifications, results and diagnostics for
external charts. Quant supplies no UI.

### 11.1 · Demand, price transmission and sectoral linkages

Start with a balanced national table following the
[UN handbook](https://digitallibrary.un.org/record/3899713).
Rows supply intermediate flows `Z`, columns purchase them. Record sector,
region, final-demand and primary-input labels, year, unit, valuation basis
and source. Accept reported or derived gross output `x` and value added.
Check both margins independently. Identify inactive zero-output sectors
before division and reject contradictory flows. Keep imbalanced imports
available for repair in 11.2.

1. Form technical coefficients by dividing columns of `Z` by output and
   allocation coefficients by dividing rows. Check productivity and solve
   residuals. Factor the nonsymmetric system once, reuse it for shocks and
   transpose solves, and solve against identity blocks for requested
   Leontief and Ghosh inverses. On the active sectors use the identity
   `G = diag(x)⁻¹ L diag(x)` to check both orientations.
2. Add open and household-closed output, income and employment multipliers,
   value-added impacts, mixed fixed-output constraints and named or vector
   demand shocks. Combine cost and production-tax changes before applying
   the Leontief price dual or descriptive Ghosh model.
3. Report Rasmussen quadrants using either forward convention, key sectors,
   concentration, degree, upstreamness, downstreamness, multiplier dispersion
   and average propagation lengths. Measure complete, backward, forward and
   partial extraction losses by industry and relative to output and GDP.
   Attenuate extracted self-inputs once.

**Check.** Use `Z = [[20,5],[20,0]]`, demand `[75,30]`, output `[100,50]`
and primary inputs `[60,45]`. Adding `[7.8,0]` to demand raises output by
`[10,2]`. A unit-cost increment of `[0.078,0]` raises prices by `[0.10,0.01]`
under Leontief and `[0.10,0.04]` under Ghosh. Permute labels together and
recover identical labelled results. Reject a singular closed system.

### 11.2 · Balance tables and explain change

After 11.1, expose nonnegative RAS and signed
[GRAS](https://www.tandfonline.com/doi/abs/10.1080/0953531032000056954)
for individual matrices and whole tables. Return margin errors, scale
factors, iterations and an auditable adjustment record. Test unequal totals,
infeasible support, structural zeros, sign preservation and exhaustion of the
iteration limit. Four unit cells with target rows `[3,7]` and columns `[4,6]`
must give `[[1.2,1.8],[2.8,4.2]]`.

Align years by labels and valuation basis. Decompose output changes into
technology and demand, optionally splitting demand into scale, mix and
destination. Average the caller's forward and reverse switching paths,
preserving factor order as discussed by
[Dietzenbacher and Los](https://research.rug.nl/en/publications/structural-decomposition-techniques-sense-and-sensitivity/).
Also support multiplicative two-factor output decomposition with explicit
ratio-domain checks. In the 11.1 shock, technology contributes zero and
demand contributes `[10,2]`. Require additive sums and multiplicative
products to reconcile. Complete intensity attribution in 11.3.

### 11.3 · Multi-region tables and environmental accounts

Extend 11.1–11.2 to region-by-industry blocks with destination and use
category on every demand column. Produce regional submatrices, bilateral
intermediate and final trade, and region extraction. Aggregate flows through
region and industry maps before recomputing coefficients. Carry multiple
satellite accounts with independent units, production flows and direct
final-use flows. Expose intensities, footprint multipliers, territorial and
consumption accounts by industry and region, demand impacts and two-period
intensity decomposition. Cross-check aligned definitions against the
[pymrio equations](https://pymrio.readthedocs.io/en/latest/math.html).

**Check.** Treat the two industries as one each in A and B. Use demand
columns by destination `[[70,5],[10,20]]`. Exports A→B equal 10 and B→A
equal 30. Production emissions `[10,10]` plus two direct final-use units
give global consumption emissions of 22. Holding direct flows fixed, the
11.1 shock adds 1.4 units. Combining regions must conserve emissions and
value added while removing cross-border trade.

Before large tables, compare dense private `nalgebra` solves with sparse
and blocked solves, including transpose residuals and factorization memory.
`sprs` is transitive through `microlp` in `Cargo.lock`. Qualify storage and
a nonsymmetric solver separately on native and wasm32. Require a sparse
case whose dense inverse exceeds Core's
[workspace limit](../../../finstack-quant/core/src/math/limits.rs).
Budget scratch, fill-in, output and host copies before allocating. Serve
selected columns and aggregated totals within budget. Fail oversized full
outputs explicitly.

### 11.4 · Global value chains

Build on 11.3. Measure backward and forward vertical specialization, domestic
content, participation shares and sector contributions for a selected exporter.
Implement the nine [Koopman–Wang–Wei](https://www.nber.org/papers/w18579)
terms using separate domestic solves and global blocks. Reconcile sector
columns and gross exports across domestic value absorbed abroad, returning
domestic value, foreign value and pure double counting. Report value-added
export ratios and distinguish undefined shares when exports vanish.

**Check.** A sells B an input worth 4. B adds 6 and exports the finished
good to C for 10. B's foreign share is 40%, A supplies 4 of onward exports,
and gross cross-border sales total 14. Give C an independent domestic
activity. Add a returning intermediate chain and a closed economy to
exercise double counting and zero exports separately.

### 11.5 · Official data and file adapters

After 11.3, run the [documented format cases](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/v2.1.0/docs/src/io/official_io_databases.md)
through the same Rust byte readers on all hosts.

- Provide a source catalogue, year/version filtering, file manifest,
  SHA-256 checks via workspace `sha2`, cache reuse and explicit replacement.
  Native paths and browser fetch or selected bytes supply the same requests.
  Inject offline transport in tests. Record provider, licence, digest,
  selections and transformations. Keep restricted datasets outside Quant.
- Parse [OECD ICIO](https://www.oecd.org/en/data/datasets/inter-country-input-output-tables.html)
  2016, 2018, 2021 and 2023 releases from CSV, ZIP and year-selected
  directories. Remove totals and optionally merge Chinese and Mexican
  subdivisions on both production axes and demand destinations. Parse WIOD
  2013 workbook headers, totals and ROM/ROU labels. Include retrieval of
  EXIOBASE 3 product and industry systems and GLORIA. The latter two
  workflows end at verified acquisition.
- Read generic rectangular `[Z Y]` CSV, TSV and text, deriving the missing
  accounts. Cover ZipFile member selection and XLSX worksheet selection by
  name or position, including legacy XLS. Qualify maintained Rust readers
  for licences, WASM size and bounded decoding before adding dependencies.
  Support explicit zero substitution for nonnumeric cells in the worksheet
  used range. Report affected cells and rounding discrepancies.

Compare independently authored text, archive and workbook variants through
11.1 and 11.3 in Rust, Python, Node and a browser. Reject wrong hashes,
ambiguous years, unsafe member paths and malformed sheets. Bound both
declared and actual decompressed bytes. Record real-provider checks by
vintage separately from deterministic offline tests.

### 11.6 · Nonlinear equilibrium

Branch from 11.3. Calibrate single- and two-nest CES networks, household
substitution and single, category-based or explicit factor payments.
Validate shares and markups, disclose negative-flow adjustments and test
the unit-elasticity limit. Apply log productivity, endowment and markup
shocks. Solve prices by sparse Newton or damped fixed point and clear
factor markets in an outer quasi-Newton loop with nominal GDP normalized.
Return wages, prices, quantities, profits, shares, residuals and iteration
history. Reject failed clearing.

**Check.** Zero shocks recover benchmark shares. With one factor, one
competitive producer and no intermediates, `log(1.1)` productivity growth
raises real output 10%. Compare both solvers across complements and
substitutes, including a forced iteration failure.

### 11.7 · Aggregation, incidence and misallocation

Use 11.6 as the independent numerical check on
[Baqaee–Farhi aggregation](https://www.nber.org/papers/w23145) and
[distorted economies](https://www.nber.org/papers/w24007).
Return cost and revenue Domar weights, goods-price and factor incidence,
Hulten and second-order responses alongside exact shock curves. Compare
full Hessians, matrix-free directional curvature and central differences
on small economies. Run the directional path alone at scale.

Separate technology, factor supply and allocative effects, including markup
and factor contributions. Solve the efficient economy at unit markups and
fixed resources for the exact log output gap. Report the efficient-point
Harberger approximation separately from local curvature at observed wedges.
In 11.1 competitive sales weights must be `[100/105,50/105]`. Unit markups
give zero frontier distance. Close with a reproducible cross-host study
from 11.5 bytes through trade, emissions and a productivity counterfactual.
