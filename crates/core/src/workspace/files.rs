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
    if info.nNumberOfLinks == 0 {
        // The file was unlinked between the metadata and handle checks.
        return Err(ErrorKind::NotFound.into());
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

// A closing SQLite worker can outlive a checkpoint on Windows. Directory
// renames can report access denied (5) as well as a sharing violation (32/33).
// The delays total 310 ms. Never force a close or unlink a WAL.
async fn after_close<T, E>(
    mut operation: impl FnMut() -> Result<T, E>,
    retry: impl Fn(&E) -> bool,
) -> Result<T, E> {
    let mut retries = 0u32;
    loop {
        match operation() {
            Err(e) if cfg!(windows) && retries < 5 && retry(&e) => {
                let delay = 10 << retries;
                retries += 1;
                tokio::time::sleep(std::time::Duration::from_millis(delay)).await;
            }
            result => return result,
        }
    }
}

fn busy(err: &std::io::Error) -> bool {
    matches!(err.raw_os_error(), Some(5 | 32 | 33))
}

pub async fn rename_closed(from: &Path, to: &Path) -> std::io::Result<()> {
    after_close(|| fs::rename(from, to), busy).await
}

/// The WAL or SHM can disappear between symlink_metadata and single_link.
/// Repeat the entire validation, never accept an unchecked file.
pub(super) async fn check_closed_db(path: &Path) -> CoreResult<()> {
    after_close(
        || check_db(path),
        |e| matches!(e, CoreError::Io(err) if busy(err) || err.kind() == ErrorKind::NotFound),
    )
    .await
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

pub(super) async fn validate_workspace(dir: &Path) -> CoreResult<()> {
    if check(dir, true)? {
        check_closed_db(&dir.join(super::catalog::DB)).await?;
        for name in ["images", "staging", "exports", "pre_migration_backups"] {
            check(&dir.join(name), true)?;
        }
        check(&dir.join("device_id"), false)?;
        check(&dir.join("legacy-import"), false)?;
    }
    Ok(())
}

#[cfg(all(test, windows))]
#[tokio::test]
async fn restore_retries_a_closing_handle_but_keeps_both_files_when_blocked() {
    use std::os::windows::fs::OpenOptionsExt;
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let staged = dir.path().join("staged.db");
    let live = dir.path().join("workspace.db");
    fs::write(&staged, b"replacement").unwrap();
    fs::write(&live, b"original").unwrap();
    let hold = || {
        fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&live)
            .unwrap()
    };
    let handle = hold();
    let err = tokio::time::timeout(Duration::from_secs(3), rename_closed(&staged, &live))
        .await
        .unwrap()
        .unwrap_err();
    assert!(matches!(err.raw_os_error(), Some(5 | 32 | 33)));
    drop(handle);
    assert_eq!(fs::read(&staged).unwrap(), b"replacement");
    assert_eq!(fs::read(&live).unwrap(), b"original");
    let handle = hold();
    let (result, ()) = tokio::join!(rename_closed(&staged, &live), async {
        tokio::time::sleep(Duration::from_millis(40)).await;
        drop(handle);
    });
    result.unwrap();
    assert_eq!(fs::read(&live).unwrap(), b"replacement");
}
