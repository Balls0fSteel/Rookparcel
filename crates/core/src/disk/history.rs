//! Evidence for Delete Data. A file list or a piece bit does not identify the
//! file that now occupies a path. Only a creation or a successful check can
//! establish a record. In particular a fast resume must never establish one.

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io;
use std::num::NonZeroU128;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

use super::{Storage, file_pool};

/// A local identifier. A birth time helps distinguish reused IDs, especially
/// on Unix. A missing birth time never authorizes removing a folder.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) struct FileId {
    volume: u64,
    index: NonZeroU128,
    created: u64,
}

impl FileId {
    #[cfg(unix)]
    fn from_metadata(m: &std::fs::Metadata) -> Option<Self> {
        use std::os::unix::fs::MetadataExt;
        let created = m
            .created()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .and_then(|d| d.as_nanos().try_into().ok())
            .unwrap_or(0);
        Some(Self { volume: m.dev(), index: NonZeroU128::new(m.ino().into())?, created })
    }

    #[cfg(unix)]
    pub(super) fn folder_at(path: &Path) -> Option<Self> {
        Self::directory(&path.symlink_metadata().ok()?)
    }

    #[cfg(unix)]
    pub(super) fn directory(m: &std::fs::Metadata) -> Option<Self> {
        if !m.is_dir() {
            return None;
        }
        Self::from_metadata(m)
    }

    #[cfg(windows)]
    pub(super) fn folder_at(path: &Path) -> Option<Self> {
        Self::folder(&attributes(path)?)
    }

    #[cfg(unix)]
    pub(super) fn folder(dir: &File) -> Option<Self> {
        Self::directory(&dir.metadata().ok()?)
    }

    #[cfg(windows)]
    pub(super) fn folder(dir: &File) -> Option<Self> {
        use std::os::windows::io::AsHandle;
        handle_info(dir.as_handle(), true).map(|(id, _)| id)
    }

    pub(super) fn same_volume(self, other: Self) -> bool {
        self.volume == other.volume
    }

    fn words(self) -> [u64; 4] {
        let n = self.index.get();
        [self.volume, n as u64, (n >> 64) as u64, self.created]
    }

    fn decode([volume, low, high, created]: [u64; 4]) -> Option<Self> {
        let index = NonZeroU128::new((u128::from(high) << 64) | u128::from(low))?;
        Some(Self { volume, index, created })
    }
}

#[cfg(windows)]
fn attributes(path: &Path) -> Option<File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
    };
    File::options()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .ok()
}

#[cfg(windows)]
fn pair(high: u32, low: u32) -> u64 {
    (u64::from(high) << 32) | u64::from(low)
}

#[cfg(windows)]
fn handle_info(
    file: std::os::windows::io::BorrowedHandle<'_>,
    directory: bool,
) -> Option<(FileId, windows_sys::Win32::Storage::FileSystem::BY_HANDLE_FILE_INFORMATION)> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ID_INFO,
        FileIdInfo, GetFileInformationByHandle, GetFileInformationByHandleEx,
    };
    let mut m = BY_HANDLE_FILE_INFORMATION::default();
    let mut id = FILE_ID_INFO::default();
    // SAFETY: the live handle outlasts both calls. The buffers and size match
    // their information classes. FileIdInfo returns all 128 bits on ReFS.
    unsafe {
        if GetFileInformationByHandle(file.as_raw_handle(), &mut m) == 0
            || m.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
            || (m.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0) != directory
            || GetFileInformationByHandleEx(
                file.as_raw_handle(),
                FileIdInfo,
                std::ptr::from_mut(&mut id).cast(),
                size_of::<FILE_ID_INFO>() as u32,
            ) == 0
        {
            return None;
        }
    }
    let created = pair(m.ftCreationTime.dwHighDateTime, m.ftCreationTime.dwLowDateTime);
    if created == 0 {
        return None;
    }
    let file_id = FileId {
        volume: id.VolumeSerialNumber,
        index: NonZeroU128::new(u128::from_le_bytes(id.FileId.Identifier))?,
        created,
    };
    Some((file_id, m))
}

/// Full precision including modification times before the Unix epoch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct FileMark {
    pub(super) id: FileId,
    pub size: u64,
    modified: u64,
}

