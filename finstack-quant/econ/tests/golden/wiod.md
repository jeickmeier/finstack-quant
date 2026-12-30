# WIOD 2013 current-price workbook controls

Stage 11.5, D118, Quant 0.11.0 development. Checked 2026-12-29 against the
[University of Groningen release](https://www.rug.nl/ggdc/valuechain/wiod/wiod-2013-release?lang=en)
and [DataverseNL dataset 10.34894/XDTAUZ](https://doi.org/10.34894/XDTAUZ),
version 2.1. The release is licensed [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
See Timmer, Dietzenbacher, Los, Stehrer and de Vries (2015),
[An Illustrated User Guide to the World Input–Output Database](https://doi.org/10.1111/roie.12178).

## File identity

The [current-price Excel archive](https://dataverse.nl/api/access/datafile/199123)
is `WIOTS_in_EXCEL.zip`, 527,401,559 bytes. The download matched the
[published metadata](https://dataverse.nl/api/datasets/:persistentId/?persistentId=doi:10.34894/XDTAUZ)
SHA-1 `4541bd3fcb458326272d8d7c54e4902566583748`. The observed SHA-256 was
`ca9b07406dd0ccb69b89c09ed1639a8d4e0bad7a2173f0620f8e95211b25598f`.
Although the file description mentions XLSB, all 17 members are XLSX workbooks.
Use the individual annual files as the outer archive exceeds the reader's
input limit. No provider bytes are stored in this repository.

| Member | Sheet | Bytes | SHA-256 |
| --- | --- | ---: | --- |
| `WIOT00_ROW_Apr12.xlsx` | `WIOT_2000` | 31,336,369 | `65f2a595d58076f817eae3b4c2f7679ba61ebb5d467f1247d193c7d74c9a8990` |
| `WIOT11_ROW_Sep12.xlsx` | `WIOT_2011` | 30,851,345 | `f05de56b87c04730a27198582308d8f5a5df0e10cb3d3b843e9592b56254526e` |

## Independent observations

Openpyxl 3.1.5 in read-only, data-only mode returned 1,449 rows by
1,645 columns in each of these two sheets. A1–A4 report the observation
year, current prices, industry-by-industry classification and millions of
US dollars. Prices on the reported output row are basic prices. Rows 3–6
carry industry code, description, region and ordinal. Columns A–D identify
suppliers. The 40 named economies plus `RoW` each contribute 35 industries.
The shared string tables use `ROM` through 2007 and `ROU` from 2008.
The reader uses `ROU` and `ROW` throughout.

The following controls use one-based worksheet positions, independent of
heading lookups. Totals were prepared offline with Python `math.fsum` on
the stored numerical cells. All monetary figures below are millions of USD.

| Cells or count | 2000 | 2011 |
| --- | ---: | ---: |
| Intermediate sales, rows 7–1441 × columns 5–1439 | 29,182,737.13097061 | 72,495,306.76453662 |
| Final sales, same rows × columns 1440–1644 | 31,634,624.77093116 | 69,272,577.17590202 |
| Of which inventory changes and valuables, c42 | 118,892.57354844408 | 592,609.7249016119 |
| Total output, column 1645 and separately row 1449 | 60,817,361.90190177 | 141,767,883.94043863 |
| Taxes less subsidies, row 1443 × buyer columns | 565,631.09988 | 1,424,848.01221 |
| Value added at basic prices, row 1447 × buyer columns | 30,886,319.27479922 | 67,396,394.28085256 |
| International transport margins, row 1448 × buyer columns | 182,674.38171 | 451,335.41306 |
| Primary inputs, rows 1443–1448 × buyer columns | 31,634,624.756389223 | 69,272,577.70612256 |
| Negative final-use cells | 914 | 1,094 |
| Producers reporting zero output | 18 | 21 |

Final uses are c37, c38, c39, c41 and c42 for each destination. The column
headed `Total output` and the r69 row agree for each producer. Keep both
reports. Exclude the r60 intermediate subtotal and count each of r99,
r61–r64 and the unnumbered international transport margins once in the
primary-input margin. The table's `value_added` field records this combined
margin. The maximum absolute purchase discrepancies against the detailed
source cells are approximately 0.05414 and 0.13292 million USD, respectively.
Both sheets contain signed sales. Inspect them before attempting to use
balanced-account models. No discrepancy adjustment or zero substitution
was applied.

## Native verification results

The native `io_import --inspect` path accepted all 17 current-price workbooks
for 1995–2011, selecting each annual sheet by name and verifying its own
file digest. Every result had 1,435 producers, 205 destination uses, both
output margins, 1,435 primary inputs and no cell replacements.

For 2000 and 2011, an independent comparison to the positions above matched
every one of the 2,059,225 transaction cells and 294,175 demand cells per
sheet, both reported output vectors, normalized axis labels and primary
inputs exactly. Primary inputs were compared to the six component rows
summed per buyer with `math.fsum`. These direct comparisons cover the
two different Romanian labels and the April and September file layouts.
The other 15 years were checked for successful decoding and dimensions.
The strict `read_io` path rejected both comparison sheets at its
nonnegative final-sales check, as required by the model.

## Native replay

From the repository root, set `archive` to a local copy of the verified
archive above. The second case uses the second member name, digest, year
and sheet in the file identity table.

```sh
work=$(mktemp -d)
work=$(cd "$work" && pwd -P)
unzip -p "$archive" WIOT00_ROW_Apr12.xlsx > "$work/annual.xlsx"
cat > "$work/request.json" <<'JSON'
{
  "bytes": [],
  "sha256": "65f2a595d58076f817eae3b4c2f7679ba61ebb5d467f1247d193c7d74c9a8990",
  "format": "xlsx",
  "sheet": {"kind": "name", "value": "WIOT_2000"},
  "layout": "wiod2013",
  "metadata": {
    "region": "World",
    "year": 2000,
    "unit": "million USD",
    "valuation": "basic prices",
    "source": "WIOD 2013",
    "final_demand_label": "Final uses",
    "primary_input_label": "Primary inputs"
  }
}
JSON
cargo run -q -p finstack-quant-econ --example io_import -- \
  "$work/request.json" "$work/annual.xlsx" --inspect > "$work/inspection.json"
```

## Offline regression controls

The [synthetic Rust tests](../macro_econ/wiod.rs) use exact integer values.
In the balanced two-sector example, sales of 100 and 50 comprise intermediate
sales of 25 and 20 plus final sales of 75 and 30. Purchases of 40 and 5
leave primary margins of 60 and 45. Those include transport charges of 3
and 2 and taxes of 2 and 1. A one-sector inspection separately preserves
an inventory withdrawal of 1, supplier output 10 and purchaser output 11.
A repeated transport row is ambiguous even if summing it would balance the
accounts.
