use std::{env, fs, path::PathBuf};
fn main() {
    println!("cargo:rerun-if-env-changed=PULSE_CAMERA_DLL");
    let mut bytes = Vec::new();
    if env::var_os("CARGO_FEATURE_LIVE").is_some()
        && env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && let Some(path) = env::var_os("PULSE_CAMERA_DLL")
    {
        let path = PathBuf::from(path);
        assert!(path.is_absolute());
        println!("cargo:rerun-if-changed={}", path.display());
        bytes = fs::read(path).expect("Pulse camera build");
        assert!(bytes.starts_with(b"MZ") && bytes.len() > 64);
        let pe = u32::from_le_bytes(bytes[60..64].try_into().unwrap()) as usize;
        assert!(bytes[pe..].starts_with(b"PE\0\0\x64\x86") && bytes[pe + 23] & 0x20 != 0);
        assert!(bytes.windows(17).any(|s| s == b"DllGetClassObject"));
    }
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("camera.dll"),
        bytes,
    )
    .unwrap();
}
