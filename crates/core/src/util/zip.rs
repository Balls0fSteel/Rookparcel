//! Zip archives, written and read in memory, for profile backups that people may open, edit by
//! hand and zip again with Windows Explorer, macOS Archive Utility, 7-Zip or Info-ZIP.
//!
//! [`ZipWriter`] builds an archive (stored or deflated entries, UTF-8 names, Zip64 records only
//! when the sizes need them). [`read`] is strict: it reads the central directory, verifies every
//! entry's CRC-32 and size, and refuses encryption, odd methods, links, hostile names, overlapping
//! data and anything over the caller's [`Limits`], with an error that names the entry.
//!
//! Only whole archives in one piece are handled (no split or spanned archives).

use std::collections::HashSet;
use std::fmt;

use crate::crypto::crc32::crc32;
use crate::util::deflate::deflate;
use crate::util::puff::{InflateError, inflate};
use crate::util::time::civil_from_days;

const LOCAL_SIG: u32 = 0x0403_4b50;
const CENTRAL_SIG: u32 = 0x0201_4b50;
const EOCD_SIG: u32 = 0x0605_4b50;
const EOCD64_SIG: u32 = 0x0606_4b50;
const LOCATOR64_SIG: u32 = 0x0706_4b50;

const FLAG_ENCRYPTED: u16 = 1;
const FLAG_UTF8: u16 = 1 << 11;
/// Strong encryption (PKWARE's) comes with its own flag.
const FLAG_STRONG: u16 = 1 << 6;

const EOCD_LEN: usize = 22;
const MAX_COMMENT: usize = 0xffff;
const MAX_U32: u64 = 0xffff_ffff;

/// Why a zip could not be written or read. The messages are meant for the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ZipError {
    /// Not a zip archive (no end record, or a spanned or split archive).
    NotZip,
    /// The archive ends too early, or a record points outside it.
    Truncated,
    /// A record is damaged.
    Corrupt {
        /// What is wrong, in a few words.
        what: &'static str,
    },
    /// More entries than the limit.
    TooMany,
    /// An entry is encrypted.
    Encrypted {
        /// The entry's name.
        name: String,
    },
    /// An entry uses a compression method other than stored or deflate.
    Method {
        /// The entry's name.
        name: String,
        /// The zip method number.
        method: u16,
    },
    /// The entry's checksum does not match its data.
    BadCrc {
        /// The entry's name.
        name: String,
    },
    /// The entry's data does not inflate.
    BadData {
        /// The entry's name.
        name: String,
    },
    /// The entry's real size differs from the size the archive declares.
    SizeMismatch {
        /// The entry's name.
        name: String,
    },
    /// The entry's name is empty, absolute, has a drive, a `..` or control characters.
    UnsafeName {
        /// The name as the archive has it.
        name: String,
    },
    /// Two entries have the same name (compared without case, `\` read as `/`).
    Duplicate {
        /// The entry's name.
        name: String,
    },
    /// The entry is bigger than the limits allow.
    TooLarge {
        /// The entry's name.
        name: String,
    },
    /// The entry is compressed so much more than the limit's ratio that it looks like a bomb.
    TooCompressed {
        /// The entry's name.
        name: String,
    },
    /// The entry is a symbolic link.
    Symlink {
        /// The entry's name.
        name: String,
    },
    /// The entry's data overlaps another entry's or the directory.
    Overlap {
        /// The entry's name.
        name: String,
    },
}

impl fmt::Display for ZipError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ZipError::NotZip => f.write_str("this is not a zip file"),
            ZipError::Truncated => f.write_str("the zip file is cut short or damaged"),
            ZipError::Corrupt { what } => write!(f, "the zip file is damaged ({what})"),
            ZipError::TooMany => f.write_str("the zip file has too many entries"),
            ZipError::Encrypted { name } => write!(f, "{name}: encrypted entries are not supported"),
            ZipError::Method { name, method } => {
                write!(f, "{name}: compression method {method} is not supported (use stored or deflate)")
            }
            ZipError::BadCrc { name } => {
                write!(f, "{name}: the checksum does not match, the data is damaged")
            }
            ZipError::BadData { name } => write!(f, "{name}: the compressed data is damaged"),
            ZipError::SizeMismatch { name } => {
                write!(f, "{name}: the size does not match the zip's directory")
            }
            ZipError::UnsafeName { name } => write!(f, "{name:?}: this name is not allowed in a zip"),
            ZipError::Duplicate { name } => write!(f, "{name}: the zip has this name more than once"),
            ZipError::TooLarge { name } => write!(f, "{name}: too large"),
            ZipError::TooCompressed { name } => write!(f, "{name}: compressed suspiciously well, refused"),
            ZipError::Symlink { name } => write!(f, "{name}: symbolic links are not allowed"),
            ZipError::Overlap { name } => write!(f, "{name}: its data overlaps other data in the zip"),
        }
    }
}

impl std::error::Error for ZipError {}

/// What [`read`] allows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The most entries (directories count).
    pub max_entries: usize,
    /// The most bytes one entry may unpack to.
    pub max_entry: u64,
    /// The most bytes all entries may unpack to together.
    pub max_total: u64,
    /// The most an entry over 1 MiB may expand: unpacked size divided by packed size.
    pub max_ratio: u64,
}

impl Limits {
    /// 200 000 entries, 512 MiB an entry, 4 GiB in all, 1000:1 for entries over 1 MiB.
    pub const DEFAULT: Limits =
        Limits { max_entries: 200_000, max_entry: 512 << 20, max_total: 4 << 30, max_ratio: 1000 };
}

impl Default for Limits {
    fn default() -> Self {
        Limits::DEFAULT
    }
}

/// One file read from a zip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZipEntry {
    /// The cleaned name: `/`-separated, relative, never `..` (see [`safe_name`]).
    pub name: String,
    /// The unpacked bytes, checked against the zip's CRC-32 and size.
    pub data: Vec<u8>,
}

/// Cleans an archive name: `\` becomes `/`, empty and `.` components go. `Ok(None)` is the
/// archive's own root (an empty name, `./`). Refuses an absolute name, a drive or any `:`, a
/// `..` component, and control characters (NUL included).
pub fn clean_name(name: &str) -> Result<Option<String>, ZipError> {
    let bad = || ZipError::UnsafeName { name: name.to_owned() };
    if name.chars().any(char::is_control) || name.starts_with(['/', '\\']) {
        return Err(bad());
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in name.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => return Err(bad()),
            p if p.contains(':') => return Err(bad()),
            p => parts.push(p),
        }
    }
    Ok((!parts.is_empty()).then(|| parts.join("/")))
}

