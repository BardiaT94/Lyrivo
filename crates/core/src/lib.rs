//! Lyrivo without its window: the account, the library, the pages, what plays and what is
//! edited. It knows nothing of how that is drawn, nor of the system it runs on: what it needs
//! of that, the app hands it as a [`system::System`].

pub mod about;
pub mod accounts;
pub mod arrange;
pub mod backend;
pub mod concerts;
pub mod deck;
pub mod downloads;
pub mod edits;
pub mod hearing;
pub mod speaking;
pub mod keeping;
pub mod light;
pub mod pages;
pub mod pictures;
pub mod places;
pub mod releases;
pub mod system;
pub mod talk;
pub mod theme;
pub mod themes;
pub mod translation;
pub mod updates;

pub use lyrics::translate::{LANGUAGES, name as language};
