//! Interrupt real disk jobs at fixed points so no test depends on copy speed.

use super::*;
use crate::disk::names_tests::link_directory;
use std::fs;

const A: &str = "test/test1.tmp";
const B: &str = "test/folder1/test2.tmp";

fn fixture(copy: bool) -> (Rig, PathBuf, PathBuf) {
    let r = move_rig("move-safety", Vec::new());
    r.disk.moves.force_copy.store(copy, Ordering::Relaxed);
    let (old, new) = (r.dir.join("save"), r.dir.join("new"));
    (r, old, new)
}

fn finish(r: Rig) {
    drop(r.disk);
    fs::remove_dir_all(r.dir).unwrap();
}

fn run(r: &mut Rig, new: &Path, flags: MoveFlags, expected: MoveStatus) -> Vec<String> {
    let old = r.storage.save_path();
    r.disk.async_move_storage(&r.storage, s(new), flags);
    let Completion::Moved { status, save_path, error, effects, .. } = next(&r.rx) else {
        panic!("missing move completion");
    };
    assert_eq!(status, expected, "{error:?}");
    assert_eq!(save_path, if error.is_some() { old } else { s(new) });
    assert_eq!(r.storage.save_path(), save_path);
    assert!(r.disk.moves().is_empty(), "move still pending");
    effects.log
}

fn interrupt(r: &Rig, change: impl FnOnce() + Send + 'static) {
    *r.disk.moves.after_transfer.lock().unwrap() = Some(Box::new(change));
}

/// Even matching size and time do not authorize a new file.
fn replace(path: &Path) {
    let original = fs::metadata(path).unwrap();
    fs::rename(path, path.with_extension("before")).unwrap();
    fs::write(path, vec![b'x'; original.len() as usize]).unwrap();
    let f = fs::File::options().write(true).open(path).unwrap();
    f.set_modified(original.modified().unwrap()).unwrap();
}

#[test]
fn copy_keeps_both_files_if_the_original_changes_or_disappears() {
    for case in 0..3 {
        let (mut r, old, new) = fixture(true);
        let path = old.join(A);
        interrupt(&r, move || match case {
            0 => replace(&path),
            1 => fs::write(path, b"user edit").unwrap(),
            _ => fs::remove_file(path).unwrap(),
        });
        let log = run(&mut r, &new, MoveFlags::AlwaysReplaceFiles, MoveStatus::FatalDiskError);
        assert!(log.iter().any(|m| m.contains("test1.tmp")), "{log:?}");
        match case {
            0 => assert_eq!(fs::read(old.join(A)).unwrap(), vec![b'x'; r.contents[0].len()]),
            1 => assert_eq!(fs::read(old.join(A)).unwrap(), b"user edit"),
            _ => assert!(!old.join(A).exists()),
        }
        assert_eq!(fs::read(new.join(A)).unwrap(), r.contents[0], "the only good copy");
        assert_eq!(fs::read(old.join(B)).unwrap(), r.contents[1]);
        assert!(!new.join(B).exists(), "other copies rolled back");
        finish(r);
    }
}

#[test]
fn rollback_leaves_an_edited_or_replaced_destination_in_place() {
    for copy in [false, true] {
        for edit in [false, true] {
            let (mut r, old, new) = fixture(copy);
            let path = new.join(A);
            let moves = r.disk.moves.clone();
            interrupt(&r, move || {
                if edit {
                    fs::write(&path, b"notes").unwrap();
                } else {
                    replace(&path);
                }
                moves.cancel.store(true, Ordering::Relaxed);
            });
            let log = run(&mut r, &new, MoveFlags::AlwaysReplaceFiles, MoveStatus::FatalDiskError);
            assert!(log.iter().any(|m| m.contains("test1.tmp")));
            if edit {
                assert_eq!(fs::read(new.join(A)).unwrap(), b"notes");
            } else {
                assert_eq!(fs::read(new.join(A)).unwrap(), vec![b'x'; r.contents[0].len()]);
                assert_eq!(fs::read(new.join(A).with_extension("before")).unwrap(), r.contents[0]);
            }
            assert_eq!(old.join(A).exists(), copy, "never return an unrelated file as the original");
            finish(r);
        }
    }
}

