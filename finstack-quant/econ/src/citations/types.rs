use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Presentation for the resolved records.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CitationFormat {
    /// American Economic Association author-year bibliography.
    #[default]
    Aea,
    /// BibTeX database with one entry per publication.
    Bibtex,
    /// HTML ordered list with escaped content and links.
    Html,
    /// LaTeX thebibliography environment, suitable for UTF-8 input.
    Latex,
}

/// Estimator families with independently curated publication records.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CitationMethod {
    /// Least squares, before selecting sampling covariance.
    Linear,
    /// Fixed-order Dickey–Fuller regression with response surfaces.
    Adf,
    /// Stationary-null test with tabulated asymptotic probabilities.
    Kpss,
    /// Simulation-calibrated root test. Supply a fit for the statistic family.
    UnitRoot,
    /// Bivariate residual-based cointegration test.
    EngleGranger,
    /// System rank inference.
    Johansen,
    /// Structural shock identification.
    Identify,
    /// Stationary solution of structural equations.
    SteadyState,
}

/// Select one real fitted result. No recomputation or statistical validation
/// of the supplied estimates is performed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum CitationSource {
    /// Linear fit with weighting, design and sampling covariance.
    Linear(Box<crate::LinearFit>),
    /// Fixed-lag unit-root test.
    Adf(crate::AdfTest),
    /// Level or trend stationarity test.
    Kpss(crate::KpssTest),
    /// Simulated reference, including search settings.
    UnitRoot(Box<crate::RootFit>),
    /// Cointegrating regression and residual test.
    EngleGranger(Box<crate::EngleGrangerTest>),
    /// System rank test.
    Johansen(Box<crate::JohansenTest>),
    /// Fitted VAR shock identification.
    Identify(Box<crate::IdentificationFit>),
    /// Checked structural solution with the actual solver.
    SteadyState(Box<crate::SteadyStateFit>),
}

/// Combine one method or fitted result with ordered publication keys and data credits.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CitationSpec {
    /// Base method with no assumptions about unreported options. Omit for a fit.
    #[serde(default)]
    pub method: Option<CitationMethod>,
    /// Fitted result tagged by method. Mutually exclusive with method.
    #[serde(default)]
    pub fit: Option<CitationSource>,
    /// Additional case-sensitive publication keys, in first-use order.
    #[serde(default)]
    pub keys: Vec<String>,
    /// Plain-text dataset credits from the caller, including provider, vintage and link.
    #[serde(default)]
    pub data: Vec<String>,
    /// Bibliographic presentation, default AEA.
    #[serde(default)]
    pub format: CitationFormat,
}

/// Personal name in publication order, preserving initials and spelling.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CitationAuthor {
    /// Family name used for alphabetization.
    pub family: String,
    /// Given names or published initials.
    pub given: String,
}

/// One publication in canonical, unescaped form.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CitationEntry {
    /// Stable bibliography key.
    pub key: String,
    /// Ordered authors with given and family names.
    pub authors: Vec<CitationAuthor>,
    /// Publication or working paper revision year.
    pub year: u16,
    /// Work title without formatting escapes.
    pub title: String,
    /// Journal, book publisher or working paper series.
    pub venue: String,
    /// Journal volume when applicable.
    pub volume: Option<String>,
    /// Journal issue or working paper number when applicable.
    pub number: Option<String>,
    /// Full page range with an ASCII hyphen where available.
    pub pages: Option<String>,
    /// Identifier for the cited edition, absent without a verified DOI.
    pub doi: Option<String>,
    /// Resolver link or source URL for a publication lacking a verified DOI.
    pub url: String,
}

/// Applicability of one published or simulated calibration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CriticalReference {
    /// Test and reference statistic.
    pub variant: String,
    /// Applicable deterministic terms.
    pub deterministic: String,
    /// Rejection direction or statistic-specific directions.
    pub tail: String,
    /// Published design or Monte Carlo sample rule.
    pub grid: String,
    /// Evaluation and interpolation rule.
    pub interpolation: String,
    /// Endpoint behavior and unavailable ranges.
    pub boundary: String,
    /// Numerical resolution and limits of statistical accuracy.
    pub accuracy: String,
}

/// Deduplicated citations and the selected statistical conventions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CitationFit {
    /// Resolved publication keys in first-use order.
    pub keys: Vec<String>,
    /// Publications in the same order as keys.
    pub entries: Vec<CitationEntry>,
    /// Unresolved publication keys in first-use order.
    pub unknown: Vec<String>,
    /// Recorded estimator, covariance, identification and numerical choices.
    pub choices: Vec<String>,
    /// Distinct data credits in input order.
    pub data: Vec<String>,
    /// Applicable statistical calibration descriptions.
    pub critical: Vec<CriticalReference>,
    /// Selected output format.
    pub format: CitationFormat,
    /// Rendered references and data credits. Inspect unknown before publishing.
    pub text: String,
}
