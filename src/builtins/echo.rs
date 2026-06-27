use crate::scripting::ShellState;

pub fn run(args: &[String], _state: &mut ShellState) -> i32 {
    let mut newline = true;
    let mut start = 0;

    if let Some(first) = args.first() {
        if first == "-n" {
            newline = false;
            start = 1;
        }
    }

    let output: Vec<String> = args[start..]
        .iter()
        .map(|arg| unquote(arg))
        .collect();

    print!("{}", output.join(" "));
    if newline {
        println!();
    }
    0
}

fn unquote(s: &str) -> String {
    if s.len() >= 2 {
        let bytes = s.as_bytes();
        if (bytes[0] == b'"' && bytes[bytes.len() - 1] == b'"')
            || (bytes[0] == b'\'' && bytes[bytes.len() - 1] == b'\'')
        {
            return s[1..s.len() - 1].to_string();
        }
    }
    s.to_string()
}
