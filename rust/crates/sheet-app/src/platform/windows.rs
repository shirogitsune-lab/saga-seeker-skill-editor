// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

//! Isolated Windows Win32 FFI for file identity, non-overwriting rename, and `ReplaceFileW`.
//!
//! All `unsafe` blocks in `sheet-app` are confined to this module with explicit `SAFETY:` proofs
//! and RAII handle ownership (`OwnedHandle`).

#![expect(unsafe_code)]

use std::ffi::{OsStr, OsString};
use std::fs::OpenOptions;
use std::io::Write as _;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicU64, Ordering};

use sha2::{Digest, Sha256};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_FILENAME_EXCED_RANGE,
    ERROR_SHARING_VIOLATION, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CreateFileW, DELETE, FILE_ATTRIBUTE_NORMAL, FILE_DISPOSITION_INFO,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_GENERIC_READ, FILE_NAME_NORMALIZED, FILE_RENAME_INFO,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FileDispositionInfo, FileRenameInfo,
    GetFileInformationByHandle, GetFinalPathNameByHandleW, OPEN_EXISTING, ReadFile, ReplaceFileW,
    SYNCHRONIZE, SetFileInformationByHandle,
};

use crate::identity::{FileIdentity, Sha256Digest, TargetProbe, TargetSnapshot};
use crate::{AppError, Win32Error};

const MAX_TEMP_ATTEMPTS: u32 = 64;
const MAX_BACKUP_ATTEMPTS: u32 = 64;
const READ_CHUNK_SIZE: usize = 64 * 1024;
static UNIQUE_COUNTER: AtomicU64 = AtomicU64::new(1);

/// RAII wrapper ensuring every valid Win32 `HANDLE` is closed on all return paths.
struct OwnedHandle(HANDLE);

impl OwnedHandle {
    fn from_raw(raw: HANDLE) -> Option<Self> {
        if raw == INVALID_HANDLE_VALUE || raw.is_null() {
            None
        } else {
            Some(Self(raw))
        }
    }

    fn raw(&self) -> HANDLE {
        self.0
    }
}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: `self.0` was validated non-null and non-INVALID_HANDLE_VALUE in `from_raw`
        // and is owned exclusively by this `OwnedHandle`.
        unsafe {
            CloseHandle(self.0);
        }
    }
}

fn to_wide_null(path: &Path) -> Vec<u16> {
    OsStr::new(path).encode_wide().chain(Some(0)).collect()
}

/// Probes a file path using a single Win32 handle to obtain physical identity, final path,
/// and SHA-256 hash without TOCTOU between identity and content read.
///
/// Only `ERROR_FILE_NOT_FOUND` (2) maps to `TargetProbe::NotFound`.
/// `ERROR_ACCESS_DENIED` (5), sharing violations (32/33), and other errors map to `Indeterminate`.
pub fn probe_file(path: &Path) -> TargetProbe {
    let wide = to_wide_null(path);
    // SAFETY: `wide` is NUL-terminated UTF-16; all pointer parameters are valid or null.
    let raw = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            ptr::null_mut(),
        )
    };
    let Some(handle) = OwnedHandle::from_raw(raw) else {
        // SAFETY: Called immediately after CreateFileW failed, before any other Win32/CRT call.
        let code = unsafe { GetLastError() };
        if code == ERROR_FILE_NOT_FOUND {
            return TargetProbe::NotFound;
        }
        return TargetProbe::Indeterminate {
            code,
            message: format_win32_reason(code),
        };
    };

    // SAFETY: `BY_HANDLE_FILE_INFORMATION` is a plain Win32 POD struct where all-zero bits are valid.
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: `handle.raw()` is a valid open handle; `info` is properly aligned and initialized.
    let ok = unsafe { GetFileInformationByHandle(handle.raw(), &mut info) };
    if ok == 0 {
        // SAFETY: Captured immediately after GetFileInformationByHandle failure.
        let code = unsafe { GetLastError() };
        return TargetProbe::Indeterminate {
            code,
            message: format!("GetFileInformationByHandle failed ({code})"),
        };
    }

    let final_path = get_final_path(&handle).unwrap_or_else(|| path.to_path_buf());
    let sha256 = match hash_from_handle(&handle) {
        Ok(digest) => digest,
        Err(code) => {
            return TargetProbe::Indeterminate {
                code,
                message: format!("ReadFile failed ({code})"),
            };
        }
    };

    let file_size = (u64::from(info.nFileSizeHigh) << 32) | u64::from(info.nFileSizeLow);
    let last_write_time = (u64::from(info.ftLastWriteTime.dwHighDateTime) << 32)
        | u64::from(info.ftLastWriteTime.dwLowDateTime);

    TargetProbe::Existing {
        identity: FileIdentity {
            volume_serial: info.dwVolumeSerialNumber,
            file_index_high: info.nFileIndexHigh,
            file_index_low: info.nFileIndexLow,
            final_path,
        },
        file_size,
        last_write_time,
        sha256,
    }
}

