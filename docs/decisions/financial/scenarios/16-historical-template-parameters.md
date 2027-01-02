# SCENARIOS-016: Embedded stress templates, assembly order and parameter provenance

- Decision status: **Accepted 2026-11-15 — complete event-inspired stress catalogue, ordered composition, exact bindings and template lineage package.**
- Implementation status: **Catalogue and lineage implemented.** The 2027-01-01 confirmations below govern target admission and priority.
- Validation status: **Scoped controls and independent review completed.** All five assets retain their shock parameters. Controls cover component order, priority, required targets, selected subsets and restored lineage. Pricing qualification for the single-name model remains in 007.
- Audit date: **2026-11-05**. Source revision: `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.
- Scope: [inventory](README.md), [source coverage](coverage.json). Shared kernels are linked as dependencies, not reassigned implementations.

## Accepted decision for checked event-inspired stress templates

1. **Classify the catalogue as stylized and event-inspired.** Expose
   that classification in discovery, built specifications and run
   provenance. Event dates, severity and asset-class labels serve
   discovery. Claims about observed moves, calibration probabilities
   or supervisory use require separate qualified evidence.
   [New York Fed SOFR launch notice](https://www.newyorkfed.org/markets/opolicy/operating_policy_180403).

2. **Preserve the five authored shock sets and units.** Retain the
   fixed GFC, COVID, 2022 rates, SVB and LTCM same-day magnitudes
   listed below. Equity, quoted sigma and ordered FX moves are
   relative percentages. Discount and spread moves are basis
   points. Severity is descriptive and does not scale the moves.
   [Shock units](01-specification-and-composition.md#accepted-decision-for-checked-scenario-specifications-and-ordered-composition).

3. **Admit one strict versioned Rust catalogue.** Require exact
   template IDs, globally unique template documents and unique
   component IDs within each template. Declared and actual
   component IDs and order must agree. Reject unknown fields or
   versions and duplicate JSON keys. Keep deterministic listings
   and independently owned builds. Cache only the immutable
   validated catalogue or its initialization failure. Python and
   WASM use the same Rust admission and lookup rules.

4. **Assemble through the accepted composer.** Use the exact
   registered ID for the full canonical build. Keep component
   operations in contiguous blocks, sort by ascending priority
   with authored order on ties, and select the minimum priority.
   Require declared order to agree with that result and one
   effective hierarchy policy across components. Retire the
   independent composite priority and policy reset.
   [Accepted ordered composition](01-specification-and-composition.md#accepted-decision-for-checked-scenario-specifications-and-ordered-composition).

5. **Require exact typed bindings and qualified operations.** Bind
   every selected role to its concrete target and required
   quote basis or dependencies. For discount nodes require an
   explicit tenor origin and date convention and use checked
   evaluated delivery within the original pillar span. Keep the
   GFC zero move at 5Y as a validated target. (Evaluated delivery is the
   [linear shock curve](06-node-delivery-solve.md#amendment-2026-12-20-linear-shock-curve) since 2026-12-20: template rate nodes
   shape the curve and every pillar moves by its value.) Elect par-CDS
   quote replay explicitly and bind the qualified original fit
   and actual staged discount source. FX requires exact ordered
   pair identity and a qualified frozen quote policy.
   [Evaluated nodes](06-node-delivery-solve.md#accepted-decision-for-exact-scenario-coordinates-and-checked-node-delivery) ·
   [CDS replay](07-hazard-quote-shocks.md#accepted-decision-for-native-hazard-shocks-and-exact-cds-scenario-replay) ·
   [Frozen FX shocks](04-fx-and-equity-shocks.md#accepted-decision-for-frozen-fx-and-checked-equity-scenario-shocks).

6. **Use the selected operations as execution prerequisites.** A full
   template requires each action to pass in order and publishes
   atomically. SVB requires inventory with supported exact
   `sector=regional_banks` matches and qualified settlement Z-spread
   centers. Its full template falls outside market-only horizon
   attribution. LTCM's rates component also requires an EM sovereign
   CDS replay route. Admit explicit component selection. A custom
   subset or edit receives its own checked scenario ID.
   [Atomic execution](02-execution-and-partial-success.md#accepted-decision-for-ordered-and-atomic-scenario-execution) ·
   [Instrument overrides](11-instrument-overrides.md#accepted-decision-for-checked-scenario-instrument-overrides) ·
   [Horizon scope](15-horizon-attribution-and-returns.md#accepted-decision-for-checked-scenario-horizon-attribution-and-returns).

7. **Carry template lineage into the run.** Record the schema version,
   immutable template content identity, ordered selected components,
   exact bindings and resulting scenario identity. Record edits when
   claiming derivative lineage. Record 017 owns replay
   representation and the additional required run inputs.
   [Reporting record 017](17-reports-and-replay.md).

## Independent asset and calculation checks

- The five documents contain 25 components, 40 operations split
  `9, 8, 7, 7, 9`, and priority `0–4` in each authored component
  order. The stable accepted composer preserves this order.
- For GFC, the parallel and node instructions request `−250`,
  `−200`, `−150` and `−125 bp` at 2Y, 5Y, 10Y and 30Y.
  These are requested net target moves.
- An opening quoted sigma of `20%` becomes `60%` under
  GFC's `+200%` action and `70%` under COVID's `+250%` action.

## Observed choice and rationale at the audit revision

Observed choice: provide reusable **stylized stress specifications** inspired by named events. The five embedded documents contain fixed market shocks and modern placeholder identifiers; they do not load historical time series, fit joint distributions, estimate probabilities or establish an observation window. Event names, dates and severity labels are descriptive metadata, not independently verified market facts or regulatory stress certification.

## Ordered assembly and validation at the audit revision

The compile-time load order is GFC 2008, COVID 2020, 2022 rate shock, SVB 2023 and LTCM 1998. Each versioned JSON document rejects unknown fields, requires nonblank template ID and nonempty components, requires exact component-ID equality/order with metadata, rejects duplicate component IDs and validates every component scenario.

Registration calls `compose_scenarios`, sorting component operations by component `priority` (preserving metadata order on ties) and inheriting the shared hierarchy `resolution_mode`. Metadata supplies composite ID and name; composite fields supply description and priority. Embedded JSON documents are parsed strictly via `parse_json_value` (rejecting duplicate keys and enforcing `LoadLimits::default()`). The registry is initialized once with `OnceLock<Result<...>>`, caching both success and initialization failure. `build_from_template` and `build_template_component` return exact cloned specifications; unknown template or component IDs return `Error::TemplateNotFound` / `Error::TemplateComponentNotFound` (`ErrorKind::NotFound`, mapping to Python `KeyError` and WASM `"not_found"`). There is no runtime template fitting; identifiers are remapped only when a caller asks, through `ScenarioSpec::retarget`.

## Embedded parameter values and audit-era operation names

Rate entries below are discount continuous-zero basis-point changes on `USD-SOFR`; listed node changes are additional ordered node operations under `Interpolate`. Credit curve entries are ParCDS bp under default solve-to-par. Equity, surface volatility and FX entries are **relative percentages**, so a +200% vol shock triples quoted vol.

| Template | Rates: parallel; additional nodes | Credit | Equity | Volatility | FX |
|---|---|---|---|---|---|
| `gfc_2008` | -200bp; 2Y -50, 5Y 0, 10Y +50, 30Y +75bp | USD-IG +300bp; USD-HY +800bp | SPX -50%; RTY -55% | SPX_VOL +200% | EUR/USD -10%; GBP/USD -25% |
| `covid_2020` | -150bp; 2Y -30, 10Y +10, 30Y +20bp | USD-IG +200bp; USD-HY +600bp | SPX -34% | SPX_VOL +250% | EUR/USD -5%; BRL/USD -15% |
| `rate_shock_2022` | +300bp | USD-IG +100bp; USD-HY +200bp | SPX -25%; NDX -33% | SPX_VOL +50% | EUR/USD -15% |
| `svb_2023` | -100bp; 2Y -50, 10Y +25bp | Instrument spread +150bp where `sector=regional_banks` | KRE -20%; SPX -5% | SPX_VOL +75% | EUR/USD -1% |
| `ltcm_1998` | -75bp; 2Y -25, 30Y +50bp | EM-SOVEREIGN +200bp; USD-IG +100bp; EM-CORPORATE +200bp | SPX -20% | SPX_VOL +100% | BRL/USD -30%; RUB/USD -50% |

The five JSON files contain 5 components each and respectively 9, 8, 7, 7 and 9 operation entries (GFC, COVID, 2022, SVB, LTCM). No time roll is included. No severity scaling is applied when building a template.

## Audit-era limitations, alternatives and evidence

Curve and entity IDs are placeholders (`svb_2023` names `USD-SOFR`, `KRE`, `SPX`, and `SPX_VOL`, not `USD-IG`); `ScenarioSpec::retarget` maps them to the intended market's IDs, leaving unbound placeholders unchanged (missing curves and FX pairs fail at application; missing equity targets warn). Every builtin ParCDS operation carries `discount_curve_id` `USD-SOFR`, the rates placeholder, so one binding sets both. ParCDS targets require lossless calibration recipes. SVB's credit operation requires an instrument inventory; the full SVB composite is rejected by `HorizonAnalysis` because it mutates instruments. Missing equity quotes can warn/skip while missing credit/volatility data errors, so application completeness differs across factor types.

Owning source: [templates/json.rs](../../../../finstack-quant/scenarios/src/templates/json.rs), [registry.rs](../../../../finstack-quant/scenarios/src/templates/registry.rs), [metadata.rs](../../../../finstack-quant/scenarios/src/templates/metadata.rs). Inspected data: [GFC](../../../../finstack-quant/scenarios/data/templates/gfc_2008.json), [COVID](../../../../finstack-quant/scenarios/data/templates/covid_2020.json), [2022](../../../../finstack-quant/scenarios/data/templates/rate_shock_2022.json), [SVB](../../../../finstack-quant/scenarios/data/templates/svb_2023.json), [LTCM](../../../../finstack-quant/scenarios/data/templates/ltcm_1998.json). Inline tests inspect registry order, exact parameter assertions, metadata/component order and priority-order conflicts. [Template integration](../../../../finstack-quant/scenarios/tests/templates/mod.rs) locates assembled fixture tests. Those are configuration regressions, not historical-data validation.

Empirically sourced event-window shocks, covariance-consistent macro factor stresses and calibrated reverse stresses are alternatives. No historical parameter adoption is inferred.

## Follow-up tracking

Closed on 2027-01-01 after [scoped verification](README.md#verification-results)
and independent review against the reconciliation baseline. The
[register](../FOLLOW_UPS.md#scenarios) retains product dependencies.

## Amendment 2026-12-20: retargeting and template discount curves

Owner decision of 2026-12-20 (fix the engine defects found by the notebook review): templates could not be applied as
shipped. `ScenarioSpec::retarget(bindings)` now maps placeholder curve, discount-curve, commodity, volatility-index,
base-correlation, volatility-surface and equity identifiers to a market's identifiers and revalidates the result; a key
that matches nothing is ignored; an unbound curve, hazard curve or FX pair keeps failing at application with a
missing-data error, while an unbound equity or attribute target records an `unresolved_target` warning. Each
builtin ParCDS operation carries an explicit `discount_curve_id` (SCENARIOS-007 §3 forbids inferring it). The retargeted
spec keeps its scenario ID; edit lineage (§6–7) is not recorded.

## Amendment 2027-01-01 — mandatory selected targets

The owner approved failure and rollback for missing selected targets, including
retargeted templates and SVB inventory. This supersedes the 2026-12-20
warning treatment for unbound equity and attribute targets. A missing
Russell 2000 quote cannot remove the GFC equity component's −55% move.
SVB's +150 bp credit component requires a supported regional-bank match.
An incomplete run publishes no market, inventory or report changes.

Retargeting retains the selected scenario ID. The admitted source block
records its effective identifier bindings. An intentional subset uses
explicit component selection and a distinct scenario ID for composition.
The event name and severity describe a stylized stress. They confer no
historical calibration or probability.

[Production catalogue](../../../../finstack-quant/scenarios/src/templates/registry.rs)
and [template controls](../../../../finstack-quant/scenarios/tests/templates/mod.rs)
cover exact source IDs, ordered selection, bindings, source identity,
native volatility examples and rollback. The [configuration snapshot](../../../../finstack-quant/scenarios/tests/data/templates_built.json)
retains the authored shock values. It includes the explicit point-date
FX policy and c2 source digests. Digest references were independently
prepared over the complete admitted document using sorted compact UTF-8
JSON, including null component descriptions and effective hierarchy
policies, with the core c2 domain prefix.

## Confirmation 2027-01-01 — ordered catalogue admission

The owner confirmed §4. The full template inherits the minimum component
priority. The document schema rejects an independent composite priority.
The order in metadata, the order in the document and the stable order by
ascending priority must agree. All five authored sets retain every shock
value, role and unit. Their component priorities remain 0 through 4.

The registry controls keep the priority-7 tie and both original unsorted
blocks. Generic composition of +10 and −10 priorities produces the
−10 block first. Registration rejects the conflicting document and accepts
those same blocks in the declared priority order.

## Implementation evidence for selection and report identity

The [source loader](../../../../finstack-quant/scenarios/src/templates/json.rs)
rejects nested lineage before decoding any component. Catalogue admission
checks authored operations without recursively consulting the catalogue
being initialized. The public specification and composition entry points
also check every claimed block against the admitted catalogue. A reserved
full-template or component ID cannot survive removal of its lineage.
A new ID permits a custom composition with ordered, intact source blocks.
Custom edits within an individual block cannot claim that block's identity.

The [application report](../../../../finstack-quant/scenarios/src/report/application.rs)
carries the resulting scenario ID and selected blocks. Its
[standalone checks](../../../../finstack-quant/scenarios/src/report/standalone.rs)
bind each source to the delivered quote requests and positions in the
operation list. A standalone SVB spread report checks basis points and
spread parameters. Verifying membership in the regional-bank selection
also requires the execution inventory. The
[portfolio batch](../../../../finstack-quant/portfolio/src/scenarios.rs)
requires the outer scenario ID to match its report.

A [breakeven trial](15-horizon-attribution-and-returns.md#breakeven-controls-and-restoration)
appends a new move. The caller gives it a distinct identity by composing
the source component under a new ID before solving. Reusing the reserved
ID fails preflight. A same-day fixed USD deposit has no exposure to SPX
or RTY, so the selected GFC equity block gives a zero USD-OIS breakeven
and zero P&L. The [Python](../../../../finstack-quant-py/tests/test_risk_horizon.py)
and [WASM](../../../../finstack-quant-wasm/tests/facade/risk_horizon.test.mjs)
controls require that result, the caller's ID and the selected block.

The [portfolio parity fixture](../../../../finstack-quant/portfolio/tests/fixtures/host_parity.json)
retains all previous inputs and expected values. For the new curve
evidence, the flat 4% continuously compounded source and +10 bp or −15 bp
moves give 4.10% and 3.85%. At 0.5, 1 and 2 years the discount factors
were evaluated independently as exp(−rt) at 70 decimal digits. The
derivatives of the log-factor shifts are −0.001 and +0.0015. Three
non-origin pillars move in each action and the origin remains 1.
