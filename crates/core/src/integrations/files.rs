//! Stage the two skill trees and MCP config before publishing any of their files.
use crate::error::{CoreError, CoreResult};
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

#[derive(Default)]
pub(crate) struct FilePlan(Vec<Change>);

struct Change {
    path: PathBuf,
    before: Option<Vec<u8>>,
    after: Vec<u8>,
    backup: Option<PathBuf>,
}

pub(crate) fn read_file(path: &Path) -> CoreResult<Option<Vec<u8>>> {
    if path.is_symlink() {
        return Err(CoreError::Conflict(format!(
            "{} 是符号链接，请手动合并配置",
            path.display()
        )));
    }
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn stage(path: &Path, bytes: &[u8]) -> CoreResult<NamedTempFile> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let mut temp = NamedTempFile::new_in(dir)?;
    temp.write_all(bytes)?;
    temp.flush()?;
    if path.is_file() {
        temp.as_file()
            .set_permissions(fs::metadata(path)?.permissions())?;
    }
    Ok(temp)
}

impl Change {
    fn publish(&self, temp: NamedTempFile) -> CoreResult<()> {
        if read_file(&self.path)? != self.before {
            return Err(CoreError::Conflict(format!(
                "{} 已被其他程序修改，请重新检测",
                self.path.display()
            )));
        }
        if let Some(before) = &self.before {
            if let Some(backup) = &self.backup {
                stage(backup, before)?
                    .persist_noclobber(backup)
                    .map_err(|e| e.error)?;
            }
            temp.persist(&self.path).map_err(|e| e.error)?;
        } else {
            temp.persist_noclobber(&self.path).map_err(|e| e.error)?;
        }
        Ok(())
    }

    fn undo(&self) -> CoreResult<()> {
        // Never discard edits made by the external application during setup.
        if read_file(&self.path)?.as_deref() == Some(&self.after) {
            if let Some(old) = &self.before {
                stage(&self.path, old)?.persist(&self.path).map_err(|e| e.error)?;
            } else {
                fs::remove_file(&self.path)?;
            }
        }
        Ok(())
    }
}

impl FilePlan {
    pub(crate) fn add(
        &mut self,
        path: PathBuf,
        before: Option<Vec<u8>>,
        after: Vec<u8>,
        backup: Option<PathBuf>,
    ) {
        self.0.push(Change {
            path,
            before,
            after,
            backup,
        });
    }

    pub(crate) fn commit(self) -> CoreResult<()> {
        let staged = self
            .0
            .iter()
            .map(|f| stage(&f.path, &f.after))
            .collect::<CoreResult<Vec<_>>>()?;
        for (i, (change, temp)) in self.0.iter().zip(staged).enumerate() {
            if let Err(err) = change.publish(temp) {
                for written in self.0[..i].iter().rev() {
                    if let Err(restore) = written.undo() {
                        tracing::warn!("恢复选品配置失败 {}: {}", written.path.display(), restore);
                    }
                }
                return Err(err);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conflicting_edit_rolls_back_only_our_files() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first");
        let second = dir.path().join("second");
        let third = dir.path().join("third");
        fs::write(&first, "old").unwrap();
        let mut plan = FilePlan::default();
        for path in [&first, &second, &third] {
            plan.add(path.clone(), read_file(path).unwrap(), b"new".to_vec(), None);
        }
        fs::write(&third, "external edit").unwrap();
        assert!(matches!(plan.commit(), Err(CoreError::Conflict(_))));
        assert_eq!(fs::read_to_string(&first).unwrap(), "old");
        assert!(!second.exists());
        assert_eq!(fs::read_to_string(&third).unwrap(), "external edit");
    }
}
