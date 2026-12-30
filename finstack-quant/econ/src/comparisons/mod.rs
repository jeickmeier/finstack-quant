//! Location, dispersion and association tests on complete numeric samples.
//! Small untied samples use finite null distributions for rank sums,
//! signed ranks and Kendall's concordance count.

mod estimation;
mod ranks;

pub use estimation::{
    ComparisonFit, ComparisonLaw, ComparisonMethod, ComparisonSpec, MedianTies, compare_groups,
};
