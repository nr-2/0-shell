use std::collections::HashMap;

use crate::lexer;
use crate::parser;
use crate::process;

/// Shell state holds the environment variables, the last exit status, the
/// current working directory, and defined shell functions. It is the source of
/// truth for variable expansion, path resolution, and function execution.
#[derive(Debug, Clone)]
pub struct ShellState {
    variables: HashMap<String, String>,
    functions: HashMap<String, Vec<crate::parser::Statement>>,
    last_status: i32,
    current_dir: String,
}

impl ShellState {
    /// Create a fresh shell state, seeding it from the OS environment and the
    /// current working directory.
    pub fn new() -> Self {
        let mut variables = HashMap::new();
        for (key, value) in std::env::vars() {
            variables.insert(key, value);
        }
        let current_dir = std::env::current_dir()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| String::from("."));
        ShellState {
            variables,
            functions: HashMap::new(),
            last_status: 0,
            current_dir,
        }
    }

    /// Set a shell variable.
    pub fn set_var(&mut self, name: &str, value: &str) {
        self.variables.insert(name.to_string(), value.to_string());
    }

    /// Export a variable to the real process environment.
    pub fn set_env(&mut self, name: &str, value: &str) {
        self.set_var(name, value);
        unsafe {
            std::env::set_var(name, value);
        }
    }

    /// Get a shell variable, returning an empty string when it is not set.
    pub fn get_var(&self, name: &str) -> String {
        self.variables
            .get(name)
            .cloned()
            .unwrap_or_else(String::new)
    }

    /// Define a shell function.
    pub fn define_function(&mut self, name: &str, body: Vec<crate::parser::Statement>) {
        self.functions.insert(name.to_string(), body);
    }

    /// Look up a shell function definition.
    pub fn get_function(&self, name: &str) -> Option<Vec<crate::parser::Statement>> {
        self.functions.get(name).cloned()
    }

    /// Update the last command exit status.
    pub fn set_last_status(&mut self, status: i32) {
        self.last_status = status;
    }

    /// Get the last command exit status.
    pub fn last_status(&self) -> i32 {
        self.last_status
    }

    /// Update the current working directory.
    pub fn set_current_dir(&mut self, path: &str) {
        self.current_dir = path.to_string();
    }

    /// Get the current working directory.
    pub fn current_dir(&self) -> &str {
        &self.current_dir
    }
}

impl Default for ShellState {
    fn default() -> Self {
        Self::new()
    }
}

/// Expand `$VAR`, `${VAR}`, `$?`, `$$`, and `$(cmd)` inside a string.
///
/// The implementation treats single-quoted sections as literal and expands
/// double-quoted sections and unquoted sections. `$(cmd)` is left as a TODO
/// stub because command substitution requires command execution.
///
/// Supported special parameters:
/// - `$?` -> last exit status
/// - `$$` -> current process id
pub fn expand(input: &str, state: &ShellState) -> String {
    let mut result = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        match ch {
            '\'' => {
                // Single-quoted: literal until next single quote.
                result.push('\'');
                while let Some(inner) = chars.next() {
                    result.push(inner);
                    if inner == '\'' {
                        break;
                    }
                }
            }
            '"' => {
                // Double-quoted: expand parameters inside.
                result.push('"');
                while let Some(inner) = chars.next() {
                    if inner == '"' {
                        result.push('"');
                        break;
                    }
                    if inner == '$' {
                        expand_parameter(&mut chars, &mut result, state);
                    } else if inner == '\\' {
                        // In double quotes only a few characters are escaped.
                        if let Some(next) = chars.next() {
                            match next {
                                '$' | '`' | '"' | '\\' | '\n' => result.push(next),
                                _ => {
                                    result.push('\\');
                                    result.push(next);
                                }
                            }
                        }
                    } else {
                        result.push(inner);
                    }
                }
            }
            '$' => {
                expand_parameter(&mut chars, &mut result, state);
            }
            _ => {
                result.push(ch);
            }
        }
    }

    result
}

