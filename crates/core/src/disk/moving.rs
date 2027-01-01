//! Move Storage. Plan the move before doing any transfers. Keep the originals
//! of copies and any displaced destinations until the whole batch checks out.
//! In particular, recovery is never permission to overwrite an occupied name.

use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::delete::{self, Directory, changed};
use super::{
    FileHistory, FileMark, FileOperation, FileStorage, MoveEffects, MoveError, MoveFlags, MoveStatus, Moves,
    PartFile, Storage, Suffix, cancelled, shown, with_suffix,
};

fn failure(path: &Path, operation: FileOperation, e: io::Error) -> MoveError {
    MoveError { file: shown(path), operation, error: e.into() }
}

fn occupied() -> io::Error {
    io::Error::new(io::ErrorKind::AlreadyExists, "file already exists")
}

/// Distinguish an absent name from a link, special file or unavailable identity.
fn inspect(path: &Path) -> io::Result<Option<FileMark>> {
    match path.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
        Ok(info) if info.is_file() => FileMark::at(path).map(Some).ok_or_else(changed),
        Ok(_) => Err(io::Error::other("expected a regular file for move")),
    }
}

/// A move may include files from an old resume without Delete Data records.
/// Snapshot their paths too, independently of any permission to delete later.
struct Tree<'a> {
    save: &'a Path,
    dirs: FileHistory,
    direct_copy: bool,
}

impl<'a> Tree<'a> {
    fn new(save: &'a Path, known: Option<&FileHistory>) -> io::Result<Self> {
        let dirs = FileHistory::default();
        dirs.remember_save(save);
        match dirs.save_id() {
            Some(id) if known.and_then(FileHistory::save_id).is_some_and(|was| was != id) => {
                return Err(changed());
            }
            // An unstarted torrent can have no save directory yet.
            None if known.is_none() || save.try_exists()? => return Err(changed()),
            _ => {}
        }
        #[cfg(target_os = "macos")]
        let direct_copy = known.is_none() && super::drive::needs_exclusive_copy(save);
        #[cfg(not(target_os = "macos"))]
        let direct_copy = false;
        Ok(Self { save, dirs, direct_copy })
    }

    fn parent(&self, path: &Path) -> io::Result<Directory> {
        delete::parent(path, self.save, Some(&self.dirs))?.ok_or_else(changed)
    }

    /// During planning, record each existing parent. During transfer, create
    /// any missing parents exclusively, descending only through checked ones.
    fn parents(&self, path: &Path, known: Option<&FileHistory>, create: bool) -> io::Result<bool> {
        let rel = path.strip_prefix(self.save).map_err(|_| changed())?;
        if rel.file_name().is_none() || !rel.components().all(|c| matches!(c, Component::Normal(_))) {
            return Err(changed());
        }
        if self.dirs.save_id().is_none() {
            return Ok(false);
        }
        let mut dir = PathBuf::new();
        for part in rel.parent().ok_or_else(changed)? {
            dir.push(part);
            if self.dirs.folder(&dir).is_some() {
                continue;
            }
            let full = self.save.join(&dir);
            if create {
                self.parent(&full)?.mkdir(&full)?;
            } else {
                match full.symlink_metadata() {
                    Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
                    Err(e) => return Err(e),
                    Ok(_) => {}
                }
            }
            let id = super::history::FileId::folder_at(&full).ok_or_else(changed)?;
            if known.and_then(|h| h.folder(&dir)).is_some_and(|was| was != id) {
                return Err(changed());
            }
            self.dirs.observe_folder(&dir, id, create);
        }
        Ok(true)
    }

    fn scan(&self, path: &Path, known: Option<&FileHistory>) -> io::Result<Option<FileMark>> {
        if !self.parents(path, known, false)? {
            return Ok(None);
        }
        let _dir = self.parent(path)?;
        inspect(path)
    }

    /// Keep the checked directory chain and file open while deciding
    /// whether a redundant copy at the other end can be unlinked.
    fn check(&self, path: &Path, mark: FileMark) -> io::Result<(Directory, fs::File)> {
        let dir = self.parent(path)?;
        let file = dir.source(path, mark)?;
        Ok((dir, file))
    }

