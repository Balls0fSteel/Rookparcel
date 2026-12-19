//! What an import found wrong ([`Report`]): errors refuse the backup, warnings are shown and
//! must be accepted. The text is meant to be copied as it is into a message or an AI chat:
//! each item names the file, the line and the line itself.

use std::fmt::Write;

/// One problem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// The file's path in the zip (`torrents/<key>.ini`), or `zip` for the archive itself.
    pub file: String,
    /// 1-based; 0 for the file as a whole.
    pub line: usize,
    /// The line as it is.
    pub text: String,
    /// What is wrong, in English (it describes the file format, for whoever fixes it).
    pub message: String,
}

impl Item {
    fn write(&self, out: &mut String) {
        let _ = match self.line {
            0 => writeln!(out, "- {}: {}", self.file, self.message),
            n => writeln!(out, "- {}, line {}: {}\n    {}", self.file, n, self.message, self.text),
        };
    }
}

/// The errors and warnings of an import.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub errors: Vec<Item>,
    pub warnings: Vec<Item>,
}

/// At most this many items of each kind are kept: a zip of 10,000 broken records says enough
/// with the first ones.
pub const MAX_ITEMS: usize = 200;

impl Report {
    pub fn error(&mut self, file: &str, line: usize, text: &str, message: &str) {
        push(&mut self.errors, file, line, text, message);
    }

    pub fn warning(&mut self, file: &str, line: usize, text: &str, message: &str) {
        push(&mut self.warnings, file, line, text, message);
    }

    pub fn is_ok(&self) -> bool {
        self.errors.is_empty()
    }

    pub fn is_clean(&self) -> bool {
        self.errors.is_empty() && self.warnings.is_empty()
    }

    /// The report as plain text: `intro` (the GUI's translated sentence above it), the errors,
    /// then the warnings, with headings in English so it reads the same wherever it is pasted.
    pub fn text(&self, intro: &str) -> String {
        let mut out = String::new();
        if !intro.is_empty() {
            out.push_str(intro);
            out.push_str("\n\n");
        }
        for (title, items) in [("Errors (the import stops)", &self.errors), ("Warnings", &self.warnings)] {
            if items.is_empty() {
                continue;
            }
            let _ = writeln!(out, "{title}:");
            for i in items {
                i.write(&mut out);
            }
            if items.len() >= MAX_ITEMS {
                let _ = writeln!(out, "- (only the first {MAX_ITEMS} are listed)");
            }
            out.push('\n');
        }
        out.trim_end().to_owned()
    }
}

fn push(items: &mut Vec<Item>, file: &str, line: usize, text: &str, message: &str) {
    if items.len() < MAX_ITEMS {
        items.push(Item { file: file.to_owned(), line, text: text.to_owned(), message: message.to_owned() });
    }
}