/// Expand a parameter that starts immediately after a `$`.
/// The leading `$` has already been consumed by the caller.
fn expand_parameter(chars: &mut std::iter::Peekable<std::str::Chars>, result: &mut String, state: &ShellState) {
    match chars.peek() {
        Some('{') => {
            chars.next(); // consume '{'
            let mut name = String::new();
            let mut closed = false;
            while let Some(inner) = chars.next() {
                if inner == '}' {
                    closed = true;
                    break;
                }
                name.push(inner);
            }
            if closed {
                result.push_str(&expand_named_param(&name, state));
            } else {
                // Unclosed brace: keep the literal text.
                result.push_str("${");
                result.push_str(&name);
            }
        }
        Some('(') => {
            chars.next(); // consume '('
            let mut command = String::new();
            let mut depth = 1i32;
            let mut closed = false;
            while let Some(inner) = chars.next() {
                if inner == '(' {
                    depth += 1;
                } else if inner == ')' {
                    depth -= 1;
                    if depth == 0 {
                        closed = true;
                        break;
                    }
                }
                command.push(inner);
            }
            if closed {
                result.push_str(&expand_command_substitution(&command, state));
            } else {
                // Unclosed substitution: keep literal text.
                result.push_str("$(");
                result.push_str(&command);
            }
        }
        Some(_) => {
            let mut name = String::new();
            while let Some(&inner) = chars.peek() {
                if inner.is_alphanumeric() || inner == '_' || inner == '?' || inner == '$' {
                    name.push(inner);
                    chars.next();
                } else {
                    break;
                }
            }
            result.push_str(&expand_named_param(&name, state));
        }
        None => {
            // Trailing `$`.
            result.push('$');
        }
    }
}

/// Expand a named or special parameter name.
fn expand_named_param(name: &str, state: &ShellState) -> String {
    match name {
        "?" => state.last_status().to_string(),
        "$" => std::process::id().to_string(),
        "" => String::from("$"),
        _ => state.get_var(name),
    }
}

/// Command substitution.
///
/// Executes the command inside `$(...)` in a subshell, captures its stdout,
/// and returns it as a string with trailing whitespace removed. The command is
/// first expanded for shell variables, then tokenized and parsed as a simple
/// command.
fn expand_command_substitution(command: &str, state: &ShellState) -> String {
    let expanded = expand(command, state);
    let tokens = lexer::tokenize(&expanded);
    let statements = parser::parse(&tokens);

    let mut output = String::new();
    for stmt in statements {
        match stmt {
            parser::Statement::Simple(cmd) => {
                let (_, text) = process::run_captured(&cmd.name, &cmd.args);
                output.push_str(text.trim_end());
            }
            _ => {}
        }
    }
    output
}

/// Evaluate an arithmetic expression and return the result.
///
/// This is a simple integer-only evaluator supporting variables, assignment,
/// comparisons, increment/decrement, and basic arithmetic operators. It is used
/// for C-style `for ((...))` loops.
///
/// The expression is evaluated against the current shell state. Any variable
/// assignments made during evaluation are written back to `state`.
pub fn eval_arithmetic(expr: &str, state: &mut ShellState) -> i64 {
    let tokens = tokenize_arithmetic(expr);
    match parse_and_eval_arithmetic(&tokens, state) {
        Ok(value) => value,
        Err(_) => 0,
    }
}

