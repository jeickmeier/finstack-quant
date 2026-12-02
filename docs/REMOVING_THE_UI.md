# Removing the UI

`finstack-quant-ui` is the shadcn component registry. It renders
`finstack-quant-wasm` results and holds no financial logic. The Cargo
workspace has no dependency on it, and no file under `finstack-quant/`,
`finstack-quant-py/` or `finstack-quant-wasm/` reads it:
`scripts/check_ui_boundary.py` enforces that. Rust, Python, and WASM keep
building and testing after the package is gone, once the seams below are cut.

Do the steps in order. The generated-artifact manifest that `gen-check`
verifies lists files inside the UI tree, so deleting the directory first fails
that gate.

The analyst curriculum in `docs-site/` stays. Its checks under
`docs-site/gen/` and `docs-site/tests/` do not call the registry. The gallery, the registry guide pages, and the
`ui-sync` and `ui-docs-install` steps inside `docs-site-install` do.

The two inputs the registry shares with engine tests,
`finstack-quant/valuations/tests/instruments/pricing-cases.json` and
`pricing-market.json`, already live in the engine tree and stay there.

## Unhook generation

In `mise.toml`:

- Remove `npm --prefix finstack-quant-ui run generate` and
  `{ task = "ui-fixtures" }` from `[tasks.gen-write]`.

In `scripts/generation_digest.py`, remove every `finstack-quant-ui/...` path
and `docs-site/content/docs/registry/instruments.mdx` from `DEFAULT_PATHS`
and `DEFAULT_MANIFEST_PATHS`. That MDX file is written by
`finstack-quant-ui/scripts/catalogue-docs.mjs`.

Delete
`test_component_registry_generated_contracts_participate_in_drift_checks`
in `scripts/tests/test_generation_digest.py`. It asserts those UI paths
stay in the digest.

Rewrite the inventory after the path lists change and before the UI tree
is deleted:

```bash
uv run --no-sync python scripts/generation_digest.py --write-manifest
```

`scripts/generated-artifacts.txt` then drops the registry files. The
manifest paragraph in `scripts/README.md` describes the instrument JSON
examples and the WASM TypeScript declarations, so it stays accurate.

## Unhook the gates

In `mise.toml`:

- Remove `ui-check` from the `gen-check ::: ui-check ::: all-audit` stage of
  `[tasks.all]`, and the comment above it that explains the overlap.
- Remove `--lockfile=finstack-quant-ui/package-lock.json` from the OSV scan in
  `[tasks.all-audit]`.

In `scripts/slice_gate.py`:

- Remove the `finstack-quant-ui/` rule, and `ui-check` from `RUST_LIBRARY`,
  from the `finstack-quant-wasm/` and `docs-site/` rules and from `STAGES`,
  together with `WASM_PACKAGES` if nothing else uses it.
- Update `scripts/tests/test_slice_gate.py` to match.

`scripts/tests/test_check_loc.py` writes a sample generated file at a
`finstack-quant-ui/` path; any other path serves.

In `.github/workflows/checks.yml`, delete the `Test UI` job. In
`.github/workflows/build-artifacts.yml`, delete the `Registry export` job and
the header sentence that describes it. Drop the `Test UI` row, the fast-tier
mentions of the component-registry check, the `ui-check` sentence and the
Registry export bullet from `.github/workflows/README.md`.

## Unhook the repository-wide scan

`finstack-quant-py/tests/parity/test_zero_trace_invariants.py` scans the whole
repository for retired names. Remove `finstack-quant-ui` from `_SOURCE_DIRS`,
the `finstack-quant-ui/tests/models/options/cases.json` manifest entry and the
block that reads the gallery `data.json`. That file then names neither the
registry nor the docs site, so empty `ALLOWED` in
`scripts/check_ui_boundary.py` and adjust its test and its row in
`scripts/README.md`.

## Keep the analyst reader, drop the gallery

In `docs-site/package.json`, remove the `finstack-quant-ui` file
dependency, then refresh the lockfile without lifecycle scripts:

```bash
npm --prefix docs-site install --ignore-scripts --package-lock-only
```

In `mise.toml` `[tasks.docs-site-install]`, remove `"ui-sync"` from the
parallel group and the `{ task = "ui-docs-install" }` step.

Delete:

- `docs-site/content/docs/registry/`
- `docs-site/src/app/(gallery)/`
- `docs-site/src/components/registry-gallery/`
- `docs-site/src/components/registry-demo.tsx`
- `docs-site/components.json`

Then edit:

- `docs-site/src/lib/navigation.tsx`: remove the Component registry folder.
- `docs-site/src/app/(reader)/layout.tsx` and `docs-site/src/app/layout.tsx`:
  remove the `REGISTRY_ONLY` branches.
- `docs-site/src/app/(reader)/docs/[[...slug]]/page.tsx`: remove the
  `registry/workbench` full-width case.
- `docs-site/src/app/globals.css`: remove the `finstack/theme.css` import, the
  two `@source` lines for the installed components and the
  `.finstack-surface` exclusions.
- `docs-site/.gitignore`: remove the entries for the installed registry
  copies.
- `docs-site/README.md`: remove the `mise run ui-sync` prerequisite and
  the "Component registry development" section.

## Remove tasks

Delete the `[tasks.ui-*]` block in `mise.toml`, from `ui-sync` through
`ui-harness`, including the section header that introduces it.

## Delete the package

```bash
rm -rf finstack-quant-ui .agents/rules/ui
```

Update the remaining mentions:

- `README.md`: the tree entry for `finstack-quant-ui/` and the
  "UI components and docs site" section. Keep the `docs-site/` description
  for the analyst reader.
- `AGENTS.md`: the bullet about the UI native fixtures that `mise run gen-write`
  regenerates, and the registry half of the dependency-direction bullet.
- `ARCHITECTURE.md`: the registry rule under "Dependency direction" and the
  mention of the UI's generated files under "Bindings and generated artifacts".
- `scripts/README.md`: the rows for the `finstack-quant-ui/scripts/` checkers
  and generators.
- `.gitattributes`: the `finstack-quant-ui/` lines.
- `.github/dependabot.yml`: the `/finstack-quant-ui` directory.
- `sonar-project.properties`: the three rules keyed on `finstack-quant-ui/`
  paths.
- `docs/decisions/financial/`: twelve records link into
  `finstack-quant-ui/registry/` or `finstack-quant-ui/src/`; drop or repoint
  those links.
- `docs/decisions/project/0017-library-first-product.md` and `docs/README.md`:
  the references to this guide and to the UI contracts.

Search the tree for `finstack-quant-ui`, `ui-check` and `ui-docs-install`.
Pre-commit does not call the UI tasks.

## Check

```bash
uv run --no-sync pytest scripts/tests/test_generation_digest.py scripts/tests/test_slice_gate.py scripts/tests/test_check_ui_boundary.py -q
mise run gen-check
mise run all
```

`gen-check` verifies the manifest that used to list the registry's generated
files. `docs-site/tests` covers the analyst reader.
