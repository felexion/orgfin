// SPDX-License-Identifier: GPL-3.0-or-later
//! OrgFin application services.
//!
//! Everything the desktop shell can do, as plain functions over a database
//! connection and a data folder, so it can be tested without a window. Money
//! moves only through [`orgfin_db::postings`]; nothing here builds journal
//! lines. Every change writes one row to the audit log in the same
//! transaction.

pub mod backup;
pub mod booklets;
pub mod budgets;
pub mod calendar;
pub mod cash;
pub mod checks;
pub mod clearance;
pub mod common;
pub mod courses;
pub mod documents;
pub mod enrollment;
pub mod expenses;
pub mod files;
pub mod fines;
pub mod fines_import;
pub mod liquidation;
pub mod lock;
pub mod meeting;
pub mod membership;
pub mod notes;
pub mod notes_import;
pub mod overview;
pub mod packet;
pub mod papers;
pub mod petty;
pub mod plan;
pub mod privacy;
pub mod render;
pub mod resolutions;
pub mod semesters;
pub mod settings;
pub mod soc;
pub mod statements;
pub mod store;
pub mod text;
pub mod turnover;
mod workbook;

pub use common::{AppError, Res};
pub use store::Store;
