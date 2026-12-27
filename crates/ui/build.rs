//! Embeds the editor's translations (issue #17, `docs/design.md` §31): `locales/<language>/webcraft.tsv` in this repository, with
//! craft-i18n's catalogs beside them when `CRAFT_I18N_DIR` names a checkout (`craft-i18n-build`'s README has the rules).

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if let Err(e) = craft_i18n_build::Catalogs::new("webcraft").app_dir("../../locales").write("craft_i18n.rs") {
        println!("cargo::error={e}");
    }
}