impl FileMark {
    #[cfg(unix)]
    pub(super) fn read(file: &File) -> Option<Self> {
        Self::from_metadata(&file.metadata().ok()?)
    }

    #[cfg(unix)]
    fn from_metadata(m: &std::fs::Metadata) -> Option<Self> {
        use std::os::unix::fs::MetadataExt;
        if !m.is_file() {
            return None;
        }
        Some(Self {
            id: FileId::from_metadata(m)?,
            size: m.len(),
            modified: Self::mtime(m.mtime().into(), m.mtime_nsec().into())?,
        })
    }

    #[cfg(unix)]
    fn mtime(seconds: i128, nanos: i128) -> Option<u64> {
        Some(i64::try_from(seconds * 1_000_000_000 + nanos).ok()? as u64)
    }

    /// Check the no-follow stat immediately before unlinking. Widen
    /// filesystem values instead of narrowing the saved identity.
    #[cfg(any(target_os = "linux", target_os = "macos", target_os = "freebsd"))]
    pub(super) fn matches(self, m: &libc::stat) -> bool {
        i128::from(m.st_dev) == i128::from(self.id.volume)
            && u128::from(m.st_ino) == self.id.index.get()
            && m.st_size >= 0
            && m.st_size as u64 == self.size
            && Self::mtime(m.st_mtime.into(), m.st_mtime_nsec.into()) == Some(self.modified)
    }

    #[cfg(windows)]
    pub(super) fn read(file: &File) -> Option<Self> {
        use std::os::windows::io::AsHandle;
        Self::read_handle(file.as_handle())
    }

    #[cfg(windows)]
    pub(super) fn read_handle(file: std::os::windows::io::BorrowedHandle<'_>) -> Option<Self> {
        let (id, m) = handle_info(file, false)?;
        let time = m.ftLastWriteTime;
        let modified = pair(time.dwHighDateTime, time.dwLowDateTime);
        (modified != 0).then_some(Self { id, size: pair(m.nFileSizeHigh, m.nFileSizeLow), modified })
    }

    /// NTFS can give a file the creation time of a recently vacated
    /// destination name. Only take that time from the handle we renamed.
    #[cfg(windows)]
    pub(super) fn after_rename(mut self, file: &File) -> Self {
        if let Some(now) = Self::read(file) {
            self.id.created = now.id.created;
        }
        self
    }

    /// A partial-name probe may find a second hard link instead of
    /// the name previously recorded for this file.
    pub(super) fn only_link_at(self, path: &Path) -> bool {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            path.symlink_metadata().is_ok_and(|m| m.nlink() == 1 && Self::from_metadata(&m) == Some(self))
        }
        #[cfg(windows)]
        {
            use std::os::windows::io::AsHandle;
            attributes(path).is_some_and(|f| {
                Self::read(&f) == Some(self)
                    && handle_info(f.as_handle(), false).is_some_and(|(_, info)| info.nNumberOfLinks == 1)
            })
        }
    }

    pub(super) fn same_file(self, other: Self) -> bool {
        self.id == other.id
    }

    pub(super) fn at(path: &Path) -> Option<Self> {
        #[cfg(unix)]
        return Self::from_metadata(&path.symlink_metadata().ok()?);
        #[cfg(windows)]
        return Self::read(&attributes(path)?);
    }
}

/// Bind a file to its known name too. A probe after a restart might pick
/// a different hard link when the incomplete-file setting has changed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct FileRecord {
    pub(super) mark: FileMark,
    /// Zero for the part file or a payload whose original name was retired.
    key: u64,
}

impl FileRecord {
    fn new(mark: FileMark, path: &Path, save: &Path) -> Self {
        Self { mark, key: FileHistory::path_key(path.strip_prefix(save).unwrap_or(path)) }
    }

    pub(super) fn at(self, path: &Path, save: &Path) -> bool {
        self.key == FileHistory::path_key(path.strip_prefix(save).unwrap_or(path))
    }

