use std::fs::{metadata, read_dir, Metadata};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::scripting::ShellState;

pub fn run(args: &[String], _state: &mut ShellState) -> i32 {
    let mut show_all = false;
    let mut long = false;
    let mut classify = false;
    let mut targets: Vec<String> = Vec::new();

    for arg in args {
        if arg.starts_with('-') && arg.len() > 1 {
            for ch in arg.chars().skip(1) {
                match ch {
                    'a' => show_all = true,
                    'l' => long = true,
                    'F' => classify = true,
                    _ => {}
                }
            }
        } else {
            targets.push(arg.clone());
        }
    }

    if targets.is_empty() {
        targets.push(".".to_string());
    }

    let target_count = targets.len();
    let mut status = 0;
    for target in &targets {
        let path = Path::new(target);
        if target_count > 1 {
            println!("{}:", target);
        }
        if path.is_dir() {
            match list_dir(path, show_all, long, classify) {
                Ok(_) => {}
                Err(e) => {
                    eprintln!("0-shell: ls: {}: {}", target, e);
                    status = 1;
                }
            }
        } else {
            match metadata(path) {
                Ok(meta) => {
                    if long {
                        print_long_entry(path, &meta, path.file_name().unwrap_or(path.as_os_str()));
                    } else {
                        print_name(path, &meta, classify);
                    }
                }
                Err(e) => {
                    eprintln!("0-shell: ls: {}: {}", target, e);
                    status = 1;
                }
            }
        }
        if target_count > 1 {
            println!();
        }
    }
    status
}

fn list_dir(path: &Path, show_all: bool, long: bool, classify: bool) -> std::io::Result<()> {
    let mut entries: Vec<_> = read_dir(path)?.filter_map(|e| e.ok()).collect();
    entries.sort_by(|a, b| a.file_name().cmp(&b.file_name()));

    if long {
        let total: u64 = entries
            .iter()
            .filter(|e| show_all || !is_hidden(&e.file_name()))
            .filter_map(|e| e.metadata().ok().map(|m| m.blocks()))
            .sum();
        println!("total {}", total / 2);
    }

    for entry in entries {
        let name = entry.file_name();
        if !show_all && is_hidden(&name) {
            continue;
        }
        let meta = entry.metadata()?;
        if long {
            print_long_entry(path, &meta, &name);
        } else {
            print_name(&entry.path(), &meta, classify);
        }
    }
    Ok(())
}

fn is_hidden(name: &std::ffi::OsStr) -> bool {
    name.to_string_lossy().starts_with('.')
}

fn print_name(path: &Path, meta: &Metadata, classify: bool) {
    let suffix = if classify {
        if meta.is_dir() {
            "/"
        } else if meta.is_symlink() {
            "@"
        } else if is_executable(meta) {
            "*"
        } else {
            ""
        }
    } else {
        ""
    };
    println!("{}{}", path.file_name().unwrap_or(path.as_os_str()).to_string_lossy(), suffix);
}

fn print_long_entry(_path: &Path, meta: &Metadata, name: &std::ffi::OsStr) {
    let mode = meta.permissions().mode();
    let perms = format_permissions(mode);
    let nlink = meta.nlink();
    let uid = meta.uid();
    let gid = meta.gid();
    let size = meta.size();
    let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
    let datetime = format_time(modified);

    println!(
        "{} {:>3} {:>5} {:>5} {:>8} {} {}",
        perms, nlink, uid, gid, size, datetime, name.to_string_lossy()
    );
}

fn format_permissions(mode: u32) -> String {
    let file_type = if (mode & 0o040000) != 0 {
        'd'
    } else if (mode & 0o120000) != 0 {
        'l'
    } else {
        '-'
    };
    let mut s = String::with_capacity(10);
    s.push(file_type);
    s.push(if (mode & 0o400) != 0 { 'r' } else { '-' });
    s.push(if (mode & 0o200) != 0 { 'w' } else { '-' });
    s.push(if (mode & 0o100) != 0 { 'x' } else { '-' });
    s.push(if (mode & 0o040) != 0 { 'r' } else { '-' });
    s.push(if (mode & 0o020) != 0 { 'w' } else { '-' });
    s.push(if (mode & 0o010) != 0 { 'x' } else { '-' });
    s.push(if (mode & 0o004) != 0 { 'r' } else { '-' });
    s.push(if (mode & 0o002) != 0 { 'w' } else { '-' });
    s.push(if (mode & 0o001) != 0 { 'x' } else { '-' });
    s
}

fn is_executable(meta: &Metadata) -> bool {
    let mode = meta.permissions().mode();
    (mode & 0o111) != 0
}

fn format_time(time: SystemTime) -> String {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let secs = since.as_secs() as i64;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;

    let dt = chrono::DateTime::from_timestamp(secs, 0)
        .unwrap_or_else(|| chrono::DateTime::UNIX_EPOCH);

    if (now - secs).abs() > 6 * 30 * 24 * 60 * 60 {
        format!("{} {:>5}", dt.format("%b %e"), dt.format("%Y"))
    } else {
        format!("{} {:>5}", dt.format("%b %e"), dt.format("%H:%M"))
    }
}
