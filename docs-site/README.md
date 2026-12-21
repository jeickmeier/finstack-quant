# Documentation site

The static site for finstack-quant: every example notebook as a searchable page
with its results, and the unified API reference (Rust, Python and WASM /
TypeScript). GitHub Pages publishes it from `master` and on each numbered release
(`https://jeickmeier.github.io/finstack-quant/`).

The site reads the engine: the notebooks, the `.pyi` stubs, rustdoc JSON and the
WASM declarations. Nothing under `finstack-quant/`, `finstack-quant-py/` or
`finstack-quant-wasm/` may name this directory
(`scripts/checks/check_docs_boundary.py`, run by the `docs-boundary` pre-commit
hook). Input that an engine test and the site both need lives in the engine tree.

## Run it locally

From the repository root:

```sh
mise run docs-site-install   # dependencies, notebook pages, references and API index
mise run docs-site-dev       # http://localhost:3000
mise run docs-site-api       # full rustdoc JSON, WASM declarations and API JSON
mise run docs-site-build     # run the notebooks, build the API docs, export and check links
```

`docs-site-install` works from a fresh clone. It writes the notebook pages from
source, so they show code without results until `docs-site-build` runs them.

## Notebook pages

The notebooks live in `finstack-quant-py/examples/notebooks/`.
[`index.toml`](../finstack-quant-py/examples/notebooks/index.toml) beside them
lists every notebook once, in levels and groups. It sets the reading order, the
site navigation and the previous / next links. A notebook missing from it is not
published.

`gen/build_notebooks.py` produces the pages:

1. It runs each notebook on a copy of the notebook tree with the strict runner
   (`run_all_notebooks.py`). An error, a warning or `stderr` output fails the
   build. Notebooks are committed without outputs; one saved with outputs is
   refused.
2. It caches each result in `.build/notebook-results.json` and reruns a notebook
   only when its fingerprint changes: the notebook, the built extension, the
   `finstack_quant` Python sources, `uv.lock`, the execution packages, the data
   files the notebooks read (`common.input_digest`), the runner and the build
   script.
3. `gen/notebook_page.py` turns each executed notebook into an MDX page at
   `/notebooks/<level>/<name>`, for example
   `/notebooks/01_foundations/core_types_and_money`.

On the page:

- The first cell opens with the `#` title. A `**Desk question:**` line becomes
  the page description.
- Markdown cells are copied, with the characters MDX would read as code escaped.
  Write inline maths as `$...$`. A notebook path in backticks becomes a link.
- A code cell tagged `setup` is collapsed in a `<details>` block whose summary is
  the cell's first comment line. Its outputs stay visible below it.
- Text, HTML tables and PNG images are the only outputs a page can show.
- Each page links to its notebook for download.

Pages go to `content/notebooks/`, outputs and notebooks to
`public/notebook-assets/`, and the navigation to `.build/notebook-index.json`.
All generated files are ignored by Git.

To rebuild one notebook, run it, then rewrite the pages (only stale notebooks
run again):

```sh
uv run --no-sync python docs-site/gen/build_notebooks.py --notebook 01_foundations/core_types_and_money.ipynb
uv run --no-sync python docs-site/gen/build_notebooks.py
```

`--force` runs every notebook; `--no-run` writes the pages from source without
outputs.

## Build

`mise run docs-site-build` is the publication entry point. It rebuilds the Python
extension (dev profile locally; release with `--release`, in CI, or with
`FQ_DOCS_SITE_RELEASE=1`), makes sure rustdoc JSON and WASM declarations exist, and
runs `gen/build_site.py`:

| Step | Writes |
| --- | --- |
| `build_references.py` | `public/references.html` from `docs/REFERENCES.md` |
| `build_notebooks.py` | notebook pages, assets and navigation |
| `build_api_docs.py --require-complete` | `.build/api/` |
| `npm run build` | `out/` |
| `check_links.py` | nothing; fails on a broken local link, asset or fragment |

`.build/release.json` records the time and exit code of each step. The build is
in no other gate, so run it after changing a notebook, the index or the site. To
check the links of an existing export alone:

```sh
uv run --no-sync python docs-site/gen/check_links.py
```

## Checks

```sh
uv run --no-sync pytest -W error docs-site/tests
npm --prefix docs-site run typecheck
```
