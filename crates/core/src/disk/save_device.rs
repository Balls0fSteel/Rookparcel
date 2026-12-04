// Rookparcel's own code, not ported. libtorrent 2.0.11 makes a missing file, and its folders,
// wherever the path leads (`posix_storage::open_file`, `create_directories`).

//! The file system a torrent's save path is on. A mount unmounted under a running torrent
//! leaves its mount point behind as an empty folder of the file system above it, so the files
//! the torrent makes next would land there (filling the system disk and splitting the
//! download). The storage notes the save path's file system when its check starts and after a
//! move ([`SaveDevice::note`]); before it makes a file it looks again ([`SaveDevice::check`]),
//! and a save path now on one of the file systems above the one noted means the mount is gone:
//! the file is not made, and the torrent stops with that error. Files already there open as
//! before. Unix only: Windows has no stable device id in `std`, and a pulled drive's path fails
//! there by itself (D79 holds the torrent then).

use std::io;
use std::path::Path;

/// The error of a file not made because the save path's mount is gone.
pub(crate) const UNMOUNTED: &str = "not created: the drive the save path was on is not mounted any more \
     (its folder is on the file system above it now); start the torrent again once it is back";

/// Looks up the device id of the file system a directory is on: `Ok(None)` where ids are not
/// known (then nothing is checked), an error as `std::fs::metadata`'s (`NotFound`: not there).
pub(crate) type DeviceOf<'a> = &'a dyn Fn(&Path) -> io::Result<Option<u64>>;

/// The file system the save path was on when it was noted.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct SaveDevice {
    /// The device of the save path, or of its nearest folder that exists (a new torrent's
    /// save path may not be made yet).
    dev: u64,
    /// The other devices of the folders above it: the save path found on one of these means
    /// the mount it was on is gone. Empty for a save path on the root file system.
    outer: Vec<u64>,
}

impl SaveDevice {
    /// The file system `save` is on, and those above it; `None` when device ids are not known
    /// (Windows) or no folder of the path can be looked at.
    pub fn note(save: &Path, device_of: DeviceOf<'_>) -> Option<SaveDevice> {
        let save = std::path::absolute(save).ok()?;
        let (dir, dev) = nearest(&save, device_of)?;
        // the folders above where the path really is (a symlinked save path's are its target's)
        let real = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        let mut outer = Vec::new();
        for up in real.ancestors().skip(1) {
            if let Ok(Some(d)) = device_of(up) {
                if d != dev && !outer.contains(&d) {
                    outer.push(d);
                }
            }
        }
        Some(SaveDevice { dev, outer })
    }

    /// Before a file is made in `save`: an error when the save path is now on one of the file
    /// systems above the one noted (the mount is gone). Another device is followed: a network
    /// or FUSE file system mounted again gets a new id, and an automount point shows its own
    /// until it is used. Nothing that cannot be looked at is refused here; the create then
    /// fails or works by itself.
    pub fn check(&mut self, save: &Path, device_of: DeviceOf<'_>) -> io::Result<()> {
        let Ok(save) = std::path::absolute(save) else { return Ok(()) };
        match nearest(&save, device_of) {
            Some((_, d)) if d == self.dev => Ok(()),
            Some((_, d)) if self.outer.contains(&d) => Err(io::Error::other(UNMOUNTED)),
            Some((_, d)) => {
                self.dev = d;
                Ok(())
            }
            None => Ok(()),
        }
    }
}

/// The nearest folder of `path` (itself first) that exists, and its device.
fn nearest<'a>(path: &'a Path, device_of: DeviceOf<'_>) -> Option<(&'a Path, u64)> {
    for dir in path.ancestors().filter(|d| !d.as_os_str().is_empty()) {
        match device_of(dir) {
            Ok(Some(d)) => return Some((dir, d)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Ok(None) | Err(_) => return None,
        }
    }
    None
}

/// The device id of the file system `dir` is on (`st_dev`). `stat` does not mount an
/// automount point, which then shows the automounter's id: [`SaveDevice::check`] follows that.
#[cfg(unix)]
pub(crate) fn device_of(dir: &Path) -> io::Result<Option<u64>> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(dir).map(|m| Some(m.dev()))
}

