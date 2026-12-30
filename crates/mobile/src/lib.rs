//! The engine for the apps on phones: `lyrivo_core` behind a few functions, for Android that
//! Kotlin calls, for iOS in C.
//!
//! What there is to show goes over as JSON, only the parts that changed ([`shown`]); what
//! the user wants comes back as JSON too ([`asks`]). Covers and the light go as pixels.

// Elsewhere nobody calls them but the tests.
#![cfg_attr(not(any(target_os = "android", target_os = "ios")), allow(dead_code))]

mod asks;
mod bell;
mod looks;
#[cfg_attr(target_os = "ios", allow(dead_code))]
mod pair;
mod shown;

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "ios")]
mod ios;