    /// Slot zero holds the part file, followed by one slot per file.
    /// Keep a byte string to avoid the bdecoder's item limit.
    pub(crate) fn encode(marks: &[Option<Self>]) -> Vec<u8> {
        encode_records(marks.iter().map(|mark| {
            mark.map_or([0; 7], |m| {
                let [a, b, c, d] = m.mark.id.words();
                [a, b, c, d, m.mark.size, m.mark.modified, m.key]
            })
        }))
    }

    pub(crate) fn decode(bytes: &[u8]) -> Vec<Option<Self>> {
        records(bytes)
            .map(|[a, b, c, d, size, modified, key]| {
                Some(Self { mark: FileMark { id: FileId::decode([a, b, c, d])?, size, modified }, key })
            })
            .collect()
    }
}

/// Any verified file can record the identity of its parent for comparison.
/// Only directories created by us or verified on the first check may be removed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct FolderMark {
    id: FileId,
    cleanup: bool,
}

impl FolderMark {
    pub(crate) fn encode(folders: &[(u64, Self)]) -> Vec<u8> {
        encode_records(folders.iter().map(|&(key, m)| {
            let [a, b, c, d] = m.id.words();
            [a, b, c, d, key, u64::from(m.cleanup)]
        }))
    }

    pub(crate) fn decode(bytes: &[u8]) -> Vec<(u64, Self)> {
        records(bytes)
            .filter_map(|[a, b, c, d, key, cleanup]| {
                Some((key, Self { id: FileId::decode([a, b, c, d])?, cleanup: cleanup == 1 }))
            })
            .collect()
    }
}

fn encode_records<const N: usize>(records: impl ExactSizeIterator<Item = [u64; N]>) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(records.len() * size_of::<[u64; N]>());
    for row in records {
        for word in row {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
    }
    bytes
}

fn records<const N: usize>(bytes: &[u8]) -> impl Iterator<Item = [u64; N]> + '_ {
    let width = size_of::<[u64; N]>();
    let bytes = if bytes.len() % width == 0 { bytes } else { &[] };
    bytes.chunks_exact(width).map(|row| {
        std::array::from_fn(|i| u64::from_le_bytes(row[i * 8..i * 8 + 8].try_into().expect("eight bytes")))
    })
}

/// Shared by the torrent and its successive disk jobs, including a stop
/// flushing pending writes before a separately queued deletion.
#[derive(Default)]
pub(crate) struct FileHistory {
    marks: Mutex<Vec<Option<FileRecord>>>,
    folders: Mutex<BTreeMap<u64, FolderMark>>,
    checked: AtomicBool,
    deleting: AtomicBool,
}

impl FileHistory {
    pub fn from_marks(marks: Vec<Option<FileRecord>>, folders: &[(u64, FolderMark)]) -> Self {
        Self {
            marks: Mutex::new(marks),
            folders: Mutex::new(folders.iter().copied().collect()),
            checked: AtomicBool::new(true),
            deleting: AtomicBool::new(false),
        }
    }

    fn folders(&self) -> MutexGuard<'_, BTreeMap<u64, FolderMark>> {
        self.folders.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn folder_marks(&self) -> Vec<(u64, FolderMark)> {
        self.folders().iter().map(|(&key, &mark)| (key, mark)).collect()
    }

    /// Bind an identity to its original relative path. A directory can be
    /// moved to another listed name. Keep the resume record fixed-size
    /// even for deeply nested names. No file contents are read here.
    fn path_key(relative: &Path) -> u64 {
        let normalized: std::path::PathBuf = relative.components().collect();
        let digest = crate::crypto::Sha256::digest(normalized.as_os_str().as_encoded_bytes());
        u64::from_le_bytes(digest.0[..8].try_into().expect("eight bytes")).max(1)
    }

    /// A chosen save symlink is valid. Compare its original target even
    /// for single-file downloads directly under it. It is never removable.
    pub(super) fn remember_save(&self, save: &Path) {
        if self.folders().contains_key(&0) {
            return;
        }
        let save = if save.as_os_str().is_empty() { Path::new(".") } else { save };
        if let Ok(actual) = save.canonicalize() {
            if let Some(id) = FileId::folder_at(&actual) {
                self.folders().entry(0).or_insert(FolderMark { id, cleanup: false });
            }
        }
    }