#[test]
fn rename_recovery_never_overwrites_a_reoccupied_old_name() {
    let (mut r, old, new) = fixture(false);
    fs::create_dir_all(new.join("test")).unwrap();
    fs::write(new.join(A), b"previous target").unwrap();
    let path = old.join(A);
    let moves = r.disk.moves.clone();
    interrupt(&r, move || {
        fs::write(path, b"new user file").unwrap();
        moves.cancel.store(true, Ordering::Relaxed);
    });
    let log = run(&mut r, &new, MoveFlags::AlwaysReplaceFiles, MoveStatus::FatalDiskError);
    assert_eq!(fs::read(old.join(A)).unwrap(), b"new user file");
    assert_eq!(fs::read(new.join(A)).unwrap(), r.contents[0]);
    let backup = fs::read_dir(new.join("test"))
        .unwrap()
        .map(|f| f.unwrap().path())
        .find(|p| p.extension().is_some_and(|s| s == "bak"))
        .unwrap();
    assert_eq!(fs::read(&backup).unwrap(), b"previous target");
    assert!(log.iter().any(|m| m.contains(&shown(&backup))), "{log:?}");
    finish(r);
}

#[test]
fn late_files_at_either_end_stop_the_move_and_restore_prior_destinations() {
    for copy in [false, true] {
        for flags in [MoveFlags::AlwaysReplaceFiles, MoveFlags::DontReplace, MoveFlags::FailIfExist] {
            let (mut r, old, new) = fixture(copy);
            fs::create_dir_all(new.join("test/folder1")).unwrap();
            let replace = flags == MoveFlags::AlwaysReplaceFiles;
            if replace {
                fs::write(new.join(A), b"original destination").unwrap();
            }
            let later = new.join(B);
            interrupt(&r, move || fs::write(later, b"mine").unwrap());
            let status = if flags == MoveFlags::FailIfExist {
                MoveStatus::FileExist
            } else {
                MoveStatus::FatalDiskError
            };
            let log = run(&mut r, &new, flags, status);
            assert!(log.is_empty(), "{log:?}");
            assert_eq!(fs::read(old.join(A)).unwrap(), r.contents[0]);
            assert_eq!(fs::read(old.join(B)).unwrap(), r.contents[1]);
            assert_eq!(fs::read(new.join(B)).unwrap(), b"mine");
            if replace {
                assert_eq!(fs::read(new.join(A)).unwrap(), b"original destination");
            } else {
                assert!(!new.join(A).exists());
            }
            finish(r);
        }
    }
}

#[test]
fn changes_to_a_planned_source_or_overwrite_are_caught_before_transfer() {
    for copy in [false, true] {
        for source in [false, true] {
            let (mut r, old, new) = fixture(copy);
            fs::create_dir_all(new.join("test/folder1")).unwrap();
            fs::write(new.join(B), b"previous").unwrap();
            let path = if source { old.join(B) } else { new.join(B) };
            let replaced = path.clone();
            interrupt(&r, move || replace(&replaced));
            r.disk.async_move_storage(&r.storage, s(&new), MoveFlags::AlwaysReplaceFiles);
            let (status, save, error) = moved(&r.rx);
            assert_eq!(status, MoveStatus::FatalDiskError);
            assert_eq!(save, s(&old));
            assert_eq!(error.unwrap().file, shown(&path));
            let len = if source { r.contents[1].len() } else { b"previous".len() };
            assert_eq!(fs::read(&path).unwrap(), vec![b'x'; len]);
            if source {
                assert_eq!(fs::read(new.join(B)).unwrap(), b"previous");
            } else {
                assert_eq!(fs::read(old.join(B)).unwrap(), r.contents[1]);
            }
            assert_eq!(fs::read(old.join(A)).unwrap(), r.contents[0]);
            assert!(!new.join(A).exists());
            finish(r);
        }
    }
}

