//! Joint endogenous regressors, k-class IV and scalar Anderson–Rubin inversion.
//!
//! See [k-class and LIML](https://bashtage.github.io/linearmodels/iv/mathematical-formula.html).
//! The coefficient influence map conditions on the selected kappa. Conventional
//! covariance does not account for weak identification.

mod inversion;
mod k_class;

pub use inversion::{
    AndersonRubinComponent, AndersonRubinSetFit, AndersonRubinSetSpec, anderson_rubin_set,
};
pub use k_class::{IvRelevance, KClassFit, KClassMethod, KClassSpec, SarganTest, k_class};

pub(crate) use inversion::{quadratic, runs};
