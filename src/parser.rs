#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    pub name: String,
    pub args: Vec<String>,
    pub background: bool,
}

/// A single statement in the shell script.
#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    /// A simple command or external program.
    Simple(Command),
    /// Variable assignment: `NAME=value` or `export NAME=value`.
    Assign {
        name: String,
        value: String,
        export: bool,
    },
    /// C-style for loop: `for ((init; condition; update)); do body; done`.
    ForLoop {
        init: String,
        condition: String,
        update: String,
        body: Vec<Statement>,
    },
    /// Function definition: `name() { body; }`.
    Function {
        name: String,
        body: Vec<Statement>,
    },
    /// Function call: `name` or `name arg1 arg2`.
    FunctionCall {
        name: String,
        args: Vec<String>,
    },
    /// If statement: `if [ condition ]; then ... else ... fi`.
    If {
        condition: Vec<String>,
        then_branch: Vec<Statement>,
        else_branch: Vec<Statement>,
    },
}

pub fn parse(tokens: &[String]) -> Vec<Statement> {
    let mut statements = Vec::new();
    let mut index = 0;

    while index < tokens.len() {
        let (stmt, consumed) = parse_statement(tokens, index);
        if consumed == 0 {
            // Avoid infinite loop on unrecognized tokens; consume one token.
            index += 1;
        } else {
            statements.push(stmt);
            index += consumed;
        }
    }

    statements
}

fn parse_statement(tokens: &[String], start: usize) -> (Statement, usize) {
    if start >= tokens.len() {
        return (Statement::Simple(Command {
            name: String::new(),
            args: Vec::new(),
            background: false,
        }), 0);
    }

    let first = &tokens[start];

    // Export assignment: `export NAME=value`
    if first == "export" && start + 1 < tokens.len() {
        if let Some((name, value)) = split_assignment(&tokens[start + 1]) {
            return (Statement::Assign { name, value, export: true }, 2);
        }
        // export NAME (without value) - treat as setting to empty string
        let name = tokens[start + 1].clone();
        return (Statement::Assign { name, value: String::new(), export: true }, 2);
    }

    // Variable assignment: `NAME=value`
    if let Some((name, value)) = split_assignment(first) {
        return (Statement::Assign { name, value, export: false }, 1);
    }

    // For loop: `for (( ... )); do ... done`
    if first == "for" && start + 1 < tokens.len() && tokens[start + 1] == "((" {
        if let Some((for_loop, consumed)) = parse_for_loop(tokens, start) {
            return (for_loop, consumed);
        }
    }

    // If statement: `if [ condition ]; then ... else ... fi`.
    if first == "if" && start + 1 < tokens.len() && tokens[start + 1] == "[" {
        if let Some((if_stmt, consumed)) = parse_if_statement(tokens, start) {
            return (if_stmt, consumed);
        }
    }

    // Function definition: `name() { ... }`.
    // A name followed immediately by `(` `)` is a function definition.
    if start + 2 < tokens.len() && tokens[start + 1] == "(" && tokens[start + 2] == ")" {
        if let Some((func, consumed)) = parse_function_definition(tokens, start) {
            return (func, consumed);
        }
    }

    // Simple command / function call.
    let (cmd, consumed) = parse_simple_command(tokens, start);
    (Statement::Simple(cmd), consumed)
}

/// Parse a C-style for loop.
/// `for (( i = 0 ; i < 5 ; i++ )); do echo $i; done`
fn parse_for_loop(tokens: &[String], start: usize) -> Option<(Statement, usize)> {
    // tokens[start] == "for", tokens[start+1] == "(("
    let mut index = start + 2;
    let mut init = String::new();
    let mut condition = String::new();
    let mut update = String::new();
    let mut part = 0; // 0=init, 1=condition, 2=update

    while index < tokens.len() {
        let token = &tokens[index];
        if token == "))" {
            index += 1;
            break;
        }
        if token == ";" {
            part += 1;
            index += 1;
            continue;
        }
        match part {
            0 => {
                if !init.is_empty() {
                    init.push(' ');
                }
                init.push_str(token);
            }
            1 => {
                if !condition.is_empty() {
                    condition.push(' ');
                }
                condition.push_str(token);
            }
            2 => {
                if !update.is_empty() {
                    update.push(' ');
                }
                update.push_str(token);
            }
            _ => {}
        }
        index += 1;
    }

    // Expect ";" and "do" after "))"
    if index < tokens.len() && tokens[index] == ";" {
        index += 1;
    }
    if index >= tokens.len() || tokens[index] != "do" {
        return None;
    }
    index += 1;

    let (body, consumed) = parse_until_done(tokens, index);
    Some((Statement::ForLoop {
        init,
        condition,
        update,
        body,
    }, index + consumed - start))
}

