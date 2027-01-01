# Group 3 · Credit support, instrument notching and distressed restructuring

30 December 2026 · **Proposed** · [Roadmap and shared contracts](PRACTITIONER-CREDIT-2026-12-30.md)
· [Group 1: Valuation and forensic](PRACTITIONER-CREDIT-2026-12-30-GROUP1-VALUATION-FORENSIC.md)
· [Group 2: Scorecards](PRACTITIONER-CREDIT-2026-12-30-GROUP2-SCORECARDS.md)
· [Group 4: Structured and CMBS](PRACTITIONER-CREDIT-2026-12-30-GROUP4-STRUCTURED-CMBS.md)
· [Group 5: Portfolio and tail risk](PRACTITIONER-CREDIT-2026-12-30-GROUP5-PORTFOLIO-QUANT-TAIL.md)
· [Group 6: Leveraged credit and distressed](PRACTITIONER-CREDIT-2026-12-30-GROUP6-LEVERAGED-CREDIT-DISTRESSED.md)

## Objective

Close the issuer-to-instrument notching, external support, distressed
restructuring and credit-cycle gaps across `models` and `statements-analytics`.
Finstack already delivers multi-entity APR recovery (`entity_recovery`), fulcrum
identification and attachment/detachment multiples (`recovery_waterfall`), LME
structural transforms (`lme_recovery`), and exchange-offer math
(`liability_management`). This spec builds directly on those engines without
duplicating them, and keeps every relative-risk table, LGF matrix and recovery
notching grid strictly caller-supplied.

## Proposed public surface

| Capability | Rust | Python | WASM |
| --- | --- | --- | --- |
| JDA support uplift | `models::credit::jda::jda_support` | `models.jda_support` | `models.jdaSupport` |
| LGF liability waterfall | `models::credit::lgf::lgf_notching` | `models.lgf_notching` | `models.lgfNotching` |
| Instrument LGD notching | `analysis::scorecard_instrument_notching` | `statements_analytics.scorecard_instrument_notching` | `statements_analytics.scorecardInstrumentNotching` |
| Post-reorg equity & rights | `analysis::reorg_plan` | `statements_analytics.reorg_plan` | `statements_analytics.reorgPlan` |
| One-call LME waterfall | `analysis::recovery_waterfall_with_lme` | `statements_analytics.recovery_waterfall_with_lme` | `statements_analytics.recoveryWaterfallWithLme` |
| Credit-cycle diagnostics | `models::credit::credit_cycle_diagnostics` | `models.credit_cycle_diagnostics` | `models.creditCycleDiagnostics` |
| Catastrophe AEP aggregator | `models::credit::aggregate_exceedance_curve` | `models.aggregate_exceedance_curve` | `models.aggregateExceedanceCurve` |

All names above are proposals. Every inbound wire struct uses
`#[serde(deny_unknown_fields)]` and `schemars::JsonSchema`.

## G3.1 · Joint Default Analysis (JDA) probabilistic support engine

