# Third-party code

| Project | License | Used in |
|---|---|---|
| [Aeri](https://github.com/grapedjuice/aeri), commit 730d6a0, by grapedjuice and contributors | GPL-3.0 | adapted in `crates/ytm/src/{session,solver,parse,stream,comments}.rs`, `crates/player/src/{buffer,decode}.rs`, `crates/sign-in/src/main.rs`, `crates/app/src/desktop/macos.rs` |
| [Mochi](https://github.com/BardiaT94/Mochi), after [Maia](https://github.com/yappologistic/Maia) by yappologistic | GPL-3.0 | adapted in `crates/app/src/{window,glass,memory,kit,lights}.rs`; the palettes in `crates/core/src/themes.rs` |
| [SongRec](https://github.com/marin-m/SongRec) by marin-m and contributors | GPL-3.0 | adapted in `crates/listen/src/{mark,lib}.rs` |
| [Exo 2](https://github.com/googlefonts/Exo-2.0), [Vazirmatn](https://github.com/rastikerdar/vazirmatn) | OFL-1.1 | fonts in `crates/app/assets`, also in the Android app, license in `OFL.txt` there |
| [GeoNames](https://www.geonames.org) | CC BY 4.0 | the cities and ZIP codes in `crates/core/assets/places.gz`, chosen and packed by `tools/places.py` |
| [yt-dlp/ejs](https://github.com/yt-dlp/ejs) 0.9.0 | Unlicense | `crates/ytm/rules/solver.core.js`, `solver.lib.js` |
| [meriyah](https://github.com/meriyah/meriyah) 7.4.2 | ISC | inside `solver.lib.js` |
| [astring](https://github.com/davidbonnet/astring) 1.9.0 | MIT | inside `solver.lib.js` |

The Rust crates in `Cargo.lock` keep their own licenses.