/// Tokenize an arithmetic expression into a list of tokens.
fn tokenize_arithmetic(expr: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut chars = expr.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch.is_whitespace() {
            continue;
        }

        if ch.is_alphanumeric() || ch == '_' {
            let mut name = String::new();
            name.push(ch);
            while let Some(&next) = chars.peek() {
                if next.is_alphanumeric() || next == '_' {
                    name.push(next);
                    chars.next();
                } else {
                    break;
                }
            }
            tokens.push(name);
            continue;
        }

        if ch.is_ascii_digit() {
            let mut number = String::new();
            number.push(ch);
            while let Some(&next) = chars.peek() {
                if next.is_ascii_digit() {
                    number.push(next);
                    chars.next();
                } else {
                    break;
                }
            }
            tokens.push(number);
            continue;
        }

        match ch {
            '+' | '-' | '*' | '/' | '%' | '(' | ')' | '=' | '!' | '<' | '>' => {
                let mut op = String::new();
                op.push(ch);
                if let Some(&next) = chars.peek() {
                    if (ch == '+' && next == '+')
                        || (ch == '-' && next == '-')
                        || (ch == '=' && next == '=')
                        || (ch == '!' && next == '=')
                        || (ch == '<' && next == '=')
                        || (ch == '>' && next == '=')
                    {
                        op.push(next);
                        chars.next();
                    }
                }
                tokens.push(op);
            }
            _ => {}
        }
    }

    tokens
}

/// Parse and evaluate arithmetic tokens using a simple recursive-descent parser.
fn parse_and_eval_arithmetic(tokens: &[String], state: &mut ShellState) -> Result<i64, ()> {
    let mut index = 0usize;
    eval_assignment(tokens, &mut index, state)
}

fn eval_assignment(tokens: &[String], index: &mut usize, state: &mut ShellState) -> Result<i64, ()> {
    if *index + 1 < tokens.len() && tokens[*index + 1] == "=" {
        let name = tokens[*index].clone();
        *index += 2;
        let value = eval_or(tokens, index, state)?;
        state.set_var(&name, &value.to_string());
        return Ok(value);
    }
    eval_or(tokens, index, state)
}

fn eval_or(tokens: &[String], index: &mut usize, state: &mut ShellState) -> Result<i64, ()> {
    let mut value = eval_and(tokens, index, state)?;
    while *index < tokens.len() && tokens[*index] == "||" {
        *index += 1;
        let rhs = eval_and(tokens, index, state)?;
        value = if value != 0 || rhs != 0 { 1 } else { 0 };
    }
    Ok(value)
}

fn eval_and(tokens: &[String], index: &mut usize, state: &mut ShellState) -> Result<i64, ()> {
    let mut value = eval_equality(tokens, index, state)?;
    while *index < tokens.len() && tokens[*index] == "&&" {
        *index += 1;
        let rhs = eval_equality(tokens, index, state)?;
        value = if value != 0 && rhs != 0 { 1 } else { 0 };
    }
    Ok(value)
}

fn eval_equality(tokens: &[String], index: &mut usize, state: &mut ShellState) -> Result<i64, ()> {
    let mut value = eval_relational(tokens, index, state)?;
    while *index < tokens.len() {
        match tokens[*index].as_str() {
            "==" => {
                *index += 1;
                let rhs = eval_relational(tokens, index, state)?;
                value = if value == rhs { 1 } else { 0 };
            }
            "!=" => {
                *index += 1;
                let rhs = eval_relational(tokens, index, state)?;
                value = if value != rhs { 1 } else { 0 };
            }
            _ => break,
        }
    }
    Ok(value)
}

fn eval_relational(tokens: &[String], index: &mut usize, state: &mut ShellState) -> Result<i64, ()> {
    let mut value = eval_additive(tokens, index, state)?;
    while *index < tokens.len() {
        match tokens[*index].as_str() {
            "<" => {
                *index += 1;
                let rhs = eval_additive(tokens, index, state)?;
                value = if value < rhs { 1 } else { 0 };
            }
            "<=" => {
                *index += 1;
                let rhs = eval_additive(tokens, index, state)?;
                value = if value <= rhs { 1 } else { 0 };
            }
            ">" => {
                *index += 1;
                let rhs = eval_additive(tokens, index, state)?;
                value = if value > rhs { 1 } else { 0 };
            }
            ">=" => {
                *index += 1;
                let rhs = eval_additive(tokens, index, state)?;
                value = if value >= rhs { 1 } else { 0 };
            }
            _ => break,
        }
    }
    Ok(value)
}

