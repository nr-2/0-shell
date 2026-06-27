use crate::builtins;
use crate::job_control::lock_jobs;
use crate::parser::{Command, Statement};
use crate::process;
use crate::scripting::{self, ShellState};

/// Execute a single statement.
///
/// This is the entry point used by the shell loop. It handles simple commands,
/// variable assignments, for loops, function definitions, and function calls.
pub fn execute_statement(stmt: &Statement, state: &mut ShellState) -> i32 {
    match stmt {
        Statement::Simple(cmd) => execute_command(cmd, state),
        Statement::Assign { name, value, export } => {
            if *export {
                state.set_env(name, value);
            } else {
                state.set_var(name, value);
            }
            state.set_last_status(0);
            0
        }
        Statement::ForLoop { init, condition, update, body } => {
            execute_for_loop(init, condition, update, body, state)
        }
        Statement::Function { name, body } => {
            state.define_function(name, body.clone());
            state.set_last_status(0);
            0
        }
        Statement::FunctionCall { name, args } => {
            if let Some(body) = state.get_function(name) {
                let mut status = 0;
                for stmt in body {
                    status = execute_statement(&stmt, state);
                }
                state.set_last_status(status);
                status
            } else {
                // Function not defined: treat as a simple command.
                let cmd = Command {
                    name: name.clone(),
                    args: args.clone(),
                    background: false,
                };
                execute_command(&cmd, state)
            }
        }
        Statement::If { condition, then_branch, else_branch } => {
            let status = builtins::test::run(condition, state);
            let branch = if status == 0 { then_branch } else { else_branch };
            let mut last_status = 0;
            for stmt in branch {
                last_status = execute_statement(stmt, state);
            }
            state.set_last_status(last_status);
            last_status
        }
    }
}

/// Execute a simple command (builtin or external program).
fn execute_command(cmd: &Command, state: &mut ShellState) -> i32 {
    let status = match cmd.name.as_str() {
        "echo" => builtins::echo::run(&cmd.args, state),
        "cd" => builtins::cd::run(&cmd.args, state),
        "pwd" => builtins::pwd::run(&cmd.args, state),
        "ls" => builtins::ls::run(&cmd.args, state),
        "cat" => builtins::cat::run(&cmd.args, state),
        "cp" => builtins::cp::run(&cmd.args, state),
        "rm" => builtins::rm::run(&cmd.args, state),
        "mv" => builtins::mv::run(&cmd.args, state),
        "mkdir" => builtins::mkdir::run(&cmd.args, state),
        "exit" => builtins::exit::run(&cmd.args, state),
        "jobs" => builtins::jobs::run(&cmd.args, state),
        "bg" => builtins::bg::run(&cmd.args, state),
        "fg" => builtins::fg::run(&cmd.args, state),
        "kill" => builtins::kill::run(&cmd.args, state),
        "read" => builtins::read::run(&cmd.args, state),
        _ => {
            // Before trying to run an external program, first reap any finished
            // background jobs so the job table stays up to date.
            {
                let mut jobs = lock_jobs();
                let _ = crate::job_control::reap_children(&mut jobs);
                jobs.cleanup_done();
            }

            let command_line = format_command(&cmd.name, &cmd.args);
            if cmd.background {
                process::run_background(&command_line, &cmd.name, &cmd.args)
            } else {
                process::run_foreground(&command_line, &cmd.name, &cmd.args)
            }
        }
    };
    state.set_last_status(status);
    status
}

/// Execute a C-style for loop.
///
/// The init, condition, and update expressions are evaluated as arithmetic.
/// The body is executed once per iteration while the condition is non-zero.
fn execute_for_loop(
    init: &str,
    condition: &str,
    update: &str,
    body: &[Statement],
    state: &mut ShellState,
) -> i32 {
    scripting::eval_arithmetic(init, state);

    let mut last_status = 0;
    while scripting::eval_arithmetic(condition, state) != 0 {
        for stmt in body {
            last_status = execute_statement(stmt, state);
        }
        scripting::eval_arithmetic(update, state);
    }

    state.set_last_status(last_status);
    last_status
}

fn format_command(name: &str, args: &[String]) -> String {
    let mut parts = vec![name.to_string()];
    parts.extend(args.iter().cloned());
    parts.join(" ")
}