/// Not known: `std` has no stable volume id on Windows.
#[cfg(not(unix))]
pub(crate) fn device_of(_dir: &Path) -> io::Result<Option<u64>> {
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::sync::Mutex;

    /// Devices by path; a path not listed is not there.
    struct Fake(Mutex<HashMap<PathBuf, u64>>);

    impl Fake {
        fn new(paths: &[(&Path, u64)]) -> Fake {
            Fake(Mutex::new(paths.iter().map(|(p, d)| (p.to_path_buf(), *d)).collect()))
        }

        fn set(&self, path: &Path, dev: Option<u64>) {
            let mut map = self.0.lock().unwrap();
            match dev {
                Some(d) => map.insert(path.to_path_buf(), d),
                None => map.remove(path),
            };
        }

        fn device_of(&self, p: &Path) -> io::Result<Option<u64>> {
            match self.0.lock().unwrap().get(p) {
                Some(&d) => Ok(Some(d)),
                None => Err(io::Error::from(io::ErrorKind::NotFound)),
            }
        }
    }

    /// An absolute path that does not exist here, so `canonicalize` leaves it as it is.
    fn root() -> PathBuf {
        std::path::absolute(Path::new("/rp-no-such-root-9f3c")).unwrap()
    }

    #[test]
    fn an_unmounted_save_path_refuses_new_files() {
        let (top, mnt) = (root(), root().join("mnt"));
        let (nas, save) = (mnt.join("nas"), mnt.join("nas/dl"));
        let fake = Fake::new(&[(&top, 1), (&mnt, 1), (&nas, 7), (&save, 7)]);
        let of = |p: &Path| fake.device_of(p);
        let mut noted = SaveDevice::note(&save, &of).unwrap();
        assert_eq!(noted, SaveDevice { dev: 7, outer: vec![1] });
        assert!(noted.check(&save, &of).is_ok());

        // the save path is the mount point: it stays, on the root file system
        let mut at_mount = SaveDevice::note(&nas, &of).unwrap();
        fake.set(&nas, Some(1));
        let e = at_mount.check(&nas, &of).unwrap_err();
        assert_eq!((e.kind(), e.to_string()), (io::ErrorKind::Other, UNMOUNTED.to_owned()));
        // a save path below the mount point is gone with it: its nearest folder is on root
        fake.set(&save, None);
        assert_eq!(noted.check(&save, &of).unwrap_err().to_string(), UNMOUNTED);

        // mounted again under a new id (NFS, FUSE): followed, not refused
        fake.set(&nas, Some(9));
        fake.set(&save, Some(9));
        assert!(noted.check(&save, &of).is_ok());
        assert_eq!(noted.dev, 9);
        fake.set(&nas, Some(1));
        fake.set(&save, None);
        assert!(noted.check(&save, &of).is_err(), "the outer file systems stay what they were");
    }

    #[test]
    fn a_save_path_not_made_yet_or_on_the_root_never_refuses() {
        let (top, dl) = (root(), root().join("home/dl"));
        let fake = Fake::new(&[(&top, 1), (&top.join("home"), 1)]);
        let of = |p: &Path| fake.device_of(p);
        // not made yet: noted from the nearest folder that exists, the root file system
        let mut noted = SaveDevice::note(&dl, &of).unwrap();
        assert_eq!(noted, SaveDevice { dev: 1, outer: vec![] });
        fake.set(&dl, Some(1));
        assert!(noted.check(&dl, &of).is_ok());
        // a file system mounted there later is followed
        fake.set(&dl, Some(4));
        assert!(noted.check(&dl, &of).is_ok());
        assert_eq!(noted.dev, 4);
    }

    #[test]
    fn unknown_devices_check_nothing() {
        let unknown = |_: &Path| -> io::Result<Option<u64>> { Ok(None) };
        assert_eq!(SaveDevice::note(&root(), &unknown), None);
        let mut noted = SaveDevice { dev: 3, outer: vec![1] };
        assert!(noted.check(&root(), &unknown).is_ok());
        let broken =
            |_: &Path| -> io::Result<Option<u64>> { Err(io::Error::from(io::ErrorKind::PermissionDenied)) };
        assert!(noted.check(&root(), &broken).is_ok(), "a look that fails refuses nothing");
    }
}