#[test]
fn cleanup_rechecks_both_ends_after_batch_validation() {
    for source in [false, true] {
        let (mut r, old, new) = fixture(true);
        let changed = if source { old.join(A) } else { new.join(A) };
        *r.disk.moves.before_cleanup.lock().unwrap() = Some(Box::new(move || replace(&changed)));
        let log = run(&mut r, &new, MoveFlags::AlwaysReplaceFiles, MoveStatus::NoError);
        assert!(log.iter().any(|m| m.contains("test1.tmp")), "{log:?}");
        let (changed, original) = if source { (&old, &new) } else { (&new, &old) };
        assert_eq!(fs::read(changed.join(A)).unwrap(), vec![b'x'; r.contents[0].len()]);
        assert_eq!(fs::read(original.join(A)).unwrap(), r.contents[0]);
        assert!(!old.join(B).exists());
        r.disk.async_fence(&r.storage, FenceAction::Delete);
        assert!(matches!(next(&r.rx), Completion::Fenced { error: None, .. }));
        assert!(changed.join(A).is_file(), "the move did not adopt the replacement");
        finish(r);
    }
}

#[test]
fn replacing_a_parent_preserves_even_a_hard_link_to_the_original() {
    for source in [false, true] {
        let (mut r, old, new) = fixture(true);
        let root = if source { &old } else { &new };
        let dir = root.join("test");
        let before = root.join("first");
        interrupt(&r, move || {
            fs::rename(&dir, &before).unwrap();
            fs::create_dir(&dir).unwrap();
            fs::hard_link(before.join("test1.tmp"), dir.join("test1.tmp")).unwrap();
        });
        run(&mut r, &new, MoveFlags::AlwaysReplaceFiles, MoveStatus::FatalDiskError);
        assert_eq!(fs::read(root.join(A)).unwrap(), r.contents[0]);
        assert_eq!(fs::read(root.join("first/test1.tmp")).unwrap(), r.contents[0]);
        finish(r);
    }
}

#[test]
fn a_linked_parent_cannot_redirect_a_transfer_or_rollback() {
    for source in [false, true] {
        for copy in [false, true] {
            let (mut r, old, new) = fixture(copy);
            let root = if source { &old } else { &new };
            let dir = root.join("test");
            let outside = r.dir.join("outside");
            interrupt(&r, move || {
                fs::rename(&dir, &outside).unwrap();
                link_directory(&outside, &dir);
            });
            run(&mut r, &new, MoveFlags::AlwaysReplaceFiles, MoveStatus::FatalDiskError);
            assert!(
                fs::symlink_metadata(root.join("test")).unwrap().file_type().is_symlink() || cfg!(windows)
            );
            if !source || copy {
                assert_eq!(fs::read(root.join(A)).unwrap(), r.contents[0]);
            }
            if source {
                assert_eq!(fs::read(root.join(B)).unwrap(), r.contents[1]);
            } else {
                assert!(!root.join(B).exists());
            }
            finish(r);
        }
    }
}

#[test]
fn a_redirected_destination_or_changed_source_fails_before_moving_anything() {
    for source in [false, true] {
        let (mut r, old, new) = fixture(false);
        let outside = r.dir.join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("test1.tmp"), b"mine").unwrap();
        if source {
            r.disk.async_fence(&r.storage, FenceAction::Release);
            assert!(matches!(next(&r.rx), Completion::Fenced { .. }));
            replace(&old.join(A));
        } else {
            fs::create_dir_all(&new).unwrap();
            link_directory(&outside, &new.join("test"));
        }
        run(&mut r, &new, MoveFlags::AlwaysReplaceFiles, MoveStatus::FatalDiskError);
        assert_eq!(fs::read(outside.join("test1.tmp")).unwrap(), b"mine");
        if source {
            assert_eq!(fs::read(old.join(A)).unwrap(), vec![b'x'; r.contents[0].len()]);
        }
        assert_eq!(fs::read(old.join(B)).unwrap(), r.contents[1]);
        finish(r);
    }
}

