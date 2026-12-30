//! Location, dispersion and association tests on complete numeric samples.
//! Small untied samples use finite null distributions for rank sums,
//! signed ranks and Kendall's concordance count. [`crate::compare_groups()`]
//! retains ties and exclusions so callers can distinguish a change of
//! reference law from a change of input sample.

mod estimation;
mod ranks;

pub use estimation::{
    ComparisonFit, ComparisonLaw, ComparisonMethod, ComparisonSpec, MedianTies, compare_groups,
};
