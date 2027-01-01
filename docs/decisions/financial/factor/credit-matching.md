# FACTOR-004: Credit issuer matching and hierarchy factor identifiers

**Decision status:** Accepted 2026-11-17 for exact issuer selection, explicit proxies and canonical credit factor identity.

**Implementation status:** Credit matching checks qualified issuer rows, explicit proxy authority, signed loadings and declared hierarchy paths.

**Validation status:** See the [2027-01-01 qualification results and limits](verification.md#verification-and-limits).

**Audit date:** 2026-11-05. **Source revision:** `7e82fd03ad98346727769e88dd5ac5d84b56e9fc`.

## Accepted decision

1. Bind each credit dependency to its exact qualified issuer ID and use the calibrated row for a known issuer. Require a unique row, finite signed betas, and tags and beta-vector dimensions matching the admitted hierarchy. Emit the generic factor followed by nonzero hierarchy loadings in model order. Retain evidence distinguishing a zero loading from a folded level.
2. Require explicit authorization for an unknown-issuer proxy. Without a permitted proxy, return a typed unmatched outcome. Strict fails required coverage and Warn reports it as incomplete. A permitted proxy names declared factors, supplies finite loadings and records its source. Runtime tags alone confer no loading. Preserve the exact calibrated row requirement where an attribution contract requires it. [Portfolio coverage](../portfolio-attribution/12-factor-assignment-and-credit-exposures.md#accepted-decision-for-checked-factor-assignment-and-credit-exposures) · [Credit attribution](../attribution/11-credit-factor-hierarchy.md#accepted-decision-for-checked-credit-hierarchy-and-spread-replay-allocation).
3. Use one checked bucket identity across calibration, matching and snapshots. Validate the full dimension and value paths against the declared hierarchy. Reject blank or ambiguous path segments and reserved delimiters within segments, including `.` and `::`. Require every emitted factor to exist on the declared covariance axis.

## Current implementation and evidence

[Issuer matching](../../../../finstack-quant/factor/src/matching/credit.rs) checks calibrated and proxy rows against the hierarchy. It records proxy provenance and distinguishes folded levels from zero betas. Runtime tags alone cannot grant proxy authority.
[Bucket identities](../../../../finstack-quant/factor/src/credit/factor_id.rs) validate level, dimension and value paths and reject ambiguous segments. [Rulebook admission](../../../../finstack-quant/factor/src/matching/config.rs) checks emitted factors against the declared universe.

In the [proxy control](../../../../finstack-quant/factor/src/matching/tests/credit.rs), the desk authorizes issuer NEW with generic loading 0.5 and level loadings [0, −0.4, 1.25]. The folded first level leaves the signed sequence [0.5, −0.4, 1.25]. The second entry belongs to `credit::level1::Rating.Region::IG.EU`. Removing the authorization source invalidates the row.
`runtime_tags_cannot_authorize_a_proxy_or_override_an_exact_row` checks calibrated-row precedence. `checked_credit_dispatch_stops_unauthorized_cascade_and_keeps_zero_loading` covers the distinct no-authority and zero-loading outcomes.

The [stress controls](../../../../finstack-quant/portfolio/src/factor_model/model/tests.rs) reject missing credit routing in both stress operations while Warn preserves the original unmatched assignment. With one rated proxy and one calibrated bond, generic loadings of 0 and 1 leave the proxy unchanged. Unit rating loadings give both positions the same USD −4,809.8206437877 change for a +10 bp shock. The [Python](../../../../finstack-quant-py/tests/test_credit_factor_model_bindings.py) and [WASM](../../../../finstack-quant-wasm/tests/facade/models_handles.test.mjs) cases exercise a convertible with and without explicit authorization.

## Historical audit

The observations, test results and open issues below describe the earlier audit. The current implementation and qualification status appear above.

**Historical implementation status:** Calibrated-row lookup and ordered hierarchy emissions are implemented. Explicit proxy admission, canonical path validation and full declared-universe checks remain pending.

**Historical validation status:** All 16 focused credit-matching tests passed on 2026-11-17 against current behavior. The accepted proxy rules, canonical identities and downstream coverage still need qualification.

### Observed choice and rationale

Map a credit dependency to a generic factor plus nonzero hierarchy betas. Known issuer rows take precedence over runtime attributes. Unknown issuers can use unit-beta runtime tags; generated calibration configs require an issuer-ID attribute.

### Input domain and conventions

Only dependencies matching Credit are handled after the configured dependency filter. Issuer identity comes from `credit::issuer_id`; runtime hierarchy tags come from `credit::<dimension_key>`. Built-in keys are lower-case rating/region/sector; custom keys are literal. A bucket ID is `credit::level{k}::{dimension_path}::{value_path}`, with dot-separated prefixes and the generic ID `credit::generic`.

### Algorithm stages

1. Sort issuer rows lexically and binary-search the issuer attribute. If `require_issuer_id` is set, an absent issuer attribute is an error; an unknown supplied ID can still enter the runtime-tag path.
2. For a known issuer, require the beta-level count to match the hierarchy and every hierarchy tag to exist. Emit the generic beta even if zero; emit only nonzero level betas with cached bucket IDs. Runtime tag overrides are ignored.
3. For an unknown issuer, start with generic beta 1. If no hierarchy tag is supplied, return generic-only. If any is supplied, require all hierarchy dimensions and reject dot-containing values; emit all corresponding level factors at beta 1.
4. Enumerate known nonzero level factors plus generic, deduplicated/sorted. Dynamic unknown-issuer buckets are not part of that static enumeration.
5. The public parser extracts level index and value path but does not verify the dimension path against a hierarchy.

### Selection and controls

Ad hoc `CreditHierarchicalConfig` defaults `require_issuer_id=false`; the calibrator sets true. Zero level betas denote folded levels and do not invent undeclared factor IDs. Shape and missing-tag failures propagate through cascades rather than trigger broad fallback.

### Limitations, failures, and fallbacks

Standalone matcher construction does not validate finite betas, duplicate issuer rows, dotted tags in known rows, or hierarchy uniqueness; callers must establish the intended validated config. Runtime unknown-issuer IDs can emit factors outside the static enumeration, leaving downstream universe handling material. Required issuer identity is not a requirement that the issuer already be calibrated.

### Alternatives and tradeoffs

Explicit proxy selection supports controlled onboarding into the declared factor basis. Calibrated rows retain priority and proxy provenance identifies where input coverage depends on an elected substitute.

### Implementation and evidence

- [src/matching/credit.rs](../../../../finstack-quant/factor/src/matching/credit.rs) — inspected implementation.
- [src/credit/factor_id.rs](../../../../finstack-quant/factor/src/credit/factor_id.rs) — inspected implementation.
- [src/credit/hierarchy/spec.rs](../../../../finstack-quant/factor/src/credit/hierarchy/spec.rs) — inspected implementation.

[src/matching/credit.rs](../../../../finstack-quant/factor/src/matching/credit.rs) includes known/unknown issuer, beta-shape, missing-tag, folded-level and ID-stability checks. [src/config.rs](../../../../finstack-quant/factor/src/config.rs) supplies duplicate-row/universe checks. These establish branching semantics; they do not establish held-out issuer accuracy for unit betas.

## Follow-up tracking

Implementation reconciliation and qualification are tracked in the
[scope follow-ups](../FOLLOW_UPS.md#factor-models).
