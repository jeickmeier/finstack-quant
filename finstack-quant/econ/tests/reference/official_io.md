# OECD ICIO · provider evidence

Reviewed 29 December 2026 for stage 11.5. The [annual 2020 check](oecd_2020.md)
covers observed monetary values in a public copy of the regular 2023 release.
This page records the OECD layout workbooks and separate full-size controls
with synthetic amounts. The [small Rust tests](../macro_econ/providers.rs)
use original tables. No OECD workbook or annual table is bundled.

## Acquisition and provenance

OECD, [Inter-Country Input-Output tables](https://www.oecd.org/en/data/datasets/inter-country-input-output-tables.html),
2018, 2021 and 2023 editions. Under **Earlier releases** each edition links
its CSV guide. We downloaded the four original XLSX guides below. The
SHA-256 pins identify the bytes reviewed here. They were computed locally
and checked with both `shasum` and Python's `hashlib`.

| Edition and guide | Bytes | SHA-256 |
| --- | ---: | --- |
| [2018](https://webfs-sti.oecd.org/files/STI-PIE/ICIO/2018/ICIO2018_ReadMe_csv.xlsx) | 199064 | `26f6c92a832febbcc724cda13a5e3a6b6b65d5216c769259efa4535cee735ea3` |
| [2021](https://webfs-sti.oecd.org/files/STI-PIE/ICIO/2021/ICIO2021_ReadMe_csv.xlsx) | 290771 | `7b314dc82698b05fc977fe4317556cebd2a483a8bb9a3fade4d13238d86f2730` |
| [2023 regular](https://webfs-sti.oecd.org/files/STI-PIE/ICIO/2023/ReadMe_ICIO_small.xlsx) | 281536 | `04a5632604d4f4349d4d15547034cef9c1bfcddc4ff58af84ebb176044b50d7c` |
| [2023 extended](https://webfs-sti.oecd.org/files/STI-PIE/ICIO/2023/ReadMe_ICIO_extended.xlsx) | 317132 | `8626bf564d9dfc50a3ca46cb69fe7e63e1ec3f68856f4ede48c48c33df70f616` |

The data host challenged or timed out on requests for the 2018 annual
ZIPs, the 2021 archive for 2015–2018 and both 2023 archives for 2016–2020.
The Julia registry's legacy 2016 URL for 2011 returned HTTP 403.
These attempts establish no archive digest, member name or equivalence
between the publisher's archive and any mirror. The
[OECD terms, section 3](https://www.oecd.org/en/about/terms-conditions.html)
and file-specific notices govern reuse. Keep the downloaded files and
derived copies outside the repository and attribute OECD in any permitted use.

## Published layout checks

Each workbook's `Structure` sheet reports current million USD. Output and
value added are at basic prices. Column C of `RowItems` and `ColItems`,
selected by numeric item IDs in column B, gives the CSV codes. This matters
for the regular 2023 guide, where some descriptive country cells in column D
do not match the final-use codes. The codes are unique within each axis.
The production headings match in order on both axes. The table below
excludes the CSV header and leftmost label column.

| Edition | Data rows × columns | Production blocks | First and last producers | Destination uses |
| --- | ---: | ---: | --- | ---: |
| 2018 | 2551 × 2875 | 69 × 36 | `AUS_01T03` … `CN2_97T98` | 65 × 6 |
| 2021 | 3264 × 3598 | 71 × 45 | `AUS_D01T02` … `CN2_D97T98` | 67 × 6 |
| 2023 regular | 3468 × 3928 | 77 × 45 | `ARG_A01_02` … `ROW_T` | 77 × 6 |
| 2023 extended | 3648 × 4108 | 81 × 45 | `ARG_A01_02` … `CN2_T` | 77 × 6 |

All 3,468 row labels and 3,928 column labels in the
[2020 replication copy](oecd_2020.md) matched the regular 2023 guide
exactly and in order, including taxes, value added and output. The
comparison excluded only the top-left `V1` field.

- **2018 and 2021.** The rows after production contain 65 and 67
  country-specific product taxes less subsidies respectively, from
  `AUS_TAXSUB` to `ROW_TAXSUB`, followed by `VALU` and `OUTPUT`.
  The last column is `TOTAL`. The 2018 `Structure` sheet mentions
  69 destinations in its final demand description. The enumerated
  `ColItems` instead contains 390 uses across 65 destinations.
- **2023.** Both grids end with `TLS`, `VA` and `OUT` rows and an
  `OUT` column. The six uses in order are `HFCE`, `NPISH`, `GGFC`,
  `GFCF`, `INVNT` and `DPABR`. The 2021 guide uses these same codes.
  The 2018 guide ends with `P33` in place of `DPABR`.
- **Subdivision handling.** The 2018, 2021 and extended 2023 lists
  include CHN and MEX alongside CN1/CN2 and MX1/MX2. China separates
  processing from other activities and Mexico distinguishes global
  manufacturing. Final demand uses the parent destinations.
  [OECD 2023 methodology, figure 5.6 and section 5](https://www.oecd.org/content/dam/oecd/en/publications/reports/2023/11/development-of-the-oecd-inter-country-input-output-database-2023_3fa45b4c/5a5d0665-en.pdf#page=41)
  illustrates split and unsplit industries in one economy. The headings
  alone cannot establish which parent cells contain zero, an independent
  flow or a subtotal. The controls below assign no activity to parent
  production rows whose children are active.
- **2016.** [OECD's description of this edition, slide 40](https://www.iioa.org/conferences/25th/download/Wyckoff_IIOA_20June2017_final.pdf#page=40)
  shows 71 production blocks with 34 industries, a primary row including
  net intermediate taxes and a `DISC` column for unspecified export
  partners. The [exvatools extractor](https://rdrr.io/cran/exvatools/src/R/extract_icio.R)
  identifies MX1–MX3 and CN1–CN4 and 64 destination regions. These are
  documentary checks only. No 2016 publisher workbook or CSV was verified.

The pinned MacroEconometricModels.jl 2.1.0
[release registry](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/io/download/registry.jl)
and [source list](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/io/download/sources.jl)
cover all four editions. Its [parser](https://github.com/FriedmanJP/MacroEconometricModels.jl/blob/6df1a43128650bef96b84d5391a6262bd93b30b9/src/io/parse.jl)
defaults to merging subdivisions with balance checking disabled. The
two small CSV fixtures in that package supply no publisher file hashes.

## Reproducing the layout controls

Keep the original guide filenames in a local directory. From the workspace
root, with openpyxl 3.1.5 cached, run the [offline writer](oecd_guides.py).
It checks each workbook digest before reading the axes and writes new
files exclusively. Omit `--synthetic` to inspect only the guides. Add
`--annual /absolute/path/to/2020_SML.csv` to check the replication file
digest and compare both full axes against the regular workbook. Warnings
about Excel print areas do not affect the cells used here.

```sh
guides=/absolute/path/to/oecd-guides
work=$(mktemp -d)
work=$(cd "$work" && pwd -P)
uv run --offline --no-project --with openpyxl==3.1.5 python \
  finstack-quant/econ/tests/reference/oecd_guides.py "$guides" --synthetic "$work"
for year in 2015 2018 2020_SML 2020_EXT; do
  input="$work/synthetic_$year"
  target/debug/examples/io_import "$input.json" "$input.csv" --inspect > "$input.inspect.json"
  if [ "$year" = 2020_SML ]; then
    target/debug/examples/io_import "$input.json" "$input.csv" > "$input.read.json"
  else
    target/debug/examples/io_import "$input.merged.json" "$input.csv" > "$input.read.json"
  fi
done
```

The commands use the [native example](../../examples/io_import.rs) after
building it, with raw inspection followed by strict reading. All inputs use
synthetic integers in millions of current USD. The hashes cover UTF-8 CSV
bytes with LF endings and an empty top-left cell. Each request pins the
entire file. The year in each filename identifies the synthetic reference
year, distinct from the edition in the request.

| Edition | Control | Bytes | SHA-256 |
| --- | --- | ---: | --- |
| 2018 | `synthetic_2015.csv` | 14715637 | `d35f7d9aee924ced7dcb7f835c6b13085fdb4bc79c8c6ecbb64fc179ea1e1347` |
| 2021 | `synthetic_2018.csv` | 23551981 | `f3ec03e318f95a5e63ff43c140112fad8451b5e74ef1346596f0cbe9fa57b661` |
| 2023 regular | `synthetic_2020_SML.csv` | 27333113 | `c08f175cca6958360cbab9354220360c7e550abdf2c3c9a8ba881a10bb00b6e2` |
| 2023 extended | `synthetic_2020_EXT.csv` | 30034229 | `2ad380e5fff06efe4f1333a5a4f22eb6998fc689e254e945e5ad38c54d3e6101` |

The regular control fills each intermediate and destination cell with one.
Each producer has 3,465 intermediate sales, 462 final sales, 461 of value
added and one of net tax. The independent total output is 13,607,055.
Inspection returned 3,465 producers and 462 destination uses, with every
intermediate and demand entry equal to one. All 3,465 output pairs were
3,927 with zero discrepancies and no replacements. Strict reading returned
primary inputs and final sales of 462 per producer.

The other controls place the [four-producer case](providers.md) in the
first industry of each split region, using CHN and MEX household
destinations. The first Chinese and first Mexican producers each pay
one of net taxes, recorded by country in 2018 and 2021 and jointly in
2023. Gross outputs in CN1, CN2, MX1, MX2 order are 56, 44, 25 and 25.
The independent target for merged production is 100 and 50, with
primary inputs of 60 and 45 and final sales of 75 and 30.

All four native inspection and strict import runs passed. For all three
split controls the observed gross output, primary inputs and final sales
matched those fixed targets exactly. Every sales and purchase discrepancy
was zero and the replacement lists were empty. Counts include inactive
producer rows retained by the import.

| Edition | Raw producers | Producers after strict import | Final-use columns |
| --- | ---: | ---: | ---: |
| 2018 | 2484 | 2340 | 390 |
| 2021 | 3195 | 3015 | 402 |
| 2023 regular | 3465 | 3465 | 462 |
| 2023 extended | 3645 | 3465 | 462 |

These controls check the published label sets, grid sizes, tax rows and
subdivision treatment. They do not establish how annual source data
represent missing cells, inactive parent sectors, signed flows or
rounding. The [2020 source comparison](oecd_2020.md) covers the regular
2023 layout separately.