#[test]
fn moving_cleans_only_original_parents_of_transferred_files() {
    let (mut r, old, new) = fixture(false);
    let missing = old.join("test/folder2");
    let empty = old.join("test/folder1");
    r.disk.async_fence(&r.storage, FenceAction::Release);
    assert!(matches!(next(&r.rx), Completion::Fenced { .. }));
    fs::remove_file(missing.join("test3.tmp")).unwrap();
    let dir = empty.clone();
    *r.disk.moves.before_cleanup.lock().unwrap() = Some(Box::new(move || {
        fs::rename(&dir, dir.with_extension("before")).unwrap();
        fs::create_dir(&dir).unwrap();
    }));
    run(&mut r, &new, MoveFlags::AlwaysReplaceFiles, MoveStatus::NoError);
    assert!(empty.is_dir(), "the replacement folder is the user's");
    assert!(missing.is_dir(), "we moved nothing out of this folder");
    assert!(!old.join("test/_folder3").exists());
    finish(r);
}

#[test]
fn a_cross_volume_move_preserves_only_existing_delete_permissions() {
    let (mut r, old, new) = fixture(true);
    let mark = r.storage.history.get(Some(1)).unwrap();
    r.storage.history.set(Some(0), None);
    fs::create_dir_all(new.join("test")).unwrap();
    let outside = r.dir.join("user");
    fs::write(&outside, b"user bytes").unwrap();
    fs::hard_link(&outside, new.join(A)).unwrap();
    run(&mut r, &new, MoveFlags::AlwaysReplaceFiles, MoveStatus::NoError);
    assert_eq!(fs::read(&outside).unwrap(), b"user bytes");
    assert_eq!(fs::read(new.join(A)).unwrap(), r.contents[0]);
    assert_eq!(r.storage.history.get(Some(0)), None);
    let copied = r.storage.history.get(Some(1)).unwrap();
    assert_eq!(Some(copied), FileMark::at(&new.join(B)));
    assert!(!copied.same_file(mark));
    assert!(!old.join("test").exists());
    r.disk.async_fence(&r.storage, FenceAction::Delete);
    assert!(matches!(next(&r.rx), Completion::Fenced { error: None, .. }));
    assert_eq!(fs::read(new.join(A)).unwrap(), r.contents[0]);
    assert!(!new.join(B).exists());
    finish(r);
}

#[test]
fn copying_the_hidden_part_file_checks_its_identity_and_follows_the_move() {
    for changed in [false, true] {
        let mut r = move_rig("move-part-guard", vec![4, 0, 4, 4, 4]);
        r.disk.moves.force_copy.store(true, Ordering::Relaxed);
        let old = r.storage.part_file_path();
        let to = r.dir.join("second");
        let new = to.join(r.storage.part_file_name());
        if changed {
            let path = old.clone();
            interrupt(&r, move || replace(&path));
            run(&mut r, &to, MoveFlags::AlwaysReplaceFiles, MoveStatus::FatalDiskError);
            assert!(!new.exists());
            let bytes = fs::read(&old).unwrap();
            assert!(!bytes.is_empty() && bytes.iter().all(|&b| b == b'x'));
            assert!(r.storage.part_files.get(&old).is_some());
            assert!(r.dir.join("save").join(A).is_file());
        } else {
            run(&mut r, &to, MoveFlags::AlwaysReplaceFiles, MoveStatus::NoError);
            assert!(!old.exists());
            assert!(new.is_file());
            assert_eq!(FileMark::at(&new), r.storage.history.get(None));
            assert!(r.storage.part_files.get(&new).is_some());
            r.disk.async_check(&r.storage, CheckMode::Full);
            assert!(checked(&r.rx).have.all_set());
            r.disk.async_fence(&r.storage, FenceAction::Delete);
            assert!(matches!(next(&r.rx), Completion::Fenced { error: None, .. }));
            assert!(!new.exists());
        }
        finish(r);
    }
}

