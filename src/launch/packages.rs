//! Resolve registered Store application IDs when a click requests a packaged app.

use std::mem::size_of;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS};
use windows_sys::Win32::Storage::Packaging::Appx::{
    ClosePackageInfo, GetPackageApplicationIds, GetPackagesByPackageFamily, OpenPackageInfoByFullName,
    _PACKAGE_INFO_REFERENCE,
};

pub fn applications(family: &str) -> Vec<String> {
    let family_wide = crate::wide(family);
    let mut count = 0;
    let mut length = 0;
    unsafe {
        if GetPackagesByPackageFamily(family_wide.as_ptr(), &mut count, null_mut(), &mut length, null_mut())
            != ERROR_INSUFFICIENT_BUFFER
        {
            return vec![];
        }
        let mut names = vec![null_mut(); count as usize];
        let mut buffer = vec![0u16; length as usize];
        if GetPackagesByPackageFamily(
            family_wide.as_ptr(), &mut count, names.as_mut_ptr(), &mut length, buffer.as_mut_ptr(),
        ) != ERROR_SUCCESS {
            return vec![];
        }
        let prefix = format!("{family}!");
        names.into_iter().take(count as usize).filter(|name| !name.is_null()).flat_map(|name| {
            let mut package = null_mut();
            if OpenPackageInfoByFullName(name, 0, &mut package) != ERROR_SUCCESS {
                return vec![];
            }
            let apps = read_application_ids(package);
            ClosePackageInfo(package);
            apps
        }).filter(|id| id.starts_with(&prefix)).collect()
    }
}

unsafe fn read_application_ids(package: *const _PACKAGE_INFO_REFERENCE) -> Vec<String> {
    let mut length = 0;
    let mut count = 0;
    if GetPackageApplicationIds(package, &mut length, null_mut(), &mut count) != ERROR_INSUFFICIENT_BUFFER {
        return vec![];
    }
    // Windows puts an array of pointers first, followed by UTF-16 strings in the same buffer.
    let mut buffer = vec![0usize; (length as usize).div_ceil(size_of::<usize>())];
    if GetPackageApplicationIds(package, &mut length, buffer.as_mut_ptr().cast(), &mut count) != ERROR_SUCCESS {
        return vec![];
    }
    let start = buffer.as_ptr() as usize;
    let offset = count as usize * size_of::<usize>();
    let strings = std::slice::from_raw_parts(buffer.as_ptr().cast::<u16>(), length as usize / size_of::<u16>());
    buffer.iter().take(count as usize).filter_map(|&pointer| {
        let byte = pointer.checked_sub(start)?;
        if byte < offset || byte % size_of::<u16>() != 0 { return None; }
        let tail = strings.get(byte / size_of::<u16>()..)?;
        let end = tail.iter().position(|&unit| unit == 0)?;
        String::from_utf16(&tail[..end]).ok()
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_only_application_ids_from_the_requested_family() {
        let family = "Microsoft.WindowsCalculator_8wekyb3d8bbwe";
        let family_wide = crate::wide(family);
        let mut count = 0;
        let mut length = 0;
        let present = unsafe {
            GetPackagesByPackageFamily(family_wide.as_ptr(), &mut count, null_mut(), &mut length, null_mut())
                == ERROR_INSUFFICIENT_BUFFER
        };
        let apps = applications(family);
        if present {
            assert!(apps.iter().any(|id| id == "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"));
        } else {
            assert!(apps.is_empty());
        }
        assert!(applications("Halo.MissingPackage_123456789abcd").is_empty());
    }
}
