# finstack-quant integration tests

The umbrella crate combines the domain crates’ JSON Schema registries in
[`../src/schema.rs`](../src/schema.rs). These integration tests exercise
contracts that need the complete workspace registry.

## Layout

| File | Covers |
|------|--------|
| [`umbrella/main.rs`](umbrella/main.rs) | Entry point for the `umbrella` integration target |
| [`umbrella/schema_projection.rs`](umbrella/schema_projection.rs) | Whole-corpus properties of the LLM schema projection |

Per-pass projection behaviour (single-document rewriting, budget arithmetic,
handle substitution) is unit-tested inside `finstack_quant_core::schema`. These
tests assert only the properties that emerge once every domain registry is
merged. `finstack_quant::schema::domains()` lists the published families.
The models index contains both `factor_model` and `models`. The latter
combines artifacts from the models and factor crates. A registry unit test
compares all registered IDs and paths against the checked-in schema indexes.

## What `schema_projection.rs` asserts

The projection tests exercise the public `canonical` and `llm` profiles.
The example check compiles a fresh validator for each artifact, sharing
only the documents and resources reachable through its references.

- **Self-containment.** Published artifacts reference each other by absolute
  `$id` on a host that does not resolve. Projection must leave zero non-fragment
  `$ref`s across the whole corpus.
- **Determinism.** Projecting the same artifact twice yields identical JSON.
- **Union collapse.** The `Currency` union of 159 `const` branches, which is
  inlined wherever `Money` appears, must become a flat `enum` more than 4x
  smaller while keeping every ISO code.
- **Handle substitution.** An oversized reference (the instrument union reached
  from `portfolio_materialization.schema.json`) must be replaced by a
  `RESOLVES_FROM_KEYWORD` handle rather than inlined.
- **Not a validator.** A payload the canonical artifact accepts must be
  *rejected* by its projection. This is deliberate: the projection is both
  stricter and looser than the runtime contract, and a caller that reached for
  it as a schema would silently mis-validate.
- **Still JSON Schema.** Every projected artifact must compile under
  `jsonschema::validator_for`. An array-form `items` once broke this.
- **Inline budget boundary.** `DEFAULT_MAX_INLINE_BYTES` is a boundary in the
  corpus, not a tuning knob: `money`, `currency`, `day_count`, `date`,
  `decimal` and `tenor` must sit below it; `instrument_pricing_overrides` and
  `metric_pricing_overrides` must sit above it.
- **Both sides of that boundary on one artifact.** A projected `fx_forward`
  must keep `Currency` inline as a flat `enum` (a payload author needs the codes
  in front of them) while `InstrumentPricingOverrides` survives only as a
  `RESOLVES_FROM_KEYWORD` handle with no `properties`, and the whole document
  must stay under 24 KB.
- **Examples.** Every published artifact must carry at least one `examples`
  entry, and every example must validate against its own artifact.

## Running

All tests in this target run in the slow suite (`mise run rust-test --slow`).
To run the projection tests alone, use the following command.

```bash
mise run rust-test-integration -- finstack-quant umbrella --slow
```

The doc tests on `finstack_quant::schema` run under `mise run rust-test --doctest`.

Schema artifacts themselves are generated from Rust types and checked for drift
by `mise run gen-check` (regenerate with `mise run gen-write`);
`mise run gen-check` wraps both plus an idempotency digest.

## See also

- [`../src/schema.rs`](../src/schema.rs) — the registry, the `$ref` resolver,
  and the union-drilling validator these tests exercise
- [`../../docs/CONTRACTS.md`](../../docs/CONTRACTS.md) — what the published
  schema contracts guarantee
- [`../../INVARIANTS.md`](../../INVARIANTS.md) — determinism, currency-safety
  and serde-stability invariants
- [`../../.agents/rules/rust/testing-standards.md`](../../.agents/rules/rust/testing-standards.md)
  — workspace testing conventions