/// [`clean_name`] for a name that must name something: the root and the empty name are refused.
pub fn safe_name(name: &str) -> Result<String, ZipError> {
    clean_name(name)?.ok_or_else(|| ZipError::UnsafeName { name: name.to_owned() })
}

// --- writing ---------------------------------------------------------------------------------

struct Record {
    name: String,
    crc: u32,
    csize: u64,
    usize_: u64,
    method: u16,
    offset: u64,
}

/// Builds a zip in memory.
pub struct ZipWriter {
    out: Vec<u8>,
    records: Vec<Record>,
    seen: HashSet<String>,
    dos_time: u16,
    dos_date: u16,
}

/// A unix time as the DOS time and date zip stores (2-second steps, 1980 to 2107, local-time
/// free: the value is read as UTC).
fn dos_datetime(unix: i64) -> (u16, u16) {
    let days = unix.div_euclid(86_400);
    let secs = unix.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    if y < 1980 {
        return (0, (1 << 5) | 1);
    }
    let y = y.min(2107);
    let date = (((y - 1980) as u16) << 9) | ((m as u16) << 5) | d as u16;
    let time = (((secs / 3600) as u16) << 11) | ((((secs / 60) % 60) as u16) << 5) | ((secs % 60) / 2) as u16;
    (time, date)
}

impl Default for ZipWriter {
    fn default() -> Self {
        Self::new()
    }
}

impl ZipWriter {
    /// An empty archive; entries are dated 1980-01-01 so the same input gives the same bytes.
    pub fn new() -> ZipWriter {
        ZipWriter {
            out: Vec::new(),
            records: Vec::new(),
            seen: HashSet::new(),
            dos_time: 0,
            dos_date: (1 << 5) | 1,
        }
    }

    /// Dates the entries added from now on `unix` (seconds since 1970, read as UTC).
    pub fn with_time(mut self, unix: i64) -> ZipWriter {
        (self.dos_time, self.dos_date) = dos_datetime(unix);
        self
    }

    /// Adds a file. Deflated when that is smaller, else stored. The name must pass
    /// [`safe_name`] unchanged in meaning (it is stored cleaned, never with a trailing `/`) and
    /// be new (compared without case).
    pub fn add(&mut self, name: &str, data: &[u8]) -> Result<(), ZipError> {
        if name.ends_with(['/', '\\']) {
            return Err(ZipError::UnsafeName { name: name.to_owned() });
        }
        let clean = safe_name(name)?;
        if !self.seen.insert(clean.to_lowercase()) {
            return Err(ZipError::Duplicate { name: clean });
        }
        let packed = if data.is_empty() { Vec::new() } else { deflate(data) };
        let (method, body): (u16, &[u8]) =
            if !data.is_empty() && packed.len() < data.len() { (8, &packed) } else { (0, data) };
        let crc = crc32(data);
        let offset = self.out.len() as u64;
        let big = data.len() as u64 >= MAX_U32 || body.len() as u64 >= MAX_U32;
        let name_bytes = clean.as_bytes();
        let le = &mut self.out;
        le.extend_from_slice(&LOCAL_SIG.to_le_bytes());
        le.extend_from_slice(&(if big { 45u16 } else { 20 }).to_le_bytes());
        le.extend_from_slice(&FLAG_UTF8.to_le_bytes());
        le.extend_from_slice(&method.to_le_bytes());
        le.extend_from_slice(&self.dos_time.to_le_bytes());
        le.extend_from_slice(&self.dos_date.to_le_bytes());
        le.extend_from_slice(&crc.to_le_bytes());
        if big {
            le.extend_from_slice(&[0xff; 8]);
        } else {
            le.extend_from_slice(&(body.len() as u32).to_le_bytes());
            le.extend_from_slice(&(data.len() as u32).to_le_bytes());
        }
        le.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        le.extend_from_slice(&(if big { 20u16 } else { 0 }).to_le_bytes());
        le.extend_from_slice(name_bytes);
        if big {
            le.extend_from_slice(&1u16.to_le_bytes());
            le.extend_from_slice(&16u16.to_le_bytes());
            le.extend_from_slice(&(data.len() as u64).to_le_bytes());
            le.extend_from_slice(&(body.len() as u64).to_le_bytes());
        }
        le.extend_from_slice(body);
        self.records.push(Record {
            name: clean,
            crc,
            csize: body.len() as u64,
            usize_: data.len() as u64,
            method,
            offset,
        });
        Ok(())
    }

