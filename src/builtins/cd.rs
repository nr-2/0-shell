use std::env;
use std::path::PathBuf;

use crate::scripting::ShellState;

pub fn run(args: &[String], _state: &mut ShellState) -> i32 {
    let target = if args.is_empty() {
        match env::var("HOME") {
            Ok(home) => PathBuf::from(home),
            Err(_) => {
                eprintln!("0-shell: cd: HOME not set");
                return 1;
            }
        }
    } else if args[0] == "-" {
        match env::var("OLDPWD") {
            Ok(old) => PathBuf::from(old),
            Err(_) => {
                eprintln!("0-shell: cd: OLDPWD not set");
                return 1;
            }
        }
    } else {
        let current = env::current_dir().unwrap_or_default();
        current.join(&args[0])
    };

    let old = env::current_dir().unwrap_or_default();
    match env::set_current_dir(&target) {
        Ok(_) => {
            unsafe {
                env::set_var("OLDPWD", old);
                if let Ok(abs) = env::current_dir() {
                    env::set_var("PWD", abs);
                }
            }
            0
        }
        Err(e) => {
            eprintln!("0-shell: cd: {}: {}", target.display(), e);
            1
        }
    }
}
