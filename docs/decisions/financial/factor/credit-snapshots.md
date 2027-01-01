# FACTOR-017: Credit anchor and dated spread decomposition

**Decision status:** Accepted 2026-11-17.

**Implementation status:** Snapshot, period and table APIs validate the frozen model basis, issuer evidence, population changes and finite bp values.

**Validation status:** See the [2027-01-01 qualification results and limits](verification.md#verification-and-limits).

**Audit date:** 2026-11-05. **Source revision:** `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.

## Accepted decision

1. Use one shared weighted peel for calibration anchors and dated snapshots. Validate the model and preserve its operative folds. Known issuers use their calibrated tags and loadings. New issuers require explicitly authorized proxies with canonical tags, finite loadings, and recorded sources. Every contributing DTS issuer requires sourced positive duration and a finite positive duration-times-current-spread weight. Fail on missing required inputs. [Panel and clock](credit-panel.md) · [Credit matching](credit-matching.md) · [Bucket folds](credit-buckets.md).
2. Compare ordered snapshots on one frozen model basis. Require consistent loadings, tags, and folds for continuing issuers. Difference common issuer and bucket keys. Report issuer and bucket entries and exits explicitly and flag continuing buckets whose contributing membership changed.
3. Report spread decomposition in basis points. With equal weights and an unchanged generic factor, replacing a 120 bp peer with a 160 bp peer raises the bucket by 20 bp in a two-issuer example. The continuing issuer's adder falls by 20 bp and reconciles its unchanged spread.

## Current implementation and evidence

[Decomposition](../../../../finstack-quant/factor/src/credit/decomposition.rs)
shares the anchor peel, keeps calibrated rows and operative folds, and
checks explicit proxy sources, canonical tags, loadings and DTS inputs.
It rejects conflicting proxy instructions and mismatched continuing rows.
Periods retain common-key changes, issuer and bucket entries and exits,
and membership changes for continuing buckets.

The [snapshot controls](../../../../finstack-quant/factor/tests/factor/credit_decomposition.rs)
cover the 120 to 160 bp replacement above. For a known issuer at 100 bp
and an authorized proxy at 300 bp, equal durations and a 50 bp generic
give weights 1 to 3. The weighted residual is 200 bp and the adders
are −150 and +50 bp. Missing or nonpositive proxy durations and invalid
current weights fail. The [anchor case](credit-panel.md) retains an
independent same-date quote set separately from calibration.

The approved [table controls](../../../../finstack-quant/factor/src/credit/tables.rs)
use calibrated snapshots. With a 100 bp generic and two folded parents,
103 and 101 bp quotes give ordered leaf values of 3 and 1 bp. With an
empty hierarchy, moves to 105 and 100 bp preserve the empty bucket schema
and give adder changes of +2 and −1 bp. Invalid shapes and nonfinite
entries fail validation before publication. The [sovereign study](sovereign-study.md#independent-estimates-and-held-out-performance)
compares 1,008 frozen-model adder changes with independent R estimates
on a constant issuer population. The replacement case separately tests
population sensitivity.

## Historical audit

The following observations and test results describe earlier revisions
through December 2026. The current implementation and qualification status
appear above and in the [factor inventory](README.md).

**Historical implementation status:** Implemented; compared with the code on 2026-12-27. Snapshots validate the model, its folds, proxies and DTS weights, and period differences require one frozen model basis and report entries, exits and changed membership.

**Historical validation status:** Tests in the factor crate check a bucket membership change, reconstruction, anchor parity, proxy authority and conflicts, DTS weights, folds, and mismatched dates or model bases. They test the accepted rules, not the economic merit of the buckets.

### Observed choice and rationale

Use one shared single-observation peel for calibration anchors and dated observed-spread snapshots, then difference only keys present at both dates. This supplies a reconstructable spread attribution in bp; it does not itself price P&L.

### Input domain and conventions

Observed spreads/generic are finite decimal spreads in (-0.5,2), converted to bp. Known model issuer tags/betas are authoritative; absent observed model issuers are skipped. A new observed issuer requires an authorized proxy with a named source, tags and loadings. Snapshot date is supplied by the caller and is not constrained to the calibration window.

### Algorithm stages

1. Validate the current model and take its canonical identity as the snapshot basis. Resolve each observed issuer from the model's table or an authorized proxy, and require complete hierarchy paths on declared factors. A proxy for a known issuer is ignored.
2. Set residual r_i=s_i-beta_pc_i*g. At each level exclude folded issuer/level pairs and compute weighted mean residual by bucket. Equal uses weight 1; DTS uses model duration times current spread for known issuers.
3. Under DTS weighting, fail when an observed issuer, known or proxied, has no positive duration or no positive weight. There is no fallback to an equal mean.
4. Subtract beta_level times the bucket value from each active residual. Output current bucket values and final issuer adders; absent buckets are omitted, not zero-filled. Calibration anchors use the same kernel with calibrated weights/folds.
5. `decompose_period` requires from<=to, two valid snapshots of one model basis, unchanged metadata for continuing issuers and identical level count/index/dimension. It subtracts generic values and intersection bucket/issuer keys, and lists the issuers and buckets that entered or left and the buckets whose members changed.
6. The snapshot and period JSON loaders validate their values and structure, and `decompose_period` validates both snapshots again. Direct serde and public struct construction do not validate by themselves.

### Selection and controls

Fold-up behavior is recovered from `diagnostics.fold_ups`. The stored anchor state is not the source of current bucket values; observations are re-peeled. Model validation requires each fold record and zero loading to agree. A proxy has no fold record, so its zero loading marks that level as folded. Period changes use fixed supplied snapshots; there is no automatic model-roll or taxonomy reconciliation.

### Limitations, failures, and fallbacks

A snapshot covers only the issuers observed on its date. A model issuer without an observation is absent from the result, so its absence shows up as an exit in the next period difference.

### Alternatives and tradeoffs

A frozen-anchor attribution or an equal-only new-issuer policy would change meanings. Requiring exact key equality would prevent silent omissions but reject legitimate evolving universes.

### Implementation and evidence

- [src/credit/decomposition.rs](../../../../finstack-quant/factor/src/credit/decomposition.rs) — inspected implementation.
- [src/credit/peel.rs](../../../../finstack-quant/factor/src/credit/peel.rs) — inspected implementation.
- [src/credit/calibration/assemble.rs](../../../../finstack-quant/factor/src/credit/calibration/assemble.rs) — inspected implementation.

[tests/factor/credit_peel_parity.rs](../../../../finstack-quant/factor/tests/factor/credit_peel_parity.rs) was inspected: anchor and snapshot agree on a single-level example because they share the peel kernel; this is integration consistency, not an independent formula oracle. [tests/factor/credit_decomposition.rs](../../../../finstack-quant/factor/tests/factor/credit_decomposition.rs) locates reconstruction, folded-issuer, unknown-issuer, proxy, DTS and period-shape checks. Reconstruction algebra establishes conservation, not the economic merit of the bucket construction.
