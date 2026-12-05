//! `qb-web-pack`: the tool behind `qb web`. It compiles a program to QIR text with
//! `qb --emit-ir` and writes a page (a folder, or one HTML file) that runs the QIR on the
//! qb-web wasm VM. Nothing is compiled in the browser.

pub mod b64;
pub mod bundle;
pub mod cli;
pub mod html;
pub mod pack;
pub mod runtime;
pub mod scan;
pub mod serve;