    /// Only known empty directories below the save root. Do not walk the
    /// tree or remove metadata files during a move.
    fn prune<'p>(&self, paths: impl Iterator<Item = &'p Path>, owners: &FileHistory) {
        let mut parents = BTreeSet::new();
        for path in paths {
            parents.extend(path.ancestors().skip(1).take_while(|d| *d != self.save));
        }
        for dir in parents.into_iter().rev() {
            let Ok(rel) = dir.strip_prefix(self.save) else { continue };
            let Some(id) = owners.cleanup_folder(rel) else { continue };
            if self.dirs.folder(rel) == Some(id) {
                if let Ok(parent) = self.parent(dir) {
                    let _ = parent.remove_dir(dir, id);
                }
            }
        }
    }

    fn remove(&self, path: &Path, mark: FileMark) -> io::Result<()> {
        if delete::remove_file(path, self.save, mark, Some(&self.dirs))? { Ok(()) } else { Err(changed()) }
    }

    fn rename(&self, path: &Path, mark: FileMark, target: &Tree<'_>, new: &Path) -> io::Result<FileMark> {
        #[cfg(unix)]
        let (src, dst) = (self.parent(path)?, target.parent(new)?);
        #[cfg(windows)]
        let (src, dst) = (
            Directory::for_rename(self.save, path, &self.dirs)?,
            Directory::for_rename(target.save, new, &target.dirs)?,
        );
        src.rename(path, mark, &dst, new)
    }
}

/// The hidden part file uses slot None. A copied file can be in staging or
/// installed at its final name. Its mark is always taken from the copy itself.
struct Item {
    index: Option<usize>,
    from: PathBuf,
    to: PathBuf,
    source: FileMark,
    replace: Option<FileMark>,
    plain: Option<(PathBuf, Option<FileMark>)>,
    backup: Option<PathBuf>,
    placed: Option<Placed>,
}

enum Placed {
    Renamed(FileMark),
    Copied(PathBuf, FileMark),
}

impl Placed {
    fn mark(&self) -> FileMark {
        match self {
            Self::Renamed(mark) | Self::Copied(_, mark) => *mark,
        }
    }
}

fn sibling(path: &Path, ext: &str) -> PathBuf {
    path.with_file_name(format!(".rp-move-{:016x}.{ext}", crate::util::random::random_u64()))
}

impl Item {
    fn error(&self, path: &Path, op: FileOperation, e: io::Error) -> MoveError {
        failure(path, if self.index.is_none() { FileOperation::PartfileMove } else { op }, e)
    }

    fn stage_copy(
        &mut self,
        old: &Tree<'_>,
        new: &Tree<'_>,
        moves: &Moves,
        id: u64,
    ) -> Result<(), MoveError> {
        let tmp = if new.direct_copy { self.to.clone() } else { sibling(&self.to, "tmp") };
        let src = old.parent(&self.from).map_err(|e| self.error(&self.from, FileOperation::FileCopy, e))?;
        let dst = new.parent(&tmp).map_err(|e| self.error(&self.to, FileOperation::FileCopy, e))?;
        let mark = copy_file(&src, &self.from, self.source, &dst, &tmp, &moves.cancel, &mut |n| {
            if self.index.is_some() {
                moves.add(id, n);
            }
        })
        .map_err(|e| {
            let path = if e.kind() == io::ErrorKind::AlreadyExists { &tmp } else { &self.from };
            let e = if e.kind() != io::ErrorKind::AlreadyExists && tmp.try_exists().unwrap_or(true) {
                io::Error::new(e.kind(), format!("{e}. Check \"{}\" for a retained copy", shown(&tmp)))
            } else {
                e
            };
            self.error(path, FileOperation::FileCopy, e)
        })?;
        self.placed = Some(Placed::Copied(tmp, mark));
        Ok(())
    }

