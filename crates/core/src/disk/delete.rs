//! Shared file and directory guards for Delete Data, Move Storage and saved .torrent files.
//! Delete Data only considers listed files and their ancestors below the save folder.
//! A folder replaced with a link must not redirect deletion.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io;
use std::path::{Component, Path};

use super::history::FileId;
use super::{FileHistory, FileMark};
pub(super) use os::Directory;

/// The save folder itself may be a symlink. An absolute Relocate outside it selects
/// just that file, never its folder.
pub(super) fn parent(
    path: &Path,
    save: &Path,
    history: Option<&FileHistory>,
) -> io::Result<Option<Directory>> {
    let Some(dir) = path.parent() else { return Ok(None) };
    if let Ok(rel) = dir.strip_prefix(save) {
        Directory::open(save, rel, history)
    } else if path.is_absolute() {
        // Relocate may name an absolute file outside the save path. Pin its
        // actual parent without following a replacement symlink or junction.
        let (Some(base), Some(name)) = (dir.parent(), dir.file_name()) else { return Ok(None) };
        let Some(opened) = Directory::open(base, Path::new(name), None)? else { return Ok(None) };
        if let Some(history) = history {
            let Some(expected) = history.folder(dir) else { return Ok(None) };
            if opened.mark() != Some(expected) {
                return Ok(None);
            }
        }
        Ok(Some(opened))
    } else {
        Ok(None)
    }
}

/// A user may have replaced a listed file or a parent folder with a different kind of entry.
pub(super) fn remove_file(
    path: &Path,
    save: &Path,
    expected: FileMark,
    history: Option<&FileHistory>,
) -> io::Result<bool> {
    let Some(dir) = parent(path, save, history)? else { return Ok(false) };
    dir.remove_file(path, expected)
}

pub(super) fn changed() -> io::Error {
    io::Error::other("file or folder changed during move")
}

/// Finder and Explorer can both leave metadata in the same folder on a shared drive.
pub(super) fn metadata_name(name: &OsStr) -> bool {
    name == ".DS_Store" || name.eq_ignore_ascii_case("Thumbs.db") || name.eq_ignore_ascii_case("desktop.ini")
}

/// Normalize the parent as well, so a mapped path through "." still
/// protects the corresponding directory entry during the metadata pass.
pub(super) fn listed_key(path: &Path) -> Option<String> {
    let name = path.file_name()?;
    #[cfg(windows)]
    let name = OsStr::new(name.to_str()?.trim_end_matches(['.', ' ']));
    (metadata_name(name) || name.eq_ignore_ascii_case(".DS_Store"))
        .then(|| super::fold_key(&path.components().collect::<std::path::PathBuf>()))
}

/// Only inspect the immediate contents of a directory from the torrent's file list.
pub(super) fn remove_dir(
    path: &Path,
    save: &Path,
    history: &FileHistory,
    listed_metadata: &HashSet<String>,
    payloads: &HashSet<FileId>,
) -> io::Result<()> {
    let Ok(rel) = path.strip_prefix(save) else { return Ok(()) };
    if rel.as_os_str().is_empty() {
        return Ok(());
    }
    let Some(expected) = history.cleanup_folder(rel) else { return Ok(()) };
    let Some(parent) = parent(path, save, Some(history))? else { return Ok(()) };
    // Only a nonempty directory is a reason to consider removing metadata. Windows
    // also checks this for Explorer's read-only folders before we touch desktop.ini.
    match parent.remove_dir(path, expected) {
        Err(e) if e.kind() == io::ErrorKind::DirectoryNotEmpty => {}
        other => return other,
    }
    let Some(dir) = Directory::open(save, rel, Some(history))? else { return Ok(()) };
    if dir.mark() != Some(expected) {
        return Ok(());
    }
    // Finish the entire scan before deleting anything. Even an empty subfolder,
    // a broken link, a hard link or an unreadable entry keeps all the metadata.
    let mut files = Vec::new();
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        if !metadata_name(&entry.file_name())
            || (!listed_metadata.is_empty()
                && listed_key(&entry.path()).is_some_and(|key| listed_metadata.contains(&key)))
        {
            return Ok(());
        }
        let Some(file) = dir.metadata_file(&entry)? else { return Ok(()) };
        // Unlinking a listed file can leave its user-created hard link
        // with a link count of one. It is still data, even under a junk name.
        if payloads.contains(&file.mark.id) {
            return Ok(());
        }
        files.push(file);
    }
    for file in files {
        dir.remove_metadata(file)?;
    }
    drop(dir);
    // A new entry arriving after the scan prevents this non-recursive removal.
    parent.remove_dir(path, expected)
}

