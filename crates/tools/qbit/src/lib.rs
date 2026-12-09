//! `qbit`, the package manager of QBNex: installs packages into one store per user, pins
//! a project's versions in qbnex.lock, makes package zips, runs the registry's bot and
//! updates itself.

pub mod cli;
pub mod gh;
pub mod http;
pub mod manifest;
pub mod net;
pub mod new;
pub mod pack;
pub mod platform;
pub mod project;
pub mod range;
pub mod regbot;
pub mod registry;
pub mod resolve;
pub mod selfup;
pub mod store;
