//! The engine for the Android app: `lyrivo_core` behind a few functions that Kotlin calls.
//!
//! What there is to show goes over as JSON, only the parts that changed ([`shown`]); what
//! the user wants comes back as JSON too ([`asks`]). Covers and the light go as pixels.

// Without Android nobody calls them but the tests.
#![cfg_attr(not(target_os = "android"), allow(dead_code))]

mod asks;
mod pair;
mod shown;

#[cfg(target_os = "android")]
mod android;
