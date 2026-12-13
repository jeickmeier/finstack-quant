//! Order constraints: the wire types a spec states them in, and the rows a
//! fit holds its coefficients to.

mod rows;
mod spec;

pub(crate) use rows::{Fitted, Problem, plan, skipped};
pub use spec::{
    Comparison, ConstraintSpec, Grid, GridPoints, GridSpan, OrderedLadder, OrderedLevels, Pairing,
    Relation, RowTemplate, Side, TemplateEffect,
};
