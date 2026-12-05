// Rookparcel's own (D92); libtorrent 2.0.11 `file.cpp` (`file_handle` with `open_mode::allocate`)
// shows the calls: `posix_fallocate` on Linux and BSD, `F_PREALLOCATE` then `ftruncate` on macOS.
// Changes: Linux calls `fallocate(2)` itself, never glibc's `posix_fallocate`, which writes the file
// full of zeros where the file system lacks the call; a refusal leaves the file as it was instead
// of failing the torrent; Windows has no such call for a normal user, so nothing is allocated there.

//! "Pre-allocate all files" (D92): a new file's whole length reserved at once, without writing.

use std::fs::File;
use std::io;

/// What [`preallocate`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Allocation {
    /// The file is `len` bytes long and its space is reserved.
    Reserved,
    /// The file system (or this platform) cannot reserve space this way; the file is unchanged.
    Unsupported,
}

/// Reserves `len` bytes for `file` from its start and makes it that long, without writing data:
/// reads of the reserved part give zeros. Unix only (Linux `fallocate`, FreeBSD
/// `posix_fallocate`, macOS `F_PREALLOCATE` and `ftruncate`); elsewhere always
/// [`Allocation::Unsupported`]. An error is the file system's refusal for want of room (`ENOSPC`,
/// `EFBIG`, `EDQUOT`) or any other failure but "not supported". `len` 0 does nothing.
pub fn preallocate(file: &File, len: u64) -> io::Result<Allocation> {
    if len == 0 {
        return Ok(Allocation::Reserved);
    }
    let Ok(len) = i64::try_from(len) else {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "file too large"));
    };
    match os::reserve(file, len) {
        Ok(()) => Ok(Allocation::Reserved),
        Err(e) if unsupported(&e) => Ok(Allocation::Unsupported),
        Err(e) => Err(e),
    }
}

/// The errors that say the file system has no such call (or not for this file), as opposed to a
/// real failure such as a full disk.
fn unsupported(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::Unsupported || e.raw_os_error().is_some_and(|c| os::UNSUPPORTED.contains(&c))
}

#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod os {
    use std::fs::File;
    use std::io;
    use std::os::fd::AsRawFd;
    use std::os::raw::c_int;

    /// EOPNOTSUPP, ENOSYS, EINVAL (no such mode here), ENODEV (not a regular file), ESPIPE.
    pub const UNSUPPORTED: &[i32] = &[95, 38, 22, 19, 29];

    pub fn reserve(file: &File, len: i64) -> io::Result<()> {
        unsafe extern "C" {
            // glibc and musl: a plain wrapper of the system call (`off_t` is 64 bits here)
            fn fallocate(fd: c_int, mode: c_int, offset: i64, len: i64) -> c_int;
        }
        loop {
            // SAFETY: a valid open descriptor; mode 0 allocates and extends the file.
            if unsafe { fallocate(file.as_raw_fd(), 0, 0, len) } == 0 {
                return Ok(());
            }
            let e = io::Error::last_os_error();
            // a large allocation can be interrupted by a signal: what is done stays done
            if e.kind() != io::ErrorKind::Interrupted {
                return Err(e);
            }
        }
    }
}

#[cfg(target_os = "freebsd")]
mod os {
    use std::fs::File;
    use std::io;
    use std::os::fd::AsRawFd;
    use std::os::raw::c_int;

    /// EOPNOTSUPP (FreeBSD 14 and later, ZFS among them), EINVAL (what earlier releases said
    /// for the same), ENODEV, ESPIPE, ENOSYS.
    pub const UNSUPPORTED: &[i32] = &[45, 22, 19, 29, 78];

