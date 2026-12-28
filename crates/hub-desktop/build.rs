// Puts the built interface (`ui/dist`) and the icon into the program. What may be in the page and when cargo runs this
// again stands in `appkit_embed`; `tools/check-hub-rebuild.py` runs those cases through cargo.

use appkit_embed::{Folder, Pages};

fn main() {
    Pages::new("../../ui")
        .folder(Folder::new("dist"))
        .hint(
            "ui/dist is missing: the hub shows a placeholder page \
             (cd ui && pnpm install --frozen-lockfile && pnpm build)",
        )
        .write();
    appkit_embed::program_icon("../../assets/hub-desktop.res");
}
