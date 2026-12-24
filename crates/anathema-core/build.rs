//! The core embeds a licence text from the drivers, which are a submodule.
fn main() {
    let file = "../../tools/m27/kext/AnathemaACPIPlatform/acpica/LICENSE.BSD-3-Clause";
    println!("cargo:rerun-if-changed={file}");
    if !std::path::Path::new(file).is_file() {
        eprintln!("The drivers are missing (tools/m27/kext is empty). Run: git submodule update --init");
        std::process::exit(1);
    }
}
