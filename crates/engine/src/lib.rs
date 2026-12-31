//! The calculation engine: no window, no files, no network.
pub mod accel;
pub mod ai;
pub mod ast;
pub mod book;
pub mod calc;
pub mod chain;
pub mod chart;
pub mod eval;
pub mod funcs;
pub mod index;
pub mod numfmt;
pub mod store;
pub mod value;
pub mod vector;
pub mod web;
pub use book::Book;
pub use value::*;
