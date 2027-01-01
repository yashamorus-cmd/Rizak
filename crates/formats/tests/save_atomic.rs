use rizak_formats::save_atomic;
use std::{fs, path::PathBuf};

fn dir(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("atomic").join(name);
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}
fn count(d: &PathBuf) -> usize {
    fs::read_dir(d).unwrap().count()
}

#[test]
fn creates_and_replaces() {
    let d = dir("replace");
    let f = d.join("Деталь їєґ.dxf");
    save_atomic(&f, b"long first text").unwrap();
    save_atomic(&f, b"second").unwrap();
    assert_eq!((fs::read(&f).unwrap(), count(&d)), (b"second".to_vec(), 1));
}

#[test]
fn errors_leave_everything_as_it_was() {
    let d = dir("errors");
    assert!(save_atomic(&d.join("немає/a.dxf"), b"x").unwrap_err().contains("Не вдалося зберегти"));
    assert!(save_atomic(&d, b"x").is_err());
    let f = d.join("a.dxf");
    fs::write(&f, "old").unwrap();
    let rights = fs::metadata(&f).unwrap().permissions();
    let mut locked = rights.clone();
    locked.set_readonly(true);
    fs::set_permissions(&f, locked).unwrap();
    assert!(save_atomic(&f, b"new").is_err());
    fs::set_permissions(&f, rights).unwrap();
    assert_eq!((fs::read(&f).unwrap(), count(&d)), (b"old".to_vec(), 1));
}

#[cfg(unix)]
#[test]
fn keeps_links_and_rights() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let d = dir("links");
    fs::create_dir(d.join("sub")).unwrap();
    let real = d.join("sub/real.dxf");
    fs::write(&real, "old").unwrap();
    fs::set_permissions(&real, fs::Permissions::from_mode(0o640)).unwrap();
    symlink("sub/real.dxf", d.join("one")).unwrap();
    symlink(d.join("one"), d.join("two")).unwrap();
    save_atomic(&d.join("two"), b"new").unwrap();
    assert!(d.join("one").is_symlink() && d.join("two").is_symlink());
    assert_eq!(fs::read(&real).unwrap(), b"new");
    assert_eq!(fs::metadata(&real).unwrap().permissions().mode() & 0o777, 0o640);
    // посилання на ще не створений файл і посилання саме на себе
    symlink("sub/later.dxf", d.join("later")).unwrap();
    save_atomic(&d.join("later"), b"x").unwrap();
    assert!(d.join("later").is_symlink() && d.join("sub/later.dxf").is_file());
    symlink("loop", d.join("loop")).unwrap();
    assert!(save_atomic(&d.join("loop"), b"x").is_err());
}

/// Так поводиться macOS: вибраний файл писати можна, а створити поруч тимчасовий — ні.
#[cfg(unix)]
#[test]
fn writes_where_neighbours_are_forbidden() {
    use std::os::unix::fs::PermissionsExt;
    let d = dir("forbidden");
    let f = d.join("a.dxf");
    fs::write(&f, "old and longer").unwrap();
    fs::set_permissions(&d, fs::Permissions::from_mode(0o555)).unwrap();
    let (saved, fresh) = (save_atomic(&f, b"new"), save_atomic(&d.join("b.dxf"), b"x"));
    fs::set_permissions(&d, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(saved.is_ok() && fresh.is_err(), "{saved:?} {fresh:?}");
    assert_eq!((fs::read(&f).unwrap(), count(&d)), (b"new".to_vec(), 1));
}

/// Диск «закінчується» посеред запису: обмеження розміру файла задає оболонка, пише окремий процес.
#[cfg(target_os = "linux")]
#[test]
fn full_disk_keeps_old_file() {
    let d = dir("full");
    let f = d.join("a.dxf");
    if let Some(f) = std::env::var_os("RIZAK_FULL_DISK") {
        assert!(save_atomic(f.as_ref(), &vec![b'x'; 1 << 20]).is_err());
        return;
    }
    let d = dir("full-child");
    let f = d.join(f.file_name().unwrap());
    fs::write(&f, "old").unwrap();
    let script = "trap '' XFSZ; ulimit -f 8; exec \"$0\" --exact full_disk_keeps_old_file >/dev/null 2>&1";
    let ok = std::process::Command::new("sh").args(["-c", script]).arg(std::env::current_exe().unwrap()).env("RIZAK_FULL_DISK", &f).status().unwrap();
    assert!(ok.success());
    assert_eq!((fs::read(&f).unwrap(), count(&d)), (b"old".to_vec(), 1));
}
