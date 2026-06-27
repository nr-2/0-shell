use std::fs;

use crate::scripting::ShellState;

pub fn run(args: &[String], _state: &mut ShellState) -> i32 {
    if args.is_empty() {
        eprintln!("0-shell: mkdir: missing operand");
        return 1;
    }

    let mut status = 0;
    for arg in args {
        match fs::create_dir(arg) {
            Ok(_) => {}
            Err(e) => {
                eprintln!("0-shell: mkdir: {}: {}", arg, e);
                status = 1;
            }
        }
    }
    status
}
