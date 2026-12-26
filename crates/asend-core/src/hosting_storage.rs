//! Filesystem capacity probe used by hosting capacity admission and health.
//!
//! This adapter is deliberately small and fails closed: unsupported platforms
//! report [`HostingStorageProbeError::Unavailable`] instead of guessing free
//! space.

use std::path::Path;

use asend_kernel::{HostingStorageProbe, HostingStorageProbeError, HostingStorageSnapshot};

#[derive(Debug, Default, Clone, Copy)]
pub struct SystemHostingStorageProbe;

impl HostingStorageProbe for SystemHostingStorageProbe {
    fn probe(&self, data_dir: &Path) -> Result<HostingStorageSnapshot, HostingStorageProbeError> {
        let metadata = std::fs::metadata(data_dir).map_err(map_io_error)?;
        if !metadata.is_dir() {
            return Err(HostingStorageProbeError::Unavailable);
        }
        if metadata.permissions().readonly() {
            return Ok(HostingStorageSnapshot {
                free_bytes: 0,
                read_only: true,
            });
        }
        let free_bytes = platform_free_bytes(data_dir)?;
        Ok(HostingStorageSnapshot {
            free_bytes,
            read_only: false,
        })
    }
}

#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
fn platform_free_bytes(path: &Path) -> Result<u64, HostingStorageProbeError> {
    use std::ffi::CString;
    use std::os::raw::{c_char, c_int, c_ulong};
    use std::os::unix::ffi::OsStrExt;

    #[repr(C)]
    struct StatVfs {
        f_bsize: c_ulong,
        f_frsize: c_ulong,
        f_blocks: c_ulong,
        f_bfree: c_ulong,
        f_bavail: c_ulong,
        f_files: c_ulong,
        f_ffree: c_ulong,
        f_favail: c_ulong,
        f_fsid: c_ulong,
        f_flag: c_ulong,
        f_namemax: c_ulong,
        __f_spare: [c_int; 6],
    }

    extern "C" {
        fn statvfs(path: *const c_char, buf: *mut StatVfs) -> c_int;
    }

    let path = CString::new(path.as_os_str().as_bytes())
        .map_err(|_| HostingStorageProbeError::Unavailable)?;
    let mut stats = std::mem::MaybeUninit::<StatVfs>::zeroed();
    // SAFETY: `path` is a valid NUL-terminated C string and `stats` points to a
    // properly sized writable `StatVfs` for the current 64-bit Linux ABI.
    let result = unsafe { statvfs(path.as_ptr(), stats.as_mut_ptr()) };
    if result != 0 {
        return Err(map_io_error(std::io::Error::last_os_error()));
    }
    // SAFETY: statvfs returned zero, so it initialized the structure.
    let stats = unsafe { stats.assume_init() };
    let block_size = if stats.f_frsize == 0 {
        stats.f_bsize
    } else {
        stats.f_frsize
    };
    Ok(stats.f_bavail.saturating_mul(block_size))
}

#[cfg(windows)]
fn platform_free_bytes(path: &Path) -> Result<u64, HostingStorageProbeError> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            directory_name: *const u16,
            free_bytes_available: *mut u64,
            total_bytes: *mut u64,
            total_free_bytes: *mut u64,
        ) -> i32;
    }

    let path: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut available = 0u64;
    let mut total = 0u64;
    let mut total_free = 0u64;
    // SAFETY: the UTF-16 path is NUL terminated and output pointers are valid.
    let result =
        unsafe { GetDiskFreeSpaceExW(path.as_ptr(), &mut available, &mut total, &mut total_free) };
    if result == 0 {
        return Err(map_io_error(std::io::Error::last_os_error()));
    }
    Ok(available)
}

#[cfg(not(any(all(target_os = "linux", target_pointer_width = "64"), windows)))]
fn platform_free_bytes(_path: &Path) -> Result<u64, HostingStorageProbeError> {
    Err(HostingStorageProbeError::Unavailable)
}

fn map_io_error(error: std::io::Error) -> HostingStorageProbeError {
    if error.kind() == std::io::ErrorKind::PermissionDenied {
        return HostingStorageProbeError::PermissionDenied;
    }
    let code = error.raw_os_error();
    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    {
        match code {
            Some(28) => return HostingStorageProbeError::Full,
            Some(30) => return HostingStorageProbeError::ReadOnly,
            Some(13) | Some(1) => return HostingStorageProbeError::PermissionDenied,
            _ => {}
        }
    }
    #[cfg(windows)]
    {
        match code {
            Some(112) | Some(39) => return HostingStorageProbeError::Full,
            Some(19) => return HostingStorageProbeError::ReadOnly,
            Some(5) => return HostingStorageProbeError::PermissionDenied,
            _ => {}
        }
    }
    let _ = code;
    HostingStorageProbeError::Unavailable
}
