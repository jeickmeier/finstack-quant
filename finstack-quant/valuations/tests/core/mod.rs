//! Framework tests that exercise the generic pricing and metric machinery
//! over built-in instruments. The machinery lives in the valuations core;
//! these tests need the instrument families and therefore run here.

mod breakeven;
mod cashflow_export;
mod cross_factor;
mod dv01;
mod enrichment;
mod fd_greeks;
mod financial_builder;
mod generic_pricer;
mod hvar;
mod registry;
mod theta;
mod var_calculator;