/// Reads the full bytes of `path` and captures its [`TargetSnapshot`] (physical identity, size,
/// last-write time, and SHA-256) from a single Win32 file handle (AUD-65 / AUD-67).
///
/// Guarantees and residual race boundary (AUD-67):
/// - Reading metadata (`GetFileInformationByHandle`) and content (`ReadFile`) on the same handle
///   eliminates path re-resolution races and verifies `bytes.len() == file_size`.
/// - Subsequent saves re-verify all four `InitialOriginalPin` fields at Stage 1, Stage 7, and Stage 8-1.
/// - Because the handle opens with `FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE`,
///   concurrent external writes during `open_file` are NOT excluded; this function reduces path
///   re-resolution races rather than guaranteeing complete TOCTOU elimination.
pub fn read_file_with_snapshot(path: &Path) -> Result<(Vec<u8>, TargetSnapshot), AppError> {
    let wide = to_wide_null(path);
    // SAFETY: `wide` is NUL-terminated UTF-16; all pointer parameters are valid or null.
    let raw = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            ptr::null_mut(),
        )
    };
    let Some(handle) = OwnedHandle::from_raw(raw) else {
        // SAFETY: Captured immediately after CreateFileW failure.
        let code = unsafe { GetLastError() };
        if code == ERROR_FILE_NOT_FOUND {
            return Err(AppError::Io(format!(
                "original sheet not found: {}",
                path.display()
            )));
        }
        return Err(AppError::IndeterminateFile {
            code,
            message: format_win32_reason(code),
        });
    };

    // SAFETY: `BY_HANDLE_FILE_INFORMATION` is a plain Win32 POD struct.
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: `handle.raw()` is a valid open handle.
    if unsafe { GetFileInformationByHandle(handle.raw(), &mut info) } == 0 {
        // SAFETY: Captured immediately after failure.
        let code = unsafe { GetLastError() };
        return Err(AppError::IndeterminateFile {
            code,
            message: format!("GetFileInformationByHandle failed ({code})"),
        });
    }

    let file_size = (u64::from(info.nFileSizeHigh) << 32) | u64::from(info.nFileSizeLow);
    let last_write_time = (u64::from(info.ftLastWriteTime.dwHighDateTime) << 32)
        | u64::from(info.ftLastWriteTime.dwLowDateTime);
    let final_path = get_final_path(&handle).unwrap_or_else(|| path.to_path_buf());

    let mut bytes = Vec::with_capacity(usize::try_from(file_size).unwrap_or(0).min(1024 * 1024));
    let mut chunk = [0u8; READ_CHUNK_SIZE];
    loop {
        let mut read_bytes: u32 = 0;
        // SAFETY: `handle.raw()` is valid for read; `chunk` is writable for `chunk.len()` bytes.
        let ok = unsafe {
            ReadFile(
                handle.raw(),
                chunk.as_mut_ptr(),
                chunk.len() as u32,
                &mut read_bytes,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            // SAFETY: Captured immediately after ReadFile failure.
            let code = unsafe { GetLastError() };
            return Err(AppError::IndeterminateFile {
                code,
                message: format!("ReadFile failed ({code})"),
            });
        }
        if read_bytes == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..read_bytes as usize]);
        if bytes.len() > sheet_core::MAX_HTML_BYTES {
            return Err(AppError::Io("input HTML exceeds maximum size".to_owned()));
        }
    }

    if u64::try_from(bytes.len()).ok() != Some(file_size) {
        return Err(AppError::Io(
            "original sheet size changed while being read".to_owned(),
        ));
    }

    let sha256 = Sha256Digest::of(&bytes);
    let snapshot = TargetSnapshot {
        identity: FileIdentity {
            volume_serial: info.dwVolumeSerialNumber,
            file_index_high: info.nFileIndexHigh,
            file_index_low: info.nFileIndexLow,
            final_path,
        },
        file_size,
        last_write_time,
        sha256,
    };
    Ok((bytes, snapshot))
}