#[test]
fn replacing_a_regular_destination_preserves_the_moved_record() {
    // An NTFS rename into a recently vacated slot can inherit the old
    // file's creation time. Keep the identity from the handle that moved.
    for copy in [false, true] {
        let (mut r, old, new) = fixture(copy);
        fs::create_dir_all(new.join("test")).unwrap();
        fs::write(new.join(A), b"previous").unwrap();
        #[cfg(target_os = "macos")]
        if drive::needs_exclusive_copy(&new) {
            // Mac FAT / exFAT cannot safely reserve the displaced name.
            run(&mut r, &new, MoveFlags::AlwaysReplaceFiles, MoveStatus::FatalDiskError);
            assert_eq!(fs::read(old.join(A)).unwrap(), r.contents[0]);
            assert_eq!(fs::read(new.join(A)).unwrap(), b"previous");
            assert!(!new.join(B).exists());
            finish(r);
            continue;
        }
        let log = run(&mut r, &new, MoveFlags::AlwaysReplaceFiles, MoveStatus::NoError);
        assert!(log.is_empty(), "{log:?}");
        assert_eq!(fs::read(new.join(A)).unwrap(), r.contents[0]);
        assert_eq!(FileMark::at(&new.join(A)), r.storage.history.get(Some(0)));
        assert!(!old.join(A).exists());
        r.disk.async_fence(&r.storage, FenceAction::Delete);
        assert!(matches!(next(&r.rx), Completion::Fenced { error: None, .. }));
        assert_eq!(fs::read_dir(new.join("test")).unwrap().count(), 0, "no stale backups");
        finish(r);
    }
}

#[test]
fn a_mapped_absolute_payload_is_never_an_overwrite_candidate() {
    let (mut r, old, new) = fixture(false);
    let absolute = new.join(A);
    r.disk.async_rename_file(&r.storage, 1, s(&absolute));
    assert!(renamed(&r.rx).2.is_none());
    run(&mut r, &new, MoveFlags::AlwaysReplaceFiles, MoveStatus::FatalDiskError);
    assert_eq!(fs::read(old.join(A)).unwrap(), r.contents[0]);
    assert_eq!(fs::read(absolute).unwrap(), r.contents[1]);
    finish(r);
}

#[test]
fn a_probe_finding_a_second_link_does_not_move_it_in_place_of_the_original() {
    let (mut r, old, new) = fixture(true);
    let other = old.join(format!("{A}.!ut"));
    fs::hard_link(old.join(A), &other).unwrap();
    r.storage.init_names(&[true]);
    r.storage.probed.store(false, Ordering::Relaxed);
    run(&mut r, &new, MoveFlags::AlwaysReplaceFiles, MoveStatus::FatalDiskError);
    assert_eq!(fs::read(old.join(A)).unwrap(), r.contents[0]);
    assert_eq!(fs::read(other).unwrap(), r.contents[0]);
    finish(r);
}

#[test]
fn a_plain_name_is_not_deleted_before_a_suffixed_move_commits() {
    for copy in [false, true] {
        for suffix in [Suffix::Ut, Suffix::Qb] {
            let (mut r, old, new) = fixture(copy);
            r.disk.async_fence(&r.storage, FenceAction::Release);
            assert!(matches!(next(&r.rx), Completion::Fenced { .. }));
            let suffixed = with_suffix(old.join(A), suffix);
            fs::rename(old.join(A), &suffixed).unwrap();
            r.storage.set_suffix(0, suffix);
            r.storage.remember_rename(0, &old.join(A));
            fs::create_dir_all(new.join("test")).unwrap();
            let plain = new.join(A);
            fs::write(&plain, b"existing").unwrap();
            interrupt(&r, move || replace(&plain));
            run(&mut r, &new, MoveFlags::AlwaysReplaceFiles, MoveStatus::FatalDiskError);
            assert_eq!(fs::read(suffixed).unwrap(), r.contents[0]);
            assert_eq!(fs::read(new.join(A)).unwrap(), b"xxxxxxxx");
            assert_eq!(fs::read(new.join(A).with_extension("before")).unwrap(), b"existing");
            assert!(!with_suffix(new.join(A), suffix).exists());
            finish(r);
        }
    }
}