struct MetadataFile {
    file: File,
    mark: FileMark,
    #[cfg(unix)]
    name: std::ffi::CString,
}

#[cfg(unix)]
mod os {
    use super::*;
    use std::ffi::{CStr, CString};
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};

    pub(in crate::disk) struct Directory(File);

    fn component(path: &Path) -> io::Result<CString> {
        Ok(CString::new(path.file_name().ok_or_else(changed)?.as_bytes())?)
    }

    /// Only read existing entries. Holding the metadata file open also prevents its
    /// inode from being recycled if another program replaces it during our scan.
    fn open_at(dir: &File, name: &CStr, directory: bool) -> io::Result<File> {
        let flags = libc::O_RDONLY
            | libc::O_NOFOLLOW
            | libc::O_CLOEXEC
            | if directory { libc::O_DIRECTORY } else { libc::O_NONBLOCK };
        // SAFETY: dir stays open and name is one NUL-terminated component. No create flag.
        let fd = unsafe { libc::openat(dir.as_raw_fd(), name.as_ptr(), flags) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: successful openat returned a new descriptor owned by this File.
        Ok(unsafe { File::from_raw_fd(fd) })
    }

    impl Directory {
        /// Descend one component at a time. Never cross a link or change devices below
        /// the save folder. All unlinks use the checked directory descriptor.
        pub(in crate::disk) fn open(
            base: &Path,
            rel: &Path,
            history: Option<&FileHistory>,
        ) -> io::Result<Option<Self>> {
            let base = if base.as_os_str().is_empty() { Path::new(".") } else { base };
            let mut dir = File::options().read(true).custom_flags(libc::O_DIRECTORY).open(base)?;
            let base_info = dir.metadata()?;
            if let Some(history) = history {
                let Some(expected) = history.save_id() else { return Ok(None) };
                if FileId::directory(&base_info) != Some(expected) {
                    return Ok(None);
                }
            }
            let device = base_info.dev();
            let mut relative = std::path::PathBuf::new();
            for part in rel.components() {
                let Component::Normal(name) = part else { return Ok(None) };
                relative.push(name);
                let name = CString::new(name.as_bytes())?;
                dir = match open_at(&dir, &name, true) {
                    // FreeBSD reports EMLINK for a symlink rejected by O_NOFOLLOW.
                    Err(e)
                        if matches!(e.raw_os_error(), Some(libc::ENOTDIR | libc::ELOOP | libc::EMLINK)) =>
                    {
                        return Ok(None);
                    }
                    result => result?,
                };
                let metadata = dir.metadata()?;
                if metadata.dev() != device {
                    return Ok(None);
                }
                if let Some(history) = history {
                    let Some(expected) = history.folder(&relative) else { return Ok(None) };
                    if FileId::directory(&metadata) != Some(expected) {
                        return Ok(None);
                    }
                }
            }
            Ok(Some(Self(dir)))
        }

        pub(in crate::disk) fn mkdir(&self, path: &Path) -> io::Result<()> {
            let name = component(path)?;
            // SAFETY: the live directory and one NUL-terminated name outlast the call.
            if unsafe { libc::mkdirat(self.0.as_raw_fd(), name.as_ptr(), 0o777) } != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }

        pub(in crate::disk) fn create(&self, path: &Path) -> io::Result<File> {
            let name = component(path)?;
            // SAFETY: create one new file relative to the checked directory. Never
            // open an existing entry, including a dangling link.
            let flags = libc::O_RDWR | libc::O_CLOEXEC | libc::O_NOFOLLOW | libc::O_CREAT | libc::O_EXCL;
            #[cfg(target_os = "macos")]
            let flags = flags | super::super::drive::write_flags(path);
            let fd = unsafe { libc::openat(self.0.as_raw_fd(), name.as_ptr(), flags, 0o600 as libc::c_int) };
            if fd < 0 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: openat returned a new descriptor owned by this file.
            Ok(unsafe { File::from_raw_fd(fd) })
        }

        pub(in crate::disk) fn source(&self, path: &Path, expected: FileMark) -> io::Result<File> {
            let name = component(path)?;
            if self.stat(&name)?.st_mode & libc::S_IFMT != libc::S_IFREG {
                return Err(changed());
            }
            let file = open_at(&self.0, &name, false)?;
            if FileMark::read(&file) != Some(expected) {
                return Err(changed());
            }
            Ok(file)
        }

        /// All moves, including recovery, must claim a vacant name atomically.
        pub(in crate::disk) fn rename(
            &self,
            path: &Path,
            expected: FileMark,
            target: &Self,
            new: &Path,
        ) -> io::Result<FileMark> {
            let (old, name) = (component(path)?, component(new)?);
            let _guard = self.source(path, expected)?;
            let (src, dst) = (self.0.as_raw_fd(), target.0.as_raw_fd());
            #[cfg(any(target_os = "linux", target_os = "macos", target_os = "freebsd"))]
            if !expected.matches(&self.stat(&old)?) {
                return Err(changed());
            }
            // SAFETY: both directories stay open and both names are single components.
            #[cfg(target_os = "macos")]
            let result =
                unsafe { libc::renameatx_np(src, old.as_ptr(), dst, name.as_ptr(), libc::RENAME_EXCL) };
            #[cfg(target_os = "linux")]
            let result = unsafe {
                libc::syscall(
                    libc::SYS_renameat2,
                    src,
                    old.as_ptr(),
                    dst,
                    name.as_ptr(),
                    libc::RENAME_NOREPLACE,
                )
            };
            #[cfg(any(target_os = "linux", target_os = "macos"))]
            {
                if result == 0 {
                    return Ok(expected);
                }
                let e = io::Error::last_os_error();
                if !matches!(e.raw_os_error(), Some(libc::ENOSYS | libc::EOPNOTSUPP | libc::EINVAL)) {
                    return Err(e);
                }
            }

            // Other Unix systems and filesystems without exclusive rename. A
            // link either claims a free name or fails. Never fall back to an
            // overwriting rename, even when hard links are unsupported.
            // SAFETY: same descriptors and names as above. No links are followed.
            if unsafe { libc::linkat(src, old.as_ptr(), dst, name.as_ptr(), 0) } != 0 {
                return Err(io::Error::last_os_error());
            }
            let _linked = target.source(new, expected)?;
            if !self.remove_file(path, expected)? {
                return Err(changed());
            }
            Ok(expected)
        }

        fn stat(&self, name: &CStr) -> io::Result<libc::stat> {
            let mut info = std::mem::MaybeUninit::uninit();
            // SAFETY: an open directory, a NUL-terminated name and writable stat buffer.
            if unsafe {
                libc::fstatat(self.0.as_raw_fd(), name.as_ptr(), info.as_mut_ptr(), libc::AT_SYMLINK_NOFOLLOW)
            } != 0
            {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: the successful call initialized the buffer.
            Ok(unsafe { info.assume_init() })
        }

        fn unlink(&self, name: &CStr, flags: i32) -> io::Result<()> {
            // SAFETY: a live directory and one NUL-terminated name. unlinkat never follows a link.
            if unsafe { libc::unlinkat(self.0.as_raw_fd(), name.as_ptr(), flags) } != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }

        pub(in crate::disk) fn remove_file(&self, path: &Path, expected: FileMark) -> io::Result<bool> {
            let Some(name) = path.file_name() else { return Ok(false) };
            let name = CString::new(name.as_bytes())?;
            let info = self.stat(&name)?;
            if info.st_mode & libc::S_IFMT != libc::S_IFREG {
                return Ok(false);
            }
            let file = match open_at(&self.0, &name, false) {
                Ok(file) => file,
                Err(e) if e.kind() == io::ErrorKind::PermissionDenied => return Ok(false),
                Err(e) => return Err(e),
            };
            if FileMark::read(&file) != Some(expected) {
                return Ok(false);
            }
            // Keep the checked inode alive until unlinkat. Recheck the
            // name without following links as late as the OS permits.
            let current = self.stat(&name)?;
            if current.st_dev != info.st_dev || current.st_ino != info.st_ino {
                return Ok(false);
            }
            #[cfg(any(target_os = "linux", target_os = "macos", target_os = "freebsd"))]
            if !expected.matches(&current) {
                return Ok(false);
            }
            self.unlink(&name, 0)?;
            Ok(true)
        }

        pub(in crate::disk) fn mark(&self) -> Option<FileId> {
            FileId::folder(&self.0)
        }

        pub(in crate::disk) fn remove_dir(&self, path: &Path, expected: FileId) -> io::Result<()> {
            let Some(name) = path.file_name() else { return Ok(()) };
            let name = CString::new(name.as_bytes())?;
            let dir = open_at(&self.0, &name, true)?;
            let original = dir.metadata()?;
            if FileId::directory(&original) != Some(expected) {
                return Ok(());
            }
            let current = self.stat(&name)?;
            if u128::from(current.st_ino) != u128::from(original.ino())
                || i128::from(current.st_dev) != i128::from(original.dev())
            {
                return Ok(());
            }
            self.unlink(&name, libc::AT_REMOVEDIR)
        }

        pub(super) fn metadata_file(&self, entry: &fs::DirEntry) -> io::Result<Option<MetadataFile>> {
            let info = entry.metadata()?;
            if !info.is_file() || info.nlink() != 1 || info.dev() != self.0.metadata()?.dev() {
                return Ok(None);
            }
            let name = CString::new(entry.file_name().as_bytes())?;
            let file = open_at(&self.0, &name, false)?;
            let opened = file.metadata()?;
            if opened.ino() != info.ino() || opened.dev() != info.dev() {
                return Ok(None);
            }
            let Some(mark) = FileMark::read(&file) else { return Ok(None) };
            Ok(Some(MetadataFile { name, file, mark }))
        }

        pub(super) fn remove_metadata(&self, item: MetadataFile) -> io::Result<()> {
            let MetadataFile { name, file, mark } = item;
            if FileMark::read(&file) != Some(mark) {
                return Err(io::Error::other("metadata file edited during deletion"));
            }
            let original = file.metadata()?;
            let info = self.stat(&name)?;
            #[cfg(any(target_os = "linux", target_os = "macos", target_os = "freebsd"))]
            if !mark.matches(&info) {
                return Err(io::Error::other("metadata file edited during deletion"));
            }
            if u128::from(info.st_ino) != u128::from(original.ino())
                || i128::from(info.st_dev) != i128::from(original.dev())
                || info.st_nlink != 1
                || info.st_mode & libc::S_IFMT != libc::S_IFREG
            {
                return Err(io::Error::other("metadata file changed during deletion"));
            }
            self.unlink(&name, 0)
        }
    }
}

#[cfg(windows)]
mod os {
    use super::*;
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, DELETE, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_DISPOSITION_FLAG_DELETE, FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE,
        FILE_DISPOSITION_FLAG_POSIX_SEMANTICS, FILE_DISPOSITION_INFO, FILE_DISPOSITION_INFO_EX,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES,
        FILE_SHARE_READ, FILE_SHARE_WRITE, FileDispositionInfo, FileDispositionInfoEx,
        GetFileInformationByHandle, SetFileInformationByHandle,
    };

    pub(in crate::disk) struct Directory {
        _guards: Vec<File>,
    }

    fn reparse_point(info: &fs::Metadata) -> bool {
        info.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }

    impl Directory {
        pub(in crate::disk) fn open(
            base: &Path,
            rel: &Path,
            history: Option<&FileHistory>,
        ) -> io::Result<Option<Self>> {
            Self::pin(base, rel, history, FILE_SHARE_READ)
        }

        pub(in crate::disk) fn for_rename(
            base: &Path,
            file: &Path,
            history: &FileHistory,
        ) -> io::Result<Self> {
            let rel = file.parent().and_then(|d| d.strip_prefix(base).ok()).ok_or_else(changed)?;
            // FileRenameInfo needs write sharing on the target directory
            // even for a sibling rename. Still deny delete sharing on all
            // directories and both write and delete sharing on the file.
            Self::pin(base, rel, Some(history), FILE_SHARE_READ | FILE_SHARE_WRITE)?.ok_or_else(changed)
        }

        pub(in crate::disk) fn pin(
            base: &Path,
            rel: &Path,
            history: Option<&FileHistory>,
            share: u32,
        ) -> io::Result<Option<Self>> {
            let base = if base.as_os_str().is_empty() { Path::new(".") } else { base };
            let mut current = base.to_owned();
            // The chosen save folder itself may be a link. Pin its name
            // and its target before resolving any children through it.
            let pin = |follow| {
                File::options()
                    .access_mode(FILE_READ_ATTRIBUTES)
                    .share_mode(share)
                    .custom_flags(
                        FILE_FLAG_BACKUP_SEMANTICS | if follow { 0 } else { FILE_FLAG_OPEN_REPARSE_POINT },
                    )
                    .open(base)
            };
            let mut guards = vec![pin(false)?];
            if reparse_point(&guards[0].metadata()?) {
                guards.push(pin(true)?);
            }
            if let Some(history) = history {
                let Some(expected) = history.save_id() else { return Ok(None) };
                if FileId::folder(guards.last().expect("pinned save folder")) != Some(expected) {
                    return Ok(None);
                }
            }
            for part in rel.components() {
                let Component::Normal(name) = part else { return Ok(None) };
                current.push(name);
                // Deny delete sharing on each component until the full-path operation finishes.
                let guard = File::options()
                    .access_mode(FILE_READ_ATTRIBUTES | FILE_LIST_DIRECTORY)
                    .share_mode(share)
                    .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
                    .open(&current)?;
                let info = guard.metadata()?;
                if !info.is_dir() || reparse_point(&info) {
                    return Ok(None);
                }
                if let Some(history) = history {
                    let Some(expected) = history.folder(current.strip_prefix(base).expect("below base"))
                    else {
                        return Ok(None);
                    };
                    if FileId::folder(&guard) != Some(expected) {
                        return Ok(None);
                    }
                }
                guards.push(guard);
            }
            Ok(Some(Self { _guards: guards }))
        }

        pub(in crate::disk) fn mkdir(&self, path: &Path) -> io::Result<()> {
            fs::create_dir(path)
        }

        pub(in crate::disk) fn source(&self, path: &Path, expected: FileMark) -> io::Result<File> {
            let file = File::options()
                .read(true)
                .share_mode(FILE_SHARE_READ)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
                .open(path)?;
            if FileMark::read(&file) != Some(expected) {
                return Err(changed());
            }
            Ok(file)
        }

        /// Rename the checked handle, without sharing write or delete access.
        /// Pin both directory chains and refuse any existing destination.
        pub(in crate::disk) fn rename(
            &self,
            path: &Path,
            expected: FileMark,
            _target: &Self,
            new: &Path,
        ) -> io::Result<FileMark> {
            use windows_sys::Win32::Storage::FileSystem::{FILE_RENAME_INFO, FileRenameInfo};
            let file = open_for_delete(path)?;
            if FileMark::read(&file) != Some(expected) {
                return Err(changed());
            }
            // NTFS can report success without moving anything when the
            // destination is already a hard link to this file. Refuse it
            // explicitly while holding the checked handle. The rename
            // itself must still refuse any name that appears afterwards.
            match new.symlink_metadata() {
                Ok(_) => return Err(io::Error::from(io::ErrorKind::AlreadyExists)),
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
            let wide = super::super::file_pool::wide_path(&std::path::absolute(new)?)?;
            let bytes = (wide.len() - 1) * size_of::<u16>();
            let len = size_of::<FILE_RENAME_INFO>() + bytes;
            let size = u32::try_from(len).map_err(|_| changed())?;
            // Aligned storage for FILE_RENAME_INFO and its trailing UTF-16 name.
            // Zeroed flags mean ReplaceIfExists is false. Use an absolute name.
            let mut buffer = vec![0usize; len.div_ceil(size_of::<usize>())];
            let info = buffer.as_mut_ptr().cast::<FILE_RENAME_INFO>();
            // SAFETY: the allocation is aligned for the structure and holds the
            // full name including its terminator. All buffers and the handle stay live.
            unsafe {
                (*info).FileNameLength = bytes as u32;
                std::ptr::copy_nonoverlapping(
                    wide.as_ptr(),
                    std::ptr::addr_of_mut!((*info).FileName).cast(),
                    wide.len(),
                );
                if SetFileInformationByHandle(file.as_raw_handle(), FileRenameInfo, info.cast(), size) == 0 {
                    return Err(io::Error::last_os_error());
                }
            }
            Ok(expected.after_rename(&file))
        }

        pub(in crate::disk) fn remove_file(&self, path: &Path, expected: FileMark) -> io::Result<bool> {
            let file = open_for_delete(path)?;
            if FileMark::read(&file) != Some(expected) {
                return Ok(false);
            }
            dispose(file)?;
            Ok(true)
        }

        pub(in crate::disk) fn mark(&self) -> Option<FileId> {
            FileId::folder(self._guards.last()?)
        }

        pub(in crate::disk) fn remove_dir(&self, path: &Path, expected: FileId) -> io::Result<()> {
            let dir = open_for_delete(path)?;
            if FileId::folder(&dir) != Some(expected) {
                return Ok(());
            }
            dispose(dir)
        }

        pub(super) fn metadata_file(&self, entry: &fs::DirEntry) -> io::Result<Option<MetadataFile>> {
            let path = entry.path();
            let file = open_for_delete(&path)?;
            let Some(parent) = path.parent() else { return Ok(None) };
            let Some(id) = self.mark() else { return Ok(None) };
            if FileId::folder_at(parent) != Some(id) {
                return Ok(None);
            }
            let mut info = BY_HANDLE_FILE_INFORMATION::default();
            // SAFETY: file is live and info is writable.
            if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
                return Err(io::Error::last_os_error());
            }
            if info.nNumberOfLinks != 1
                || info.dwFileAttributes & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY) != 0
            {
                return Ok(None);
            }
            let Some(mark) = FileMark::read(&file) else { return Ok(None) };
            Ok(Some(MetadataFile { file, mark }))
        }

        pub(super) fn remove_metadata(&self, item: MetadataFile) -> io::Result<()> {
            dispose(item.file)
        }
    }

    fn open_for_delete(path: &Path) -> io::Result<File> {
        // Windows may defer a file's final write time until its last writer
        // closes. Refuse concurrent writers through the disposition call.
        File::options()
            .access_mode(DELETE | FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
    }

    /// Delete only the entry checked on this handle. The filesystem still enforces delete
    /// access and refuses nonempty folders. Leave Explorer's read-only attribute intact
    /// if a customized folder gained another file during the scan.
    fn dispose(file: File) -> io::Result<()> {
        let disposition = FILE_DISPOSITION_INFO_EX {
            Flags: FILE_DISPOSITION_FLAG_DELETE
                | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS
                | FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE,
        };
        // SAFETY: both calls use a live handle and a matching disposition buffer and size.
        unsafe {
            if SetFileInformationByHandle(
                file.as_raw_handle(),
                FileDispositionInfoEx,
                std::ptr::from_ref(&disposition).cast(),
                size_of::<FILE_DISPOSITION_INFO_EX>() as u32,
            ) != 0
            {
                return Ok(());
            }
            let e = io::Error::last_os_error();
            if !matches!(e.kind(), io::ErrorKind::Unsupported | io::ErrorKind::InvalidInput) {
                return Err(e);
            }
            // Older file systems can still delete ordinary metadata files.
            let legacy = FILE_DISPOSITION_INFO { DeleteFile: true };
            if SetFileInformationByHandle(
                file.as_raw_handle(),
                FileDispositionInfo,
                std::ptr::from_ref(&legacy).cast(),
                size_of::<FILE_DISPOSITION_INFO>() as u32,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disk::tests::temp_dir;

    #[test]
    fn deleting_never_takes_a_file_added_after_the_scan() {
        let save = temp_dir("late-file");
        let path = save.join("folder");
        fs::create_dir(&path).unwrap();
        fs::write(path.join("Thumbs.db"), b"cache").unwrap();
        let parent = parent(&path, &save, None).unwrap().unwrap();
        let folder = Directory::open(&save, Path::new("folder"), None).unwrap().unwrap();
        let entry = fs::read_dir(&path).unwrap().next().unwrap().unwrap();
        let file = folder.metadata_file(&entry).unwrap().unwrap();
        fs::write(path.join("notes.txt"), b"mine").unwrap();

        folder.remove_metadata(file).unwrap();
        let mark = folder.mark().unwrap();
        drop(folder);
        assert_eq!(parent.remove_dir(&path, mark).unwrap_err().kind(), io::ErrorKind::DirectoryNotEmpty);
        assert_eq!(fs::read(path.join("notes.txt")).unwrap(), b"mine");
        drop(parent);
        fs::remove_dir_all(save).unwrap();
    }

    #[test]
    fn deleting_never_unlinks_a_replacement_for_a_scanned_file() {
        let save = temp_dir("replaced-cache");
        let path = save.join("desktop.ini");
        fs::write(&path, b"old").unwrap();
        let folder = Directory::open(&save, Path::new(""), None).unwrap().unwrap();
        let entry = fs::read_dir(&save).unwrap().next().unwrap().unwrap();
        let file = folder.metadata_file(&entry).unwrap().unwrap();

        // Unix rechecks the file identity. Windows holds the inspected file open
        // without sharing delete access, preventing the replacement in the first place.
        #[cfg(unix)]
        {
            fs::rename(&path, save.join("old")).unwrap();
            fs::write(&path, b"new").unwrap();
            assert!(folder.remove_metadata(file).is_err());
            assert_eq!(fs::read(&path).unwrap(), b"new");
        }
        #[cfg(windows)]
        {
            assert!(fs::rename(&path, save.join("old")).is_err());
            drop(file);
            assert_eq!(fs::read(&path).unwrap(), b"old");
        }
        drop(folder);
        fs::remove_dir_all(save).unwrap();
    }
}