/// Parse a sequence of statements until `done` is encountered.
fn parse_until_done(tokens: &[String], start: usize) -> (Vec<Statement>, usize) {
    let mut statements = Vec::new();
    let mut index = start;

    while index < tokens.len() {
        if tokens[index] == "done" {
            return (statements, index - start + 1);
        }
        let (stmt, consumed) = parse_statement(tokens, index);
        if consumed == 0 {
            index += 1;
        } else {
            statements.push(stmt);
            index += consumed;
        }
    }

    (statements, index - start)
}

/// Parse a function definition: `name() { body; }`
fn parse_function_definition(tokens: &[String], start: usize) -> Option<(Statement, usize)> {
    // tokens[start] == name, tokens[start+1] == "(", tokens[start+2] == ")"
    let name = tokens[start].clone();
    let mut index = start + 3;

    if index >= tokens.len() || tokens[index] != "{" {
        return None;
    }
    index += 1;

    let (body, consumed) = parse_until_brace(tokens, index);
    Some((Statement::Function { name, body }, index + consumed - start))
}

/// Parse an if statement: `if [ condition ]; then ... else ... fi`.
fn parse_if_statement(tokens: &[String], start: usize) -> Option<(Statement, usize)> {
    // tokens[start] == "if", tokens[start+1] == "["
    let mut index = start + 2;

    let mut condition = Vec::new();
    while index < tokens.len() && tokens[index] != "]" {
        condition.push(tokens[index].clone());
        index += 1;
    }
    if index >= tokens.len() || tokens[index] != "]" {
        return None;
    }
    index += 1; // consume "]"

    if index < tokens.len() && tokens[index] == ";" {
        index += 1;
    }
    if index >= tokens.len() || tokens[index] != "then" {
        return None;
    }
    index += 1; // consume "then"

    let (then_branch, then_consumed) = parse_until_fi_or_else(tokens, index);
    index += then_consumed;

    let mut else_branch = Vec::new();
    if index < tokens.len() && tokens[index] == "else" {
        index += 1; // consume "else"
        let (else_body, else_consumed) = parse_until_fi(tokens, index);
        else_branch = else_body;
        index += else_consumed;
    }

    if index >= tokens.len() || tokens[index] != "fi" {
        return None;
    }
    index += 1; // consume "fi"

    Some((Statement::If { condition, then_branch, else_branch }, index - start))
}

/// Parse a sequence of statements until `fi` or `else` is encountered.
fn parse_until_fi_or_else(tokens: &[String], start: usize) -> (Vec<Statement>, usize) {
    let mut statements = Vec::new();
    let mut index = start;

    while index < tokens.len() {
        if tokens[index] == "fi" || tokens[index] == "else" {
            return (statements, index - start);
        }
        // A nested `if` must stop at its own `fi`, not at the outer one.
        if tokens[index] == "if" {
            if let Some((nested, nested_consumed)) = parse_if_statement(tokens, index) {
                statements.push(nested);
                index += nested_consumed;
                continue;
            }
        }
        let (stmt, consumed) = parse_statement(tokens, index);
        if consumed == 0 {
            index += 1;
        } else {
            statements.push(stmt);
            index += consumed;
        }
    }

    (statements, index - start)
}

