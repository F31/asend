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
mod hosting_platform_approval;
mod hosting_remote;
mod hosting_wire;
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
pub use hosting_platform_approval::*;
pub use hosting_remote::*;
pub use hosting_wire::*;
pub use identity::*;
pub use load::*;
pub use operations::*;
pub use persist_error::*;
pub use ports::*;
