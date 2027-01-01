//! Gives a finished program its icon, its name and its manifest: `cargo run -p fan-desktop --example dress -- PROGRAM ICON`.
//! Compilers for resources come with toolchains this project does without, and Windows itself can do it.
#[cfg(windows)]
fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let [_, program, icon] = args.as_slice() else { panic!("dress PROGRAM ICON") };
    windows::dress(program, &std::fs::read(icon)?)
}
#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
mod windows {
    use std::{io, ptr};

    use windows_sys::Win32::System::LibraryLoader::{BeginUpdateResourceW, EndUpdateResourceW, UpdateResourceW};

    const ICON: u16 = 3;
    const GROUP_ICON: u16 = 14;
    const VERSION: u16 = 16;
    const MANIFEST: u16 = 24;
    const SHARP: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings><dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness></windowsSettings></application>
</assembly>
"#;

    pub fn dress(program: &str, icon: &[u8]) -> io::Result<()> {
        let mut all = vec![(MANIFEST, 1, SHARP.as_bytes().to_vec()), (VERSION, 1, version())];
        // An .ico says where each picture is in the file; inside a program it says its number instead.
        let count = u16::from_le_bytes([icon[4], icon[5]]);
        let mut group = icon[..6].to_vec();
        for n in 0..count {
            let entry = &icon[6 + 16 * n as usize..][..16];
            let part = |at: usize| u32::from_le_bytes([entry[at], entry[at + 1], entry[at + 2], entry[at + 3]]) as usize;
            all.push((ICON, n + 1, icon[part(12)..][..part(8)].to_vec()));
            group.extend(&entry[..12]);
            group.extend((n + 1).to_le_bytes());
        }
        all.push((GROUP_ICON, 1, group));

        let name: Vec<u16> = program.encode_utf16().chain([0]).collect();
        // SAFETY: the name ends with a zero; types and names are numbers, given as Windows wants them; the data outlives each call.
        unsafe {
            let file = BeginUpdateResourceW(name.as_ptr(), 0);
            let mut fine = !file.is_null();
            for (kind, id, data) in &all {
                fine = fine
                    && UpdateResourceW(
                        file,
                        ptr::without_provenance(*kind as usize),
                        ptr::without_provenance(*id as usize),
                        0,
                        data.as_ptr().cast(),
                        data.len() as u32,
                    ) != 0;
            }
            if fine && EndUpdateResourceW(file, 0) != 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
        }
    }

    /// One piece of what the properties of a file show: length, length of the value, kind, name, value, and what belongs to it.
    fn piece(name: &str, value: &[u8], text: bool, inside: &[Vec<u8>]) -> Vec<u8> {
        let mut out = vec![0; 4];
        out.extend(u16::from(text).to_le_bytes());
        out.extend(name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        let whole = |out: &mut Vec<u8>| out.resize(out.len().next_multiple_of(4), 0);
        whole(&mut out);
        out.extend(value);
        for part in inside {
            whole(&mut out);
            out.extend(part);
        }
        let (all, own) = (out.len() as u16, (value.len() / if text { 2 } else { 1 }) as u16);
        out[..2].copy_from_slice(&all.to_le_bytes());
        out[2..4].copy_from_slice(&own.to_le_bytes());
        out
    }
    fn version() -> Vec<u8> {
        let version = env!("CARGO_PKG_VERSION");
        let numbers: Vec<u32> = version.split('.').map(|n| n.parse().unwrap_or(0)).collect();
        let (high, low) = (numbers[0] << 16 | numbers[1], numbers[2] << 16);
        // Signature, layout, version of the file and of the product, flags, Windows, a program.
        let fixed: Vec<u8> = [0xFEEF_04BD, 0x1_0000, high, low, high, low, 0x3F, 0, 0x4_0004, 1, 0, 0, 0]
            .iter()
            .flat_map(|n: &u32| n.to_le_bytes())
            .collect();
        let text = |name: &str, value: &str| {
            piece(name, &value.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<_>>(), true, &[])
        };
        let texts = [
            text("CompanyName", "繁星"),
            text("FileDescription", "繁星"),
            text("FileVersion", version),
            text("ProductName", "繁星"),
            text("ProductVersion", version),
        ];
        let table = piece("StringFileInfo", &[], true, &[piece("080404b0", &[], true, &texts)]);
        let languages = piece("VarFileInfo", &[], true, &[piece("Translation", &[0x04, 0x08, 0xb0, 0x04], false, &[])]);
        piece("VS_VERSION_INFO", &fixed, false, &[table, languages])
    }
}