    fn apply(&mut self, old: &Tree<'_>, new: &Tree<'_>, moves: &Moves, id: u64) -> Result<(), MoveError> {
        new.parents(&self.to, None, true).map_err(|e| self.error(&self.to, FileOperation::Mkdir, e))?;
        // On volumes without atomic no-replace operations even a same-volume
        // move needs a copy. Exclusive creation can only take a vacant name.
        if new.direct_copy {
            return self.stage_copy(old, new, moves, id);
        }
        let copy = !self.source.id.same_volume(new.dirs.save_id().expect("destination exists"));
        #[cfg(test)]
        let copy = copy || moves.force_copy.load(Ordering::Relaxed);
        if copy {
            self.stage_copy(old, new, moves, id)?;
        }
        // Keep the original destination recoverable until every file is across.
        if let Some(previous) = self.replace {
            let backup = sibling(&self.to, "bak");
            let parked = new
                .rename(&self.to, previous, new, &backup)
                .map_err(|e| self.error(&self.to, FileOperation::FileRename, e))?;
            self.replace = Some(parked);
            self.backup = Some(backup);
        }
        if !copy {
            match old.rename(&self.from, self.source, new, &self.to) {
                Ok(mark) => {
                    self.placed = Some(Placed::Renamed(mark));
                    return Ok(());
                }
                // A bind mount can share a device number yet refuse a rename.
                Err(e) if e.kind() == io::ErrorKind::CrossesDevices => {
                    self.stage_copy(old, new, moves, id)?;
                }
                Err(e) => {
                    let path = if e.kind() == io::ErrorKind::AlreadyExists { &self.to } else { &self.from };
                    return Err(self.error(path, FileOperation::FileRename, e));
                }
            }
        }
        let Some(Placed::Copied(tmp, mark)) = &self.placed else { unreachable!("staged copy") };
        let placed = new
            .rename(tmp, *mark, new, &self.to)
            .map_err(|e| self.error(&self.to, FileOperation::FileRename, e))?;
        self.placed = Some(Placed::Copied(self.to.clone(), placed));
        Ok(())
    }

    fn validate(&self, old: &Tree<'_>, new: &Tree<'_>) -> Result<(), MoveError> {
        let placed = self.placed.as_ref().expect("transferred");
        let stat = |path: &Path, e| self.error(path, FileOperation::FileStat, e);
        new.check(&self.to, placed.mark()).map_err(|e| stat(&self.to, e))?;
        if matches!(placed, Placed::Copied(..)) {
            old.check(&self.from, self.source).map_err(|e| stat(&self.from, e))?;
        }
        if let Some((backup, mark)) = self.backup.as_ref().zip(self.replace) {
            new.check(backup, mark).map_err(|e| stat(backup, e))?;
        }
        if let Some((path, expected)) = &self.plain {
            if inspect(path).map_err(|e| stat(path, e))? != *expected {
                return Err(stat(path, changed()));
            }
        }
        Ok(())
    }

    fn rollback(&self, old: &Tree<'_>, new: &Tree<'_>, history: &FileHistory, log: &mut Vec<String>) {
        if let Some(placed) = &self.placed {
            // Never discard the only remaining copy. A rename back also
            // requires a vacant old name, even for AlwaysReplaceFiles.
            let (path, restored) = match placed {
                Placed::Renamed(mark) => {
                    let result = new.rename(&self.to, *mark, old, &self.from);
                    match &result {
                        Ok(restored) if history.get(self.index) == Some(self.source) => {
                            history.set(self.index, Some(*restored));
                        }
                        // We vacated the old name and could not put it back.
                        // Even a link with matching ID, size and timestamps
                        // at that path now belongs to somebody else.
                        Err(_) => match self.index {
                            Some(i) => history.retire_name(i, *mark),
                            None => history.set(None, None),
                        },
                        Ok(_) => {}
                    }
                    (&self.to, result.map(|_| ()))
                }
                Placed::Copied(path, mark) => {
                    (path, old.check(&self.from, self.source).and_then(|_original| new.remove(path, *mark)))
                }
            };
            if let Err(e) = restored {
                log.push(format!(
                    "Move rollback could not restore \"{}\" from \"{}\" ({e})",
                    shown(&self.from),
                    shown(path)
                ));
            }
        }
        if let Some((backup, mark)) = self.backup.as_ref().zip(self.replace) {
            if let Err(e) = new.rename(backup, mark, new, &self.to) {
                log.push(format!(
                    "Move rollback could not restore \"{}\" from \"{}\" ({e})",
                    shown(&self.to),
                    shown(backup)
                ));
            }
        }
    }

