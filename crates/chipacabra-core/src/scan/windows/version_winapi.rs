//! `GetFileVersionInfo` fallback for executables `pelite` cannot parse.
//!
//! The Win32 version APIs are unsafe C APIs, so this module is the single
//! place in the crate where `unsafe` is allowed; the safety of every block is
//! documented at the call site.

#![expect(
    unsafe_code,
    reason = "GetFileVersionInfo and VerQueryValue are unsafe Win32 APIs"
)]

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows_sys::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};

use crate::model::ExeMeta;
use crate::scan::normalize::non_empty;

/// Reads version metadata through the Win32 API.
pub(super) fn read_exe_meta(path: &Path) -> Option<ExeMeta> {
    let file: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    // SAFETY: `file` is a NUL-terminated wide string that outlives the call;
    // the handle output is optional and null is accepted.
    let size = unsafe { GetFileVersionInfoSizeW(file.as_ptr(), std::ptr::null_mut()) };
    if size == 0 {
        return None;
    }
    let mut buffer = vec![0u8; size as usize];
    // SAFETY: `buffer` is exactly `size` bytes, the length reported above,
    // and `file` is still NUL-terminated and alive.
    let loaded = unsafe { GetFileVersionInfoW(file.as_ptr(), 0, size, buffer.as_mut_ptr().cast()) };
    if loaded == 0 {
        return None;
    }

    let fixed = query(&buffer, "\\").and_then(|(pointer, length)| {
        (length >= 52).then(|| {
            // SAFETY: the API returned `length` valid bytes at `pointer`.
            let bytes = unsafe { std::slice::from_raw_parts(pointer, length as usize) };
            let word = |offset: usize| {
                u32::from_le_bytes([
                    bytes[offset],
                    bytes[offset + 1],
                    bytes[offset + 2],
                    bytes[offset + 3],
                ])
            };
            (
                format_version(word(8), word(12)),
                format_version(word(16), word(20)),
            )
        })
    });
    let (file_version, product_version) = fixed.unwrap_or_default();

    let language = translation(&buffer).unwrap_or((0x0409, 0x04b0));
    let string = |key: &str| {
        let block = format!(
            r"\StringFileInfo\{:04x}{:04x}\{key}",
            language.0, language.1
        );
        query_utf16(&buffer, &block).and_then(|value| non_empty(&value))
    };

    Some(ExeMeta {
        product_name: string("ProductName"),
        company_name: string("CompanyName"),
        file_description: string("FileDescription"),
        file_version: string("FileVersion").or(file_version),
        product_version: string("ProductVersion").or(product_version),
    })
}

/// Queries a raw sub-block, returning a pointer and its byte length.
fn query(buffer: &[u8], sub_block: &str) -> Option<(*const u8, u32)> {
    let block: Vec<u16> = sub_block.encode_utf16().chain([0]).collect();
    let mut pointer: *mut core::ffi::c_void = std::ptr::null_mut();
    let mut length = 0u32;
    // SAFETY: `buffer` holds the data returned by `GetFileVersionInfoW`,
    // `block` is NUL-terminated, and both out-pointers are valid for writes.
    let found = unsafe {
        VerQueryValueW(
            buffer.as_ptr().cast(),
            block.as_ptr(),
            &raw mut pointer,
            &raw mut length,
        )
    };
    (found != 0 && !pointer.is_null() && length > 0)
        .then(|| (pointer.cast::<u8>().cast_const(), length))
}

/// The language and code page pairs listed in `VarFileInfo\Translation`.
fn translation(buffer: &[u8]) -> Option<(u16, u16)> {
    let (pointer, length) = query(buffer, r"\VarFileInfo\Translation")?;
    if length < 4 {
        return None;
    }
    // SAFETY: the API reported at least four valid bytes at `pointer`.
    let bytes = unsafe { std::slice::from_raw_parts(pointer, 4) };
    let language = u16::from_le_bytes([bytes[0], bytes[1]]);
    let code_page = u16::from_le_bytes([bytes[2], bytes[3]]);
    Some((language, code_page))
}

/// Queries a UTF-16 string sub-block.
fn query_utf16(buffer: &[u8], sub_block: &str) -> Option<String> {
    let (pointer, length) = query(buffer, sub_block)?;
    // `length` is counted in characters for string blocks. The bytes are
    // copied through a byte slice, so no alignment of `pointer` is assumed.
    // SAFETY: the API returned `length` UTF-16 characters at `pointer`.
    let bytes = unsafe { std::slice::from_raw_parts(pointer, length as usize * 2) };
    let words: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    Some(
        String::from_utf16_lossy(&words)
            .trim_end_matches('\0')
            .to_owned(),
    )
}

/// Formats a two-word version, dropping the all-zero value.
fn format_version(ms: u32, ls: u32) -> Option<String> {
    let version = format!("{}.{}.{}.{}", ms >> 16, ms & 0xffff, ls >> 16, ls & 0xffff);
    (version != "0.0.0.0").then_some(version)
}
