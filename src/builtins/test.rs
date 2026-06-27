use std::fs;

use crate::scripting::ShellState;

/// Evaluate a POSIX-style test command: `[ condition ]`.
///
/// Returns 0 for true and 1 for false. The first element of `args` is expected
/// to be the operator or left operand. For multi-word conditions, the standard
/// `[ operand operator operand ]` form is supported.
///
/// Supported operators:
/// - `-d path`: directory exists
/// - `-e path`: path exists
/// - `-f path`: regular file exists
/// - `-z string`: string length is zero
/// - `-n string`: string length is non-zero
/// - `s1 = s2`, `s1 != s2`: string equality/inequality
/// - `n1 -eq n2`, `n1 -ne n2`, `n1 -lt n2`, `n1 -le n2`, `n1 -gt n2`, `n1 -ge n2`:
///   integer comparisons
/// - `! expr`: negate the test result
/// - `a && b` (using `-a`) or `a || b` (using `-o`): combine two tests
/// - `s1`: true if string is non-empty
pub fn run(args: &[String], state: &ShellState) -> i32 {
    if let Some(result) = eval_test(args, state) {
        if result { 0 } else { 1 }
    } else {
        // Syntax error or unsupported test: treat as false.
        1
    }
}

fn eval_test(args: &[String], state: &ShellState) -> Option<bool> {
    if args.is_empty() {
        return Some(false);
    }

    // Handle negation: `! expr ...`
    if args[0] == "!" {
        let inner = eval_test(&args[1..], state)?;
        return Some(!inner);
    }

    // Binary operators: `a -o b` and `a -a b` (low-precedence, left-to-right).
    if let Some(pos) = find_top_level(&args, &["-o"]) {
        let left = eval_test(&args[..pos], state)?;
        let right = eval_test(&args[pos + 1..], state)?;
        return Some(left || right);
    }
    if let Some(pos) = find_top_level(&args, &["-a"]) {
        let left = eval_test(&args[..pos], state)?;
        let right = eval_test(&args[pos + 1..], state)?;
        return Some(left && right);
    }

    // Parentheses: `( expr )`
    if args[0] == "(" && args[args.len() - 1] == ")" {
        return eval_test(&args[1..args.len() - 1], state);
    }

    match args.len() {
        1 => {
            // Non-empty string test.
            Some(!args[0].is_empty())
        }
        2 => {
            match args[0].as_str() {
                "-d" => Some(fs::metadata(expand_path(&args[1], state)).map(|m| m.is_dir()).unwrap_or(false)),
                "-e" => Some(fs::metadata(expand_path(&args[1], state)).is_ok()),
                "-f" => Some(fs::metadata(expand_path(&args[1], state)).map(|m| m.is_file()).unwrap_or(false)),
                "-z" => Some(args[1].is_empty()),
                "-n" => Some(!args[1].is_empty()),
                _ => None,
            }
        }
        3 => {
            match args[1].as_str() {
                "=" => Some(args[0] == args[2]),
                "!=" => Some(args[0] != args[2]),
                "-eq" => int_cmp(&args[0], &args[2], |a, b| a == b),
                "-ne" => int_cmp(&args[0], &args[2], |a, b| a != b),
                "-lt" => int_cmp(&args[0], &args[2], |a, b| a < b),
                "-le" => int_cmp(&args[0], &args[2], |a, b| a <= b),
                "-gt" => int_cmp(&args[0], &args[2], |a, b| a > b),
                "-ge" => int_cmp(&args[0], &args[2], |a, b| a >= b),
                _ => None,
            }
        }
        _ => None,
    }
}

fn expand_path(arg: &str, state: &ShellState) -> String {
    crate::scripting::expand(arg, state)
}

fn int_cmp(a: &str, b: &str, cmp: impl Fn(i64, i64) -> bool) -> Option<bool> {
    let a = a.parse::<i64>().ok()?;
    let b = b.parse::<i64>().ok()?;
    Some(cmp(a, b))
}

/// Find the top-level position of one of the operators in `ops`.
/// Nested parentheses and brackets are ignored so that combined expressions
/// stay grouped correctly.
fn find_top_level(args: &[String], ops: &[&str]) -> Option<usize> {
    let mut depth = 0i32;
    for (i, arg) in args.iter().enumerate() {
        match arg.as_str() {
            "(" | "[" => depth += 1,
            ")" | "]" => depth -= 1,
            _ => {
                if depth == 0 && ops.contains(&arg.as_str()) {
                    return Some(i);
                }
            }
        }
    }
    None
}
