//! Opt-in exchange of real zip files between three machines. See tools/gui-drive/README.md.

use std::env::consts::OS;
use std::fs;

use super::*;
use crate::app::{Os, dirs_for};

const SYSTEMS: [(&str, Gui, &str); 3] = [
    ("windows", Gui::Win32, r"C:\Média"),
    ("linux", Gui::Gtk, "/data/Média"),
    ("macos", Gui::Mac, "/Volumes/Média"),
];

fn exchange_dir() -> PathBuf {
    let dir = PathBuf::from(std::env::var_os("ROOKPARCEL_EXCHANGE").expect("set ROOKPARCEL_EXCHANGE"));
    assert!(dir.is_absolute() && dir.is_dir(), "use an absolute scratch directory");
    dir
}

fn native_layout(home: &Path) -> Layout {
    fs::create_dir(home).unwrap();
    let gui = SYSTEMS.iter().find(|s| s.0 == OS).expect("unsupported system").1;
    let name = Some("exchange".to_owned());
    if gui == Gui::Win32 {
        return Layout::win32(home.join("profiles/exchange"), None, name);
    }
    let dirs = dirs_for(gui.id(), Os::current(), name.as_deref(), None, |key| {
        (key == "HOME").then(|| home.as_os_str().to_owned())
    });
    Layout::from_dirs(gui, &dirs, None, name)
}

#[test]
#[ignore = "export on each OS, then copy the zips to the other two"]
fn export_archive() {
    let dir = exchange_dir();
    let layout = native_layout(&dir.join("source"));
    let root = Path::new(SYSTEMS.iter().find(|s| s.0 == OS).unwrap().2);
    profile_in(
        &layout.settings,
        &layout.library,
        root.join("tv").to_str().unwrap(),
        root.join("new").to_str().unwrap(),
    );
    let zip = export::to_zip(&export_layout(&layout, false)).unwrap();
    let files = files_of(&zip);
    for key in ["lt.proxy_password", "webui.password", "ui.lock_pin", "user:pass"] {
        assert!(!text_of(&files, SETTINGS).contains(key));
    }
    assert!(!text_of(&files, "settings/remote/nas_8080/rookparcel.ini").contains("webui.password"));
    let mut file = fs::File::create_new(dir.join(format!("{OS}.zip"))).unwrap();
    std::io::Write::write_all(&mut file, &zip).unwrap();
}

#[test]
#[ignore = "needs both foreign archives in ROOKPARCEL_EXCHANGE"]
fn import_archives() {
    let dir = exchange_dir();
    for (os, gui, root) in SYSTEMS {
        if os == OS {
            continue;
        }
        let zip = fs::read(dir.join(format!("{os}.zip"))).unwrap();
        let (mut b, report) = from_zip(&zip).unwrap();
        // A mixed-version run also warns when reading a newer app's archive.
        let mut expected = Vec::new();
        if manifest::newer(&b.manifest.app, rookparcel_core::VERSION) {
            expected.push("made by Rookparcel ");
        }
        expected.push("exported without passwords and keys");
        assert_eq!(report.warnings.len(), expected.len(), "{}", report.text(""));
        for (warning, prefix) in report.warnings.iter().zip(expected) {
            assert_eq!(warning.file, MANIFEST);
            assert!(warning.message.starts_with(prefix), "{}", report.text(""));
        }
        assert_eq!(b.manifest.os, os);
        assert_eq!(b.manifest.gui, Some(gui));
        assert_eq!(b.manifest.profile, "exchange");
        assert!(!b.manifest.secrets);
        assert_eq!(b.torrents.len(), 2);
        assert!(b.torrents.iter().any(|t| t.name() == "show" && t.record.is_complete()));
        let roots = paths::roots(&b, cfg!(windows));
        assert_eq!(roots.len(), 1);
        assert_eq!(roots[0].from, root);
        assert_eq!(roots[0].foreign, (os == "windows") != cfg!(windows));
        let home = dir.join(format!("from-{os}"));
        let layout = native_layout(&home);
        let dest = home.join("media");
        paths::apply(&mut b, &[(root.to_owned(), dest.to_str().unwrap().to_owned())], cfg!(windows));
        restore::into_new_profile(&b, &layout).unwrap();
        let restored = export_layout(&layout, false);
        assert_eq!(restored.setting("dir.download"), dest.join("tv").to_str());
        assert_eq!(restored.files, b.files);
        assert_eq!(restored.torrents.len(), 2);
        for (name, folder, key, value) in [("show", "tv", "label", "TV"), ("other", "new", "tags", "x,y")] {
            let t = restored.torrents.iter().find(|t| t.name() == name).unwrap();
            assert_eq!(t.prefs, [(key.to_owned(), value.to_owned())]);
            assert_eq!(t.record.save_path(), dest.join(folder).to_str().unwrap());
            assert_eq!(t.info.is_some(), name == "show");
            assert!(!t.record.is_complete());
        }
        println!("{os} ({}) -> {OS} ({}) passed", b.manifest.app, rookparcel_core::VERSION);
    }
}