    /// Check both ends again at cleanup, even after the batch validation.
    /// If either has changed, leave the redundant data for the user.
    fn cleanup(&self, old: &Tree<'_>, new: &Tree<'_>, log: &mut Vec<String>) {
        let placed = self.placed.as_ref().expect("transferred");
        let mut remove = |tree: &Tree<'_>, path: &Path, expected| {
            if let Err(e) = new.check(&self.to, placed.mark()).and_then(|_copy| tree.remove(path, expected)) {
                log.push(format!("Move kept \"{}\" during cleanup ({e})", shown(path)));
            }
        };
        if matches!(placed, Placed::Copied(..)) {
            remove(old, &self.from, self.source);
        }
        if let Some((backup, previous)) = self.backup.as_ref().zip(self.replace) {
            remove(new, backup, previous);
        }
        if let Some((plain, Some(previous))) = &self.plain {
            remove(new, plain, *previous);
        }
    }
}

/// A non-overwriting move counts any of the names the probe would use (D77).
fn other_name(storage: &Storage, i: usize, base: &Path, tree: &Tree<'_>) -> io::Result<Option<PathBuf>> {
    for s in [Suffix::Plain, Suffix::Ut, Suffix::Qb] {
        if storage.suffix(i) == s || !storage.may_find(i, base, s) {
            continue;
        }
        let path = with_suffix(base.to_owned(), s);
        if tree.scan(&path, None)?.is_some() {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

fn check_part_destination(storage: &Storage, new: &Tree<'_>) -> Result<(), MoveError> {
    let path = new.save.join(storage.part_file_name());
    let fail = |e| failure(&path, FileOperation::PartfileMove, e);
    if storage.part_files.get(&path).is_some() || new.scan(&path, None).map_err(fail)?.is_some() {
        return Err(fail(occupied()));
    }
    Ok(())
}

fn plan_part(
    storage: &Storage,
    old: &Tree<'_>,
    new: &Tree<'_>,
    items: &mut Vec<Item>,
) -> Result<Option<Arc<PartFile>>, MoveError> {
    let from = storage.part_file_path();
    let to = new.save.join(storage.part_file_name());
    let fail = |e| failure(&from, FileOperation::PartfileMove, e);
    // A future priority change must not open somebody else's part file,
    // even when we have no slots to transfer today.
    check_part_destination(storage, new)?;
    let initial = old.scan(&from, Some(&storage.history)).map_err(fail)?;
    let part = {
        let mut files = storage.lock_files();
        if files.part.is_none() && initial.is_some() {
            storage.need_partfile(&mut files);
        }
        files.part.clone()
    };
    let Some(part) = part else { return Ok(None) };
    if !part.belongs_to(&storage.history) {
        return Err(fail(io::Error::other("part file is in use by another storage")));
    }
    if storage.history.get(None).is_some_and(|mark| Some(mark) != initial) {
        return Err(fail(changed()));
    }
    if part.prepare_move().map_err(fail)? {
        let source = old.scan(&from, Some(&storage.history)).map_err(fail)?.ok_or_else(|| fail(changed()))?;
        if initial.is_none_or(|m| !m.same_file(source))
            || storage.history.get(None).is_some_and(|m| m != source)
        {
            return Err(fail(changed()));
        }
        items.push(Item {
            index: None,
            from,
            to,
            source,
            replace: None,
            plain: None,
            backup: None,
            placed: None,
        });
    }
    Ok(Some(part))
}

/// A destination can overlap the old tree or be the absolute Relocate
/// path of a file which must stay put. Reject even an alias of such data.
fn check_overlap(storage: &Storage, fs: &FileStorage, items: &[Item]) -> Result<(), MoveError> {
    let mut replaced = HashSet::new();
    for item in items {
        if let Some(m) = item.replace {
            replaced.insert(m.id);
        }
        if let Some((_, Some(m))) = &item.plain {
            replaced.insert(m.id);
        }
    }
    if replaced.is_empty() {
        return Ok(());
    }
    let conflict = |path: &Path| {
        failure(
            path,
            FileOperation::FileRename,
            io::Error::other("move would replace another name of a torrent file"),
        )
    };
    for item in items {
        if replaced.contains(&item.source.id) {
            return Err(conflict(&item.from));
        }
    }
    for i in (0..fs.num_files()).filter(|&i| fs.file_absolute_path(i)) {
        let path = storage.file_path(i);
        if FileMark::at(&path).is_some_and(|m| replaced.contains(&m.id)) {
            return Err(conflict(&path));
        }
    }
    Ok(())
}

pub(super) fn transfer(
    storage: &Storage,
    moves: &Moves,
    fs: &FileStorage,
    dest: &str,
    flags: MoveFlags,
    effects: &mut MoveEffects,
) -> Result<MoveStatus, MoveError> {
    let save = storage.save_path();
    let old = Tree::new(Path::new(&save), Some(&storage.history))
        .map_err(|e| failure(Path::new(&save), FileOperation::FileStat, e))?;
    let new =
        Tree::new(Path::new(dest), None).map_err(|e| failure(Path::new(dest), FileOperation::FileStat, e))?;
    if old.dirs.save_id() == new.dirs.save_id() && flags == MoveFlags::AlwaysReplaceFiles {
        return Err(failure(
            new.save,
            FileOperation::FileStat,
            io::Error::other("destination aliases save folder"),
        ));
    }
    let mut items = Vec::new();
    let mut absent = Vec::new();
    let mut status = MoveStatus::NoError;
    for i in 0..fs.num_files() {
        if fs.file_absolute_path(i) || storage.skip_file(i) {
            continue;
        }
        let from = storage.file_path(i);
        if moves.cancelled() {
            return Err(failure(&from, FileOperation::FileCopy, cancelled()));
        }
        let suffix = storage.suffix(i);
        let base = PathBuf::from(fs.file_path(i, dest));
        let to = with_suffix(base.clone(), suffix);
        let fail = |e| failure(&to, FileOperation::FileRename, e);
        let replace = new.scan(&to, None).map_err(fail)?;
        if flags != MoveFlags::AlwaysReplaceFiles {
            let there = if replace.is_some() {
                Some(to.clone())
            } else {
                other_name(storage, i, &base, &new).map_err(fail)?
            };
            if let Some(path) = there {
                if flags == MoveFlags::FailIfExist {
                    return Err(failure(&path, FileOperation::FileStat, occupied()));
                }
                effects.foreign.push(i as u32);
                status = MoveStatus::NeedFullCheck;
                moves.add(storage.id, fs.file_size(i));
                continue;
            }
        }
        let stat = |e| failure(&from, FileOperation::FileStat, e);
        let Some(source) = old.scan(&from, Some(&storage.history)).map_err(stat)? else {
            // If we retained a pre-existing file here, drop any old
            // allocation claim just as we do for DontReplace.
            if replace.is_some()
                || (flags == MoveFlags::AlwaysReplaceFiles
                    && other_name(storage, i, &base, &new).map_err(fail)?.is_some())
            {
                effects.foreign.push(i as u32);
            } else {
                absent.push(i);
            }
            moves.add(storage.id, fs.file_size(i));
            continue;
        };
        if new.direct_copy && replace.is_some() {
            return Err(fail(io::Error::new(
                io::ErrorKind::Unsupported,
                "cannot safely replace an existing file on this volume",
            )));
        }
        if let Some(record) = storage.history.record(i) {
            if source != record.mark || storage.history.get(Some(i)).is_none() {
                return Err(stat(io::Error::other("source changed since it was recorded")));
            }
            if !record.at(&from, old.save) && !source.only_link_at(&from) {
                return Err(stat(io::Error::other("cannot move an alternate hard link to the source")));
            }
        }
        // A suffixed payload takes the place of the plain file on success.
        // Leave that file alone until the whole batch has arrived.
        let plain = if suffix != Suffix::Plain && flags == MoveFlags::AlwaysReplaceFiles {
            let mark = new.scan(&base, None).map_err(fail)?;
            Some((base, mark))
        } else {
            None
        };
        items.push(Item { index: Some(i), from, to, source, replace, plain, backup: None, placed: None });
    }
    let part = plan_part(storage, &old, &new, &mut items)?;
    check_overlap(storage, fs, &items)?;
    let mut plan = Plan { flags, status, items, absent, part };
    if let Err(error) = plan.run(storage, moves, fs, &old, &new) {
        for item in plan.items.iter().rev() {
            item.rollback(&old, &new, &storage.history, &mut effects.log);
        }
        new.prune(plan.items.iter().map(|item| item.to.as_path()), &new.dirs);
        return Err(error);
    }
    #[cfg(test)]
    if let Some(hook) = moves.before_cleanup.lock().unwrap().take() {
        hook();
    }
    Ok(plan.commit(storage, &old, &new, effects))
}

struct Plan {
    flags: MoveFlags,
    status: MoveStatus,
    items: Vec<Item>,
    absent: Vec<usize>,
    part: Option<Arc<PartFile>>,
}

impl Plan {
    fn run(
        &mut self,
        storage: &Storage,
        moves: &Moves,
        fs: &FileStorage,
        old: &Tree<'_>,
        new: &Tree<'_>,
    ) -> Result<(), MoveError> {
        let dest = new.save.to_str().expect("destination came from a string");
        for item in &mut self.items {
            if moves.cancelled() {
                return Err(item.error(&item.from, FileOperation::FileCopy, cancelled()));
            }
            let done = moves.done(storage.id) + item.index.map_or(0, |i| fs.file_size(i));
            item.apply(old, new, moves, storage.id)?;
            moves.set_done(storage.id, done);
            #[cfg(test)]
            if let Some(hook) = moves.after_transfer.lock().unwrap().take() {
                hook();
            }
        }
        for item in &self.items {
            item.validate(old, new)?;
            if let Some(i) = item.index.filter(|_| self.flags != MoveFlags::AlwaysReplaceFiles) {
                let base = PathBuf::from(fs.file_path(i, dest));
                if let Some(path) = other_name(storage, i, &base, new)
                    .map_err(|e| item.error(&item.to, FileOperation::FileStat, e))?
                {
                    return Err(failure(&path, FileOperation::FileStat, occupied()));
                }
            }
        }
        // Do not switch a missing download onto a newly arrived file.
        for &i in &self.absent {
            let base = PathBuf::from(fs.file_path(i, dest));
            let to = with_suffix(base.clone(), storage.suffix(i));
            let fail = |e| failure(&to, FileOperation::FileStat, e);
            if new.scan(&to, None).map_err(fail)?.is_some()
                || other_name(storage, i, &base, new).map_err(fail)?.is_some()
            {
                return Err(fail(occupied()));
            }
        }
        if self.items.iter().all(|item| item.index.is_some()) {
            check_part_destination(storage, new)?;
        }
        if moves.cancelled() {
            return Err(failure(old.save, FileOperation::FileCopy, cancelled()));
        }
        Ok(())
    }

    /// Never promote an unverified source or a different hard-link
    /// name into a Delete Data record just because it was easy to copy.
    fn commit(
        self,
        storage: &Storage,
        old: &Tree<'_>,
        new: &Tree<'_>,
        effects: &mut MoveEffects,
    ) -> MoveStatus {
        let Self { status, items, absent, part, .. } = self;
        for item in &items {
            item.cleanup(old, new, &mut effects.log);
            let mark = item.placed.as_ref().expect("transferred").mark();
            if let Some(i) = item.index {
                if let Some(record) = storage.history.record(i) {
                    if record.at(&item.from, old.save) {
                        storage.history.set(Some(i), Some(mark));
                    } else {
                        storage.history.retire_name(i, mark);
                    }
                }
            } else if storage.history.get(None).is_some() {
                storage.history.set(None, Some(mark));
            }
        }
        if !items.iter().any(|item| item.index.is_none()) {
            storage.history.set(None, None);
        }
        if let Some(part) = part {
            let path = storage.part_file_path();
            part.finish_move(new.save);
            storage.part_files.rekey(&path, &new.save.join(storage.part_file_name()));
        }
        for i in absent.into_iter().chain(effects.foreign.iter().map(|&i| i as usize)) {
            storage.history.set(Some(i), None);
        }
        old.prune(items.iter().map(|item| item.from.as_path()), &storage.history);
        storage.history.moved_to(&new.dirs);
        status
    }
}

/// A resource fork is a second stream of file data. Its bytes do not
/// appear in the regular file length or in the torrent's pieces.
#[cfg(target_os = "macos")]
pub(super) fn fork_size(file: &fs::File) -> io::Result<usize> {
    use std::os::fd::AsRawFd;
    // SAFETY: a live descriptor and a static name. A null buffer asks for the size.
    let len = unsafe {
        libc::fgetxattr(file.as_raw_fd(), c"com.apple.ResourceFork".as_ptr(), std::ptr::null_mut(), 0, 0, 0)
    };
    if len >= 0 {
        return Ok(len as usize);
    }
    let e = io::Error::last_os_error();
    match e.raw_os_error() {
        Some(libc::ENOATTR | libc::ENOTSUP) => Ok(0),
        _ => Err(e),
    }
}

/// Stream into an exclusively created sibling. Keep the last mark we wrote
/// before calling out to progress, so even cancellation cannot adopt edits.
#[cfg(unix)]
pub(super) fn copy_file(
    src_dir: &Directory,
    from: &Path,
    expected: FileMark,
    dst_dir: &Directory,
    to: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> io::Result<FileMark> {
    use std::io::{Read, Write};
    let mut src = src_dir.source(from, expected)?;
    if cancel.load(Ordering::Relaxed) {
        return Err(cancelled());
    }
    #[cfg(target_os = "macos")]
    let fork = fork_size(&src)?;
    #[cfg(target_os = "macos")]
    if fork != 0 && !super::drive::native_forks(to.parent().ok_or_else(changed)?) {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "cannot safely copy a Mac resource fork to this volume",
        ));
    }
    let mut dst = dst_dir.create(to)?;
    let mut last = FileMark::read(&dst);
    let mut copy = || {
        let mut buf = vec![0u8; 4 << 20];
        let mut written = 0u64;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(cancelled());
            }
            let n = match src.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(e),
            };
            written += n as u64;
            if written > expected.size || last.is_none() || FileMark::read(&dst) != last {
                return Err(changed());
            }
            dst.write_all(&buf[..n])?;
            last = FileMark::read(&dst).filter(|m| m.size == written);
            progress(n as u64);
        }
        if written != expected.size || FileMark::read(&src) != Some(expected) || FileMark::read(&dst) != last
        {
            return Err(changed());
        }
        #[cfg(target_os = "macos")]
        if fork != 0 {
            use std::os::fd::AsRawFd;
            let before = last.ok_or_else(changed)?;
            // SAFETY: copy the extended attributes (including the resource
            // fork) between the same two open files. No pathname is reopened.
            let rc = unsafe {
                libc::fcopyfile(src.as_raw_fd(), dst.as_raw_fd(), std::ptr::null_mut(), libc::COPYFILE_XATTR)
            };
            if rc != 0 {
                return Err(io::Error::last_os_error());
            }
            if fork_size(&dst)? != fork || FileMark::read(&src) != Some(expected) {
                return Err(changed());
            }
            // Writing a fork updates the file's modification time.
            last = FileMark::read(&dst).filter(|m| m.same_file(before) && m.size == written);
        }
        dst.set_permissions(src.metadata()?.permissions())?;
        // macOS exFAT assigns a new synthetic inode to an empty file
        // after chmod. Learn it only through the file we created, then
        // still check the actual name and require an empty result.
        #[cfg(target_os = "macos")]
        if written == 0 {
            last = FileMark::read(&dst).filter(|m| m.size == 0);
        }
        dst.sync_all()?;
        let mark = last.ok_or_else(changed)?;
        if FileMark::read(&dst) != Some(mark) || FileMark::at(to) != Some(mark) {
            return Err(changed());
        }
        Ok(mark)
    };
    copy().inspect_err(|_| {
        if let Some(mark) = last {
            // Cancellation can arrive after the last block and while
            // another program is moving or modifying the source.
            if FileMark::at(from) == Some(expected) && src_dir.source(from, expected).is_ok() {
                let _ = dst_dir.remove_file(to, mark);
            }
        }
    })
}

