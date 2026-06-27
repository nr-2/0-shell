use std::fs;
use std::path::Path;

use crate::scripting::ShellState;

pub fn run(args: &[String], _state: &mut ShellState) -> i32 {
    if args.len() < 2 {
        eprintln!("0-shell: mv: missing operand");
        return 1;
    }

    let dest = Path::new(&args[args.len() - 1]);
    let dest_is_dir = dest.is_dir();

    let mut status = 0;
    for i in 0..args.len() - 1 {
        let src = Path::new(&args[i]);
        let target = if dest_is_dir {
            dest.join(src.file_name().unwrap_or(src.as_os_str()))
        } else {
            dest.to_path_buf()
        };

        if let Err(e) = fs::rename(src, &target) {
            if e.raw_os_error() == Some(libc::EXDEV) {
                if fs::copy(src, &target).is_ok() {
                    let _ = fs::remove_file(src);
                } else {
                    eprintln!("0-shell: mv: {} -> {}: {}", src.display(), target.display(), e);
                    status = 1;
                }
            } else {
                eprintln!("0-shell: mv: {} -> {}: {}", src.display(), target.display(), e);
                status = 1;
            }
        }
    }
    status
}
