//! Build-time guard for the tree `rust-embed` compiles into the binary.
//!
//! `web/` is embedded whole, so a dependency tree inside it would be shipped in
//! every release and would be readable in a debug build. `src/assets.rs` keeps
//! it out of the embedded set with `#[exclude = "node_modules/**"]`, but a test
//! cannot police that: `rust-embed` fixes the embedded set while compiling, so a
//! directory created afterwards is invisible to the exclusion and the assertion
//! passes no matter what. This script makes the guarantee structural instead:
//! a binary containing `web/node_modules` cannot be produced.
//!
//! The message is Spanish because whoever hits it is a developer on this
//! project, and the advice is to install the CSS engine where it belongs
//! (`.css-engine/`, see `web/build-css.sh`) rather than inside the served tree.

use std::path::{Path, PathBuf};

fn main() {
    // The guard must notice a directory created *after* a successful build, and
    // `web/` is the only input that changes then: watching the missing
    // `web/node_modules` path itself would make cargo treat the script as stale on
    // every build. Watching the directory also matches what `rust-embed` embeds.
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../web");

    let web = Path::new(
        &std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo always defines CARGO_MANIFEST_DIR"),
    )
    .join("../../web");
    let node_modules: PathBuf = web.join("node_modules");

    assert!(
        !node_modules.exists(),
        "web/node_modules existe ({}): un árbol de dependencias dentro de web/ acabaría \
         embebido en el binario y servido a cada móvil. Instala el motor de CSS en \
         .css-engine/ con web/build-css.sh y borra web/node_modules antes de compilar.",
        node_modules.display()
    );
}
