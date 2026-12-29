# Third-party code

| Project | License | Used in |
|---|---|---|
| [Aeri](https://github.com/grapedjuice/aeri), commit 730d6a0, by grapedjuice and contributors | GPL-3.0 | adapted in `crates/ytm/src/{session,solver,parse,stream}.rs`, `crates/player/src/{buffer,decode}.rs`, `crates/login/src/lib.rs` |
| [yt-dlp/ejs](https://github.com/yt-dlp/ejs) 0.9.0 | Unlicense | `crates/ytm/rules/solver.core.js`, `solver.lib.js` |
| [meriyah](https://github.com/meriyah/meriyah) 7.4.2 | ISC | inside `solver.lib.js` |
| [astring](https://github.com/davidbonnet/astring) 1.9.0 | MIT | inside `solver.lib.js` |

The Rust crates in `Cargo.lock` keep their own licenses.
