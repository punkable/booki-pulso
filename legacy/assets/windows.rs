// Shared Windows Explorer identity. Neither helper opens a console or a tray icon.
fn main() {
    println!("cargo:rerun-if-changed=../assets/brand/Pulso.ico");
    println!("cargo:rerun-if-changed=../assets/brand/Estudio.ico");
    println!("cargo:rerun-if-changed=../assets/windows.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let title = match env!("CARGO_PKG_NAME") {
        "booki-pulso" => "Pulso",
        "booki-estudio" => "Pulso - Estudio",
        _ => unreachable!(),
    };
    let icon = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(if title == "Pulso" {
            "../assets/brand/Pulso.ico"
        } else {
            "../assets/brand/Estudio.ico"
        })
        .display()
        .to_string()
        .replace('\\', "/");
    let version = env!("CARGO_PKG_VERSION");
    let numbers = version.replace('.', ",");
    let text = format!(
        r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numbers},0
PRODUCTVERSION {numbers},0
FILEOS 0x40004
FILETYPE 0x1
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904b0"
  BEGIN
   VALUE "CompanyName", "Booki"
   VALUE "FileDescription", "{title}"
   VALUE "ProductName", "Pulso"
   VALUE "FileVersion", "{version}"
   VALUE "ProductVersion", "{version}"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation", 0x409, 1200
 END
END"#
    );
    let file = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("pulso.rc");
    std::fs::write(&file, text).unwrap();
    embed_resource::compile(&file, embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