    /// Record a directory for this move only. An existing directory is
    /// checked during the move but never becomes eligible for cleanup.
    pub(super) fn observe_folder(&self, relative: &Path, id: FileId, created: bool) {
        self.folders().entry(Self::path_key(relative)).or_insert(FolderMark { id, cleanup: created });
    }

    pub(super) fn save_id(&self) -> Option<FileId> {
        self.folders().get(&0).map(|m| m.id)
    }

    pub(super) fn folder(&self, relative: &Path) -> Option<FileId> {
        let key = Self::path_key(relative);
        self.folders().get(&key).map(|m| m.id)
    }

    pub(super) fn cleanup_folder(&self, relative: &Path) -> Option<FileId> {
        let key = Self::path_key(relative);
        self.folders().get(&key).filter(|m| m.cleanup && m.id.created != 0).map(|m| m.id)
    }

    /// The save path is never ours to clean up. Learn only directories we
    /// actually created, even if another job is creating the same parents.
    pub(super) fn create_dirs(&self, save: &Path, path: &Path) -> io::Result<()> {
        let missing: Vec<_> =
            path.ancestors().take_while(|d| !d.as_os_str().is_empty() && !d.is_dir()).collect();
        for dir in missing.into_iter().rev() {
            match std::fs::create_dir(dir) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    if dir.is_dir() {
                        continue;
                    }
                    // Do not mistake a parent collision for an existing payload.
                    return Err(io::Error::new(io::ErrorKind::NotADirectory, e));
                }
                Err(e) => return Err(e),
            }
            let Ok(rel) = dir.strip_prefix(save) else { continue };
            if rel.as_os_str().is_empty() || !normal_path(rel) {
                continue;
            }
            if let Some(id) = FileId::folder_at(dir) {
                self.folders().insert(Self::path_key(rel), FolderMark { id, cleanup: true });
            }
        }
        Ok(())
    }

    pub(super) fn moved_to(&self, new: &FileHistory) {
        *self.folders() = std::mem::take(&mut *new.folders());
    }

    pub(super) fn forget_folders(&self) {
        self.folders().clear();
    }

    pub fn checked(&self) -> bool {
        self.checked.load(Ordering::Relaxed)
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Option<FileRecord>>> {
        self.marks.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Also discard pending writes from an earlier storage if a stop
    /// immediately preceded Delete Data. A new add gets a new history.
    pub(super) fn begin_delete(&self) {
        self.deleting.store(true, Ordering::Relaxed);
    }

    pub(super) fn deleting(&self) -> bool {
        self.deleting.load(Ordering::Relaxed)
    }

    pub fn snapshot(&self) -> Vec<Option<FileRecord>> {
        self.lock().clone()
    }

    /// Reserve slot zero for the hidden part file. A malformed record
    /// must never shift an identity onto a different file.
    pub(super) fn prepare(&self, count: usize) {
        let mut marks = self.lock();
        if marks.len() != count + 1 {
            *marks = vec![None; count + 1];
            self.forget_folders();
        }
    }

    pub(super) fn get(&self, index: Option<usize>) -> Option<FileMark> {
        let record = self.lock().get(index.map_or(0, |f| f + 1)).copied().flatten()?;
        (index.is_none() || record.key != 0).then_some(record.mark)
    }

    pub(super) fn record(&self, index: usize) -> Option<FileRecord> {
        self.lock().get(index + 1).copied().flatten()
    }

    /// The original name is no longer ours. Remember the identity from
    /// the last operation, without granting any name permission to delete
    /// it. Even a recheck must not adopt a new hard link in the old slot.
    pub(super) fn retire_name(&self, index: usize, mark: FileMark) {
        self.lock()[index + 1] = Some(FileRecord { mark, key: 0 });
    }

    pub(super) fn set(&self, index: Option<usize>, mark: Option<FileMark>) {
        let mut records = self.lock();
        let slot = &mut records[index.map_or(0, |f| f + 1)];
        *slot = mark.map(|mark| FileRecord { mark, key: slot.map_or(0, |r| r.key) });
    }
}

/// Disk workers may write different pieces of one file concurrently.
/// Check the starting state before the first write and record the result
/// of the last, without serializing writes or locking out resume saves.
#[derive(Default)]
pub(super) struct Writers(Mutex<HashMap<Option<usize>, Batch>>);

#[derive(Default)]
struct Batch {
    active: usize,
    size: u64,
}

impl Writers {
    pub(super) fn write_at(
        &self,
        history: &FileHistory,
        index: Option<usize>,
        file: &File,
        offset: u64,
        buf: &[u8],
    ) -> io::Result<()> {
        self.track(
            history,
            index,
            file,
            |n| n.max(offset.saturating_add(buf.len() as u64)),
            || file_pool::write_at(file, buf, offset),
        )
    }

    pub(super) fn track(
        &self,
        history: &FileHistory,
        index: Option<usize>,
        file: &File,
        new_len: impl FnOnce(u64) -> u64,
        write: impl FnOnce() -> io::Result<()>,
    ) -> io::Result<()> {
        let mut initial = None;
        {
            let mut active = self.0.lock().unwrap_or_else(|e| e.into_inner());
            let batch = active.entry(index).or_default();
            if let Some(old) = history.get(index) {
                if batch.active == 0 {
                    batch.size = old.size;
                }
                initial = FileMark::read(file);
                let valid = initial.is_some_and(|m| {
                    m == old
                        || (batch.active != 0
                            && m.same_file(old)
                            && (old.size..=batch.size).contains(&m.size))
                });
                if valid {
                    batch.size = new_len(batch.size);
                } else {
                    history.set(index, None);
                }
            }
            batch.active += 1;
        }
        let result = write();
        let mut active = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let batch = active.get_mut(&index).expect("active writer");
        batch.active -= 1;
        if result.is_err() {
            history.set(index, None);
        }
        if batch.active == 0 {
            let size = batch.size;
            active.remove(&index);
            if let Some(old) = history.get(index) {
                // On macOS FAT and exFAT the first allocation replaces an empty
                // file's synthetic inode with its cluster number. Accept
                // that transition only on the same open handle that matched
                // the entire starting record, never on a new path lookup.
                let first_allocation =
                    cfg!(target_os = "macos") && old.size == 0 && size != 0 && initial == Some(old);
                history.set(
                    index,
                    FileMark::read(file).filter(|m| {
                        m.size == size
                            && (m.same_file(old)
                                || (first_allocation
                                    && m.id.volume == old.id.volume
                                    && m.id.created == old.id.created))
                    }),
                );
            }
        }
        result
    }
}

fn normal_path(path: &Path) -> bool {
    path.components().all(|c| matches!(c, std::path::Component::Normal(_)))
}

fn parents(rel: &Path) -> impl Iterator<Item = &Path> {
    rel.ancestors().skip(1).take_while(|p| !p.as_os_str().is_empty())
}

impl Storage {
    pub(super) fn remember(&self, index: usize, mark: Option<FileMark>) {
        let mark = mark.filter(|m| m.size <= self.info.files().file_size(index));
        let record = mark.map(|m| FileRecord::new(m, &self.file_path(index), Path::new(&self.save_path())));
        self.history.lock()[index + 1] = record;
        if let Some(mark) = mark {
            self.remember_folders(index, mark);
        }
    }

    /// A check can read an existing record's file through a second
    /// hard link if the partial-name setting changed. Matching contents
    /// do not transfer the record to the name the probe chose this time.
    pub(super) fn remember_verified(&self, index: usize, mark: FileMark) {
        if let Some(record) = self.history.record(index) {
            if record.mark.same_file(mark) && !record.at(&self.file_path(index), Path::new(&self.save_path()))
            {
                return;
            }
        }
        self.remember(index, Some(mark));
    }

    /// Only a rename that we actually performed can move the record.
    /// Merely probing the names already on disk leaves the record alone.
    pub(super) fn remember_rename(&self, index: usize, from: &Path) {
        let Some(record) = self.history.record(index) else { return };
        if record.at(from, Path::new(&self.save_path())) {
            self.remember(index, Some(record.mark));
        } else {
            self.history.retire_name(index, record.mark);
        }
    }

    /// Only learn directories from a known file still at its path. Keep
    /// the first identity on replacement. A recheck cannot adopt a new
    /// folder just because it now contains matching files.
    pub(super) fn remember_folders(&self, index: usize, mark: FileMark) {
        let path = self.file_path(index);
        let save = self.save_path();
        self.history.remember_save(Path::new(&save));
        let Ok(rel) = path.strip_prefix(&save) else {
            // Relocate outside the save folder can authorize its file only.
            if let Some(dir) = path.parent().filter(|d| d.is_absolute()) {
                if let Some(id) = FileId::folder_at(dir).filter(|_| FileMark::at(&path) == Some(mark)) {
                    self.history
                        .folders()
                        .entry(FileHistory::path_key(dir))
                        .or_insert(FolderMark { id, cleanup: false });
                }
            }
            return;
        };
        if !normal_path(rel) {
            return;
        }
        let mut folders = Vec::new();
        for dir in parents(rel) {
            let key = FileHistory::path_key(dir);
            if self.history.folders().contains_key(&key) {
                continue;
            }
            let Some(id) = FileId::folder_at(&Path::new(&save).join(dir)) else { return };
            folders.push((key, FolderMark { id, cleanup: false }));
        }
        if !folders.is_empty() && FileMark::at(&path) == Some(mark) {
            let mut observed = self.history.folders();
            for (key, folder) in folders {
                observed.entry(key).or_insert(folder);
            }
        }
    }

    /// Snapshot candidates before the first check creates or exports any
    /// files. A fast resume, a later recheck and an empty file cannot grant
    /// permission to remove an existing directory.
    pub(super) fn first_check(&self, full: bool, sizes: &[Option<u64>]) -> Option<Vec<Option<FileMark>>> {
        if self.history.checked.swap(true, Ordering::Relaxed) || !full || sizes.iter().all(Option::is_none) {
            return None;
        }
        Some(
            sizes
                .iter()
                .enumerate()
                .map(|(f, &size)| {
                    let size = size?;
                    if self.skip_file(f) || size == 0 || size != self.info.files().file_size(f) {
                        return None;
                    }
                    let mark = FileMark::at(&self.file_path(f))?;
                    self.remember_folders(f, mark);
                    Some(mark)
                })
                .collect(),
        )
    }

    /// Every nonempty payload below a candidate must have been present,
    /// read in full and verified in this very check. No second data read.
    pub(super) fn finish_first_check(&self, originals: Vec<Option<FileMark>>) {
        let save = self.save_path();
        let mut eligible = HashMap::new();
        for (f, initial) in originals.into_iter().enumerate() {
            if self.skip_file(f) || self.info.files().file_size(f) == 0 {
                continue;
            }
            let path = self.file_path(f);
            let Ok(rel) = path.strip_prefix(&save) else { continue };
            let verified =
                initial.is_some() && self.history.get(Some(f)) == initial && FileMark::at(&path) == initial;
            for dir in parents(rel) {
                *eligible.entry(FileHistory::path_key(dir)).or_insert(true) &= verified;
            }
        }
        let mut observed = self.history.folders();
        for (key, verified) in eligible {
            if let Some(m) = observed.get_mut(&key) {
                m.cleanup |= verified;
            }
        }
    }

    pub(super) fn prepare_creation(&self, path: &Path) -> io::Result<()> {
        self.may_create()?;
        if let Some(dir) = path.parent() {
            self.history.create_dirs(Path::new(&self.save_path()), dir)?;
        }
        Ok(())
    }

    pub(super) fn write_to(&self, index: usize, file: &File, offset: u64, buf: &[u8]) -> io::Result<()> {
        self.writers.write_at(&self.history, Some(index), file, offset, buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Also run with TMPDIR on a FAT32 or exFAT volume. These can defer
    /// the first real file ID and the final write time until close.
    #[cfg(target_os = "macos")]
    #[test]
    fn the_record_for_a_new_file_survives_close() {
        let dir = crate::disk::tests::temp_dir("writer-close");
        let path = dir.join("data");
        let history = FileHistory::default();
        history.prepare(1);
        let writers = Writers::default();
        let file = file_pool::create_new(&path, &|| Ok(())).unwrap();
        history.lock()[1] = Some(FileRecord::new(FileMark::read(&file).unwrap(), &path, &dir));
        writers.write_at(&history, Some(0), &file, 0, b"one").unwrap();
        writers.write_at(&history, Some(0), &file, 3, b"two").unwrap();
        drop(file);
        let recorded = history.get(Some(0)).unwrap();
        assert_eq!(FileMark::at(&path), Some(recorded));
        std::fs::rename(&path, dir.join("old")).unwrap();
        std::fs::write(&path, b"onetwo").unwrap();
        assert_ne!(FileMark::at(&path), Some(recorded));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn failed_writes_or_unexpected_lengths_revoke_the_record() {
        let dir = crate::disk::tests::temp_dir("writer-history");
        let path = dir.join("data");
        let file = std::fs::File::options().create_new(true).read(true).write(true).open(&path).unwrap();
        let history = FileHistory::default();
        history.prepare(1);
        let writers = Writers::default();
        for change in ["error", "truncate", "extend", "overlap-error", "normal"] {
            file.set_len(8).unwrap();
            history.lock()[1] = Some(FileRecord::new(FileMark::read(&file).unwrap(), &path, &dir));
            let result = writers.track(
                &history,
                Some(0),
                &file,
                |n| n.max(10),
                || {
                    file_pool::write_at(&file, &[1; 2], 8)?;
                    match change {
                        "error" => return Err(io::Error::other("write failed")),
                        "truncate" => file.set_len(3)?,
                        "extend" => file.set_len(15)?,
                        "overlap-error" => {
                            let other = writers.track(
                                &history,
                                Some(0),
                                &file,
                                |n| n,
                                || Err(io::Error::other("failed")),
                            );
                            assert!(other.is_err());
                        }
                        "normal" => writers.write_at(&history, Some(0), &file, 12, &[7; 2])?,
                        _ => unreachable!(),
                    }
                    Ok(())
                },
            );
            assert_eq!(result.is_err(), change == "error");
            if change == "normal" {
                assert_eq!(history.get(Some(0)).unwrap().size, 14);
            } else {
                assert!(history.get(Some(0)).is_none(), "{change}");
            }
        }
        drop(file);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_missing_birth_time_never_authorizes_directory_cleanup() {
        let history = FileHistory::default();
        let dir = Path::new("folder");
        let id = FileId::decode([1, 23, 0, 0]).unwrap();
        history.folders().insert(FileHistory::path_key(dir), FolderMark { id, cleanup: true });
        assert_eq!(history.folder(dir), Some(id));
        assert_eq!(history.cleanup_folder(dir), None);
    }

    #[test]
    fn records_retain_every_identifier_bit_and_reject_truncation() {
        let id = FileId::decode([u64::MAX, 1, 2, 3]).unwrap();
        let mark = FileRecord { mark: FileMark { id, size: 4, modified: 5 }, key: 6 };
        let data = FileRecord::encode(&[Some(mark)]);
        assert_eq!(FileRecord::decode(&data), [Some(mark)]);
        let history = FileHistory::from_marks(vec![None, Some(mark)], &[]);
        history.retire_name(0, mark.mark);
        let saved = FileRecord::encode(&history.snapshot());
        let restored = FileHistory::from_marks(FileRecord::decode(&saved), &[]);
        assert_eq!(restored.get(Some(0)), None);
        assert_eq!(restored.record(0).unwrap().mark.id, id);
        let folder = FolderMark { id, cleanup: true };
        let data = FolderMark::encode(&[(7, folder)]);
        assert_eq!(FolderMark::decode(&data), [(7, folder)]);
        assert!(FolderMark::decode(&data[..47]).is_empty());
    }

    #[test]
    fn malformed_records_never_identify_a_file() {
        assert!(FileRecord::decode(&[1; 63]).is_empty(), "truncated record");
        let mut bytes = [1; 56];
        bytes[8..24].fill(0);
        assert_eq!(FileRecord::decode(&bytes), [None], "missing file ID");
        let history = FileHistory::from_marks(FileRecord::decode(&[1; 112]), &FolderMark::decode(&[1; 48]));
        history.prepare(2);
        assert!(history.folder_marks().is_empty());
        assert_eq!(history.snapshot(), [None; 3], "wrong file count");
    }
}
