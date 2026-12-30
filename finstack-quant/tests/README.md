# finstack-quant integration tests

The umbrella crate combines the domain crates’ JSON Schema registries in
[`../src/schema.rs`](../src/schema.rs). These integration tests exercise
contracts that need the complete workspace registry.

## Layout

| File | Covers |
|------|--------|
| [`umbrella/main.rs`](umbrella/main.rs) | Entry point for the `umbrella` integration target |
| [`umbrella/schema_projection.rs`](umbrella/schema_projection.rs) | Whole-corpus properties of the compact schema view |

Per-pass projection behaviour (single-document rewriting, budget arithmetic,
handle substitution) is unit-tested inside `finstack_quant_core::schema`. These
tests assert only the properties that emerge once every domain registry is
merged. `finstack_quant::schema::domains()` lists the published families.
The models index contains both `factor_model` and `models`. The latter
combines artifacts from the models and factor crates. A registry unit test
compares all registered IDs and paths against the checked-in schema indexes.

## What `schema_projection.rs` asserts

The compact view retains the canonical ID for reference resolution. Each
view carries the compact label, original examples and required fields.
The corpus check compiles a fresh offline validator for each canonical artifact
and verifies that every artifact provides at least one valid example.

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