**Deferred** until a caller asks for it. The
[delivery sequence](PRACTITIONER-CREDIT-2026-12-30.md#delivery-sequence) lists what starts first.

### Specification

Add `finstack-quant/models/src/credit/jda.rs` implementing closed-form JDA
probabilistic support uplift for affiliate and government support:

$$
P(L \cap H) = W \cdot P(H) + (1 - W) \cdot P(L) \cdot P(H),
$$

$$
p_{\mathrm{supported}} = (1 - S) P(L) + S P(L \cap H),
$$

where:

- `P(L)` and `P(H)` are calibrated standalone failure probabilities
  in [0, 1] for the supported entity and supporter. Require the same
  horizon, default definition, observation cutoff and calibration basis.
  Reject inverted support (`P(H) > P(L)`) for this ordered formulation.
  A separate symmetric model would require its own approval.
- `W` in `[0, 1]` is the default-dependence weight (`0` independent, `1`
  nested default events);
- `S` in [0, 1] is the proposed timely-support mixture weight. The output
  is the supported entity's failure probability. Report the joint event
  separately. No support must reproduce the standalone PD and full support
  the joint PD. Reject uncalibrated scores, ranks and relative-risk indices
  as probability inputs.

Accept scalar or `[low, mid, high]` range inputs for `W` and `S` so callers get
`min_uplift_notches`, `mid_uplift_notches` and `max_uplift_notches`. Map
continuous supported PDs onto an ordered rating scale only through
caller-supplied, strictly increasing positive PD anchors at that horizon.
Use proposed geometric thresholds `sqrt(p_k * p_{k+1})`, with an approved
tie rule. If anchors are absent, return PDs without notches. Support sequential
chaining (standalone -> affiliate support -> government support) with explicit
audit rows in `JdaSupportReport::to_table()`.

### Worked reference pin

- `P(L) = 0.01`, `P(H) = 0.001`, `W = 0.5`, `S = 0.6`:
  - `P(L ∩ H) = 0.5 * 0.001 + 0.5 * 0.01 * 0.001 = 0.0005050000`
  - `supported_pd = 0.4 * 0.01 + 0.6 * 0.000505 = 0.0043030000`
- Geometric-mean threshold between adjacent PD anchors `0.001` and
  `0.005`: `sqrt(0.001 * 0.005) = 0.0022360680`.

## G3.2 · Generic Liability-Waterfall / Loss-Given-Failure (LGF) and hybrid notching

**Deferred** until a caller asks for it. The
[delivery sequence](PRACTITIONER-CREDIT-2026-12-30.md#delivery-sequence) lists what starts first.

### Specification

Add `finstack-quant/models/src/credit/lgf.rs` computing resolution-perimeter
instrument notching from a caller-configured liability stack:

1. **Failure-date runoff transform:** Apply caller-supplied runoff fractions
   per liability/deposit class to produce `perimeter_assets` (in exact `Money`,
   single currency) and adjusted class volumes.
2. **Subordination and volume metrics:** For each ranked liability class `i`:
   - `subordination_share = junior_volume_i / perimeter_assets`
   - `sub_plus_volume_share = (junior_volume_i + class_volume_i) / perimeter_assets`
   - Express each as multiples of caller-supplied `asset_loss_rate` (`L_a > 0`),
     matching `s_i / L_a` and `(s_i + v_i) / L_a` into a caller-supplied 2D
     `(subordination_band, volume_band) -> notch_offset` grid.
3. **Priority-regime blend:** Accept multiple weighted ranking regimes (for
   example `de jure` at weight `p` and `de facto` at weight `1 - p`, weights
   summing to `1.0`) and report each regime's notch result alongside the
   probability-weighted rounded notch offset.
4. **Hybrid additional notching and ceilings:** Apply cumulative caller-defined
   feature rules (coupon-skip mechanics, non-viability/CET1 trigger distance,
   MDA buffer) and clamp final grades against caller-supplied local-currency /
   foreign-currency country ceilings.

### Worked reference pin

`perimeter_assets = USD 100`, `junior_volume = USD 10`, `class_volume = USD 15`,
`asset_loss_rate = 0.08`:

- `subordination_share = 0.10`, `sub_plus_volume_share = 0.25`
- Multiples of loss rate: `sub / L_a = 1.2500`, `(sub + vol) / L_a = 3.1250`.

## G3.3 · Corporate issuer-to-instrument notching bridge

### Specification

Add `scorecard_instrument_notching(report, recovery, spec)` bridging
[`ScorecardReport`](../../../finstack-quant/statements-analytics/src/extensions/scorecards/report.rs)
(anchor grade) and
[`RecoveryWaterfallReport`](../../../finstack-quant/statements-analytics/src/analysis/credit/recovery_waterfall.rs)
(per-tranche `recovery_fraction`, `rank` and structural subordination) via a
caller-supplied:

- Ordered recovery-fraction bands mapped to integer notch offsets. The
  caller supplies them, and there is no default table. Documentation and tests
  use bands that are clearly made up, such as `[0.50, 1.00] -> +1` and
  `[0.00, 0.50) -> -1`, so nobody mistakes them for an agency's scale;
- Optional max up/down notch cap and scale endpoint clamping.

Return an `InstrumentNotchingReport` with `to_table()` listing tranche id,
rank, recovery fraction, anchor grade, raw offset, capped offset and final
internal instrument grade.

## G3.4 · Post-reorg equity, rights offering and one-call LME waterfall

### Existing baseline

[`recovery_waterfall.rs`](../../../finstack-quant/statements-analytics/src/analysis/credit/recovery_waterfall.rs)
already identifies `is_fulcrum` tranches, `fulcrum_tranche_ids`,
`attachment_multiple`, `detachment_multiple`, `implied_creation_multiple` and
returns `structure: Option<RecoveryStructure>` ready for
[`lme_recovery`](../../../finstack-quant/models/src/credit/lme_recovery.rs).

### Specification

1. **`reorg_plan(recovery_case, spec)`:** Given one `RecoveryCaseResult`,
   `exit_ev`, `exit_debt`, optional `retained_cash`, optional
   `new_money_rights_offering` (`amount`, `discount_to_plan_equity`,
   `backstop_fee_fraction`) and optional `mip_dilution_fraction` in `[0, 1)`:
   - Compute pre-money plan equity `E_pre = exit_ev - exit_debt + retained_cash`
     (reject negative `E_pre` with explicit error or zero-equity flag);
   - Rights-offering new-investor equity share before MIP:
     `s_rights = C / ((1 - d) * E_pre + C)` (algebraically identical to
     `(C / (1 - d)) / (E_pre + C / (1 - d))`);
   - Post-MIP ownership shares scale all non-MIP slices by `(1 - mip)`;
   - Report per-class exit debt + cash + equity allocations, blended dollar and
     percent recovery, and implied exit EV/EBITDA creation multiple.
2. **`recovery_waterfall_with_lme(model, results, waterfall_spec, lme_steps)`:**
   Execute `recovery_waterfall` on a `RecoveryGroup`, apply `Vec<LmeStep>`
   (`DropDown`, `Uptier`, `NewDebt`, `DoubleDip`) via `lme_recovery` to every
   valuation case's `RecoveryStructure`, and emit base vs. post-LME recovery
   deltas in a single `LmeWaterfallReport` with optional
   `analyze_exchange_offer` bridge inputs.

### Worked reference pin (rights offering + MIP)

`E_pre = USD 300`, rights cash `C = USD 100`, discount `d = 0.20`,
`mip = 0.10`:

- Pre-MIP shares: rights `= 100 / (0.80 * 300 + 100) = 0.2941176471`, old
  fulcrum `= 0.7058823529`.
- Post-MIP shares: rights `= 0.2647058824`, old fulcrum `= 0.6352941176`,
  MIP `= 0.1000000000` (sum `= 1.0000000000`).

## G3.5 · Credit-cycle diagnostics and catastrophe exceedance helper

### Specification

1. **`credit_cycle_diagnostics(bonds, spec)` (Altman / Marks):**
   - **Distressed ratio:** share of universe by issuer count and by par face
     amount whose OAS exceeds a configurable decimal threshold (default
     `0.1000` = 1,000 bp).
   - **Spread decomposition:** for each bond/bucket with `oas`, `pd_annual`
     and `lgd`:

     $$
     \text{EDL} = \text{PD}_{\text{annual}} \cdot \text{LGD}, \qquad
     \text{LiquidityAndRiskPremium} = \text{OAS} - \text{EDL}.
     $$

     Also provide a hazard-implied variant `-ln(1 - pd_annual) * lgd`.
2. **`aggregate_exceedance_curve(curves, spec)`:** Combine independent
   peril-region Occurrence/Aggregate Exceedance Probability (OEP/AEP) tables
   via discrete loss-bin convolution (or seeded Monte Carlo when dependence is
   supplied via Gaussian/t-copula from `models`), returning exact 1-in-`N`
   return-period VaR and TVaR shocks suitable as direct inputs to `G2.3`
   `scorecard_stress_delta`.

### Worked reference pin

`OAS = 0.055` (550 bp), `PD = 0.03`, `LGD = 0.60` → `EDL = 0.018000` (180 bp),
`LiquidityAndRiskPremium = 0.037000` (370 bp).

## Binding, schema and verification checklist

- Register all new wire structs in `models` and `statements-analytics` schema
  generators; run `mise run gen-write && mise run gen-check`.
- Update [`parity_contract.toml`](../../../finstack-quant-py/parity_contract.toml),
  PyO3 wrappers (`.pyi` stubs) and WASM exports/JS facades in the same slice.
- Scoped verification:
  - `mise run rust-lint-crate -- finstack-quant-models`
  - `mise run rust-lint-crate -- finstack-quant-statements-analytics`
  - `mise run rust-test-crate -- finstack-quant-models`
  - `mise run rust-test-crate -- finstack-quant-statements-analytics`
  - `mise run python-build && mise run python-lint && mise run wasm-test && mise run wasm-lint`
