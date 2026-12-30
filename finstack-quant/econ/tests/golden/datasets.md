# Economic data catalogue and offline controls

Stage 13.5 covers the thirteen example keys A001–A013. All thirteen
publisher extracts remain external. No empirical match, redistribution
permission or publisher checksum is inferred from a citation or a successful
load. Every record has `bundled = false`. The catalogue pins independent
normalized extracts for Nile and stackloss. The other eleven have no
built-in digests. Separate local checks below cover Denmark, Grunfeld,
Mroz and the county panel.
A successful load returns the verified digest of the caller's
**normalized extract** under `data.sha256`. Keep the raw acquisition record
separately, including the provider digest when available.

## Source register

Historical vintage identifiers refer to the cited study or teaching edition.
Selectors and units for each normalized column are returned in the catalogue.
For FRED and PWT the user must supply the actual series selection and units,
which cannot be recovered from a row count or a publication date.

| Key | Vintage | Rows × measurements | Independent source and selection |
| --- | --- | --- | --- |
| ddcg | 2019 | 9,384 × 2 | [Acemoglu, Naidu, Restrepo and Robinson](https://doi.org/10.1086/700936), 184 countries on a 1960–2010 grid |
| denmark | 1990 | 55 × 5 | [Danish money demand](https://www.statsmodels.org/stable/datasets/generated/danish_data.html), 1974Q1–1987Q3 |
| fred_md | 2026-01 | 804 × 114 | [FRED-MD archive](https://www.stlouisfed.org/research/economists/mccracken/fred-databases), federal selection from January 1959 through December 2025 |
| fred_qd | 2026-01 | 268 × 226 | [FRED-QD archive](https://www.stlouisfed.org/research/economists/mccracken/fred-databases), federal selection from 1959Q1 through 2025Q4 |
| gnp_hamilton | 1989 | 135 × 1 | [Hamilton's archived series](https://econweb.ucsd.edu/~jhamilto/software.htm), 1951Q2–1984Q4 |
| grunfeld | 2001 | 200 × 3 | [Baltagi ten-firm edition](https://rdrr.io/cran/plm/man/Grunfeld.html), 1935–1954 |
| mp_shocks | 2023 | 240 × 8 | [McKay and Wolf](https://www.nber.org/papers/w30358), 1960Q1–2019Q4, four macro variables and four external instruments |
| mpdta | 2021 | 2,500 × 3 | [Callaway and Sant'Anna](https://bcallaway11.github.io/did/reference/mpdta.html), 500 counties over 2003–2007 |
| mroz | 1976 | 753 × 22 | [Wooldridge codebook](https://rdrr.io/cran/wooldridge/man/mroz.html), married women in the 1976 survey |
| nile | 1978 | 100 × 1 | [Cobb's Aswan measurements](https://stat.ethz.ch/R-manual/R-devel/library/datasets/html/Nile.html), annual flows in 100 million cubic metres |
| pwt | 10.01 | 2,660 × 42 | [Groningen release](https://www.rug.nl/ggdc/productivity/pwt/pwt-releases/pwt1001?lang=en), 1950–2019 and [2021 OECD membership](https://www.oecd.org/en/about/news/press-releases/2021/05/oecd-welcomes-costa-rica-as-its-38th-member.html) |
| stackloss | 1965 | 21 × 4 | [Brownlee's plant example](https://stat.ethz.ch/R-manual/R-devel/library/datasets/html/stackloss.html), operation, cooling water, concentration and losses |
| wiot | 2009 | 2 × 7 | [Miller and Blair, second edition](https://doi.org/10.1017/CBO9780511626982), two purchasing sectors, three margins and two direct extensions |

**Known vintage conflict.** The reference inventory requests 38 countries
through 2023 and names PWT 10.01. Groningen ends that release in 2019.
[Version 11.0](https://www.rug.nl/ggdc/productivity/pwt/?lang=en) reaches
2023. Its observations cannot fill the four years of the earlier edition.
The loader requires 70 annual rows for each of 38 entities. The requested
2,812-row comparison remains unresolved. Attribute PWT 10.01 to Feenstra,
Inklaar and Timmer, [doi:10.34894/QT5BCC](https://doi.org/10.34894/QT5BCC),
cite [their paper](https://doi.org/10.1257/aer.20130954), link
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) and describe the
OECD selection, normalization and any other modifications.

For FRED, review the [provider terms](https://fred.stlouisfed.org/legal/terms/)
and each constituent series. For all other external extracts check the
original data terms before use. A package licence alone does not establish
rights in third-party observations. The loader checks presence of the
declared provenance. It cannot certify the truth of a rights declaration,
agency assignment or source identity.

## Offline CSV contract

Call `dataset` with an empty specification for the catalogue. Supply
`key`, `vintage` and `file` to load. The file contains the exact bytes,
independent lowercase hexadecimal SHA-256, source, licence, permitted
uses and a required synthetic flag. Each line of the unquoted UTF-8 CSV
can contain up to 64 KiB of content. The whole file can contain up to
16 MiB. Preserve LF or CRLF when hashing. Omit a byte order mark.

1. Begin the header with `key,vintage`, then the entry's ordered axes and
   exact variable headings. Repeat the selected key and vintage on every row.
2. Use `period` for time series and `entity,period` for balanced panels.
   Dates use YYYY, YYYYQn or YYYY-MM in complete ascending order per entity.
   Use a distinct `id` per cross-sectional observation. The two supplier
   rows are Agriculture and Manufacturing in that order.
3. For FRED provide the ordered `file.variables` with labels, units,
   recommended transformation codes as strings 1–7 and originating agency
   identifiers BEA, BLS, Census, DOL, FRB, Treasury or FHFA. PWT needs
   ordered labels, units and transformation descriptions without agencies.
   Metadata declarations sit outside the CSV digest. Preserve them with
   the file. All remaining keys use the fixed catalogue codebook.
4. Keep absent observations blank where allowed. No transformations or
   missing-value repairs occur. The two-sector transaction columns use
   supplier rows and purchaser columns. Report final demand, primary
   inputs and output in the same monetary units, then employment and CO2
   totals. The engine verifies both margins and returns a usable `IoSpec`.

## Independent local R extracts

The R `datasets` package version 4.6.1 supplies two independent series.
The edition keys 1978 and 1965 identify Cobb's publication and Brownlee's
second edition respectively. They do not identify the R release. We
checked all dates, row identifiers and numerical fields after reading the
normalized files back in R. Both the installed Python binding and the
WASM facade in Node returned all 100 annual measurements and 84 plant
measurements exactly, with the expected field names, axis order and
edition. The catalogue pins these LF exports. Both hosts returned
`reference_match = true` with the measured inputs.
An alternate serialization can pass its own integrity check without
qualifying as a reference match. Synthetic inputs never qualify.

| Extract | Rows | Bytes | SHA-256 |
| --- | ---: | ---: | --- |
| Nile | 100 | 1,954 | `f4ce13193a3a7d6b0a5b63fea0e95d1be43e4d4493d8911190a62fbbe56de907` |
| stackloss | 21 | 673 | `4507425f635b9c9ec520e9afd81eda616a7c9fbfcf0a82598a3282b41097c9cf` |

From the workspace root with R 4.6.1 and the built Python package,
reproduce the extraction and checks in a private temporary directory.
No observed values need to be committed or published.

```sh
export DATA_CHECK_DIR="$(mktemp -d)"
Rscript --vanilla - <<'RS'
stopifnot(as.character(packageVersion("datasets")) == "4.6.1")
setwd(Sys.getenv("DATA_CHECK_DIR"))
river <- datasets::Nile
plant <- datasets::stackloss
stopifnot(identical(tsp(river), c(1871, 1970, 1)),
          length(river) == 100L, identical(dim(plant), c(21L, 4L)),
          identical(names(plant), c("Air.Flow", "Water.Temp", "Acid.Conc.", "stack.loss")),
          identical(rownames(plant), as.character(1:21)), !anyNA(river), !anyNA(plant))
nile <- data.frame(key="nile", vintage="1978", period=as.integer(time(river)),
                   flow=as.numeric(river))
stackloss <- data.frame(key="stackloss", vintage="1965", id=rownames(plant),
                        plant, check.names=FALSE)
write.csv(nile, "nile.csv", row.names=FALSE, quote=FALSE, eol="\n")
write.csv(stackloss, "stackloss.csv", row.names=FALSE, quote=FALSE, eol="\n")
nr <- read.csv("nile.csv")
sr <- read.csv("stackloss.csv")
stopifnot(identical(nr$period, as.integer(time(river))),
          identical(as.numeric(nr$flow), as.numeric(river)),
          identical(as.character(sr$id), rownames(plant)))
for (name in names(plant)) {
    stopifnot(identical(as.numeric(sr[[name]]), as.numeric(plant[[name]])))
}
RS
shasum -a 256 "$DATA_CHECK_DIR"/*.csv
uv run --no-sync python - <<'PY'
import csv
import hashlib
import os
from pathlib import Path
from finstack_quant import econ

for key, vintage, n, labels, pin in [
    ("nile", "1978", 100, ["flow"],
     "f4ce13193a3a7d6b0a5b63fea0e95d1be43e4d4493d8911190a62fbbe56de907"),
    ("stackloss", "1965", 21, ["Air.Flow", "Water.Temp", "Acid.Conc.", "stack.loss"],
     "4507425f635b9c9ec520e9afd81eda616a7c9fbfcf0a82598a3282b41097c9cf"),
]:
    path = Path(os.environ["DATA_CHECK_DIR"]) / f"{key}.csv"
    raw = path.read_bytes()
    assert hashlib.sha256(raw).hexdigest() == pin
    rows = list(csv.reader(raw.decode("utf-8").splitlines()))[1:]
    file = dict(bytes=list(raw), sha256=pin, source=f"R datasets 4.6.1, {key}",
                licence="R datasets terms, separate data rights unresolved",
                permitted_uses="Local offline verification only", synthetic=False)
    fit = econ.dataset(dict(key=key, vintage=vintage, file=file))
    entry, = fit["catalogue"]
    data = fit["data"]
    assert (entry["key"], entry["vintage"], entry["rows"]) == (key, vintage, n)
    assert [v["label"] for v in data["variables"]] == labels
    assert data["sha256"] == entry["sha256"] == pin and data["reference_match"]
    assert data["axes"] == [[row[2]] for row in rows]
    assert data["values"] == [list(map(float, row[3:])) for row in rows]
    print(key, n, "rows passed")
PY
```

## External checks without built-in pins

Four additional extracts were available through CRAN under R 4.6.1. We verified the
normalized CSV digests below with `shasum` and Python, then compared both
hosts against independent little-endian binary exports of the R numbers.
Python and the Node WASM facade agreed exactly on the axes, column order
and all 24,941 cells, including 650 absent wages and log wages. These
digests identify only the specified extractions. For all four the
catalogue checksum remains absent,
`data.sha256` verifies the supplied pin and `data.reference_match` is false.

| Extract | Edition | Numeric dimensions | Bytes | SHA-256 |
| --- | --- | ---: | ---: | --- |
| `urca` 1.3-4 Denmark | 1990 | 55 × 5 | 5,740 | `965500db4f1907d1e4e5fa3d21ba80d9f402af90edc324f5a3396c33813e89a7` |
| `plm` 2.6-7 Grunfeld | 2001 | 200 × 3 | 13,644 | `e2079bafd3f0ed499c70cf51b0aeebe98ee121cab7aea730efc5804545279eca` |
| `did` 2.5.1 mpdta | 2021 | 2,500 × 3 | 157,464 | `89676f60735c03d5f621ac2a2cb3fb39944f0e93e7594fabea5a9dc24d0deeb3` |
| `wooldridge` 1.4-7 mroz | 1976 | 753 × 22 | 109,412 | `8362bcd168ea2039e353fcbb3748e7f76c7554acafd286a96e02dd057716fbf0` |

The Denmark dates use the original `ENTRY` quarter labels normalized to
YYYYQn. The `ARDL` 0.2.5 Denmark object agrees exactly on the dates and
values. For Grunfeld the decimal firm identifiers are retained and `inv`
becomes `invest`. The 2001 edition identifies the ten-firm Baltagi sample.
The installed `systemfit` 1.1-30 `GrunfeldGreene` has only 100 rows.
The installed `carData` 3.0-6 `Mroz` contains 753 rows but only eight
fields. It cannot supply the required 22-field Wooldridge extract.
Neither alternative was substituted. Original row numbers identify women
in the full Wooldridge series. Blank wage fields correspond to R missing
values. The county panel uses original county identifiers, chronological
order and the first treatment year, excluding the redundant treatment flag.

Run from the workspace root with the indicated packages in `target/econ-r`
and both host packages built. Install `wooldridge` in the same library using
`install.packages("wooldridge", lib="target/econ-r")`. Obtain the CRAN
source archive using `download.packages("did", destdir="target", type="source")`
or retrieve the stated version from the CRAN archive. Only its data file is
required. The CSV, binary and JSON files remain in a
private temporary directory. The decimal CSV uses 17 significant digits
for a lossless double round trip.

```sh
export DATA_CHECK_DIR="$(mktemp -d)"
echo "d8c09312fff542324640835912cc77de000a705a171288d1738c4a8efc9bbc72  target/did_2.5.1.tar.gz" | shasum -a 256 -c - || exit 1
tar -xOf target/did_2.5.1.tar.gz did/data/mpdta.rda > "$DATA_CHECK_DIR/mpdta.rda"
R_LIBS="$PWD/target/econ-r" Rscript --vanilla - <<'RS'
setwd(Sys.getenv("DATA_CHECK_DIR"))
stopifnot(packageDescription("ARDL")$Version == "0.2.5",
          packageDescription("urca")$Version == "1.3-4",
          packageDescription("plm")$Version == "2.6-7")
data(denmark, package="urca")
data(Grunfeld, package="plm")
stopifnot(identical(dim(denmark), c(55L, 6L)),
          identical(names(denmark), c("ENTRY", "LRM", "LRY", "LPY", "IBO", "IDE")),
          identical(names(Grunfeld), c("firm", "year", "inv", "value", "capital")),
          identical(Grunfeld$firm, rep(1:10, each=20)),
          identical(Grunfeld$year, rep(1935:1954, 10)))
dates <- sub(":0", "Q", as.character(denmark$ENTRY), fixed=TRUE)
dk <- denmark[-1]
us <- Grunfeld[3:5]
names(us)[1] <- "invest"
save_table <- function(key, vintage, axes, x) {
    writeBin(as.double(t(as.matrix(x))), paste0(key, ".bin"), endian="little")
    values <- lapply(x, function(v) ifelse(is.na(v), "", sprintf("%.17g", v)))
    write.csv(data.frame(key, vintage, axes, values), paste0(key, ".csv"),
              row.names=FALSE, quote=FALSE, eol="\n")
}
save_table("denmark", "1990", data.frame(period=dates), dk)
save_table("grunfeld", "2001", data.frame(entity=Grunfeld$firm, period=Grunfeld$year), us)
data(denmark, package="ARDL")
stopifnot(identical(unname(zoo::coredata(denmark)), unname(as.matrix(dk))),
          identical(gsub(" ", "", as.character(zoo::index(denmark))), dates))
library(wooldridge)
data(mroz)
load("mpdta.rda")
stopifnot(packageDescription("wooldridge")$Version == "1.4-7",
          identical(dim(mroz), c(753L, 22L)), sum(is.na(mroz)) == 650L,
          identical(dim(mpdta), c(2500L, 6L)), !anyNA(mpdta))
save_table("mroz", "1976", data.frame(id=seq_len(nrow(mroz))), mroz)
mp <- mpdta[order(mpdta$countyreal, mpdta$year), ]
save_table("mpdta", "2021", data.frame(entity=mp$countyreal, period=mp$year),
           data.frame(lemp=mp$lemp, lpop=mp$lpop, first_treat=mp$first.treat))
RS
shasum -a 256 "$DATA_CHECK_DIR"/*.csv
uv run --no-sync python - <<'PY'
import csv, hashlib, json, math, os, struct
from pathlib import Path
from finstack_quant import econ

root = Path(os.environ["DATA_CHECK_DIR"])
for key, release, source, n, labels, pin in [
    ("denmark", "1990", "urca 1.3-4", 55, ["LRM", "LRY", "LPY", "IBO", "IDE"],
     "965500db4f1907d1e4e5fa3d21ba80d9f402af90edc324f5a3396c33813e89a7"),
    ("grunfeld", "2001", "plm 2.6-7", 200, ["invest", "value", "capital"],
     "e2079bafd3f0ed499c70cf51b0aeebe98ee121cab7aea730efc5804545279eca"),
    ("mpdta", "2021", "did 2.5.1", 2500, ["lemp", "lpop", "first_treat"],
     "89676f60735c03d5f621ac2a2cb3fb39944f0e93e7594fabea5a9dc24d0deeb3"),
    ("mroz", "1976", "wooldridge 1.4-7", 753,
     "inlf hours kidslt6 kidsge6 age educ wage repwage hushrs husage huseduc huswage faminc mtr motheduc fatheduc unem city exper nwifeinc lwage expersq".split(),
     "8362bcd168ea2039e353fcbb3748e7f76c7554acafd286a96e02dd057716fbf0"),
]:
    raw = (root / f"{key}.csv").read_bytes()
    assert hashlib.sha256(raw).hexdigest() == pin
    file = dict(bytes=list(raw), sha256=pin, source=source,
                licence="Separate data redistribution rights unresolved",
                permitted_uses="Local offline comparison only", synthetic=False)
    spec = dict(key=key, vintage=release, file=file)
    (root / f"{key}.json").write_text(json.dumps(spec))
    fit = econ.dataset(spec)
    entry, = fit["catalogue"]
    data = fit["data"]
    assert (entry["key"], entry["vintage"], entry["rows"]) == (key, release, n)
    assert entry["sha256"] is None and data["reference_match"] is False
    assert data["sha256"] == pin and data["synthetic"] is False
    assert [v["label"] for v in data["variables"]] == labels
    rows = list(csv.reader(raw.decode().splitlines()))[1:]
    assert data["axes"] == [row[2:-len(labels)] for row in rows]
    binary = (root / f"{key}.bin").read_bytes()
    source_rows = struct.iter_unpack(f"<{len(labels)}d", binary)
    assert data["values"] == [[None if math.isnan(x) else x for x in row] for row in source_rows]
    print(key, n, "Python rows passed")
PY
node --input-type=module <<'JS'
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import init, {econ} from './finstack-quant-wasm/index.js';
await init({module_or_path: readFileSync('finstack-quant-wasm/pkg/finstack_quant_wasm_bg.wasm')});
for (const key of ['denmark', 'grunfeld', 'mpdta', 'mroz']) {
    const base = process.env.DATA_CHECK_DIR + '/' + key;
    const spec = JSON.parse(readFileSync(base + '.json', 'utf8'));
    spec.file.bytes = new Uint8Array(spec.file.bytes);
    const {catalogue: [entry], data} = econ.dataset(spec);
    assert.equal(entry.key, key);
    assert.equal(entry.vintage, spec.vintage);
    assert.equal(entry.sha256, null);
    assert.equal(data.reference_match, false);
    assert.equal(data.sha256, spec.file.sha256);
    const [header, ...rows] = readFileSync(base + '.csv', 'utf8').trim().split('\n').map(s => s.split(','));
    const offset = ['denmark', 'mroz'].includes(key) ? 3 : 4;
    assert.deepEqual(data.variables.map(v => v.label), header.slice(offset));
    assert.deepEqual(data.axes, rows.map(row => row.slice(2, offset)));
    const raw = readFileSync(base + '.bin');
    const source = Array.from({length: raw.byteLength / 8}, (_, i) => {
        const value = raw.readDoubleLE(i * 8);
        return Number.isNaN(value) ? null : value;
    });
    assert.deepEqual(data.values.flat(), source);
    console.log(key, data.values.length, 'Node rows passed');
}
JS
```

## Independent synthetic controls

Both Python and the Node facade loaded independently prepared synthetic
files for all thirteen layouts at the dimensions above. Every returned
axis and measurement agreed with direct decoding of the CSV. Python
results also validated against the generated output schema. Setting the
synthetic flag on the two pinned files suppressed
`reference_match` in both cases.

The Rust tests contain original synthetic CSV literals. SHA-256 pins were
prepared offline using Python's `hashlib.sha256` over the UTF-8 bytes.
No upstream values or engine output entered those fixtures. Measurements
are small integers, so the checks use exact equality.

| Synthetic input | SHA-256 |
| --- | --- |
| Two sectors | `23d79994255ef394f39f260cf0e9c5ee2f7e1a3edc91911bb600a721c0305574` |
| Quarterly shocks | `fcbbb747529c303f57ddc960fbdf5af9a02c9f3aed8237a4fbed37c4d97d0da3` |
| Firm panel | `a01535b1f50143a0cc0fd6fa9a6813ebefb759809991a785ca06044fb8c99a6b` |
| Plant observations with CRLF | `00b0c2be4a06b4a78671d47c13f3383d0987e3e95010d34b74ddf11fac078b4b` |

The two-sector example has output 10 and primary inputs 5 in each sector.
The quarterly example distinguishes an absent instrument through 1969Q4
from a reported zero. Firm A ends in 1954 immediately before firm B starts
in 1935. The twenty-first plant row has identifier r21. Independent pins
for damaged variants exercise the loader after checksum verification.
A separate changed-byte control retains its original pin and must fail
the digest check. None of these controls supplies a measured-data match.