#[test]
fn a_late_file_for_an_absent_download_is_not_adopted() {
    for flags in [MoveFlags::AlwaysReplaceFiles, MoveFlags::DontReplace, MoveFlags::FailIfExist] {
        let mut r = move_rig("move-missing", vec![4, 0, 4, 4, 4]);
        let new = r.dir.join("new");
        let later = new.join(format!("{B}.!qB"));
        let path = later.clone();
        interrupt(&r, move || {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, b"my file").unwrap();
        });
        let status =
            if flags == MoveFlags::FailIfExist { MoveStatus::FileExist } else { MoveStatus::FatalDiskError };
        run(&mut r, &new, flags, status);
        assert_eq!(fs::read(later).unwrap(), b"my file");
        assert!(r.storage.part_file_path().exists());
        assert_eq!(fs::read(r.dir.join("save").join(A)).unwrap(), r.contents[0]);
        finish(r);
    }
}

#[test]
fn a_hidden_destination_collision_preserves_both_part_files() {
    for flags in [MoveFlags::AlwaysReplaceFiles, MoveFlags::DontReplace, MoveFlags::FailIfExist] {
        let mut r = move_rig("move-parts-exist", vec![4, 0, 4, 4, 4]);
        let new = r.dir.join("new");
        fs::create_dir(&new).unwrap();
        let conflict = new.join(r.storage.part_file_name());
        fs::write(&conflict, b"mine").unwrap();
        let status =
            if flags == MoveFlags::FailIfExist { MoveStatus::FileExist } else { MoveStatus::FatalDiskError };
        run(&mut r, &new, flags, status);
        assert!(r.storage.part_file_path().exists());
        assert_eq!(fs::read(conflict).unwrap(), b"mine");
        assert!(!new.join(A).exists());
        finish(r);
    }
}

