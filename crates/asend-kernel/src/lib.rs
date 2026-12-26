//! Pure protocol-adjacent domain kernel: subjects, endpoints, authorization,
//! budgets, lifecycle, operation evidence, small ports and domain errors.
//!
//! This crate contains no sockets, filesystem access, SQLite, TLS parsing or
//! async runtime adaptation.

mod authorization;
pub mod config;
mod credit;
mod domain;
mod files;
mod hosting;
mod identity;
mod load;
mod operations;
mod persist_error;
mod ports;

pub use authorization::*;
pub use credit::*;
pub use domain::*;
pub use files::*;
pub use hosting::*;
pub use identity::*;
pub use load::*;
pub use operations::*;
pub use persist_error::*;
pub use ports::*;
