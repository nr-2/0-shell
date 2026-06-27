use std::fs;
use std::io::{self, Read, Write};

use crate::scripting::ShellState;

pub fn run(args: &[String], _state: &mut ShellState) -> i32 {
    if args.is_empty() {
        let mut stdin = io::stdin();
        let mut stdout = io::stdout();
        let mut buffer = [0u8; 4096];
        loop {
            match stdin.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => {
                    if stdout.write_all(&buffer[..n]).is_err() {
                        return 1;
                    }
                }
                Err(e) => {
                    eprintln!("0-shell: cat: {}", e);
                    return 1;
                }
            }
        }
        return 0;
    }

    let mut status = 0;
    for arg in args {
        match fs::read_to_string(arg) {
            Ok(content) => print!("{}", content),
            Err(e) => {
                eprintln!("0-shell: cat: {}: {}", arg, e);
                status = 1;
            }
        }
    }
    status
}