    /// Ends the archive: the central directory and the end record (with Zip64 records when
    /// there are over 65 535 entries or an offset or size does not fit 32 bits).
    pub fn finish(mut self) -> Vec<u8> {
        let cd_start = self.out.len() as u64;
        for r in &self.records {
            let big_sizes = r.usize_ >= MAX_U32 || r.csize >= MAX_U32;
            let big_offset = r.offset >= MAX_U32;
            let mut extra = Vec::new();
            if big_sizes || big_offset {
                if big_sizes {
                    extra.extend_from_slice(&r.usize_.to_le_bytes());
                    extra.extend_from_slice(&r.csize.to_le_bytes());
                }
                if big_offset {
                    extra.extend_from_slice(&r.offset.to_le_bytes());
                }
            }
            let o = &mut self.out;
            o.extend_from_slice(&CENTRAL_SIG.to_le_bytes());
            let zip64 = !extra.is_empty();
            o.extend_from_slice(&((3u16 << 8) | if zip64 { 45 } else { 20 }).to_le_bytes()); // Unix
            o.extend_from_slice(&(if zip64 { 45u16 } else { 20 }).to_le_bytes());
            o.extend_from_slice(&FLAG_UTF8.to_le_bytes());
            o.extend_from_slice(&r.method.to_le_bytes());
            o.extend_from_slice(&self.dos_time.to_le_bytes());
            o.extend_from_slice(&self.dos_date.to_le_bytes());
            o.extend_from_slice(&r.crc.to_le_bytes());
            let size32 = |big: bool, v: u64| if big { 0xffff_ffffu32 } else { v as u32 };
            o.extend_from_slice(&size32(big_sizes, r.csize).to_le_bytes());
            o.extend_from_slice(&size32(big_sizes, r.usize_).to_le_bytes());
            o.extend_from_slice(&(r.name.len() as u16).to_le_bytes());
            let extra_len = if zip64 { extra.len() as u16 + 4 } else { 0 };
            o.extend_from_slice(&extra_len.to_le_bytes());
            o.extend_from_slice(&0u16.to_le_bytes()); // comment
            o.extend_from_slice(&0u16.to_le_bytes()); // disk
            o.extend_from_slice(&0u16.to_le_bytes()); // internal attributes
            o.extend_from_slice(&(0o100_644u32 << 16).to_le_bytes());
            o.extend_from_slice(&size32(big_offset, r.offset).to_le_bytes());
            o.extend_from_slice(r.name.as_bytes());
            if zip64 {
                o.extend_from_slice(&1u16.to_le_bytes());
                o.extend_from_slice(&(extra.len() as u16).to_le_bytes());
                o.extend_from_slice(&extra);
            }
        }
        let cd_size = self.out.len() as u64 - cd_start;
        let count = self.records.len() as u64;
        let need64 = count > 0xfffe || cd_start >= MAX_U32 || cd_size >= MAX_U32;
        let o = &mut self.out;
        if need64 {
            let rec_at = o.len() as u64;
            o.extend_from_slice(&EOCD64_SIG.to_le_bytes());
            o.extend_from_slice(&44u64.to_le_bytes());
            o.extend_from_slice(&((3u16 << 8) | 45).to_le_bytes());
            o.extend_from_slice(&45u16.to_le_bytes());
            o.extend_from_slice(&0u32.to_le_bytes());
            o.extend_from_slice(&0u32.to_le_bytes());
            o.extend_from_slice(&count.to_le_bytes());
            o.extend_from_slice(&count.to_le_bytes());
            o.extend_from_slice(&cd_size.to_le_bytes());
            o.extend_from_slice(&cd_start.to_le_bytes());
            o.extend_from_slice(&LOCATOR64_SIG.to_le_bytes());
            o.extend_from_slice(&0u32.to_le_bytes());
            o.extend_from_slice(&rec_at.to_le_bytes());
            o.extend_from_slice(&1u32.to_le_bytes());
        }
        o.extend_from_slice(&EOCD_SIG.to_le_bytes());
        o.extend_from_slice(&[0; 4]); // disk numbers
        let n16 = if need64 { 0xffffu16 } else { count as u16 };
        o.extend_from_slice(&n16.to_le_bytes());
        o.extend_from_slice(&n16.to_le_bytes());
        let c32 = |v: u64| if need64 { 0xffff_ffffu32 } else { v as u32 };
        o.extend_from_slice(&c32(cd_size).to_le_bytes());
        o.extend_from_slice(&c32(cd_start).to_le_bytes());
        o.extend_from_slice(&0u16.to_le_bytes()); // comment length
        self.out
    }
}

// --- reading ---------------------------------------------------------------------------------

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(at..at.checked_add(8)?)?.try_into().ok()?))
}

/// IBM code page 437 for the bytes 0x80 to 0xFF, what zip tools used before UTF-8 names.
const CP437_HIGH: [char; 128] = [
    'Ç', 'ü', 'é', 'â', 'ä', 'à', 'å', 'ç', 'ê', 'ë', 'è', 'ï', 'î', 'ì', 'Ä', 'Å', //
    'É', 'æ', 'Æ', 'ô', 'ö', 'ò', 'û', 'ù', 'ÿ', 'Ö', 'Ü', '¢', '£', '¥', '₧', 'ƒ', //
    'á', 'í', 'ó', 'ú', 'ñ', 'Ñ', 'ª', 'º', '¿', '⌐', '¬', '½', '¼', '¡', '«', '»', //
    '░', '▒', '▓', '│', '┤', '╡', '╢', '╖', '╕', '╣', '║', '╗', '╝', '╜', '╛', '┐', //
    '└', '┴', '┬', '├', '─', '┼', '╞', '╟', '╚', '╔', '╩', '╦', '╠', '═', '╬', '╧', //
    '╨', '╤', '╥', '╙', '╘', '╒', '╓', '╫', '╪', '┘', '┌', '█', '▄', '▌', '▐', '▀', //
    'α', 'ß', 'Γ', 'π', 'Σ', 'σ', 'µ', 'τ', 'Φ', 'Θ', 'Ω', 'δ', '∞', 'φ', 'ε', '∩', //
    '≡', '±', '≥', '≤', '⌠', '⌡', '÷', '≈', '°', '∙', '·', '√', 'ⁿ', '²', '■', '\u{a0}',
];

fn cp437(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| if b < 0x80 { char::from(b) } else { CP437_HIGH[usize::from(b - 0x80)] }).collect()
}

/// The entry name: UTF-8 with bit 11; Info-ZIP's Unicode Path field when it matches the name
/// bytes; else UTF-8 if the bytes are valid and printable (macOS Archive Utility); else CP437.
fn decode_name(bytes: &[u8], flags: u16, extra: &[u8]) -> Result<String, ZipError> {
    if flags & FLAG_UTF8 != 0 {
        return String::from_utf8(bytes.to_vec())
            .map_err(|_| ZipError::UnsafeName { name: String::from_utf8_lossy(bytes).into_owned() });
    }
    let mut i = 0;
    while i + 4 <= extra.len() {
        let (id, len) = (u16_at(extra, i).unwrap_or(0), usize::from(u16_at(extra, i + 2).unwrap_or(0)));
        let body = extra.get(i + 4..i + 4 + len).unwrap_or(&[]);
        if id == 0x7075 && body.len() >= 5 && body[0] == 1 && u32_at(body, 1) == Some(crc32(bytes)) {
            if let Ok(s) = std::str::from_utf8(&body[5..]) {
                return Ok(s.to_owned());
            }
        }
        i += 4 + len;
    }
    match std::str::from_utf8(bytes) {
        Ok(s) if !s.chars().any(char::is_control) => Ok(s.to_owned()),
        _ => Ok(cp437(bytes)),
    }
}