/// Parse a sequence of statements until `fi` is encountered.
fn parse_until_fi(tokens: &[String], start: usize) -> (Vec<Statement>, usize) {
    let mut statements = Vec::new();
    let mut index = start;

    while index < tokens.len() {
        if tokens[index] == "fi" {
            return (statements, index - start);
        }
        // A nested `if` must stop at its own `fi`, not at the outer one.
        if tokens[index] == "if" {
            if let Some((nested, nested_consumed)) = parse_if_statement(tokens, index) {
                statements.push(nested);
                index += nested_consumed;
                continue;
            }
        }
        let (stmt, consumed) = parse_statement(tokens, index);
        if consumed == 0 {
            index += 1;
        } else {
            statements.push(stmt);
            index += consumed;
        }
    }

    (statements, index - start)
}

/// Parse a sequence of statements until `}` is encountered.
fn parse_until_brace(tokens: &[String], start: usize) -> (Vec<Statement>, usize) {
    let mut statements = Vec::new();
    let mut index = start;

    while index < tokens.len() {
        if tokens[index] == "}" {
            return (statements, index - start + 1);
        }
        let (stmt, consumed) = parse_statement(tokens, index);
        if consumed == 0 {
            index += 1;
        } else {
            statements.push(stmt);
            index += consumed;
        }
    }

    (statements, index - start)
}

/// Parse a simple command starting at `start`, stopping at `;` or end.
fn parse_simple_command(tokens: &[String], start: usize) -> (Command, usize) {
    let mut parts = Vec::new();
    let mut background = false;
    let mut index = start;

    while index < tokens.len() {
        let token = &tokens[index];
        if token == ";" {
            break;
        }
        if token == "&" {
            background = true;
            index += 1;
            break;
        }
        if token == "done" || token == "}" || token == "do" || token == "then" || token == "fi" || token == "else" {
            break;
        }
        parts.push(token.clone());
        index += 1;
    }

    let mut it = parts.into_iter();
    let name = it.next().unwrap_or_default();
    let args = it.collect();

    (Command { name, args, background }, index - start)
}

/// Split `NAME=value` into `(NAME, value)`.
fn split_assignment(token: &str) -> Option<(String, String)> {
    if token.is_empty() || !token.chars().next().unwrap().is_alphabetic() {
        return None;
    }
    let mut found_eq = false;
    for (i, ch) in token.chars().enumerate() {
        if i == 0 {
            continue;
        }
        if ch == '=' {
            if i > 1 {
                found_eq = true;
            }
            break;
        }
        if !ch.is_alphanumeric() && ch != '_' {
            return None;
        }
    }
    if !found_eq {
        return None;
    }
    let mut parts = token.splitn(2, '=');
    let name = parts.next()?.to_string();
    let value = parts.next().unwrap_or("").to_string();
    Some((name, value))
}

