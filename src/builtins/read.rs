use std::io::{self, BufRead, Write};

use crate::scripting::ShellState;

pub fn run(args: &[String], state: &mut ShellState) -> i32 {
    let var_name = args.first().map_or("REPLY", String::as_str);

    print!("");
    io::stdout().flush().ok();

    let mut line = String::new();
    match io::stdin().lock().read_line(&mut line) {
        Ok(0) => {
            state.set_var(var_name, "");
            1
        }
        Ok(_) => {
            if line.ends_with('\n') {
                line.pop();
                if line.ends_with('\r') {
                    line.pop();
                }
            }
            state.set_var(var_name, &line);
            0
        }
        Err(e) => {
            eprintln!("0-shell: read: {}", e);
            1
        }
    }
}
