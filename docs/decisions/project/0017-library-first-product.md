# ADR 0017: Reusable computation library with optional presentation

**Status:** Accepted

**Decision date:** 2026-11-04

**Amended:** 2026-12-11. The component registry (`finstack-quant-ui`) was
removed. The repository no longer ships display components; the capability
this record preserves is presenting results through the WASM package's types
and codec without loading WASM.

**Category:** Project policy

## Decision

Financial computation remains usable independently of the documentation site
or a particular application. User interfaces are consumers of the engine and
live outside this repository. Introducing a mandatory hosted service, account, or
application dependency requires an explicit product decision.

Preserve the ability to present supplied financial results without loading
WASM or requiring a computation provider: the WASM package's
schema-generated types and JSON codec import without the WebAssembly module.
An application that calculates in the browser loads WASM for that capability.

A hosted application may be built around Finstack within an authorized
project; the computation library remains independently usable.

## Rationale

Rust services, Python notebooks, and browser or Node consumers use the engine
in different environments. A presentation-layer convenience must not become a
mandatory dependency of financial computation or force consumers into a
particular application.

## Examples

| Change or use | Treatment |
| --- | --- |
| Use Rust or Python valuation functions without installing the UI | Required supported use. |
| Render server-priced results in an application's own components, using the WASM package's types and codec without loading WASM | Required supported use. |
| Load WASM in an application that computes in the browser | Appropriate for that computational capability. |
| Make a pricing API depend on demo-application assets | Violates the boundary. |
| Build a hosted application around the library | Allowed within an authorized project; retain independent library use. |
| Require an online account before local calculations work | Requires an explicit product decision. |

## Enforcement

- Use headless library checks and clean consumer-package tests to detect
  dependencies on UI or documentation application infrastructure.
- `scripts/checks/check_docs_boundary.py` fails when a file under `finstack-quant/`,
  `finstack-quant-py/` or `finstack-quant-wasm/` names `docs-site`, so no
  engine or binding test reads a docs-site file.
- `mise run wasm-consumer-check` installs the packed npm tarball into a fresh
  project and imports the facade and the codec, to protect consumption of the
  contract layer without the repository.
- Keep presentation and application conveniences out of mandatory engine
  dependencies, consistent with [ADR 0001](../architecture/0001-rust-owned-financial-behavior.md)
  and [ADR 0002](../architecture/0002-crate-boundaries.md).

## Implementation notes and references

The [root README](../../../README.md) describes library and binding consumers.
The [WASM package README](../../../finstack-quant-wasm/README.md) describes the
contract layer an application presents results through: schema-generated
types, the schema-checking JSON codec and the bundled schema profile.

This record protects the product boundary. It does not claim that every
consumer configuration or removal path has been tested by this documentation
change.
