// Embeds the translation catalogues as `CRAFT_I18N` (docs/07 §12.6): the app's own, `i18n/<locale>/retirecraft.tsv`
// at the repository root, and, when CRAFT_I18N_DIR names a storytold/craft-i18n checkout, the rows of that too.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if let Err(e) = craft::i18n_build::Catalogs::new("retirecraft").app_dir("../../i18n").write("craft_i18n.rs") {
        println!("cargo::error={e}");
    }
}
