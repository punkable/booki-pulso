//! Regenerate the two scalable app symbols from the approved master.
use std::{fs, io, path::Path};
fn main() -> io::Result<()> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/brand");
    let original = fs::read_to_string(folder.join("isotipo.svg"))?;
    let face = original.replace(
        r#" width="320" height="320" role="img" aria-label="Pulso""#,
        "",
    );
    let start = face
        .find(r##"<path fill="#fff""##)
        .ok_or(io::ErrorKind::InvalidData)?;
    let end = start + face[start..].find("/>").ok_or(io::ErrorKind::InvalidData)? + 2;
    let mut editor = face.clone();
    editor.replace_range(start..end,r##"<path stroke="#fff" stroke-width="22" stroke-linecap="round" d="M55 191h54m-20 43h54"/><path stroke="#302f35" stroke-width="13" stroke-linecap="round" d="M130 171v39"/>"##);
    fs::write(folder.join("dock/pulso.svg"), face)?;
    fs::write(folder.join("dock/estudio.svg"), editor)
}
