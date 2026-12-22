use crate::error::{CoreError, CoreResult};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

/// Refuse junctions as well as symlinks. The parent of each managed path is
/// either the installation's root or a directory already checked here.
pub(crate) fn check(path: &Path, directory: bool) -> CoreResult<bool> {
    let meta = match fs::symlink_metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        result => result?,
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & REPARSE_POINT != 0
            || (!directory && meta.is_file() && !single_link(path)?)
        {
            return Err(CoreError::OwnerMismatch);
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if !directory && meta.nlink() != 1 {
            return Err(CoreError::OwnerMismatch);
        }
    }
    if meta.is_symlink()
        || if directory {
            !meta.is_dir()
        } else {
            !meta.is_file()
        }
    {
        return Err(CoreError::OwnerMismatch);
    }
    Ok(true)
}

// Stable std::fs metadata on Windows does not include the hard-link count.
#[cfg(windows)]
fn single_link(path: &Path) -> std::io::Result<bool> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
    };
    let file = fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the live File owns the handle and info is initialized, writable,
    // and exclusively borrowed for this synchronous Win32 call.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(info.nNumberOfLinks == 1 && info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT == 0)
}

pub fn private_dir(dir: &Path) -> CoreResult<PathBuf> {
    if !check(dir, true)? {
        match fs::create_dir(dir) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.into()),
        }
        if !check(dir, true)? {
            return Err(CoreError::OwnerMismatch);
        }
    }
    Ok(dir.to_owned())
}

/// After a successful checkpoint Windows can still briefly retain the
/// handle of a closing SQLite worker. Never force a close or unlink a WAL.
pub async fn rename_closed(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut retries = 0;
    loop {
        match fs::rename(from, to) {
            Err(e)
                if cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33)) && retries < 10 =>
            {
                retries += 1;
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            result => return result,
        }
    }
}

pub(crate) fn check_db(path: &Path) -> CoreResult<()> {
    let db = check(path, false)?;
    for suffix in ["-shm", "-wal", "-journal"] {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        if check(Path::new(&name), false)? && !db {
            return Err(CoreError::OwnerMismatch);
        }
    }
    Ok(())
}

pub(super) fn validate_workspace(dir: &Path) -> CoreResult<()> {
    if check(dir, true)? {
        check_db(&dir.join(super::catalog::DB))?;
        for name in ["images", "staging", "exports", "pre_migration_backups"] {
            check(&dir.join(name), true)?;
        }
        check(&dir.join("device_id"), false)?;
        check(&dir.join("legacy-import"), false)?;
    }
    Ok(())
}
