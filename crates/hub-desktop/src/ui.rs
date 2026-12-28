//! The files of the user interface, held in memory (`appkit_hub::pages`): the built UI (`ui/dist`) that `build.rs` puts
//! into the program.

pub use appkit_hub::pages::{UiFile, UiFiles};

/// What a test of the page says when the binary was built without `ui/dist` (it then carries the placeholder page of
/// the kit), and the step that builds it.
pub const NOT_BUILT: &str =
    "the interface is not built (no ui/dist when the crate was built): run \
     `cd ui && pnpm install --frozen-lockfile && pnpm build`, then build and test again";

/// The interface that is part of this program (empty when it was built without `ui/dist`).
#[must_use]
pub fn embedded() -> UiFiles {
    appkit_hub::embedded_pages!()
}
