# Input-output file controls

Stage 11.5 · D118 and E009 file adapters, X004 and X005 · 2026-12-29 · Econ 0.11.0

The Rust reader takes the complete file as bytes on every host. No filesystem
extraction, download, macro execution or formula evaluation is involved.
The [production tests](../macro_econ/io_reader.rs) supply an independent
SHA-256 pin for the original bytes, including an outer ZIP when present.
The source layout, member, worksheet, digest and metadata accompany the
regional table. The national view preserves producer order and sums the
final-use columns. The reader subtracts
intermediate and final sales from output for `sales_rounding`, and purchases
and primary inputs from output for `purchase_rounding`. Both are in the source unit. Source imbalances outside
the accounting tolerance fail validation.

## Independent control

A and B each have one industry and one final-use category. Rows supply
intermediate and final sales in the same monetary unit at basic prices.

| Supplier | A production | B production | A final | B final | Output |
| --- | ---: | ---: | ---: | ---: | ---: |
| A | 20 | 5 | 70 | 5 | 100 |
| B | 20 | 0 | 10 | 20 | 50 |
| Value added | 60 | 45 | | | |

Final sales are 75 and 30. Column purchases are 40 and 5. Subtracting
these purchases from output gives primary inputs of 60 and 45. These
integer amounts are exactly representable, so the expected rounding
residual is zero. Numeric controls use exact equality.

