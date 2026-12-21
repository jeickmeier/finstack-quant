# Documentation site

The static site for finstack-quant: every example notebook as a searchable page
with its results, and the unified API reference (Rust, Python and WASM /
TypeScript). GitHub Pages publishes it from `master` and on each numbered release
(`https://jeickmeier.github.io/finstack-quant/`).

From the repository root:

```sh
mise run docs-site-install   # dependencies, notebook pages, references and API index
mise run docs-site-api       # full rustdoc JSON, WASM declarations and API JSON
mise run docs-site-build     # run the notebooks, build the API docs, export and check links
mise run docs-site-dev       # http://localhost:3000
```

`docs-site-install` works from a fresh clone. Notebook pages then show code without
results until `docs-site-build` runs them.

## Build

`mise run docs-site-build` is the publication entry point. It rebuilds the Python
extension (dev profile locally; release with `--release`, in CI, or with
`FQ_DOCS_SITE_RELEASE=1`), makes sure rustdoc JSON and WASM declarations exist, and
runs `gen/build_site.py`:

| Step | Writes |
| --- | --- |
| `build_references.py` | `public/references.html` from `docs/REFERENCES.md` |
| `build_notebooks.py` | `content/notebooks/` and `public/notebook-assets/` |
| `build_api_docs.py --require-complete` | `.build/api/` |
| `npm run build` | `out/` |
| `check_links.py` | nothing; fails on a broken link or fragment |

`.build/release.json` records the time and exit code of each step. The build is in
no other gate, so run it after changing a notebook, the index or the site.

## Notebook pages

[`index.toml`](../finstack-quant-py/examples/notebooks/index.toml) beside the
notebooks sets the levels and the reading order. `build_notebooks.py` runs each
notebook on a copy with the strict runner, where an error, a warning or `stderr`
output fails the build. It reuses a result while the notebook, the extension, the
Python sources, the data files the notebooks read and the runner are unchanged;
`--force` runs everything, and `--notebook <path>` runs one.

`notebook_page.py` then turns each notebook into an MDX page:

- Markdown cells are copied, with the characters MDX would read as code escaped.
  Write inline maths as `$...$`. A notebook path in backticks becomes a link.
- The first cell opens with the page title. A `**Desk question:**` line becomes the
  page description.
- A code cell tagged `setup` is collapsed. Its outputs stay visible.
- Text, HTML tables and PNG images are the only outputs a page can show.

Generated files are ignored by Git; notebooks are committed without outputs.

## Checks

```sh
uv run --no-sync pytest -W error docs-site/tests
npm --prefix docs-site run typecheck
```
