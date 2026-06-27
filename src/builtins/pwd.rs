use std::env;

use crate::scripting::ShellState;

pub fn run(_args: &[String], _state: &mut ShellState) -> i32 {
    match env::current_dir() {
        Ok(path) => {
            println!("{}", path.display());
            0
        }
        Err(e) => {
            eprintln!("0-shell: pwd: {}", e);
            1
        }
    }
}
