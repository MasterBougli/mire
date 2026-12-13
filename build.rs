//! Génère l'icône (.ico) et le manifeste Windows, puis les intègre à l'exécutable.

#[path = "src/icon.rs"]
#[allow(dead_code)]
mod icon;

use std::path::{Path, PathBuf};

fn write_ico(path: &Path, sizes: &[u32]) {
    let pngs: Vec<Vec<u8>> = sizes
        .iter()
        .map(|&s| icon::draw_icon(s).encode_png().expect("encodage PNG"))
        .collect();
    let mut out = Vec::new();
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(sizes.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * sizes.len() as u32;
    for (s, png) in sizes.iter().zip(&pngs) {
        let dim = if *s >= 256 { 0u8 } else { *s as u8 };
        out.extend_from_slice(&[dim, dim, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(png.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for png in &pngs {
        out.extend_from_slice(png);
    }
    std::fs::write(path, out).expect("écriture de l'icône");
}

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="Mire" version="{VERSION}.0"/>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    </windowsSettings>
  </application>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0"
        processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
</assembly>
"#;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/icon.rs");

    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let ico = out.join("mire.ico");
    write_ico(&ico, &[16, 20, 24, 32, 40, 48, 64, 256]);
    let version = env!("CARGO_PKG_VERSION");
    let manifest = out.join("mire.manifest");
    std::fs::write(&manifest, MANIFEST.replace("{VERSION}", version)).unwrap();

    // Informations de version (Propriétés > Détails, Gestionnaire des tâches) : un
    // exécutable bien identifié est mieux traité par SmartScreen et les antivirus.
    let nums: Vec<u32> = version
        .split('.')
        .map(|n| n.parse().unwrap_or(0))
        .chain(std::iter::repeat(0))
        .take(4)
        .collect();
    let comma = nums
        .iter()
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let version_info = format!(
        r#"1 VERSIONINFO
FILEVERSION {comma}
PRODUCTVERSION {comma}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040C04B0"
    BEGIN
      VALUE "CompanyName", "Mire"
      VALUE "FileDescription", "Mire - réticule en overlay"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "mire"
      VALUE "OriginalFilename", "mire.exe"
      VALUE "ProductName", "Mire"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x040C, 1200
  END
END
"#
    );

    let esc = |p: &Path| p.display().to_string().replace('\\', "\\\\");
    let rc = out.join("mire.rc");
    std::fs::write(
        &rc,
        format!(
            "#pragma code_page(65001)\n1 ICON \"{}\"\n1 24 \"{}\"\n{version_info}",
            esc(&ico),
            esc(&manifest)
        ),
    )
    .unwrap();
    embed_resource::compile(&rc, embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