#[test]
fn copy_never_opens_an_existing_file_for_writing() {
    let dir = temp_dir("move-copy-existing");
    let (src, dst) = (dir.join("from"), dir.join("to"));
    fs::write(&src, b"payload").unwrap();
    fs::write(&dst, b"user data").unwrap();
    let mark = FileMark::at(&src).unwrap();
    assert!(copy_file(&src, &dst, mark, &AtomicBool::new(false), &mut |_| {}).is_err());
    assert_eq!(fs::read(&dst).unwrap(), b"user data");
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn an_edit_to_a_partial_copy_is_preserved_on_cancellation() {
    let dir = temp_dir("move-copy-edit");
    let (src, dst) = (dir.join("from"), dir.join("to"));
    fs::write(&src, b"payload").unwrap();
    let cancel = AtomicBool::new(false);
    let e = copy_file(&src, &dst, FileMark::at(&src).unwrap(), &cancel, &mut |_| {
        fs::write(&dst, b"mine").unwrap();
        cancel.store(true, Ordering::Relaxed);
    })
    .unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::Interrupted);
    assert_eq!(fs::read(&dst).unwrap(), b"mine");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_overlapping_plain_and_partial_name_cannot_consume_the_last_payload_link() {
    // Model an ambiguous layout even if the usual D77 name checks would
    // prevent creating it. One payload's final name is another's plain one.
    let (mut r, old, new) = fixture(false);
    r.disk.async_fence(&r.storage, FenceAction::Release);
    assert!(matches!(next(&r.rx), Completion::Fenced { .. }));
    let stem = format!("{A}.!ut");
    let mut files = r.storage.info.files().clone();
    files.rename_file(1, &stem);
    *r.storage.mapped.write().unwrap() = Some(Arc::new(files));
    let first = old.join(&stem);
    let second = with_suffix(first.clone(), Suffix::Ut);
    fs::rename(old.join(A), &first).unwrap();
    fs::rename(old.join(B), &second).unwrap();
    for (i, path) in [&first, &second].into_iter().enumerate() {
        r.storage.set_suffix(i, Suffix::Ut);
        r.storage.remember(i, FileMark::at(path));
    }
    fs::create_dir_all(new.join("test")).unwrap();
    fs::hard_link(&first, new.join(&stem)).unwrap();
    run(&mut r, &new, MoveFlags::AlwaysReplaceFiles, MoveStatus::FatalDiskError);
    assert_eq!(fs::read(first).unwrap(), r.contents[0]);
    assert_eq!(fs::read(second).unwrap(), r.contents[1]);
    assert_eq!(fs::read(new.join(stem)).unwrap(), r.contents[0]);
    finish(r);
}

#[test]
fn cancelling_a_copy_from_the_progress_callback_cleans_just_the_partial_file() {
    let dir = temp_dir("move-copy-stop");
    let (src, dst) = (dir.join("from"), dir.join("to"));
    fs::File::create(&src).unwrap().set_len(10 << 20).unwrap();
    let cancel = AtomicBool::new(false);
    let e = copy_file(&src, &dst, FileMark::at(&src).unwrap(), &cancel, &mut |n| {
        if n > 0 {
            cancel.store(true, Ordering::Relaxed);
        }
    })
    .unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::Interrupted);
    assert!(!dst.exists());
    assert_eq!(fs::metadata(src).unwrap().len(), 10 << 20);
    fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn cancelling_after_the_last_block_keeps_the_only_surviving_copy() {
    let dir = temp_dir("move-final-copy");
    let (src, dst) = (dir.join("from"), dir.join("to"));
    fs::write(&src, b"data").unwrap();
    let cancel = AtomicBool::new(false);
    let e = copy_file(&src, &dst, FileMark::at(&src).unwrap(), &cancel, &mut |_| {
        fs::remove_file(&src).unwrap();
        cancel.store(true, Ordering::Relaxed);
    })
    .unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::Interrupted);
    assert_eq!(fs::read(dst).unwrap(), b"data");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn rollback_only_prunes_empty_directories_created_by_this_move() {
    for case in 0..4 {
        let (mut r, old, new) = fixture(true);
        let dir = new.join("test");
        if case == 1 {
            fs::create_dir_all(&dir).unwrap();
        }
        let during = dir.clone();
        let moves = r.disk.moves.clone();
        interrupt(&r, move || {
            match case {
                2 => {
                    fs::rename(&during, during.with_extension("before")).unwrap();
                    fs::create_dir(&during).unwrap();
                }
                3 => fs::create_dir(during.join("mine")).unwrap(),
                _ => {}
            }
            moves.cancel.store(true, Ordering::Relaxed);
        });
        run(&mut r, &new, MoveFlags::AlwaysReplaceFiles, MoveStatus::FatalDiskError);
        assert!(new.is_dir(), "never remove the selected root");
        assert_eq!(dir.is_dir(), case != 0);
        assert_eq!(dir.join("mine").is_dir(), case == 3);
        assert!(!new.join(A).exists());
        assert_eq!(fs::read(old.join(A)).unwrap(), r.contents[0]);
        finish(r);
    }
}

#[test]
fn a_same_length_edit_in_place_is_protected_by_the_modification_time() {
    for source in [false, true] {
        let (mut r, old, new) = fixture(true);
        let path = if source { old.join(A) } else { new.join(A) };
        let edited = path.clone();
        let bytes = vec![b'!'; r.contents[0].len()];
        let change = bytes.clone();
        interrupt(&r, move || {
            let time = fs::metadata(&edited).unwrap().modified().unwrap();
            fs::write(&edited, change).unwrap();
            let handle = fs::File::options().write(true).open(edited).unwrap();
            handle.set_modified(time + Duration::from_secs(10)).unwrap();
        });
        run(&mut r, &new, MoveFlags::AlwaysReplaceFiles, MoveStatus::FatalDiskError);
        assert_eq!(fs::read(path).unwrap(), bytes);
        assert_eq!(fs::read(if source { new.join(A) } else { old.join(A) }).unwrap(), r.contents[0]);
        finish(r);
    }
}

#[test]
fn any_change_to_the_parked_destination_keeps_it_for_recovery() {
    for cleanup in [false, true] {
        let (mut r, old, new) = fixture(true);
        let dir = new.join("test");
        fs::create_dir_all(&dir).unwrap();
        fs::write(new.join(A), b"previous").unwrap();
        let change = move || {
            let backup = fs::read_dir(dir)
                .unwrap()
                .map(|f| f.unwrap().path())
                .find(|p| p.extension().is_some_and(|s| s == "bak"))
                .unwrap();
            fs::write(backup, b"my new data").unwrap();
        };
        let status = if cleanup {
            *r.disk.moves.before_cleanup.lock().unwrap() = Some(Box::new(change));
            MoveStatus::NoError
        } else {
            interrupt(&r, change);
            MoveStatus::FatalDiskError
        };
        let log = run(&mut r, &new, MoveFlags::AlwaysReplaceFiles, status);
        let backup = fs::read_dir(new.join("test"))
            .unwrap()
            .map(|f| f.unwrap().path())
            .find(|p| p.extension().is_some_and(|s| s == "bak"))
            .unwrap();
        assert_eq!(fs::read(&backup).unwrap(), b"my new data");
        assert!(log.iter().any(|m| m.contains(&shown(&backup))), "{log:?}");
        assert_eq!(fs::read(if cleanup { new.join(A) } else { old.join(A) }).unwrap(), r.contents[0]);
        finish(r);
    }
}

#[test]
fn a_foreign_hidden_part_file_is_not_adopted_even_without_slots_to_move() {
    for late in [false, true] {
        let (mut r, old, new) = fixture(false);
        assert!(!r.storage.part_file_path().exists());
        fs::create_dir_all(&new).unwrap();
        let conflict = new.join(r.storage.part_file_name());
        let target = conflict.clone();
        if late {
            interrupt(&r, move || fs::write(target, b"mine").unwrap());
        } else {
            fs::write(&target, b"mine").unwrap();
        }
        run(&mut r, &new, MoveFlags::AlwaysReplaceFiles, MoveStatus::FatalDiskError);
        assert_eq!(fs::read(conflict).unwrap(), b"mine");
        assert_eq!(fs::read(old.join(A)).unwrap(), r.contents[0]);
        assert!(!new.join(A).exists());
        finish(r);
    }
}

#[test]
#[cfg(target_os = "macos")]
fn a_copy_keeps_native_mac_resource_forks() {
    // The test needs a volume on which a named fork can actually be created.
    if !drive::native_forks(&std::env::temp_dir()) {
        return;
    }
    let (mut r, old, new) = fixture(true);
    let fork = |root: &Path| root.join(A).join("..namedfork/rsrc");
    fs::write(fork(&old), b"extra user bytes").unwrap();
    // A check can verify the torrent stream without seeing the fork.
    r.disk.async_check(&r.storage, CheckMode::Full);
    assert!(checked(&r.rx).have.all_set());
    assert_eq!(fs::read(fork(&old)).unwrap(), b"extra user bytes");
    run(&mut r, &new, MoveFlags::AlwaysReplaceFiles, MoveStatus::NoError);
    assert_eq!(fs::read(new.join(A)).unwrap(), r.contents[0]);
    assert_eq!(fs::read(fork(&new)).unwrap(), b"extra user bytes");
    assert!(!old.join(A).exists());
    finish(r);
}

#[test]
fn rollback_cannot_authorize_deleting_a_link_created_in_the_vacated_slot() {
    let (mut r, old, new) = fixture(false);
    let from = new.join(A);
    let link = old.join(A);
    let moves = r.disk.moves.clone();
    interrupt(&r, move || {
        fs::hard_link(from, link).unwrap();
        moves.cancel.store(true, Ordering::Relaxed);
    });
    let log = run(&mut r, &new, MoveFlags::AlwaysReplaceFiles, MoveStatus::FatalDiskError);
    assert!(!log.is_empty());
    assert_eq!(r.storage.history.get(Some(0)), None);
    r.disk.async_check(&r.storage, CheckMode::Full);
    assert!(checked(&r.rx).have.all_set());
    r.disk.async_fence(&r.storage, FenceAction::Delete);
    assert!(matches!(next(&r.rx), Completion::Fenced { error: None, .. }));
    assert_eq!(fs::read(old.join(A)).unwrap(), r.contents[0]);
    assert_eq!(fs::read(new.join(A)).unwrap(), r.contents[0]);
    assert!(!old.join(B).exists());
    finish(r);
}
