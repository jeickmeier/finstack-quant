//! Edition identifiers and derivation notes. No measured observations are distributed.
//!
//! The key fixes the edition, expected dimensions and calendar. Some
//! selections depend on a caller-supplied codebook. A reference digest
//! identifies a specific normalized CSV independently of caller metadata.

use super::{
    types::{DatasetEntry, DatasetFrequency, DatasetKey},
    variables::variables,
};
use DatasetFrequency::{Annual, CrossSection, InputOutput, Monthly, Quarterly};
use DatasetKey::{
    Ddcg, Denmark, FredMd, FredQd, GnpHamilton, Grunfeld, MpShocks, Mpdta, Mroz, Nile, Pwt,
    Stackloss, Wiot,
};

pub(super) const KEYS: [(DatasetKey, &str); 13] = [
    (Ddcg, "ddcg"),
    (Denmark, "denmark"),
    (FredMd, "fred_md"),
    (FredQd, "fred_qd"),
    (GnpHamilton, "gnp_hamilton"),
    (Grunfeld, "grunfeld"),
    (MpShocks, "mp_shocks"),
    (Mpdta, "mpdta"),
    (Mroz, "mroz"),
    (Nile, "nile"),
    (Pwt, "pwt"),
    (Stackloss, "stackloss"),
    (Wiot, "wiot"),
];

struct Source {
    vintage: &'static str,
    provider: &'static str,
    attribution: &'static str,
    url: &'static str,
    licence: &'static str,
    selection: &'static str,
    retrieval: &'static str,
}

const UNRESOLVED: &str = "No independent data redistribution licence established";
const FRED: &str = "https://www.stlouisfed.org/research/economists/mccracken/fred-databases";
const FRED_TERMS: &str =
    "FRED terms and series-specific rights at https://fred.stlouisfed.org/legal/terms/";

fn source(key: DatasetKey) -> Source {
    match key {
        Ddcg => Source {
            vintage: "2019",
            provider: "Acemoglu, Naidu, Restrepo and Robinson",
            attribution: "Democracy Does Cause Growth (2019), doi:10.1086/700936",
            url: "https://doi.org/10.1086/700936",
            licence: UNRESOLVED,
            selection: "184 countries, 1960–2010, log income per person and democracy indicator",
            retrieval: "Use the study replication archive. Preserve gaps on the country-year grid.",
        },
        Denmark => Source {
            vintage: "1990",
            provider: "Johansen and Juselius",
            attribution: "Maximum Likelihood Estimation and Inference on Cointegration (1990)",
            url: "https://www.statsmodels.org/stable/datasets/generated/danish_data.html",
            licence: UNRESOLVED,
            selection: "Danish money demand, 1974Q1–1987Q3",
            retrieval: "Export the Danish data from statsmodels with uppercase headings.",
        },
        FredMd | FredQd => Source {
            vintage: "2026-01",
            provider: "Federal Reserve Bank of St. Louis and individual originating agencies",
            attribution: if key == FredMd {
                "McCracken and Ng (2016), FRED-MD"
            } else {
                "McCracken and Ng (2020), FRED-QD"
            },
            url: FRED,
            licence: FRED_TERMS,
            selection: if key == FredMd {
                "114 federal series, 1959-01 through 2025-12"
            } else {
                "226 federal series, 1959Q1 through 2025Q4"
            },
            retrieval: "Use the January 2026 archive. Select authorized federal series, retain levels, declare agency, units and transformation codes separately and normalize dates.",
        },
        GnpHamilton => Source {
            vintage: "1989",
            provider: "US Bureau of Economic Analysis series archived by James D. Hamilton",
            attribution: "Hamilton (1989), A New Approach to the Economic Analysis of Nonstationary Time Series and the Business Cycle",
            url: "https://econweb.ucsd.edu/~jhamilto/software.htm",
            licence: UNRESOLVED,
            selection: "US quarterly real GNP growth, 1951Q2–1984Q4",
            retrieval: "Use the paper's historical growth series, preserving its original revisions.",
        },
        Grunfeld => Source {
            vintage: "2001",
            provider: "Grunfeld investment data, Baltagi ten-firm edition",
            attribution: "Grunfeld (1958), Baltagi (2001) and the plm maintainers",
            url: "https://rdrr.io/cran/plm/man/Grunfeld.html",
            licence: UNRESOLVED,
            selection: "Ten US companies, 1935–1954",
            retrieval: "Use plm Grunfeld. Map inv and capital stock to invest and capital. Exclude the eleven-firm variant.",
        },
        MpShocks => Source {
            vintage: "2023",
            provider: "Alisdair McKay and Christian K. Wolf, replication archive",
            attribution: "What Can Time-Series Regressions Tell Us About Policy Counterfactuals? (2023), with shock authors credited separately",
            url: "https://www.nber.org/papers/w30358",
            licence: "Replication archive and constituent series terms unresolved",
            selection: "US macro series and four external shock measures, 1960Q1–2019Q4",
            retrieval: "Align the published quarterly series. Keep out-of-coverage shocks blank and observed zero shocks numeric.",
        },
        Mpdta => Source {
            vintage: "2021",
            provider: "Callaway and Sant'Anna, did county sample",
            attribution: "Difference-in-Differences with multiple time periods (2021)",
            url: "https://bcallaway11.github.io/did/reference/mpdta.html",
            licence: UNRESOLVED,
            selection: "500 US counties, 2003–2007, teen employment, population and adoption year",
            retrieval: "Export did mpdta in countyreal and year order. Rename first.treat to first_treat.",
        },
        Mroz => Source {
            vintage: "1976",
            provider: "University of Michigan PSID, Thomas Mroz extract",
            attribution: "Mroz (1987), married women's labour supply, Wooldridge teaching extract",
            url: "https://rdrr.io/cran/wooldridge/man/mroz.html",
            licence: "PSID data-use conditions and textbook extract rights require separate verification",
            selection: "753 married women, 1976 survey and 1975 employment",
            retrieval: "Use an authorized Wooldridge mroz extract. Keep unobserved wages blank.",
        },
        Nile => Source {
            vintage: "1978",
            provider: "Nile at Aswan historical record as tabulated by Cobb",
            attribution: "Cobb (1978), Biometrika 65, Table 1",
            url: "https://stat.ethz.ch/R-manual/R-devel/library/datasets/html/Nile.html",
            licence: UNRESOLVED,
            selection: "Annual river flow, 1871–1970",
            retrieval: "Export the annual R datasets Nile sequence with explicit calendar years.",
        },
        Pwt => Source {
            vintage: "10.01",
            provider: "Groningen Growth and Development Centre",
            attribution: "Feenstra, Inklaar and Timmer (2015), doi:10.1257/aer.20130954. Penn World Table 10.01, doi:10.34894/QT5BCC",
            url: "https://www.rug.nl/ggdc/productivity/pwt/pwt-releases/pwt1001?lang=en",
            licence: "CC BY 4.0 https://creativecommons.org/licenses/by/4.0/",
            selection: "38 OECD members as of 2021, 1950–2019, 42 numerical measures",
            retrieval: "Select from the published 10.01 workbook, identify countries by ISO alpha-3, declare ordered units and transformations and preserve missing cells.",
        },
        Stackloss => Source {
            vintage: "1965",
            provider: "K. A. Brownlee, industrial measurements",
            attribution: "Statistical Theory and Methodology in Science and Engineering, second edition (1965)",
            url: "https://stat.ethz.ch/R-manual/R-devel/library/datasets/html/stackloss.html",
            licence: UNRESOLVED,
            selection: "21 nitric-acid plant observations, three inputs and one response",
            retrieval: "Export R datasets stackloss preserving row order.",
        },
        Wiot => Source {
            vintage: "2009",
            provider: "Miller and Blair, illustrative national accounts",
            attribution: "Input-Output Analysis, second edition (2009), Table 2.3",
            url: "https://doi.org/10.1017/CBO9780511626982",
            licence: "Textbook example and separate illustrative satellite data, redistribution unverified",
            selection: "Two industries in supplier rows, transactions, final sales, primary inputs, output and two direct extensions",
            retrieval: "Prepare authorized accounts and separate employment and CO2 totals. Use one common monetary unit.",
        },
    }
}

