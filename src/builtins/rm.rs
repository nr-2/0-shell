use std::fs;

use crate::scripting::ShellState;

pub fn run(args: &[String], _state: &mut ShellState) -> i32 {
    if args.is_empty() {
        eprintln!("0-shell: rm: missing operand");
        return 1;
    }

    let mut recursive = false;
    let mut targets = Vec::new();

    for arg in args {
        if arg == "-r" || arg == "-R" {
            recursive = true;
        } else {
            targets.push(arg);
        }
    }

    let mut status = 0;
    for target in targets {
        let path = std::path::Path::new(target);
        if path.is_dir() {
            if recursive {
                match fs::remove_dir_all(path) {
                    Ok(_) => {}
                    Err(e) => {
                        eprintln!("0-shell: rm: {}: {}", target, e);
                        status = 1;
                    }
                }
            } else {
                eprintln!("0-shell: rm: {}: is a directory", target);
                status = 1;
            }
        } else {
            match fs::remove_file(path) {
                Ok(_) => {}
                Err(e) => {
                    eprintln!("0-shell: rm: {}: {}", target, e);
                    status = 1;
                }
            }
        }
    }
    status
}