#[cfg(windows)]
pub(super) fn copy_file(
    src_dir: &Directory,
    from: &Path,
    expected: FileMark,
    dst_dir: &Directory,
    to: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> io::Result<FileMark> {
    use windows_sys::Win32::Foundation::{ERROR_REQUEST_ABORTED, HANDLE};
    use windows_sys::Win32::Storage::FileSystem::{
        COPY_FILE_FAIL_IF_EXISTS, CopyFileExW, LPPROGRESS_ROUTINE_CALLBACK_REASON, PROGRESS_CANCEL,
        PROGRESS_CONTINUE,
    };

    struct Progress<'a> {
        cancel: &'a AtomicBool,
        progress: &'a mut dyn FnMut(u64),
        reported: u64,
        expected: Option<FileMark>,
        destination: Option<fs::File>,
    }
    #[allow(clippy::too_many_arguments)]
    unsafe extern "system" fn routine(
        _total: i64,
        transferred: i64,
        _stream_size: i64,
        _stream_transferred: i64,
        stream: u32,
        _reason: LPPROGRESS_ROUTINE_CALLBACK_REASON,
        src: HANDLE,
        dst: HANDLE,
        data: *const std::ffi::c_void,
    ) -> u32 {
        // SAFETY: `data` is the `Progress` below, alive for the whole CopyFileExW call, which
        // runs this routine on the calling thread.
        let p = unsafe { &mut *(data as *mut Progress<'_>) };
        if stream == 1 && p.expected.is_some() && (p.reported == 0 || transferred == _total) {
            use std::os::windows::io::BorrowedHandle;
            // SAFETY: CopyFileExW lends both handles for this callback.
            let (source, target) =
                unsafe { (BorrowedHandle::borrow_raw(src), BorrowedHandle::borrow_raw(dst)) };
            if FileMark::read_handle(source) != p.expected {
                p.expected = None;
            } else if p.destination.is_none() {
                // A duplicate refers to the same open file object. Keep it
                // through the final flush and timestamp update.
                p.destination = target.try_clone_to_owned().ok().map(fs::File::from);
            }
        }
        let now = transferred.max(0) as u64;
        (p.progress)(now.saturating_sub(p.reported));
        p.reported = now;
        if p.cancel.load(Ordering::Relaxed) { PROGRESS_CANCEL } else { PROGRESS_CONTINUE }
    }

    if cancel.load(Ordering::Relaxed) {
        return Err(cancelled());
    }
    let _source = src_dir.source(from, expected)?;
    let (src, dst) = (super::file_pool::wide_path(from)?, super::file_pool::wide_path(to)?);
    let mut p = Progress { cancel, progress, reported: 0, expected: Some(expected), destination: None };
    // CopyFileExW is what `std::fs::copy` calls: the same attributes, and a share may copy on
    // the server. A cancelled copy deletes its partial file.
    let ok = unsafe {
        CopyFileExW(
            src.as_ptr(),
            dst.as_ptr(),
            Some(routine),
            &mut p as *mut Progress<'_> as *const std::ffi::c_void,
            std::ptr::null_mut(),
            COPY_FILE_FAIL_IF_EXISTS,
        )
    };
    if ok != 0 {
        // Flush the actual new file, including its final copy timestamps.
        // Never learn a fresh modification time by reopening the name.
        let (old, copied) = p.expected.zip(p.destination).ok_or_else(changed)?;
        let flushed = copied.sync_all();
        let mark = FileMark::read(&copied).ok_or_else(changed)?;
        drop(copied);
        if let Err(e) = flushed {
            // The successfully opened source still denies write and delete sharing.
            let _ = dst_dir.remove_file(to, mark);
            return Err(e);
        }
        if mark.size != old.size || FileMark::at(to) != Some(mark) {
            return Err(changed());
        }
        return Ok(mark);
    }
    let e = io::Error::last_os_error();
    if e.raw_os_error() == Some(ERROR_REQUEST_ABORTED as i32) { Err(cancelled()) } else { Err(e) }
}