fn eval_additive(tokens: &[String], index: &mut usize, state: &mut ShellState) -> Result<i64, ()> {
    let mut value = eval_multiplicative(tokens, index, state)?;
    while *index < tokens.len() {
        match tokens[*index].as_str() {
            "+" => {
                *index += 1;
                let rhs = eval_multiplicative(tokens, index, state)?;
                value += rhs;
            }
            "-" => {
                *index += 1;
                let rhs = eval_multiplicative(tokens, index, state)?;
                value -= rhs;
            }
            _ => break,
        }
    }
    Ok(value)
}

fn eval_multiplicative(tokens: &[String], index: &mut usize, state: &mut ShellState) -> Result<i64, ()> {
    let mut value = eval_unary(tokens, index, state)?;
    while *index < tokens.len() {
        match tokens[*index].as_str() {
            "*" => {
                *index += 1;
                let rhs = eval_unary(tokens, index, state)?;
                value *= rhs;
            }
            "/" => {
                *index += 1;
                let rhs = eval_unary(tokens, index, state)?;
                value /= rhs;
            }
            "%" => {
                *index += 1;
                let rhs = eval_unary(tokens, index, state)?;
                value %= rhs;
            }
            _ => break,
        }
    }
    Ok(value)
}

fn eval_unary(tokens: &[String], index: &mut usize, state: &mut ShellState) -> Result<i64, ()> {
    if *index < tokens.len() {
        match tokens[*index].as_str() {
            "++" => {
                *index += 1;
                let name = expect_name(tokens, index)?;
                let value = get_var_value(&name, state) + 1;
                state.set_var(&name, &value.to_string());
                return Ok(value);
            }
            "--" => {
                *index += 1;
                let name = expect_name(tokens, index)?;
                let value = get_var_value(&name, state) - 1;
                state.set_var(&name, &value.to_string());
                return Ok(value);
            }
            "-" => {
                *index += 1;
                let value = eval_unary(tokens, index, state)?;
                return Ok(-value);
            }
            "+" => {
                *index += 1;
                return eval_unary(tokens, index, state);
            }
            _ => {}
        }
    }
    eval_postfix(tokens, index, state)
}

fn eval_postfix(tokens: &[String], index: &mut usize, state: &mut ShellState) -> Result<i64, ()> {
    let value = eval_primary(tokens, index, state)?;
    if *index < tokens.len() {
        match tokens[*index].as_str() {
            "++" => {
                *index += 1;
                if let Some(name) = last_name(tokens, *index - 1) {
                    let new_value = value + 1;
                    state.set_var(&name, &new_value.to_string());
                }
                return Ok(value);
            }
            "--" => {
                *index += 1;
                if let Some(name) = last_name(tokens, *index - 1) {
                    let new_value = value - 1;
                    state.set_var(&name, &new_value.to_string());
                }
                return Ok(value);
            }
            _ => {}
        }
    }
    Ok(value)
}

fn eval_primary(tokens: &[String], index: &mut usize, state: &mut ShellState) -> Result<i64, ()> {
    if *index >= tokens.len() {
        return Err(());
    }

    let token = tokens[*index].clone();
    *index += 1;

    if token == "(" {
        let value = eval_or(tokens, index, state)?;
        if *index < tokens.len() && tokens[*index] == ")" {
            *index += 1;
            return Ok(value);
        }
        return Err(());
    }

    if token.parse::<i64>().is_ok() {
        return token.parse::<i64>().map_err(|_| ());
    }

    if is_valid_name(&token) {
        return Ok(get_var_value(&token, state));
    }

    Err(())
}

fn expect_name(tokens: &[String], index: &mut usize) -> Result<String, ()> {
    if *index >= tokens.len() {
        return Err(());
    }
    let name = tokens[*index].clone();
    if !is_valid_name(&name) {
        return Err(());
    }
    *index += 1;
    Ok(name)
}

fn last_name(tokens: &[String], before: usize) -> Option<String> {
    if before > 0 {
        let name = &tokens[before - 1];
        if is_valid_name(name) {
            return Some(name.clone());
        }
    }
    None
}