/// Zip64's extended information (0x0001): the values of the fields that were all ones, in the
/// order unpacked size, packed size, header offset.
fn zip64_fields(extra: &[u8], usize_: &mut u64, csize: &mut u64, offset: &mut u64) -> Result<(), ZipError> {
    let mut i = 0;
    while i + 4 <= extra.len() {
        let (id, len) = (u16_at(extra, i).unwrap_or(0), usize::from(u16_at(extra, i + 2).unwrap_or(0)));
        let body = extra.get(i + 4..i + 4 + len).ok_or(ZipError::Corrupt { what: "extra field" })?;
        if id == 1 {
            let mut at = 0;
            for v in [usize_, csize, offset] {
                if *v == MAX_U32 {
                    *v = u64_at(body, at).ok_or(ZipError::Corrupt { what: "Zip64 field" })?;
                    at += 8;
                }
            }
            return Ok(());
        }
        i += 4 + len;
    }
    if [*usize_, *csize, *offset].contains(&MAX_U32) {
        return Err(ZipError::Corrupt { what: "Zip64 field missing" });
    }
    Ok(())
}

struct Central {
    name: String,
    method: u16,
    crc: u32,
    csize: u64,
    usize_: u64,
    offset: u64,
}

/// Reads every file of the zip `data`. Directory entries are skipped; every other entry is
/// returned in archive order, its name cleaned by [`clean_name`], its data checked. Nothing is
/// returned for an archive with any problem: the first error wins.
pub fn read(data: &[u8], limits: Limits) -> Result<Vec<ZipEntry>, ZipError> {
    if data.len() < EOCD_LEN {
        return Err(ZipError::NotZip);
    }
    // the end record is the last 22 bytes plus a comment of up to 65535 bytes
    let lowest = data.len().saturating_sub(EOCD_LEN + MAX_COMMENT);
    let eocd = (lowest..=data.len() - EOCD_LEN)
        .rev()
        .find(|&i| {
            u32_at(data, i) == Some(EOCD_SIG)
                && u16_at(data, i + 20).is_some_and(|c| i + EOCD_LEN + usize::from(c) == data.len())
        })
        .ok_or(ZipError::NotZip)?;
    let disk = u16_at(data, eocd + 4).unwrap_or(0);
    let cd_disk = u16_at(data, eocd + 6).unwrap_or(0);
    if disk != 0 || cd_disk != 0 {
        return Err(ZipError::NotZip);
    }
    let mut count = u64::from(u16_at(data, eocd + 10).ok_or(ZipError::Truncated)?);
    let mut cd_size = u64::from(u32_at(data, eocd + 12).ok_or(ZipError::Truncated)?);
    let mut cd_offset = u64::from(u32_at(data, eocd + 16).ok_or(ZipError::Truncated)?);
    let mut cd_limit = eocd as u64; // the directory must end before the end record
    if eocd >= 20 && u32_at(data, eocd - 20) == Some(LOCATOR64_SIG) {
        let at = usize::try_from(u64_at(data, eocd - 12).ok_or(ZipError::Truncated)?)
            .map_err(|_| ZipError::Truncated)?;
        if u32_at(data, at) != Some(EOCD64_SIG) || at + 56 > eocd - 20 {
            return Err(ZipError::Corrupt { what: "Zip64 end record" });
        }
        count = u64_at(data, at + 32).ok_or(ZipError::Truncated)?;
        cd_size = u64_at(data, at + 40).ok_or(ZipError::Truncated)?;
        cd_offset = u64_at(data, at + 48).ok_or(ZipError::Truncated)?;
        cd_limit = at as u64;
    } else if count == 0xffff || cd_size == MAX_U32 || cd_offset == MAX_U32 {
        return Err(ZipError::Corrupt { what: "Zip64 end record missing" });
    }
    if count > limits.max_entries as u64 {
        return Err(ZipError::TooMany);
    }
    let cd_end = cd_offset.checked_add(cd_size).filter(|&e| e <= cd_limit).ok_or(ZipError::Truncated)?;
    let (cd_offset, cd_end) = (cd_offset as usize, cd_end as usize);

    // pass 1: the central directory
    let mut files: Vec<Central> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut total: u64 = 0;
    let mut at = cd_offset;
    for _ in 0..count {
        if at + 46 > cd_end || u32_at(data, at) != Some(CENTRAL_SIG) {
            return Err(ZipError::Corrupt { what: "central directory" });
        }
        let g16 = |o: usize| u16_at(data, at + o).ok_or(ZipError::Truncated);
        let g32 = |o: usize| u32_at(data, at + o).ok_or(ZipError::Truncated);
        let made_by = g16(4)?;
        let flags = g16(8)?;
        let method = g16(10)?;
        let crc = g32(16)?;
        let mut csize = u64::from(g32(20)?);
        let mut usize_ = u64::from(g32(24)?);
        let (name_len, extra_len, comment_len) =
            (usize::from(g16(28)?), usize::from(g16(30)?), usize::from(g16(32)?));
        let external = g32(38)?;
        let mut offset = u64::from(g32(42)?);
        let next = at + 46 + name_len + extra_len + comment_len;
        if next > cd_end {
            return Err(ZipError::Corrupt { what: "central directory entry" });
        }
        let name_bytes = &data[at + 46..at + 46 + name_len];
        let extra = &data[at + 46 + name_len..at + 46 + name_len + extra_len];
        at = next;
        let raw_name = decode_name(name_bytes, flags, extra)?;
        if raw_name.ends_with(['/', '\\']) {
            continue; // a folder: nothing to restore, and no name rules for the folder itself
        }
        if flags & (FLAG_ENCRYPTED | FLAG_STRONG) != 0 {
            return Err(ZipError::Encrypted { name: raw_name });
        }
        // the host byte: 3 is Unix, 19 is macOS; the file type sits in the mode's high bits
        if matches!(made_by >> 8, 3 | 19) && (external >> 16) & 0o170_000 == 0o120_000 {
            return Err(ZipError::Symlink { name: raw_name });
        }
        if method != 0 && method != 8 {
            return Err(ZipError::Method { name: raw_name, method });
        }
        zip64_fields(extra, &mut usize_, &mut csize, &mut offset)?;
        let name = clean_name(&raw_name)?.ok_or(ZipError::UnsafeName { name: raw_name.clone() })?;
        if !seen.insert(name.to_lowercase()) {
            return Err(ZipError::Duplicate { name });
        }
        if usize_ > limits.max_entry {
            return Err(ZipError::TooLarge { name });
        }
        total = total.saturating_add(usize_);
        if total > limits.max_total {
            return Err(ZipError::TooLarge { name });
        }
        if usize_ > (1 << 20) && (csize == 0 || usize_ / csize > limits.max_ratio) {
            return Err(ZipError::TooCompressed { name });
        }
        files.push(Central { name, method, crc, csize, usize_, offset });
    }

    // pass 2: where each entry's data lies; no overlaps, nothing inside the directory
    let mut spans: Vec<(usize, usize, usize)> = Vec::with_capacity(files.len()); // start, end, index
    let mut starts: Vec<usize> = Vec::with_capacity(files.len());
    for (i, f) in files.iter().enumerate() {
        let local = usize::try_from(f.offset).map_err(|_| ZipError::Truncated)?;
        if u32_at(data, local) != Some(LOCAL_SIG) {
            return Err(ZipError::Corrupt { what: "local header" });
        }
        let name_len = usize::from(u16_at(data, local + 26).ok_or(ZipError::Truncated)?);
        let extra_len = usize::from(u16_at(data, local + 28).ok_or(ZipError::Truncated)?);
        let start = local + 30 + name_len + extra_len;
        let end = usize::try_from(f.csize)
            .ok()
            .and_then(|c| start.checked_add(c))
            .filter(|&e| e <= cd_offset)
            .ok_or(ZipError::Truncated)?;
        spans.push((local, end, i));
        starts.push(start);
    }
    spans.sort_unstable();
    for w in spans.windows(2) {
        if w[1].0 < w[0].1 {
            return Err(ZipError::Overlap { name: files[w[1].2].name.clone() });
        }
    }

    // pass 3: the data
    let mut out = Vec::with_capacity(files.len());
    for (i, f) in files.into_iter().enumerate() {
        let raw = &data[starts[i]..starts[i] + f.csize as usize];
        let mismatch = || ZipError::SizeMismatch { name: f.name.clone() };
        let bytes = if f.method == 0 {
            if f.csize != f.usize_ {
                return Err(mismatch());
            }
            raw.to_vec()
        } else {
            // bounded by the declared size, itself within the limits: a bomb cannot grow past it
            let (v, _) = inflate(raw, f.usize_ as usize).map_err(|e| match e {
                InflateError::TooLarge => mismatch(),
                _ => ZipError::BadData { name: f.name.clone() },
            })?;
            if v.len() as u64 != f.usize_ {
                return Err(mismatch());
            }
            v
        };
        if crc32(&bytes) != f.crc {
            return Err(ZipError::BadCrc { name: f.name });
        }
        out.push(ZipEntry { name: f.name, data: bytes });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A raw entry for hand-built archives.
    #[derive(Clone)]
    struct Raw {
        name: Vec<u8>,
        flags: u16,
        method: u16,
        crc: u32,
        csize: u32,
        usize_: u32,
        body: Vec<u8>,
        made_by: u16,
        external: u32,
        descriptor: bool,
    }

    fn raw(name: &str, data: &[u8]) -> Raw {
        Raw {
            name: name.as_bytes().to_vec(),
            flags: FLAG_UTF8,
            method: 0,
            crc: crc32(data),
            csize: data.len() as u32,
            usize_: data.len() as u32,
            body: data.to_vec(),
            made_by: (3 << 8) | 20,
            external: 0o100_644 << 16,
            descriptor: false,
        }
    }

    fn deflated(name: &str, data: &[u8]) -> Raw {
        let body = deflate(data);
        Raw { method: 8, csize: body.len() as u32, body, ..raw(name, data) }
    }

    /// An archive from raw entries; `zip64` writes the sizes and offsets as Zip64 extras.
    fn build(entries: &[Raw], comment: &[u8], zip64: bool) -> Vec<u8> {
        let mut out = Vec::new();
        let mut cd = Vec::new();
        for e in entries {
            let offset = out.len() as u32;
            let flags = e.flags | if e.descriptor { 8 } else { 0 };
            out.extend_from_slice(&LOCAL_SIG.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&flags.to_le_bytes());
            out.extend_from_slice(&e.method.to_le_bytes());
            out.extend_from_slice(&[0; 4]);
            let (crc, cs, us) = if e.descriptor { (0, 0, 0) } else { (e.crc, e.csize, e.usize_) };
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&cs.to_le_bytes());
            out.extend_from_slice(&us.to_le_bytes());
            out.extend_from_slice(&(e.name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&e.name);
            out.extend_from_slice(&e.body);
            if e.descriptor {
                out.extend_from_slice(&0x0807_4b50u32.to_le_bytes());
                out.extend_from_slice(&e.crc.to_le_bytes());
                out.extend_from_slice(&e.csize.to_le_bytes());
                out.extend_from_slice(&e.usize_.to_le_bytes());
            }

            cd.extend_from_slice(&CENTRAL_SIG.to_le_bytes());
            cd.extend_from_slice(&e.made_by.to_le_bytes());
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&flags.to_le_bytes());
            cd.extend_from_slice(&e.method.to_le_bytes());
            cd.extend_from_slice(&[0; 4]);
            cd.extend_from_slice(&e.crc.to_le_bytes());
            let ones = 0xffff_ffffu32.to_le_bytes();
            if zip64 {
                cd.extend_from_slice(&ones);
                cd.extend_from_slice(&ones);
            } else {
                cd.extend_from_slice(&e.csize.to_le_bytes());
                cd.extend_from_slice(&e.usize_.to_le_bytes());
            }
            cd.extend_from_slice(&(e.name.len() as u16).to_le_bytes());
            cd.extend_from_slice(&(if zip64 { 28u16 } else { 0 }).to_le_bytes());
            cd.extend_from_slice(&[0; 6]);
            cd.extend_from_slice(&e.external.to_le_bytes());
            cd.extend_from_slice(&(if zip64 { ones } else { offset.to_le_bytes() }));
            cd.extend_from_slice(&e.name);
            if zip64 {
                cd.extend_from_slice(&1u16.to_le_bytes());
                cd.extend_from_slice(&24u16.to_le_bytes());
                cd.extend_from_slice(&u64::from(e.usize_).to_le_bytes());
                cd.extend_from_slice(&u64::from(e.csize).to_le_bytes());
                cd.extend_from_slice(&u64::from(offset).to_le_bytes());
            }
        }
        let cd_at = out.len() as u64;
        out.extend_from_slice(&cd);
        if zip64 {
            let rec_at = out.len() as u64;
            out.extend_from_slice(&EOCD64_SIG.to_le_bytes());
            out.extend_from_slice(&44u64.to_le_bytes());
            out.extend_from_slice(&[45, 0, 45, 0]);
            out.extend_from_slice(&[0; 8]);
            out.extend_from_slice(&(entries.len() as u64).to_le_bytes());
            out.extend_from_slice(&(entries.len() as u64).to_le_bytes());
            out.extend_from_slice(&(cd.len() as u64).to_le_bytes());
            out.extend_from_slice(&cd_at.to_le_bytes());
            out.extend_from_slice(&LOCATOR64_SIG.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&rec_at.to_le_bytes());
            out.extend_from_slice(&1u32.to_le_bytes());
        }
        out.extend_from_slice(&EOCD_SIG.to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        let n = if zip64 { 0xffff } else { entries.len() as u16 };
        out.extend_from_slice(&n.to_le_bytes());
        out.extend_from_slice(&n.to_le_bytes());
        let (s, o) = if zip64 { (0xffff_ffffu32, 0xffff_ffffu32) } else { (cd.len() as u32, cd_at as u32) };
        out.extend_from_slice(&s.to_le_bytes());
        out.extend_from_slice(&o.to_le_bytes());
        out.extend_from_slice(&(comment.len() as u16).to_le_bytes());
        out.extend_from_slice(comment);
        out
    }

    fn rd(data: &[u8]) -> Result<Vec<ZipEntry>, ZipError> {
        read(data, Limits::DEFAULT)
    }

    fn names(v: &[ZipEntry]) -> Vec<&str> {
        v.iter().map(|e| e.name.as_str()).collect()
    }

    #[test]
    fn round_trip() {
        let big = b"rookparcel ".repeat(2000);
        let noise: Vec<u8> = (0..300u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect();
        let mut w = ZipWriter::new().with_time(1_700_000_000);
        w.add("rookparcel-backup.ini", b"version=1\n").unwrap();
        w.add("settings/big.ini", &big).unwrap();
        w.add("torrents/empty", b"").unwrap();
        w.add("torrents/noise.bin", &noise).unwrap();
        w.add("settings/ünï \u{1F600}.txt", b"utf8").unwrap();
        let z = w.finish();
        assert!(z.len() < big.len()); // the big one was deflated
        let v = rd(&z).unwrap();
        assert_eq!(
            names(&v),
            [
                "rookparcel-backup.ini",
                "settings/big.ini",
                "torrents/empty",
                "torrents/noise.bin",
                "settings/ünï \u{1F600}.txt"
            ]
        );
        assert_eq!(v[0].data, b"version=1\n");
        assert_eq!(v[1].data, big);
        assert!(v[2].data.is_empty());
        assert_eq!(v[3].data, noise);
        assert_eq!(v[4].data, b"utf8");
    }

    #[test]
    fn writer_is_deterministic_and_dated() {
        let mk = |t: Option<i64>| {
            let mut w = ZipWriter::new();
            if let Some(t) = t {
                w = w.with_time(t);
            }
            w.add("a", b"x").unwrap();
            w.finish()
        };
        assert_eq!(mk(None), mk(None));
        assert_ne!(mk(None), mk(Some(1_700_000_000)));
        // 2023-11-14 22:13:20 UTC
        assert_eq!(dos_datetime(1_700_000_000), ((22 << 11) | (13 << 5) | 10, (43 << 9) | (11 << 5) | 14));
        assert_eq!(dos_datetime(0), (0, (1 << 5) | 1)); // before 1980: clamped
    }

    #[test]
    fn writer_refuses_bad_and_repeated_names() {
        let mut w = ZipWriter::new();
        for bad in ["", "/a", "../a", "a/../b", "C:/a", "a\0b", "dir/", "a\nb", "."] {
            assert!(matches!(w.add(bad, b""), Err(ZipError::UnsafeName { .. })), "{bad:?}");
        }
        w.add("a/b", b"1").unwrap();
        assert!(matches!(w.add("A\\B", b"2"), Err(ZipError::Duplicate { .. })));
        assert!(matches!(w.add("./a/b", b"2"), Err(ZipError::Duplicate { .. })));
    }

    #[test]
    fn empty_archive_reads_as_nothing() {
        assert_eq!(rd(&ZipWriter::new().finish()).unwrap(), Vec::new());
        let mut e = Vec::new();
        e.extend_from_slice(&EOCD_SIG.to_le_bytes());
        e.extend_from_slice(&[0; 18]);
        assert_eq!(rd(&e).unwrap(), Vec::new());
    }

    #[test]
    fn not_a_zip() {
        assert_eq!(rd(b""), Err(ZipError::NotZip));
        assert_eq!(rd(b"hello world, this is plain text, not a zip file"), Err(ZipError::NotZip));
        assert_eq!(rd(&[0u8; 100]), Err(ZipError::NotZip));
    }

    #[test]
    fn names_are_cleaned_and_unsafe_ones_refused() {
        assert_eq!(safe_name("a\\b/./c").unwrap(), "a/b/c");
        assert_eq!(clean_name("./").unwrap(), None);
        assert_eq!(clean_name("").unwrap(), None);
        assert!(safe_name("./").is_err());
        for bad in ["/etc/passwd", "\\x", "a/../../b", "..", "C:/x", "a/c:x", "a\0b", "a\\..\\b", "a\u{7}b"] {
            assert!(matches!(safe_name(bad), Err(ZipError::UnsafeName { .. })), "{bad:?}");
        }
        for bad in ["../x", "/abs", "C:\\x", "a/../b", "ctl\u{1}"] {
            let z = build(&[raw(bad, b"x")], b"", false);
            assert!(matches!(rd(&z), Err(ZipError::UnsafeName { .. })), "{bad:?}");
        }
        let z = build(&[raw("a\\b\\c.txt", b"x"), raw("./d.txt", b"y")], b"", false);
        assert_eq!(names(&rd(&z).unwrap()), ["a/b/c.txt", "d.txt"]);
    }

    #[test]
    fn directories_are_skipped() {
        let dir = Raw { external: 0o040_755 << 16, ..raw("pkg/", b"") };
        let z = build(&[dir, raw("pkg/a", b"1"), Raw { ..raw("__MACOSX/", b"") }], b"", false);
        assert_eq!(names(&rd(&z).unwrap()), ["pkg/a"]);
    }

    #[test]
    fn duplicates_ignore_case_and_slash_style() {
        let z = build(&[raw("a/b.txt", b"1"), raw("A\\B.TXT", b"2")], b"", false);
        assert!(matches!(rd(&z), Err(ZipError::Duplicate { .. })));
        let z = build(&[raw("a.txt", b"1"), raw("./a.txt", b"2")], b"", false);
        assert!(matches!(rd(&z), Err(ZipError::Duplicate { .. })));
    }

    #[test]
    fn encrypted_method_and_symlink_refused() {
        let enc = Raw { flags: FLAG_UTF8 | 1, ..raw("secret.txt", b"x") };
        assert!(
            matches!(rd(&build(&[enc], b"", false)), Err(ZipError::Encrypted { name }) if name == "secret.txt")
        );
        let strong = Raw { flags: FLAG_UTF8 | FLAG_STRONG, ..raw("s.txt", b"x") };
        assert!(matches!(rd(&build(&[strong], b"", false)), Err(ZipError::Encrypted { .. })));
        let aes = Raw { method: 99, flags: FLAG_UTF8 | 1, ..raw("aes.txt", b"x") };
        assert!(matches!(rd(&build(&[aes], b"", false)), Err(ZipError::Encrypted { .. })));
        let bz = Raw { method: 12, ..raw("bz.txt", b"x") };
        assert!(matches!(rd(&build(&[bz], b"", false)), Err(ZipError::Method { method: 12, .. })));
        let link = Raw { external: 0o120_777 << 16, ..raw("link", b"/etc/passwd") };
        assert!(matches!(rd(&build(std::slice::from_ref(&link), b"", false)), Err(ZipError::Symlink { .. })));
        // the same bits from a DOS host are just attributes
        let dos = Raw { made_by: 20, ..link };
        assert!(rd(&build(&[dos], b"", false)).is_ok());
    }

    #[test]
    fn bad_crc_and_sizes_refused() {
        let bad = Raw { crc: 1234, ..raw("a", b"data") };
        assert!(matches!(rd(&build(&[bad], b"", false)), Err(ZipError::BadCrc { name }) if name == "a"));
        let big = b"zzzz".repeat(100);
        let short = Raw { usize_: 399, ..deflated("a", &big) };
        assert!(matches!(rd(&build(&[short], b"", false)), Err(ZipError::SizeMismatch { .. })));
        let long = Raw { usize_: 401, ..deflated("a", &big) };
        assert!(matches!(rd(&build(&[long], b"", false)), Err(ZipError::SizeMismatch { .. })));
        let stored = Raw { usize_: 3, ..raw("a", b"data") };
        assert!(matches!(rd(&build(&[stored], b"", false)), Err(ZipError::SizeMismatch { .. })));
        let mut garbled = deflated("a", &big);
        garbled.body = vec![0xff; garbled.body.len()];
        assert!(matches!(rd(&build(&[garbled], b"", false)), Err(ZipError::BadData { .. })));
        // a flipped data byte in a stored entry is caught by the CRC
        let mut z = build(&[raw("a", b"data")], b"", false);
        let at = z.windows(4).position(|w| w == b"data").unwrap();
        z[at] ^= 1;
        assert!(matches!(rd(&z), Err(ZipError::BadCrc { .. })));
    }

    #[test]
    fn truncation_and_bad_offsets_refused() {
        let z = build(&[raw("a", b"data"), raw("b", b"more")], b"", false);
        for cut in [1, 10, 22, 40, z.len() - 1] {
            assert!(rd(&z[..z.len() - cut]).is_err(), "cut {cut}");
        }
        // a directory entry offset past the end
        let mut z = build(&[raw("a", b"data")], b"", false);
        let cd = z.windows(4).position(|w| w == CENTRAL_SIG.to_le_bytes()).unwrap();
        z[cd + 42..cd + 46].copy_from_slice(&5000u32.to_le_bytes());
        assert!(rd(&z).is_err());
        // a size that runs into the directory
        let mut z = build(&[raw("a", b"data")], b"", false);
        z[cd + 20..cd + 24].copy_from_slice(&900u32.to_le_bytes());
        z[cd + 24..cd + 28].copy_from_slice(&900u32.to_le_bytes());
        assert_eq!(rd(&z), Err(ZipError::Truncated));
    }

    #[test]
    fn overlapping_entries_refused() {
        let mut z = build(&[raw("a", b"data"), raw("b", b"more")], b"", false);
        // point b's header at a's
        let cds: Vec<usize> = z
            .windows(4)
            .enumerate()
            .filter(|(_, w)| *w == CENTRAL_SIG.to_le_bytes())
            .map(|(i, _)| i)
            .collect();
        z[cds[1] + 42..cds[1] + 46].copy_from_slice(&0u32.to_le_bytes());
        assert!(matches!(rd(&z), Err(ZipError::Overlap { .. })));
    }

    #[test]
    fn too_many_entries_and_limits() {
        let mut w = ZipWriter::new();
        for i in 0..5 {
            w.add(&format!("f{i}"), b"x").unwrap();
        }
        let z = w.finish();
        let lim = Limits { max_entries: 4, ..Limits::DEFAULT };
        assert_eq!(read(&z, lim), Err(ZipError::TooMany));
        let lim = Limits { max_total: 4, ..Limits::DEFAULT };
        assert!(matches!(read(&z, lim), Err(ZipError::TooLarge { .. })));
        let lim = Limits { max_entry: 0, ..Limits::DEFAULT };
        assert!(matches!(read(&z, lim), Err(ZipError::TooLarge { .. })));
        assert_eq!(read(&z, Limits { max_entries: 5, ..Limits::DEFAULT }).unwrap().len(), 5);
    }

    #[test]
    fn zip_bomb_refused_before_it_grows() {
        let mut w = ZipWriter::new();
        w.add("bomb", &vec![0u8; 2 << 20]).unwrap();
        let z = w.finish();
        let lim = Limits { max_entry: 1 << 20, ..Limits::DEFAULT };
        assert!(matches!(read(&z, lim), Err(ZipError::TooLarge { .. })));
        // under the size limit but over the ratio: 2 MiB of zeros packs to about 2 KiB
        let lim = Limits { max_ratio: 10, ..Limits::DEFAULT };
        assert!(matches!(read(&z, lim), Err(ZipError::TooCompressed { .. })));
        let lim = Limits { max_ratio: 100_000, ..Limits::DEFAULT };
        assert_eq!(read(&z, lim).unwrap()[0].data.len(), 2 << 20);
        // a header that lies about the size: the inflater stops at the declared size
        let lie = Raw { usize_: 1000, ..deflated("lie", &vec![0u8; 1 << 20]) };
        assert!(matches!(rd(&build(&[lie], b"", false)), Err(ZipError::SizeMismatch { .. })));
    }

    #[test]
    fn data_descriptors_and_sizes_from_the_directory() {
        let big = b"stream ".repeat(300);
        let e = Raw { descriptor: true, ..deflated("streamed.txt", &big) };
        let z = build(
            &[e, Raw { descriptor: true, ..raw("plain.txt", b"abc") }, raw("after.txt", b"zz")],
            b"",
            false,
        );
        let v = rd(&z).unwrap();
        assert_eq!(names(&v), ["streamed.txt", "plain.txt", "after.txt"]);
        assert_eq!(v[0].data, big);
        assert_eq!(v[1].data, b"abc");
        assert_eq!(v[2].data, b"zz");
    }

    #[test]
    fn cp437_names() {
        // 0x81 ü, 0x84 ä, 0x94 ö (and 0x8e Ä): not UTF-8
        let e = Raw { name: vec![b'a', 0x81, 0x84, 0x94, 0x8e, b'.', b't'], flags: 0, ..raw("", b"x") };
        let z = build(&[e], b"", false);
        assert_eq!(names(&rd(&z).unwrap()), ["aüäöÄ.t"]);
        assert_eq!(cp437(&[0xe1, 0xfb, 0xff, 0xb0, 0x80]), "ß√\u{a0}░Ç");
        // UTF-8 bytes without the flag (macOS Archive Utility) are taken as UTF-8
        let e = Raw { name: "ünï.txt".as_bytes().to_vec(), flags: 0, ..raw("", b"x") };
        assert_eq!(names(&rd(&build(&[e], b"", false)).unwrap()), ["ünï.txt"]);
    }

    #[test]
    fn invalid_utf8_with_the_flag_refused() {
        let e = Raw { name: vec![b'a', 0xff, 0xfe], ..raw("", b"x") };
        assert!(matches!(rd(&build(&[e], b"", false)), Err(ZipError::UnsafeName { .. })));
    }

    #[test]
    fn trailing_comment() {
        let z = build(&[raw("a", b"1")], b"made by some tool", false);
        assert_eq!(rd(&z).unwrap()[0].data, b"1");
        // a comment that itself holds an end-record signature
        let mut c = Vec::new();
        c.extend_from_slice(&EOCD_SIG.to_le_bytes());
        c.extend_from_slice(&[0; 30]);
        let z = build(&[raw("a", b"1")], &c, false);
        assert_eq!(rd(&z).unwrap()[0].data, b"1");
        // junk after the archive that is not a comment
        let mut z = build(&[raw("a", b"1")], b"", false);
        z.extend_from_slice(b"junk");
        assert_eq!(rd(&z), Err(ZipError::NotZip));
    }

    #[test]
    fn zip64_archive() {
        let big = b"sixty-four ".repeat(100);
        let z = build(&[deflated("a.txt", &big), raw("b.txt", b"bee")], b"", true);
        let v = rd(&z).unwrap();
        assert_eq!(names(&v), ["a.txt", "b.txt"]);
        assert_eq!(v[0].data, big);
        assert_eq!(v[1].data, b"bee");
        // a damaged locator or a missing one
        let mut bad = z.clone();
        let loc = bad.windows(4).position(|w| w == LOCATOR64_SIG.to_le_bytes()).unwrap();
        bad[loc + 8..loc + 16].copy_from_slice(&3u64.to_le_bytes());
        assert!(rd(&bad).is_err());
        let mut gone = z.clone();
        gone[loc] = 0;
        assert!(rd(&gone).is_err());
    }

    #[test]
    fn writer_zip64_end_records_for_many_entries() {
        let mut w = ZipWriter::new();
        for i in 0..70_000 {
            w.add(&format!("f{i}"), b"").unwrap();
        }
        let z = w.finish();
        assert!(z.windows(4).any(|w| w == EOCD64_SIG.to_le_bytes()));
        let v = rd(&z).unwrap();
        assert_eq!(v.len(), 70_000);
        assert_eq!(v[69_999].name, "f69999");
        assert_eq!(rd(&ZipWriter::new().finish()).unwrap().len(), 0);
        // few entries: no Zip64 records
        let mut w = ZipWriter::new();
        w.add("a", b"1").unwrap();
        assert!(!w.finish().windows(4).any(|w| w == EOCD64_SIG.to_le_bytes()));
    }

    #[test]
    fn display_names_the_entry() {
        let e = ZipError::BadCrc { name: "settings/rookparcel.ini".into() };
        assert!(e.to_string().contains("settings/rookparcel.ini"));
        assert!(ZipError::Symlink { name: "x".into() }.to_string().contains("symbolic"));
    }

    // Fixtures made once with real tools, from a folder `pkg` holding a.txt ("hello\n"),
    // sub/b.txt, ünï.txt and rep.txt ("abc123 " x 400):
    //   zip -q -r -X infozip.zip pkg                          (Info-ZIP)
    //   ditto -c -k --norsrc --noextattr --noacl --keepParent pkg ditto.zip (Archive Utility's
    //   engine: UTF-8 names without the flag, data descriptors; without extended attributes,
    //   which macOS stamps with a per-machine provenance id)
    //   python3: zipfile.ZipFile(.., 'w', ZIP_DEFLATED).write(..) for python.zip, and the same
    //   on a non-seekable stream (data descriptors) for python-stream.zip
    fn fixture(name: &str) -> Vec<u8> {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/zip").join(name);
        std::fs::read(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
    }

    #[test]
    fn real_tools_fixtures() {
        let rep = "abc123 ".repeat(400);
        // macOS may spell the name decomposed (u + combining diaeresis)
        let uni = |n: &str| n == "pkg/ünï.txt" || n == "pkg/u\u{308}ni\u{308}.txt";
        for f in ["infozip.zip", "ditto.zip", "python.zip", "python-stream.zip"] {
            let v = rd(&fixture(f)).unwrap_or_else(|e| panic!("{f}: {e}"));
            let get = |n: &str| v.iter().find(|e| e.name == n).unwrap_or_else(|| panic!("{f}: no {n}"));
            assert_eq!(get("pkg/a.txt").data, b"hello\n", "{f}");
            assert_eq!(get("pkg/sub/b.txt").data, b"nested file\n", "{f}");
            assert_eq!(get("pkg/rep.txt").data, rep.as_bytes(), "{f}");
            let u = v.iter().find(|e| uni(&e.name)).unwrap_or_else(|| panic!("{f}: no unicode name"));
            assert_eq!(u.data, b"unicode name\n", "{f}");
            assert_eq!(v.len(), 4, "{f}");
        }
    }
}
