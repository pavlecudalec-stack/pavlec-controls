//! Embedded verified TrueKeys Custom runtime artifacts (`payload/`).

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use sha2::{Digest, Sha256};

pub const RUNTIME_VERSION: &str = "0.6.2-custom";

pub const STANDIN_DLL: &[u8] = include_bytes!("../../payload/amd_fidelityfx_loader_xbox.dll");
pub const STANDIN_SHA256: &str =
    "cd9ddb43b359a57758c7594af2f75317c9e2a7ebcd16df01893e8c84a8cadd1e";

pub const ICONS_GFX: &[u8] = include_bytes!("../../payload/input_icons_truekeys.gfx");
pub const ICONS_SHA256: &str =
    "8fd8e6cad027601cecc071fe74316ec555707fa398a717ae36fc4516f5391f88";

pub const DEFAULT_INI: &str = include_str!("../../payload/presets/rdr2_gta6_tkl.ini");
pub const DEFAULT_INI_SHA256: &str =
    "e02860ae8d763692e2b1ca2543746a9a6ba515ca34c6ffe3511ff43c1f9d0597";

pub fn sha256_bytes(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    hex_lower(&digest)
}

pub fn sha256_file(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex_lower(&hasher.finalize()))
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_payload_matches_expected_sha256() {
        assert_eq!(sha256_bytes(STANDIN_DLL), STANDIN_SHA256);
        assert_eq!(sha256_bytes(ICONS_GFX), ICONS_SHA256);
        assert_eq!(sha256_bytes(DEFAULT_INI.as_bytes()), DEFAULT_INI_SHA256);
    }

    #[test]
    fn embedded_standin_is_valid_truekeys_dll() {
        assert_eq!(&STANDIN_DLL[..2], b"MZ");
        assert!(
            STANDIN_DLL
                .windows(b"truekeys_dll_main".len())
                .any(|w| w == b"truekeys_dll_main")
        );
        assert!(
            STANDIN_DLL
                .windows(b"amd_fidelityfx_loader_xbox_original.dll".len())
                .any(|w| w == b"amd_fidelityfx_loader_xbox_original.dll")
        );
    }
}