fn is_valid_name(name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    let mut chars = name.chars();
    let first = chars.next().unwrap();
    if !first.is_alphabetic() && first != '_' {
        return false;
    }
    chars.all(|c| c.is_alphanumeric() || c == '_')
}

fn get_var_value(name: &str, state: &ShellState) -> i64 {
    state.get_var(name).parse::<i64>().unwrap_or(0)
}

/// Resolve a path against the current directory in `ShellState`.
///
/// If the path is already absolute it is returned unchanged. Relative paths are
/// joined with the state's current directory, then normalized by collapsing
/// `.` and trailing `..` segments. This is a lightweight helper useful for
/// builtins and command lookup.
///
/// Note: This does not consult the filesystem, so it will not resolve symbolic
/// links; it is intended for logical path resolution only.
pub fn resolve_path(input: &str, state: &ShellState) -> String {
    let path = std::path::Path::new(input);
    if path.is_absolute() {
        return normalize_path(input);
    }

    let base = std::path::Path::new(state.current_dir());
    let combined = base.join(path);
    normalize_path(&combined.to_string_lossy())
}

/// Collapse `.` and trailing `..` segments in a path string.
fn normalize_path(input: &str) -> String {
    let parts: Vec<&str> = input.split('/').collect();
    let mut stack: Vec<&str> = Vec::new();
    let mut leading_empty = false;

    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() {
            if i == 0 {
                leading_empty = true;
            }
            continue;
        }
        if *part == "." {
            continue;
        }
        if *part == ".." {
            if stack.pop().is_none() && !leading_empty {
                stack.push("..");
            }
            continue;
        }
        stack.push(part);
    }

    let mut out = String::new();
    if leading_empty {
        out.push('/');
    }
    for (i, part) in stack.iter().enumerate() {
        if i > 0 {
            out.push('/');
        }
        out.push_str(part);
    }
    if out.is_empty() {
        out.push('.');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_var_expansion() {
        let mut state = ShellState::new();
        state.set_var("NAME", "Ada");
        assert_eq!(expand("hello $NAME", &state), "hello Ada");
    }

    #[test]
    fn braced_var_expansion() {
        let mut state = ShellState::new();
        state.set_var("NAME", "Ada");
        assert_eq!(expand("hello ${NAME}", &state), "hello Ada");
    }

    #[test]
    fn unknown_var_expands_to_empty() {
        let state = ShellState::new();
        assert_eq!(expand("hello $MISSING", &state), "hello ");
    }

    #[test]
    fn single_quotes_are_literal() {
        let mut state = ShellState::new();
        state.set_var("NAME", "Ada");
        assert_eq!(expand("'$NAME'", &state), "'$NAME'");
    }

    #[test]
    fn double_quotes_expand() {
        let mut state = ShellState::new();
        state.set_var("NAME", "Ada");
        assert_eq!(expand("\"$NAME\"", &state), "\"Ada\"");
    }

    #[test]
    fn expand_last_status() {
        let mut state = ShellState::new();
        state.set_last_status(42);
        assert_eq!(expand("status=$?", &state), "status=42");
    }

    #[test]
    fn expand_pid() {
        let state = ShellState::new();
        let pid = std::process::id().to_string();
        assert_eq!(expand("$$", &state), pid);
    }

    #[test]
    fn resolve_relative_path() {
        let mut state = ShellState::new();
        state.set_current_dir("/home/user");
        assert_eq!(resolve_path("docs/readme.md", &state), "/home/user/docs/readme.md");
    }

    #[test]
    fn resolve_absolute_path() {
        let mut state = ShellState::new();
        state.set_current_dir("/home/user");
        assert_eq!(resolve_path("/etc/passwd", &state), "/etc/passwd");
    }

    #[test]
    fn resolve_normalizes_dotdot() {
        let mut state = ShellState::new();
        state.set_current_dir("/home/user/projects");
        assert_eq!(resolve_path("../..", &state), "/home");
    }
}
