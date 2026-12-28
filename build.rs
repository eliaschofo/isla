// El manifiesto va adentro del exe: escala por monitor, rutas largas y UTF-8.
fn main() {
    let aca = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rerun-if-changed=isla.manifest");
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{aca}/isla.manifest");
    println!("cargo:rustc-link-arg-bins=/MANIFESTUAC:NO");
}
