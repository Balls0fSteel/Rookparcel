//! Automatic .torrent files use the same checked operations as Move Storage.
//! The info-hash identifies a download, but it doesn't cover the entire .torrent.

use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use super::delete::{Directory, changed};
use super::history::{FileId, FileMark};
use super::moving;
use crate::Sha256Hash;
use crate::crypto::Sha256;
use crate::metainfo::{LoadLimits, MetainfoError};

/// A bounded read of a regular .torrent file, tied to the name and folder it
/// came from. Keep this across an asynchronous add instead of reopening the
/// name and accepting any file with the same info-hash.
#[derive(Debug, PartialEq, Eq)]
pub struct TorrentFileSnapshot {
    path: PathBuf,
    folder: FileId,
    mark: FileMark,
    digest: Sha256Hash,
}

fn parent(path: &Path) -> io::Result<Directory> {
    let dir = path.parent().ok_or_else(changed)?;
    #[cfg(unix)]
    let opened = Directory::open(dir, Path::new(""), None)?;
    // As in Move Storage, a rename needs write sharing on the target directory.
    #[cfg(windows)]
    let opened = {
        use windows_sys::Win32::Storage::FileSystem::{FILE_SHARE_READ, FILE_SHARE_WRITE};
        Directory::pin(dir, Path::new(""), None, FILE_SHARE_READ | FILE_SHARE_WRITE)?
    };
    opened.ok_or_else(changed)
}

