//! How fast GLPI is, and where the time goes.
//!
//! ABOUT GLPI, NOT ABOUT THIS DASHBOARD. Every figure here is a reading of
//! the install being watched - PHP answering its own endpoints, and MariaDB
//! answering a query of the shape GLPI's list views run. This app's own
//! latency is deliberately absent: it is the instrument, and an instrument
//! that reports on itself invites tuning the wrong thing.
//!
//! WHY THE COMPARISON IS THE POINT. A millisecond count on its own says
//! nothing - nobody knows whether 20 ms is good. The two numbers beside each
//! other do say something: what a GLPI request costs, and what the database
//! inside it costs. When the second is a rounding error against the first,
//! the database is not what to tune, however tempting its 137 settings are.
//! If that ratio ever closes, this page is where it shows.
use crate::api;
use crate::app::Route;
use crate::components::{FetchError, InfoButton, Panel, TuningField};
use dioxus::prelude::*;
use dioxus_router::Link;

// One file per page, plus the charts two of them share. Split out of
// pages/perf.rs on 2026-12-04.
mod charts;
mod history;
mod nginx;
mod overview;
mod php;

use charts::*;

pub use history::PerfHistory;
pub use nginx::PerfNginx;
pub use overview::Perf;
pub use php::PerfPhp;