fn build_command(parts: Vec<String>, background: bool) -> Command {
    let mut it = parts.into_iter();
    let name = it.next().unwrap_or_default();
    let args = it.collect();
    Command {
        name,
        args,
        background,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn as_simple(stmt: &Statement) -> &Command {
        match stmt {
            Statement::Simple(cmd) => cmd,
            _ => panic!("expected simple command"),
        }
    }

    #[test]
    fn test_single() {
        let tokens = vec!["echo".to_string(), "hello".to_string()];
        let cmds = parse(&tokens);
        assert_eq!(cmds.len(), 1);
        assert_eq!(as_simple(&cmds[0]).name, "echo");
        assert_eq!(as_simple(&cmds[0]).args, vec!["hello"]);
        assert!(!as_simple(&cmds[0]).background);
    }

    #[test]
    fn test_chained() {
        let tokens = vec![
            "echo".to_string(),
            "a".to_string(),
            ";".to_string(),
            "echo".to_string(),
            "b".to_string(),
        ];
        let cmds = parse(&tokens);
        assert_eq!(cmds.len(), 2);
        assert_eq!(as_simple(&cmds[0]).args, vec!["a"]);
        assert_eq!(as_simple(&cmds[1]).args, vec!["b"]);
    }

    #[test]
    fn test_background() {
        let tokens = vec![
            "sleep".to_string(),
            "10".to_string(),
            "&".to_string(),
        ];
        let cmds = parse(&tokens);
        assert_eq!(cmds.len(), 1);
        assert!(as_simple(&cmds[0]).background);
    }

    #[test]
    fn test_assignment() {
        let tokens = vec!["NAME=value".to_string()];
        let stmts = parse(&tokens);
        assert_eq!(stmts.len(), 1);
        match &stmts[0] {
            Statement::Assign { name, value, export } => {
                assert_eq!(name, "NAME");
                assert_eq!(value, "value");
                assert!(!export);
            }
            _ => panic!("expected assignment"),
        }
    }

    #[test]
    fn test_export_assignment() {
        let tokens = vec!["export".to_string(), "NAME=value".to_string()];
        let stmts = parse(&tokens);
        assert_eq!(stmts.len(), 1);
        match &stmts[0] {
            Statement::Assign { name, value, export } => {
                assert_eq!(name, "NAME");
                assert_eq!(value, "value");
                assert!(*export);
            }
            _ => panic!("expected export assignment"),
        }
    }

    #[test]
    fn test_for_loop() {
        let tokens = vec![
            "for".to_string(),
            "((".to_string(),
            "i".to_string(),
            "=".to_string(),
            "0".to_string(),
            ";".to_string(),
            "i".to_string(),
            "<".to_string(),
            "5".to_string(),
            ";".to_string(),
            "i++".to_string(),
            "))".to_string(),
            ";".to_string(),
            "do".to_string(),
            "echo".to_string(),
            "$i".to_string(),
            "done".to_string(),
        ];
        let stmts = parse(&tokens);
        assert_eq!(stmts.len(), 1);
        match &stmts[0] {
            Statement::ForLoop { init, condition, update, body } => {
                assert_eq!(init, "i = 0");
                assert_eq!(condition, "i < 5");
                assert_eq!(update, "i++");
                assert_eq!(body.len(), 1);
            }
            _ => panic!("expected for loop"),
        }
    }

    #[test]
    fn test_function_definition() {
        let tokens = vec![
            "myfunc".to_string(),
            "(".to_string(),
            ")".to_string(),
            "{".to_string(),
            "echo".to_string(),
            "hello".to_string(),
            "}".to_string(),
        ];
        let stmts = parse(&tokens);
        assert_eq!(stmts.len(), 1);
        match &stmts[0] {
            Statement::Function { name, body } => {
                assert_eq!(name, "myfunc");
                assert_eq!(body.len(), 1);
            }
            _ => panic!("expected function definition"),
        }
    }

    #[test]
    fn test_if_statement_with_else() {
        let tokens = vec![
            "if".to_string(),
            "[".to_string(),
            "-d".to_string(),
            "test".to_string(),
            "]".to_string(),
            ";".to_string(),
            "then".to_string(),
            "echo".to_string(),
            "exists".to_string(),
            "else".to_string(),
            "mkdir".to_string(),
            "test".to_string(),
            "fi".to_string(),
        ];
        let stmts = parse(&tokens);
        assert_eq!(stmts.len(), 1);
        match &stmts[0] {
            Statement::If { condition, then_branch, else_branch } => {
                assert_eq!(condition, &vec!["-d", "test"]);
                assert_eq!(then_branch.len(), 1);
                assert_eq!(else_branch.len(), 1);
            }
            _ => panic!("expected if statement"),
        }
    }

    #[test]
    fn test_if_statement_without_else() {
        let tokens = vec![
            "if".to_string(),
            "[".to_string(),
            "-z".to_string(),
            "$x".to_string(),
            "]".to_string(),
            "then".to_string(),
            "echo".to_string(),
            "empty".to_string(),
            "fi".to_string(),
        ];
        let stmts = parse(&tokens);
        assert_eq!(stmts.len(), 1);
        match &stmts[0] {
            Statement::If { condition, then_branch, else_branch } => {
                assert_eq!(condition, &vec!["-z", "$x"]);
                assert_eq!(then_branch.len(), 1);
                assert!(else_branch.is_empty());
            }
            _ => panic!("expected if statement"),
        }
    }
}