fn contents(file: &File, mark: FileMark) -> io::Result<Vec<u8>> {
    let max = LoadLimits::default().max_buffer_size as u64;
    if mark.size > max {
        return Err(io::Error::new(io::ErrorKind::InvalidData, MetainfoError::MetadataTooLarge));
    }
    let mut bytes = Vec::with_capacity(mark.size as usize);
    file.take(mark.size + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != mark.size || FileMark::read(file) != Some(mark) {
        return Err(changed());
    }
    Ok(bytes)
}

impl TorrentFileSnapshot {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn same_contents(&self, other: &Self) -> bool {
        self.mark.size == other.mark.size && self.digest == other.digest
    }

    /// Reject links and special files before opening, then check the open file.
    pub fn read(path: &Path) -> io::Result<(Self, Vec<u8>)> {
        let dir = parent(path)?;
        let folder = dir.mark().ok_or_else(changed)?;
        if !path.symlink_metadata()?.is_file() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "not a regular .torrent file"));
        }
        let mark = FileMark::at(path).ok_or_else(changed)?;
        let file = dir.source(path, mark)?;
        let bytes = contents(&file, mark)?;
        let digest = Sha256::digest(&bytes);
        Ok((Self { path: path.to_owned(), folder, mark, digest }, bytes))
    }

    /// Create a new copy. An error writing it is never permission to unlink
    /// a replacement at the same path.
    pub fn create(path: &Path, bytes: &[u8]) -> io::Result<Self> {
        let dir = parent(path)?;
        let folder = dir.mark().ok_or_else(changed)?;
        #[cfg(unix)]
        let mut file = dir.create(path)?;
        #[cfg(windows)]
        let mut file = {
            use std::os::windows::fs::OpenOptionsExt;
            File::options().write(true).create_new(true).share_mode(0).open(path)?
        };
        let result = file.write_all(bytes).and_then(|()| file.sync_all());
        let mark = FileMark::read(&file).ok_or_else(changed)?;
        drop(file);
        if let Err(e) = result {
            if let Ok(part) = dir.source(path, mark) {
                let ours = contents(&part, mark).is_ok_and(|b| bytes.starts_with(&b));
                drop(part);
                if ours {
                    let _ = dir.remove_file(path, mark);
                }
            }
            return Err(e);
        }
        // Windows may finalize the modification time on close.
        let (stored, actual) = Self::read(path)?;
        if stored.folder != folder || !stored.mark.same_file(mark) || actual != bytes {
            return Err(changed());
        }
        Ok(stored)
    }

    /// Compare directory identities too. Different path spellings, including
    /// aliases for one folder, must never turn a file into its own duplicate.
    pub fn in_folder(&self, dir: &Path) -> bool {
        dir.canonicalize().ok().and_then(|d| FileId::folder_at(&d)) == Some(self.folder)
    }

    fn check(&self) -> io::Result<(Directory, File)> {
        let dir = parent(&self.path)?;
        if dir.mark() != Some(self.folder) {
            return Err(changed());
        }
        let file = dir.source(&self.path, self.mark)?;
        if Sha256::digest(&contents(&file, self.mark)?) != self.digest || !self.mark.only_link_at(&self.path)
        {
            return Err(changed());
        }
        Ok((dir, file))
    }

    /// Delete only the .torrent that was actually loaded.
    pub fn remove(&self) -> io::Result<()> {
        self.remove_checked(None)
    }

    /// Keep the checked copy open while removing the original. Never rely
    /// on the continued existence of an earlier matching name alone.
    pub fn remove_duplicate(&self, copy: &Self) -> io::Result<()> {
        if self.mark.same_file(copy.mark) || !self.same_contents(copy) {
            return Err(changed());
        }
        // Matching .torrent bytes don't prove a pre-existing copy also has
        // the original's resource fork. Only copy_file can carry it over.
        #[cfg(target_os = "macos")]
        if moving::fork_size(&parent(&self.path)?.source(&self.path, self.mark)?)? != 0 {
            return Err(io::Error::other("the original .torrent also has a resource fork"));
        }
        self.remove_checked(Some(copy))
    }

    fn remove_checked(&self, keep: Option<&Self>) -> io::Result<()> {
        let (dir, file) = self.check()?;
        let retained = keep.map(Self::check).transpose()?;
        #[cfg(target_os = "macos")]
        if let Some((_, other)) = &retained {
            let fork = moving::fork_size(&file)?;
            if fork != 0 && moving::fork_size(other)? != fork {
                return Err(io::Error::other("the .torrent copies have different resource forks"));
            }
        }
        // Windows opens the source again with DELETE and denies other writers.
        // The retained file stays open across that operation.
        drop(file);
        let removed = dir.remove_file(&self.path, self.mark)?;
        drop(retained);
        if removed { Ok(()) } else { Err(changed()) }
    }

    /// Only a vacant name. On another volume, check the exact flushed copy
    /// and the original before removing anything.
    pub fn move_to(&self, to: &Path) -> io::Result<()> {
        let dst = parent(to)?;
        let folder = dst.mark().ok_or_else(changed)?;
        let (src, file) = self.check()?;
        drop(file);
        let copy = !self.mark.id.same_volume(folder);
        #[cfg(target_os = "macos")]
        let copy = copy || super::drive::needs_exclusive_copy(to.parent().ok_or_else(changed)?);
        if !copy {
            match src.rename(&self.path, self.mark, &dst, to) {
                Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {}
                result => return result.map(|_| ()),
            }
        }
        self.copy_to(&src, &dst, to)
    }

    fn copy_to(&self, src: &Directory, dst: &Directory, to: &Path) -> io::Result<()> {
        let folder = dst.mark().ok_or_else(changed)?;
        let mark =
            moving::copy_file(src, &self.path, self.mark, dst, to, &AtomicBool::new(false), &mut |_| {})?;
        self.remove_checked(Some(&Self { path: to.to_owned(), folder, mark, digest: self.digest }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disk::names_tests::link_directory;
    use crate::disk::tests::temp_dir;
    use std::fs;

    #[test]
    fn late_arrivals_survive_rename_and_cross_volume_copy() {
        let dir = temp_dir("late-torrent");
        let from = dir.join("a.torrent");
        let to = dir.join("b.torrent");
        let src = TorrentFileSnapshot::create(&from, b"saved").unwrap();
        let dst = parent(&to).unwrap();
        fs::write(&to, b"new file").unwrap();
        assert!(src.move_to(&to).is_err());
        assert!(src.copy_to(&parent(&from).unwrap(), &dst, &to).is_err());
        assert_eq!(fs::read(&to).unwrap(), b"new file");
        assert_eq!(fs::read(&from).unwrap(), b"saved");
        fs::remove_file(&to).unwrap();
        src.copy_to(&parent(&from).unwrap(), &dst, &to).unwrap();
        assert_eq!(fs::read(&to).unwrap(), b"saved");
        assert!(!from.exists());
        drop(dst);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn duplicate_cleanup_rechecks_both_files_even_when_size_and_time_match() {
        let dir = temp_dir("torrent-duplicate");
        let from = dir.join("a.torrent");
        let to = dir.join("b.torrent");
        for (i, path) in [&from, &to].into_iter().enumerate() {
            for replace in [false, true] {
                fs::write(&from, b"same").unwrap();
                fs::write(&to, b"same").unwrap();
                let (src, _) = TorrentFileSnapshot::read(&from).unwrap();
                let (dst, _) = TorrentFileSnapshot::read(&to).unwrap();
                let time = path.metadata().unwrap().modified().unwrap();
                if replace {
                    fs::rename(path, dir.join(format!("old{i}"))).unwrap();
                    assert!(src.remove_duplicate(&dst).is_err(), "name disappeared");
                    fs::write(path, b"same").unwrap();
                } else {
                    fs::write(path, b"edit").unwrap();
                }
                File::options().write(true).open(path).unwrap().set_modified(time).unwrap();
                assert!(src.remove_duplicate(&dst).is_err(), "{path:?} replace={replace}");
                assert!(from.is_file() && to.is_file());
                assert_eq!(fs::read(path).unwrap(), if replace { b"same" } else { b"edit" });
            }
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_replaced_parent_cannot_take_the_same_file_with_it() {
        let dir = temp_dir("torrent-folder");
        let store = dir.join("store");
        let original = dir.join("original");
        fs::create_dir(&store).unwrap();
        let from = store.join("a.torrent");
        let src = TorrentFileSnapshot::create(&from, b"saved").unwrap();
        fs::rename(&store, &original).unwrap();
        let other = dir.join("other");
        fs::create_dir(&other).unwrap();
        fs::rename(original.join("a.torrent"), other.join("a.torrent")).unwrap();
        link_directory(&other, &store);
        assert!(src.remove().is_err());
        assert!(src.move_to(&dir.join("moved")).is_err());
        assert_eq!(fs::read(&from).unwrap(), b"saved");
        fs::remove_dir_all(dir).unwrap();
    }
}
