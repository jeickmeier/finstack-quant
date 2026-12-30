# Stage 11.5 · Official source catalogue and table layouts

Quant 0.11.0 development, D118. The [provider controls](../macro_econ/providers.rs)
use original synthetic data and the public byte reader. No vendor tables
are redistributed. File selection and digest verification precede layout
normalization. The output records the original file digest, selected
member and worksheet, applied layout and the supplied accounting metadata.

## Coverage by release

| Source and edition | Included years | Scope |
| --- | --- | --- |
| [OECD ICIO 2016 and 2018](https://www.cepal.org/sites/default/files/presentations/icio-global-inter-country-input-output-tables-oecd-2021.pdf#page=35) | 1995–2011 and 2005–2015 | Labelled tables |
| [OECD ICIO 2021 and 2023](https://www.oecd.org/content/dam/oecd/en/data/methods/oecd-statistics-and-data-outputs/OECD-Statistics-and-Data-Outputs.pdf#page=124) | 1995–2018 and 1995–2020 | Labelled tables |
| [WIOD 2013](https://www.rug.nl/ggdc/valuechain/wiod/wiod-2013-release?lang=en) | 1995–2011 | World tables in current prices |
| [EXIOBASE 3.8.2](https://zenodo.org/records/5589597) | 1995–2022 | Product and industry systems, acquisition only |
| [GLORIA 057](https://www.nature.com/articles/s41467-025-63383-5) | 1990–2027 | Acquisition only |

The catalogue describes these specific releases. Some late reference years
are nowcasts or projections. Each catalogue URL points to a provider page.
The caller obtains the original file under its applicable licence, supplies
its source and an independent lowercase SHA-256 pin, and retains its bytes.
The manifest identifies provider, edition, year and filename separately.
Passing the previous index preserves other entries. Matching acquisitions
reuse the existing record. A changed file or provenance requires explicit
replacement. Verification hashes the supplied bytes even on a cache hit.

The acquisition test uses ASCII `abc` and `hello` with no trailing newline.
The pins are independently reproducible with `printf abc | shasum -a 256`
and `printf hello | shasum -a 256`. Digests, size, names and reuse decisions
must match exactly. A digest mismatch fails before replacement.

## Independent layout controls

The common two-region case uses the stage 11.1–11.3 hand table in millions
of US dollars at basic prices. All numerical inputs and outputs in these
controls are integers or exact binary fractions. Exact comparison is appropriate.

- **ICIO.** Columns identify the producer ordering. Look up each supplier
  by the same region and activity key, so a row permutation has no effect.
  Exclude aggregate headings. Combine a separate net product tax row with
  reported value added for the primary input margin. For all four vintages
  the synthetic year 2010 case gives gross outputs 56, 44, 25 and 25.
  Combining CN1 and CN2 into CHN and MX1 and MX2 into MEX yields intermediate
  rows (20, 5) and (20, 0), destination sales (70, 5) and (10, 20), and
  primary inputs 60 and 45. A separate case uses a parent destination
  already present in the original headings. Check each original producer
  before grouping to reject offsetting discrepancies.
- **WIOD.** Four leading cells describe the industry code, description,
  country and industry ordinal. Header rows supply the purchaser country
  and ordinal. Sector numbers 1–35 identify producers. The control uses
  numeric or c-prefixed codes such as c37 for final demand. Exclude
  r60, preserve r69 as purchaser output and include r99 taxes, r61–r68
  and international transport margins in primary inputs. Retain c42 inventory changes. Normalize ROM to
  ROU on every axis, align permuted supplier rows and reject a conflicting
  heading year. The text control exercises the same decoded grid used by
  the workbook reader.

## Qualification limits

The [OECD release controls](official_io.md) include full-size publisher
layouts and a [2020 annual CSV](oecd_2020.md). The [WIOD controls](wiod.md)
cover all 17 annual workbooks. Use `inspect_io` for signed or unbalanced
amounts. It retains the observed flows, derives only missing margins and
reports each discrepancy. Inspect before merging subdivisions. The strict
`read_io` path requires balanced, nonnegative solver inputs. Numeric solvers
and host copies have separate limits. The [acquisition example](../../examples/README.md#acquire-a-pinned-input-output-file)
shows how to supply transport and cache the original bytes. The catalogue itself performs no network
requests and never stores restricted data in the repository.

## Native file and directory import

The [native example](../../examples/io_import.rs) accepts a pinned
`IoReadSpec` JSON file and one local file or directory. Leave `bytes` empty
so the selected document supplies them. For a ZIP, pin the entire archive.
Use an explicit file for ZIP, XLS, XLSX, WIOD and generic inputs. Pass the
same member or worksheet selection as for the public `read_io` API.
The example writes the full `IoReadFit` as JSON to standard output. Append
`--inspect` to emit `IoInspection` instead.

For an OECD CSV directory the example scans only the top level. It accepts
one regular CSV with the requested year as its only four-digit number after
an optional matching edition prefix such as `ICIO2023_`. It rejects ambiguous
names, duplicate matches, symlink paths and missing years. Limits are 1 MiB
for the request, 128 MiB for the document and 10,000 directory entries.
Use a stable directory whose contents you control.

Run this original single-sector example from the workspace root in a
POSIX shell. The SHA-256 covers the exact CSV with LF endings and a final
newline. The second CSV demonstrates that other years do not participate.

```sh
work=$(mktemp -d)
work=$(cd "$work" && pwd -P)
mkdir "$work/annual"
cat > "$work/annual/ICIO2023_2020.csv" <<'CSV'
,CAN_A,CAN_HFCE,OUT
CAN_A,2,3,5
VA,3,0,3
OUT,5,3,5
CSV
printf 'different vintage\n' > "$work/annual/2019.csv"
cat > "$work/request.json" <<'JSON'
{
  "bytes": [],
  "sha256": "a74edc78e66473c0cdc197d7d827985c3494c34501148aeff29be46173376ced",
  "format": "csv",
  "layout": {"oecd_icio": {"release": 2023, "merge_subdivisions": false}},
  "metadata": {
    "region": "CAN",
    "year": 2020,
    "unit": "million USD",
    "valuation": "basic prices",
    "source": "synthetic ICIO 2023 layout",
    "final_demand_label": "Households",
    "primary_input_label": "Value added"
  }
}
JSON
cargo run -q -p finstack-quant-econ --example io_import -- \
  "$work/request.json" "$work/annual"
```

The returned table has producer CAN/A, output 5 and value added 3.
To check duplicate rejection, run the following in the same shell.
The command must fail with `multiple annual CSV files for 2020` before
reading either candidate, even though their contents are identical.

```sh
cp "$work/annual/ICIO2023_2020.csv" "$work/annual/2020.csv"
cargo run -q -p finstack-quant-econ --example io_import -- \
  "$work/request.json" "$work/annual"
```