    pub fn reserve(file: &File, len: i64) -> io::Result<()> {
        unsafe extern "C" {
            // a system call on FreeBSD: no fallback that writes zeros
            fn posix_fallocate(fd: c_int, offset: i64, len: i64) -> c_int;
        }
        loop {
            // SAFETY: a valid open descriptor. Returns the error number itself (errno untouched).
            match unsafe { posix_fallocate(file.as_raw_fd(), 0, len) } {
                0 => return Ok(()),
                4 => continue, // EINTR
                e => return Err(io::Error::from_raw_os_error(e)),
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod os {
    use std::fs::File;
    use std::io;
    use std::os::fd::AsRawFd;
    use std::os::raw::c_int;

    /// ENOTSUP, EINVAL, ENOSYS, ENODEV.
    pub const UNSUPPORTED: &[i32] = &[45, 22, 78, 19];

    /// `<sys/fcntl.h>` `fstore_t`.
    #[repr(C)]
    struct FStore {
        flags: u32,
        posmode: c_int,
        offset: i64,
        length: i64,
        bytesalloc: i64,
    }
    const F_PREALLOCATE: c_int = 42;
    const F_ALLOCATECONTIG: u32 = 0x2;
    const F_ALLOCATEALL: u32 = 0x4;
    /// The offset counts from the file's physical end (all of it is new for a new file).
    const F_PEOFPOSMODE: c_int = 3;

    pub fn reserve(file: &File, len: i64) -> io::Result<()> {
        unsafe extern "C" {
            fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
        }
        let call = |flags: u32| {
            let mut store = FStore { flags, posmode: F_PEOFPOSMODE, offset: 0, length: len, bytesalloc: 0 };
            // SAFETY: a valid descriptor and an `fstore_t` that outlives the call.
            if unsafe { fcntl(file.as_raw_fd(), F_PREALLOCATE, &mut store as *mut FStore) } == -1 {
                Err(io::Error::last_os_error())
            } else {
                Ok(())
            }
        };
        // in one piece where the disk has room for that, else in as few as it can
        call(F_ALLOCATECONTIG | F_ALLOCATEALL)
            .or_else(|e| if super::unsupported(&e) { Err(e) } else { call(F_ALLOCATEALL) })?;
        // the reservation is past the end until the file is made that long
        file.set_len(len as u64)
    }
}

#[cfg(not(any(
    all(target_os = "linux", target_pointer_width = "64"),
    target_os = "freebsd",
    target_os = "macos"
)))]
mod os {
    use std::fs::File;
    use std::io;

    pub const UNSUPPORTED: &[i32] = &[];

    /// Windows: NTFS keeps a reservation past a file's end only while the file is open, and a
    /// file made that long is filled with zeros before any write past what was written (D92).
    pub fn reserve(_file: &File, _len: i64) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}

/// Whether this platform can pre-allocate at all (the box is greyed where it cannot).
pub const SUPPORTED: bool = cfg!(any(
    all(target_os = "linux", target_pointer_width = "64"),
    target_os = "freebsd",
    target_os = "macos"
));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_file_is_reserved_and_reads_as_zeros() {
        let dir = std::env::temp_dir().join(format!("rp-prealloc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("f.bin");
        let file = std::fs::OpenOptions::new().read(true).write(true).create_new(true).open(&path).unwrap();
        let r = preallocate(&file, 3 << 20).unwrap();
        if SUPPORTED && r == Allocation::Reserved {
            assert_eq!(file.metadata().unwrap().len(), 3 << 20);
            let mut buf = vec![1u8; 4096];
            crate::disk::file_pool::read_at(&file, &mut buf, (3 << 20) - 4096).unwrap();
            assert!(buf.iter().all(|&b| b == 0));
        } else {
            // the temp folder's file system may not have it (tmpfs does; a few do not)
            assert_eq!(r, Allocation::Unsupported);
            assert_eq!(file.metadata().unwrap().len(), 0, "left as it was");
        }
        assert_eq!(preallocate(&file, 0).unwrap(), Allocation::Reserved);
        drop(file);
        // reserved, not just long: the blocks stay the file's after it is closed (macOS gives back
        // a reservation past the end at close, hence the truncate)
        #[cfg(unix)]
        if r == Allocation::Reserved {
            use std::os::unix::fs::MetadataExt;
            let m = std::fs::metadata(&path).unwrap();
            assert!(m.blocks() * 512 >= 3 << 20, "{} blocks of 512 bytes", m.blocks());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn windows_reserves_nothing() {
        let dir = std::env::temp_dir().join(format!("rp-prealloc-w-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = File::create(dir.join("f.bin")).unwrap();
        assert_eq!(preallocate(&file, 1 << 20).unwrap(), Allocation::Unsupported);
        assert_eq!(file.metadata().unwrap().len(), 0);
        drop(file);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
