pub fn tokenize(input: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escape = false;
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        if escape {
            current.push(ch);
            escape = false;
            continue;
        }

        if in_single {
            if ch == '\'' {
                in_single = false;
            } else {
                current.push(ch);
            }
            continue;
        }

        if in_double {
            if ch == '\\' {
                escape = true;
            } else if ch == '"' {
                in_double = false;
            } else {
                current.push(ch);
            }
            continue;
        }

        match ch {
            '\'' => in_single = true,
            '"' => in_double = true,
            '\\' => escape = true,
            ' ' | '\t' | '\n' | '\r' => {
                if !current.is_empty() {
                    tokens.push(current.clone());
                    current.clear();
                }
                if ch == '\n' || ch == '\r' {
                    tokens.push(";".to_string());
                }
            }
            ';' => {
                if !current.is_empty() {
                    tokens.push(current.clone());
                    current.clear();
                }
                tokens.push(";".to_string());
            }
            '&' => {
                if !current.is_empty() {
                    tokens.push(current.clone());
                    current.clear();
                }
                tokens.push("&".to_string());
            }
            '(' => {
                if !current.is_empty() {
                    tokens.push(current.clone());
                    current.clear();
                }
                if chars.peek() == Some(&'(') {
                    chars.next();
                    tokens.push("((".to_string());
                } else {
                    tokens.push("(".to_string());
                }
            }
            ')' => {
                if !current.is_empty() {
                    tokens.push(current.clone());
                    current.clear();
                }
                if chars.peek() == Some(&')') {
                    chars.next();
                    tokens.push("))".to_string());
                } else {
                    tokens.push(")".to_string());
                }
            }
            '{' => {
                if !current.is_empty() {
                    tokens.push(current.clone());
                    current.clear();
                }
                tokens.push("{".to_string());
            }
            '}' => {
                if !current.is_empty() {
                    tokens.push(current.clone());
                    current.clear();
                }
                tokens.push("}".to_string());
            }
            _ => current.push(ch),
        }
    }

    if !current.is_empty() {
        tokens.push(current);
    }

    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_simple() {
        assert_eq!(tokenize("echo hello world"), vec!["echo", "hello", "world"]);
    }

    #[test]
    fn test_quoted() {
        assert_eq!(
            tokenize("echo \"hello world\""),
            vec!["echo", "hello world"]
        );
    }

    #[test]
    fn test_single_quoted() {
        assert_eq!(tokenize("echo 'hello world'"), vec!["echo", "hello world"]);
    }

    #[test]
    fn test_semicolon() {
        assert_eq!(
            tokenize("echo a; echo b"),
            vec!["echo", "a", ";", "echo", "b"]
        );
    }
}