fn get_final_path(handle: &OwnedHandle) -> Option<PathBuf> {
    // SAFETY: First call with null buffer queries required length in UTF-16 code units.
    let needed = unsafe {
        GetFinalPathNameByHandleW(handle.raw(), ptr::null_mut(), 0, FILE_NAME_NORMALIZED)
    };
    if needed == 0 {
        return None;
    }
    let buf_len = usize::try_from(needed).ok()?.checked_add(1)?;
    let buf_len_u32 = u32::try_from(buf_len).ok()?;
    let mut buf = vec![0u16; buf_len];
    // SAFETY: `buf` has capacity `buf_len_u32` UTF-16 code units.
    let written = unsafe {
        GetFinalPathNameByHandleW(
            handle.raw(),
            buf.as_mut_ptr(),
            buf_len_u32,
            FILE_NAME_NORMALIZED,
        )
    };
    if written == 0 || (written as usize) >= buf.len() {
        return None;
    }
    Some(PathBuf::from(OsString::from_wide(&buf[..written as usize])))
}

/// Streams file bytes directly into SHA-256 using a fixed 64 KiB stack buffer (O(1) memory).
fn hash_from_handle(handle: &OwnedHandle) -> Result<Sha256Digest, u32> {
    let mut hasher = Sha256::new();
    let mut chunk = [0u8; READ_CHUNK_SIZE];
    loop {
        let mut read_bytes: u32 = 0;
        // SAFETY: `handle.raw()` is valid for read; `chunk` is writable for `chunk.len()` bytes.
        let ok = unsafe {
            ReadFile(
                handle.raw(),
                chunk.as_mut_ptr(),
                chunk.len() as u32,
                &mut read_bytes,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            // SAFETY: Captured immediately after ReadFile failure.
            return Err(unsafe { GetLastError() });
        }
        if read_bytes == 0 {
            break;
        }
        hasher.update(&chunk[..read_bytes as usize]);
    }
    let finalized = hasher.finalize();
    let mut arr = [0u8; 32];
    arr.copy_from_slice(&finalized);
    Ok(Sha256Digest::from_raw(arr))
}

/// Creates an exclusive same-directory temporary file, writes all bytes, and calls `sync_all`.
pub fn write_exclusive_temp_and_sync(dir: &Path, bytes: &[u8]) -> Result<PathBuf, AppError> {
    let pid = std::process::id();
    for _ in 0..MAX_TEMP_ATTEMPTS {
        let seq = UNIQUE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate = dir.join(format!(".ssse-tmp-{pid}-{seq}.tmp"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(mut file) => {
                if let Err(err) = file.write_all(bytes).and_then(|()| file.sync_all()) {
                    drop(file);
                    let _ = std::fs::remove_file(&candidate);
                    return Err(AppError::Io(err.to_string()));
                }
                return Ok(candidate);
            }
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(AppError::Io(err.to_string())),
        }
    }
    Err(AppError::Io(
        "failed to allocate unique temporary file after bounded attempts".to_owned(),
    ))
}

/// Allocates an unused backup path in `dir` for `ReplaceFileW`'s `lpBackupFileName`.
///
/// Refuses if an unused path cannot be confirmed within bounded attempts (AUD-44).
pub fn allocate_unused_backup_path(dir: &Path) -> Result<PathBuf, AppError> {
    let pid = std::process::id();
    for _ in 0..MAX_BACKUP_ATTEMPTS {
        let seq = UNIQUE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let candidate = dir.join(format!(".ssse-bak-{pid}-{seq}.bak"));
        if matches!(probe_file(&candidate), TargetProbe::NotFound) {
            return Ok(candidate);
        }
    }
    Err(AppError::BackupAllocationFailed)
}

/// Publishes `temp_path` to a new destination `dest_path` without overwriting an existing file.
///
/// Uses `SetFileInformationByHandle(FileRenameInfo, ReplaceIfExists = FALSE)`.
/// If another process creates `dest_path` concurrently, Windows returns `ERROR_ALREADY_EXISTS`.
pub fn rename_new_non_overwriting(temp_path: &Path, dest_path: &Path) -> Result<(), Win32Error> {
    let wide_temp = to_wide_null(temp_path);
    // SAFETY: `wide_temp` is NUL-terminated UTF-16.
    let raw = unsafe {
        CreateFileW(
            wide_temp.as_ptr(),
            DELETE | SYNCHRONIZE,
            0,
            ptr::null(),
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            ptr::null_mut(),
        )
    };
    let Some(handle) = OwnedHandle::from_raw(raw) else {
        // SAFETY: Captured immediately after CreateFileW failure.
        let code = unsafe { GetLastError() };
        return Err(Win32Error::new(code, "CreateFileW(temp for rename)"));
    };

    let dest_wide: Vec<u16> = OsStr::new(dest_path).encode_wide().collect();
    let name_bytes = dest_wide
        .len()
        .checked_mul(std::mem::size_of::<u16>())
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| Win32Error::new(ERROR_FILENAME_EXCED_RANGE, "destination path too long"))?;

    let header_size = std::mem::offset_of!(FILE_RENAME_INFO, FileName);
    let total_size = header_size
        .checked_add(name_bytes as usize)
        .and_then(|n| n.checked_add(std::mem::size_of::<u16>()))
        .ok_or_else(|| Win32Error::new(ERROR_FILENAME_EXCED_RANGE, "rename buffer overflow"))?
        .max(std::mem::size_of::<FILE_RENAME_INFO>());
    let total_u32 = u32::try_from(total_size)
        .map_err(|_| Win32Error::new(ERROR_FILENAME_EXCED_RANGE, "rename buffer exceeds u32"))?;

    // Compile-time guarantee that `Vec<u64>` meets `FILE_RENAME_INFO` alignment.
    const {
        assert!(std::mem::align_of::<FILE_RENAME_INFO>() <= std::mem::align_of::<u64>());
    }
    let u64_len = total_size.div_ceil(std::mem::size_of::<u64>());
    let mut backing = vec![0u64; u64_len];
    let info_ptr = backing.as_mut_ptr().cast::<FILE_RENAME_INFO>();

    // SAFETY: `backing` is zero-initialized, aligned >= align_of::<FILE_RENAME_INFO>(), and has
    // at least `total_size` bytes, covering the header plus `dest_wide` UTF-16 code units + NUL.
    unsafe {
        (*info_ptr).Anonymous.ReplaceIfExists = 0; // FALSE: strictly non-overwriting!
        (*info_ptr).RootDirectory = ptr::null_mut();
        (*info_ptr).FileNameLength = name_bytes;
        let dst_name_ptr = ptr::addr_of_mut!((*info_ptr).FileName).cast::<u16>();
        ptr::copy_nonoverlapping(dest_wide.as_ptr(), dst_name_ptr, dest_wide.len());
        *dst_name_ptr.add(dest_wide.len()) = 0;

        let ok =
            SetFileInformationByHandle(handle.raw(), FileRenameInfo, info_ptr.cast(), total_u32);
        if ok == 0 {
            let code = GetLastError();
            return Err(Win32Error::new(
                code,
                "SetFileInformationByHandle(FileRenameInfo, ReplaceIfExists=FALSE)",
            ));
        }
    }
    Ok(())
}

/// Replaces an existing destination file atomically via `ReplaceFileW` with `dwReplaceFlags = 0`.
///
/// Per AUD-42/43:
/// - `dwReplaceFlags` is strictly `0` (no `REPLACEFILE_IGNORE_MERGE_ERRORS` or
///   `REPLACEFILE_IGNORE_ACL_ERRORS`, and no relaxed retries).
/// - `GetLastError()` is captured immediately on `FALSE` before any other Win32/CRT call.
pub fn replace_existing_file(
    dest_path: &Path,
    temp_path: &Path,
    backup_path: Option<&Path>,
) -> Result<(), Win32Error> {
    let wide_dest = to_wide_null(dest_path);
    let wide_temp = to_wide_null(temp_path);
    let wide_backup = backup_path.map(to_wide_null);
    let backup_ptr = wide_backup.as_ref().map_or(ptr::null(), |v| v.as_ptr());

    // SAFETY: All non-null pointers are NUL-terminated UTF-16 buffers valid for the call duration.
    // `dwReplaceFlags` is strictly 0 (AUD-43). `GetLastError()` is captured immediately on failure.
    let ok = unsafe {
        ReplaceFileW(
            wide_dest.as_ptr(),
            wide_temp.as_ptr(),
            backup_ptr,
            0,
            ptr::null(),
            ptr::null(),
        )
    };
    if ok == 0 {
        // SAFETY: Captured immediately after ReplaceFileW returned FALSE (AUD-42).
        let code = unsafe { GetLastError() };
        return Err(Win32Error::new(code, "ReplaceFileW(dwReplaceFlags=0)"));
    }
    Ok(())
}

/// Deletes `path` ONLY if it still refers to the exact physical file, size, last-write time,
/// and SHA-256 captured in `expected` (AUD-59 TOCTOU-safe backup deletion).
///
/// Opens the file with exclusive share mode (`0`), verifies `BY_HANDLE_FILE_INFORMATION` and
/// streaming SHA-256 on that exact handle, and deletes via `FileDispositionInfo` on the same
/// handle. If an unrelated file was swapped into `path` or state is indeterminate, it is
/// preserved untouched and an error is returned.
pub fn remove_file_if_snapshot_matches(
    path: &Path,
    expected: &TargetSnapshot,
) -> Result<(), AppError> {
    let wide = to_wide_null(path);
    // SAFETY: `wide` is NUL-terminated UTF-16. Opening with `dwShareMode = 0` prevents any
    // concurrent modification or replacement while we verify identity/content and mark deletion.
    let raw = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_GENERIC_READ | DELETE | SYNCHRONIZE,
            0,
            ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            ptr::null_mut(),
        )
    };
    let Some(handle) = OwnedHandle::from_raw(raw) else {
        // SAFETY: Captured immediately after CreateFileW failure.
        let code = unsafe { GetLastError() };
        return Err(AppError::Io(format!(
            "verified backup delete open failed (Win32 error {code}): {}",
            format_win32_reason(code)
        )));
    };

    // SAFETY: `BY_HANDLE_FILE_INFORMATION` is a plain Win32 POD struct.
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: `handle.raw()` is a valid open handle.
    if unsafe { GetFileInformationByHandle(handle.raw(), &mut info) } == 0 {
        // SAFETY: Captured immediately after failure.
        let code = unsafe { GetLastError() };
        return Err(AppError::Io(format!(
            "verified backup delete identity check failed (Win32 error {code})"
        )));
    }

    let identity = FileIdentity {
        volume_serial: info.dwVolumeSerialNumber,
        file_index_high: info.nFileIndexHigh,
        file_index_low: info.nFileIndexLow,
        final_path: get_final_path(&handle).unwrap_or_else(|| path.to_path_buf()),
    };
    let file_size = (u64::from(info.nFileSizeHigh) << 32) | u64::from(info.nFileSizeLow);
    let last_write_time = (u64::from(info.ftLastWriteTime.dwHighDateTime) << 32)
        | u64::from(info.ftLastWriteTime.dwLowDateTime);

    let sha256 = hash_from_handle(&handle).map_err(|code| {
        AppError::Io(format!(
            "verified backup delete hash read failed (Win32 error {code})"
        ))
    })?;

    if !expected.matches(&identity, file_size, last_write_time, sha256) {
        return Err(AppError::Io(
            "backup file identity or content changed before deletion; file preserved".to_owned(),
        ));
    }

    let disp = FILE_DISPOSITION_INFO { DeleteFile: 1 };
    let disp_size = u32::try_from(std::mem::size_of::<FILE_DISPOSITION_INFO>())
        .expect("FILE_DISPOSITION_INFO fits in u32");
    // SAFETY: `handle.raw()` has `DELETE` access and `disp` is a valid `FILE_DISPOSITION_INFO`.
    let ok = unsafe {
        SetFileInformationByHandle(
            handle.raw(),
            FileDispositionInfo,
            (&raw const disp).cast(),
            disp_size,
        )
    };
    if ok == 0 {
        // SAFETY: Captured immediately after SetFileInformationByHandle failure.
        let code = unsafe { GetLastError() };
        return Err(AppError::Io(format!(
            "SetFileInformationByHandle(FileDispositionInfo) failed (Win32 error {code})"
        )));
    }
    Ok(())
}

