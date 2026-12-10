//! bindaru core: no root, no network, no Qt. Everything here is pure so it can be tested anywhere.
pub mod aur;
pub mod config;
pub mod failure;
pub mod foreign;
pub mod guard;
pub mod icons;
pub mod keep;
pub mod names;
pub mod parse;
pub mod pkg;
pub mod plan;
pub mod protocol;
pub mod repos;
pub mod review;
pub mod scan;
pub mod uq_diag;
#[allow(dead_code)]
#[rustfmt::skip]
pub mod uq_handoff;