The offline [fixture writer](io_reader.py) takes no input from the reader.
Run it in an empty working directory with CPython 3.14.9 and XlsxWriter
3.2.9. The worksheet named Data is at zero-based position 1. Its occupied
rectangle is B3:E4. The legacy file uses a 512-byte compound sector and
a 4 KiB Workbook stream, authored from the Microsoft
[CFB layout](https://learn.microsoft.com/en-us/openspecs/windows_protocols/ms-cfb/53989ce4-7b05-4f8d-829b-d08d6148375b)
and [BIFF8 records](https://learn.microsoft.com/en-us/openspecs/office_file_formats/ms-xls/6fba0383-0d7a-4c7a-afe9-642ff70cbd36).
The Notes sheet of the XLSX file contains text at C4. The strict reader
rejects that generic field. Explicit substitution records row 4, column
3 and the original text. Only nonnumeric or absent generic worksheet
cells can be replaced. Numeric infinities and NaNs remain invalid.

```sh
writer="$PWD/finstack-quant/econ/tests/reference/io_reader.py"
work=$(mktemp -d)
(cd "$work" && uv run --no-project --with xlsxwriter==3.2.9 python "$writer")
```

| Source | SHA-256 |
| --- | --- |
| LF CSV | `ef76a79f7d8ff3cd7f053a92ec0438e38f78a5a02e837e0e9846fa042b1d7c25` |
| `io_reader.zip`, member `2020.csv` | `394d9294a648c0dbc7ad12b7633ba2f8788e7e62663a968e7fd38309c164591d` |
| `io_reader.xlsx` | `6fe840d72561e825384b7232d5d4d93cc605705eb34addea08870b07ec9844d9` |
| `io_reader.xls` | `44538fa5d21b23eb62fa142f1783b7511649841d4514988ffde35b1c6c1aea46` |
| `io_reader_conflict.zip` | `a206d81f2335177c25c595634d284ffa0d068103195b18ee6eeae6cc8f20cdd5` |
| `io_reader_oversize.zip` | `1ff925768aa4a5cd131c0dbd282c37d7ab794de3ee1b3bfc112633bc8186c706` |
| `io_reader_understated.zip` | `0425f204735088b3614686f7c4bf5659e850e91f7aae15918846738d36c61476` |
| `io_reader_unsafe.zip` | `c6f0ac5196ea89aff902039275cbe6ccc0457aba6eef9d31a4588d34c9cfd9c3` |
| `io_reader_year.zip` | `69c82ce13892de6047b477f05d015ce43ba3fe91682707f68b1019c21b83a64b` |
| `io_reader_years.zip` | `0487eee414f8e0d0ed9b7c933d889e30532f0dfad09ab1d62859109d2cede2a9` |

The annual ZIP cases distinguish ICIO release 2023 from reference years
2019 and 2020. An exact member can resolve a duplicate year. An explicit
name still fails if its year conflicts with the requested observation or
its directory. The three invalid ZIP fixtures exercise an unsafe path, an inflated
size declaration and an understated size on an unselected member.
Fixture regeneration in a separate directory reproduced all nine binaries
byte for byte. Other controls exercise wrong hashes, missing and ambiguous
selections, malformed shapes and contradictory flows.

## Reader qualification

The locked CSV reader is csv 1.4.0 (MIT or Unlicense). ZIP 9.10.1 and
calamine 0.41.0 use MIT terms. The latter uses cfb 0.17.0 (MIT) for legacy
workbooks. ZIP and calamine disable default features. ZIP enables deflate.
SHA-256 comes from workspace sha2. The earlier cached ZIP 8.6.0 was
excluded after an advisory check. These readers have no external program
or network requirement.

* Outer files and individual members are limited to 128 MiB. The expansion
  budget is 256 MiB across the outer ZIP and internal XLSX archive, including
  unselected members. The reader validates local and central headers,
  rejects overlapping entries, duplicate or unsafe paths, symlinks, encryption,
  split archives and ZIP64. A streaming read checks each actual length
  against the declaration with a one-byte excess probe. There may be at
  most 2,048 archive entries.
* Delimited files use UTF-8 with an optional BOM. CSV and TSV accept quoted
  fields with doubled quotes on one physical line. Whitespace text collapses
  separators. The maximum physical text record is 4 MiB. The reader allows
  200,000 rows, 65,536 fields per row and 6,000,000 fields in total for generic
  and workbook grids. Annual OECD CSV and TSV files index row positions,
  retain only headers and supplier keys and decode numeric rows on demand.
  The indexed limit is 18,000,000 fields.
* XLSX uses the calamine cell iterator and checks the occupied rectangle
  before allocating a dense matrix. The XLS reader uses the calamine
  workbook-wide 6,000,000-cell cap, including formula ranges and interior
  blanks on other sheets. Sheet choice is mandatory when ambiguous. At
  most 1,024 names and 100,000 explicitly requested substitutions are
  accepted. Workbooks use stored values. Formula caches and provider
  data quality remain the publisher's responsibility.
* File limits are independent of numerical solver capacity. Very large
  provider releases can exceed the file or solver budgets. The fixtures
  contain no licensed provider data. See the [annual verification](providers.md#qualification-limits).

## WASM measurements

The generated development web package on 2026-12-29 loaded in Node.
ZIP, XLSX and XLS returned the indicated hashes, transaction matrix and
value added. The three invalid archives produced validation failures
for an unsafe path, declared expansion and understated size respectively.

| Whole development WASM | Bytes | Bytes compressed with `gzip -n -1` |
| --- | ---: | ---: |
| Before the stage 11 build | 209,094,784 | 44,272,023 |
| Integrated stage 11 build | 212,154,759 | 45,121,133 |

The 849,110-byte compressed increase includes the entire stage. The
integrated WASM SHA-256 was
`3c4cb05403c8ce14689d0052f10795909913024ed2769a7223481aaf74086115`.
For a narrower estimate, match its function names to their Code-section
body lengths, offset by 116 imported functions. Count a body once if
its name contains the Econ `macro_econ::io_reader` module or a crate
identifier for calamine, cfb, zip, csv, csv_core, quick_xml, zlib_rs,
flate2, encoding_rs or crc32fast. Require the Rust crate's bracketed
16-digit hex suffix to exclude unrelated iterator names. This yields
802 bodies with a combined 607,655 uncompressed bytes. Shared generic
code may be included, while inlined code, data sections and metadata
may be missed. These measurements apply to the development artifact.
No isolated release-build size estimate is claimed.

## Archive year selection

The additional synthetic ICIO archives contain one US sector, one unit
of intermediate sales and two units of household demand. Gross output
is three. `io_reader_year.zip` identifies release 2023 and reference
year 2019. Both automatic and explicit selection must reject a request
for 2020. `io_reader_years.zip` contains an edition-only filename,
one 2019 member and two 2020 members. The latter require an exact
choice. `io_reader_conflict.zip` places the 2019 file in a 2020 folder.
A member cannot resolve contradictory reference years in its own path.