fn format_win32_reason(code: u32) -> String {
    match code {
        ERROR_ACCESS_DENIED => "access denied (ERROR_ACCESS_DENIED)".to_owned(),
        ERROR_SHARING_VIOLATION => "sharing violation (ERROR_SHARING_VIOLATION)".to_owned(),
        _ => format!("Win32 error {code}"),
    }
}

/// Reads a `REG_SZ` string value under `HKEY_CURRENT_USER\<subkey>` strictly read-only (`KEY_READ`).
///
/// Returns `Ok(None)` if the key or value does not exist (`ERROR_FILE_NOT_FOUND`).
/// Never opens with write access and never modifies any registry entry (R2 / R3-S5).
pub fn read_hkcu_string_readonly(
    subkey: &str,
    value_name: &str,
) -> Result<Option<String>, Win32Error> {
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, REG_SZ, REG_VALUE_TYPE, RegCloseKey, RegOpenKeyExW,
        RegQueryValueExW,
    };

    let wide_subkey: Vec<u16> = OsStr::new(subkey)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let wide_val: Vec<u16> = OsStr::new(value_name)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let mut hkey: HKEY = ptr::null_mut();
    // SAFETY: `wide_subkey` is NUL-terminated UTF-16 and `KEY_READ` requests read-only access.
    let open_status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            wide_subkey.as_ptr(),
            0,
            KEY_READ,
            &raw mut hkey,
        )
    };
    if open_status == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if open_status != 0 {
        return Err(Win32Error::new(open_status, "RegOpenKeyExW(KEY_READ)"));
    }

    struct RegKeyGuard(HKEY);
    impl Drop for RegKeyGuard {
        fn drop(&mut self) {
            // SAFETY: `self.0` is a valid open HKEY from `RegOpenKeyExW`.
            unsafe {
                RegCloseKey(self.0);
            }
        }
    }
    let _guard = RegKeyGuard(hkey);

    let mut val_type: REG_VALUE_TYPE = 0;
    let mut byte_len: u32 = 0;
    // SAFETY: Query required buffer size with null output pointer.
    let size_status = unsafe {
        RegQueryValueExW(
            hkey,
            wide_val.as_ptr(),
            ptr::null(),
            &raw mut val_type,
            ptr::null_mut(),
            &raw mut byte_len,
        )
    };
    if size_status == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if size_status != 0 {
        return Err(Win32Error::new(size_status, "RegQueryValueExW(size)"));
    }
    if val_type != REG_SZ || byte_len == 0 || !byte_len.is_multiple_of(2) || byte_len > 65_536 {
        return Err(Win32Error::new(13, "RegQueryValueExW(non-REG_SZ)"));
    }

    let mut buf = vec![0u16; (byte_len as usize) / 2];
    let mut actual_bytes = byte_len;
    // SAFETY: `buf` has capacity `byte_len` bytes, aligned to `u16`.
    let read_status = unsafe {
        RegQueryValueExW(
            hkey,
            wide_val.as_ptr(),
            ptr::null(),
            &raw mut val_type,
            buf.as_mut_ptr().cast::<u8>(),
            &raw mut actual_bytes,
        )
    };
    if read_status != 0 {
        return Err(Win32Error::new(read_status, "RegQueryValueExW(read)"));
    }
    let u16_len = ((actual_bytes as usize) / 2).min(buf.len());
    let slice = &buf[..u16_len];
    let trimmed = slice.split(|&c| c == 0).next().unwrap_or(&[]);
    String::from_utf16(trimmed)
        .map(Some)
        .map_err(|_| Win32Error::new(1113, "RegQueryValueExW(invalid-UTF16)"))
}