pub(super) fn entry(key: DatasetKey) -> DatasetEntry {
    let source = source(key);
    let (rows, columns, frequency, calendar) = match key {
        Ddcg => (9384, 2, Annual, Some((1960, 1, 184))),
        Denmark => (55, 5, Quarterly, Some((1974, 1, 1))),
        FredMd => (804, 114, Monthly, Some((1959, 1, 1))),
        FredQd => (268, 226, Quarterly, Some((1959, 1, 1))),
        GnpHamilton => (135, 1, Quarterly, Some((1951, 2, 1))),
        Grunfeld => (200, 3, Annual, Some((1935, 1, 10))),
        MpShocks => (240, 8, Quarterly, Some((1960, 1, 1))),
        Mpdta => (2500, 3, Annual, Some((2003, 1, 500))),
        Mroz => (753, 22, CrossSection, None),
        Nile => (100, 1, Annual, Some((1871, 1, 1))),
        Pwt => (2660, 42, Annual, Some((1950, 1, 38))),
        Stackloss => (21, 4, CrossSection, None),
        Wiot => (2, 7, InputOutput, None),
    };
    let axes = match frequency {
        InputOutput => vec!["sector".into()],
        CrossSection => vec!["id".into()],
        Annual if key != Nile => vec!["entity".into(), "period".into()],
        _ => vec!["period".into()],
    };
    let gap = match key {
        Pwt => {
            "The claimed 2812-row 1950–2023 sample cannot be drawn from 10.01. The publisher ends 10.01 in 2019. No substitution of 11.0."
        }
        FredMd | FredQd => {
            "Series selection, agency attribution and the original digest require independent verification."
        }
        Nile | Stackloss => {
            "Reference digest covers the normalized R datasets 4.6.1 extract. Original observations are external."
        }
        _ => {
            "No bundled extract or verified publisher digest. Supplied bytes establish file identity only."
        }
    };
    let permitted_uses = if key == Pwt {
        "Share and adapt under CC BY 4.0 with attribution, licence link and change notice."
    } else {
        "Use only within independently established source permissions. No redistribution permission inferred."
    };
    // Reproduction instructions for the canonical LF exports in tests/reference/datasets.md.
    let sha256 = match key {
        Nile => Some("f4ce13193a3a7d6b0a5b63fea0e95d1be43e4d4493d8911190a62fbbe56de907"),
        Stackloss => Some("4507425f635b9c9ec520e9afd81eda616a7c9fbfcf0a82598a3282b41097c9cf"),
        _ => None,
    };
    DatasetEntry {
        key,
        vintage: source.vintage.into(),
        provider: source.provider.into(),
        attribution: source.attribution.into(),
        url: source.url.into(),
        licence: source.licence.into(),
        permitted_uses: permitted_uses.into(),
        retrieval: source.retrieval.into(),
        selection: source.selection.into(),
        rows,
        columns,
        frequency,
        first_year: calendar.map(|(year, _, _)| year),
        first_subperiod: calendar.map(|(_, first, _)| first),
        entities: calendar.map(|(_, _, count)| count),
        axes,
        variables: variables(key),
        bundled: false,
        sha256: sha256.map(String::from),
        gap: gap.into(),
    }
}
