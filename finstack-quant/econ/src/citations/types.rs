//! Publication and statistical provenance returned by [`crate::citations()`].
//!
//! A method names a family. A fitted source also records selected options.
//! Critical-value metadata separates the reference distribution, its numerical
//! resolution and the domain where the calibration applies.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Presentation for the resolved records.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum CitationFormat {
    /// American Economic Association author-year text with source URLs, the default.
    #[default]
    Aea,
    /// BibTeX database with one entry per publication and a numbered `@misc`
    /// entry for each distinct data credit.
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
    /// Two-series cointegration test with a residual-based reference distribution.
    EngleGranger,
    /// Cointegration rank inference from trace and maximum eigenvalue tests.
    Johansen,
    /// Structural shock identification, with additional restrictions described by a fit.
    Identify,
    /// Deterministic steady-state solution of the structural model.
    SteadyState,
}

/// Select one real fitted result. No recomputation or statistical validation
/// of the supplied estimates is performed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum CitationSource {
    /// Linear fit with weighting, design and sampling covariance.
    Linear(Box<crate::LinearFit>),
    /// Dickey–Fuller test with its actual lag order and deterministic regression.
    Adf(crate::AdfTest),
    /// KPSS result identifying the stationarity null and deterministic terms.
    Kpss(crate::KpssTest),
    /// Simulation-calibrated test including its statistic family and search settings.
    UnitRoot(Box<crate::RootFit>),
    /// Estimated cointegrating regression with the selected residual test specification.
    EngleGranger(Box<crate::EngleGrangerTest>),
    /// System rank test with its fitted deterministic specification.
    Johansen(Box<crate::JohansenTest>),
    /// Identified VAR shocks with the chosen identification method.
    Identify(Box<crate::IdentificationFit>),
    /// Checked structural solution with the actual solver.
    SteadyState(Box<crate::SteadyStateFit>),
}

/// Request references and calibration notes from [`crate::citations()`].
///
/// Supply a method, a fit, or just explicit keys and credits. A default
/// request with no content is invalid. The combined input limit is 512
/// keys and credits, each up to 2048 UTF-8 bytes without control characters.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CitationSpec {
    /// Base method with no assumptions about unreported options. Omit for a fit.
    #[serde(default)]
    pub method: Option<CitationMethod>,
    /// Fitted result supplying the method and its options. Omit when giving
    /// a method directly or resolving explicit keys and credits alone.
    #[serde(default)]
    pub fit: Option<CitationSource>,
    /// Additional case-sensitive keys appended after the method references.
    /// Repeated keys retain their first position and unknown keys are
    /// reported in [`crate::CitationFit::unknown`].
    #[serde(default)]
    pub keys: Vec<String>,
    /// Plain-text credits, typically provider, vintage and link. Give each
    /// credit as one nonblank line. Identical credits are rendered once,
    /// after the publication list.
    #[serde(default)]
    pub data: Vec<String>,
    /// Rendering for the text field, defaulting to AEA author-year text.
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
    /// One calibration description for ADF, KPSS, simulation-based unit-root,
    /// Engle–Granger or Johansen requests. Empty for other methods.
    pub critical: Vec<CriticalReference>,
    /// Presentation convention used for [`Self::text`]. Structured entries
    /// remain unescaped regardless of this selection.
    pub format: CitationFormat,
    /// Rendered references and data credits. Inspect unknown before publishing.
    pub text: String,
}
