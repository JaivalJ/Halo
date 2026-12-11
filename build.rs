use std::env;
use std::fmt::Write;
use std::fs;
use std::path::PathBuf;

const LANGUAGE: u16 = 0x0409;
const CODE_PAGE: u16 = 1200;

fn main() {
    println!("cargo:rerun-if-changed=LICENSE");
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "windows" {
        return;
    }

    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let version = version_info();
    if env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc" {
        // The MSVC linker accepts a .res file and merges it with other resources.
        let mut resource = Vec::new();
        res_entry(&mut resource, 0, 0, 0, &[]);
        res_entry(&mut resource, 16, 1, LANGUAGE, &version);
        let path = out.join("version.res");
        fs::write(&path, resource).unwrap();
        println!("cargo:rustc-link-arg={}", path.display());
    } else {
        // GNU ld needs a COFF resource section. Rust's assembler emits the RVA relocation.
        let mut asm = format!(r#"
            .section .rsrc,"dr"
            .p2align 2
        .Lresource_root:
            .long 0, 0
            .short 0, 0, 0, 1
            .long 16, .Lresource_type - .Lresource_root + 0x80000000
        .Lresource_type:
            .long 0, 0
            .short 0, 0, 0, 1
            .long 1, .Lresource_id - .Lresource_root + 0x80000000
        .Lresource_id:
            .long 0, 0
            .short 0, 0, 0, 1
            .long {LANGUAGE}, .Lresource_data - .Lresource_root
        .Lresource_data:
            .rva .Lversion_info
            .long {}, {CODE_PAGE}, 0
        .Lversion_info:
        "#, version.len());
        for byte in version {
            writeln!(asm, "    .byte {byte}").unwrap();
        }
        fs::write(out.join("version.s"), asm).unwrap();
    }
}

fn version_info() -> Vec<u8> {
    let version = env!("CARGO_PKG_VERSION");
    let major = env!("CARGO_PKG_VERSION_MAJOR").parse::<u16>().unwrap();
    let minor = env!("CARGO_PKG_VERSION_MINOR").parse::<u16>().unwrap();
    let patch = env!("CARGO_PKG_VERSION_PATCH").parse::<u16>().unwrap();
    let ms = (u32::from(major) << 16) | u32::from(minor);
    let ls = u32::from(patch) << 16;
    let copyright = include_str!("LICENSE").lines().find(|line| line.starts_with("Copyright ")).unwrap();

    let strings = [
        ("ProductName", "Halo"), ("FileDescription", "Halo"), ("CompanyName", "JaivalJ"),
        ("LegalCopyright", copyright), ("FileVersion", version), ("ProductVersion", version),
    ].map(|(key, text)| {
        let value = utf16(text);
        block(key, &value, (value.len() / 2) as u16, 1, &[])
    });
    let table = format!("{LANGUAGE:04X}{CODE_PAGE:04X}");
    let string_info = block("StringFileInfo", &[], 0, 1, &[block(&table, &[], 0, 1, &strings)]);
    let translation = [LANGUAGE, CODE_PAGE].map(u16::to_le_bytes).concat();
    let var_info = block("VarFileInfo", &[], 0, 1, &[block("Translation", &translation, 4, 0, &[])]);

    // VS_FIXEDFILEINFO: signature, structure version, file and product versions,
    // flags mask and flags, Windows NT, application type, subtype and file date.
    let fixed = [0xFEEF04BD_u32, 0x00010000, ms, ls, ms, ls, 0x3f, 0, 0x00040004, 1, 0, 0, 0]
        .map(u32::to_le_bytes).concat();
    block("VS_VERSION_INFO", &fixed, fixed.len() as u16, 0, &[string_info, var_info])
}

fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

fn align_dword(bytes: &mut Vec<u8>) {
    bytes.resize(bytes.len().next_multiple_of(4), 0);
}

fn block(key: &str, value: &[u8], value_len: u16, kind: u16, children: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = [0, value_len, kind].map(u16::to_le_bytes).concat();
    bytes.extend(utf16(key));
    align_dword(&mut bytes);
    bytes.extend_from_slice(value);
    for child in children {
        align_dword(&mut bytes);
        bytes.extend_from_slice(child);
    }
    let length = u16::try_from(bytes.len()).unwrap().to_le_bytes();
    bytes[..2].copy_from_slice(&length);
    bytes
}

fn res_entry(out: &mut Vec<u8>, kind: u16, id: u16, language: u16, value: &[u8]) {
    let header = [u32::try_from(value.len()).unwrap(), 32].map(u32::to_le_bytes).concat();
    out.extend(header);
    // Numeric type and ID, data version, memory flags, language, version, characteristics.
    let fields = [0xffff, kind, 0xffff, id, 0, 0, 0, language, 0, 0, 0, 0];
    out.extend(fields.into_iter().flat_map(u16::to_le_bytes));
    out.extend_from_slice(value);
    align_dword(out);
}
