use std::env;
use std::fs;
use std::io::{self, Write};

use nix::sys::signal::{self, SigAction, SigHandler, Signal, SigSet, SaFlags};

use crate::lexer;
use crate::parser;
use crate::process;
use crate::scripting::{self, ShellState};

pub fn run() {
    setup_shell_signals();

    let mut state = ShellState::new();

    let args: Vec<String> = env::args().collect();
    if args.len() > 1 {
        let path = &args[1];
        run_script(path, &mut state);
        return;
    }

    let stdin = io::stdin();
    let mut buffer = String::new();

    loop {
        process::update_background_jobs();
        process::reclaim_terminal();

        print!("$ ");
        if io::stdout().flush().is_err() {
            break;
        }

        buffer.clear();
        match stdin.read_line(&mut buffer) {
            Ok(0) => {
                println!();
                break;
            }
            Ok(_) => {
                let input = buffer.trim();
                if input.is_empty() {
                    continue;
                }

                execute_line(input, &mut state);
            }
            Err(_) => break,
        }
    }

    // EOF: wait for any remaining background jobs to finish before exiting.
    let mut jobs = crate::job_control::lock_jobs();
    while !jobs.list().is_empty() {
        drop(jobs);
        std::thread::sleep(std::time::Duration::from_millis(50));
        process::update_background_jobs();
        jobs = crate::job_control::lock_jobs();
    }
}

fn execute_line(input: &str, state: &mut ShellState) {
    let expanded = scripting::expand(input, state);
    let tokens = lexer::tokenize(&expanded);
    let statements = parser::parse(&tokens);
    for stmt in statements {
        crate::executor::execute_statement(&stmt, state);
        process::update_background_jobs();
    }
}

fn run_script(path: &str, state: &mut ShellState) {
    match fs::read_to_string(path) {
        Ok(content) => {
            let expanded = scripting::expand(&content, state);
            let tokens = lexer::tokenize(&expanded);
            let statements = parser::parse(&tokens);
            for stmt in statements {
                crate::executor::execute_statement(&stmt, state);
                process::update_background_jobs();
            }
        }
        Err(e) => {
            eprintln!("0-shell: {}: {}", path, e);
            std::process::exit(1);
        }
    }
}

fn setup_shell_signals() {
    // Ignore SIGINT and SIGTSTP in the shell so Ctrl+C and Ctrl+Z do not
    // terminate or stop the shell itself. SIGCHLD is handled so finished
    // children are reaped promptly.
    unsafe {
        let _ = signal::signal(Signal::SIGINT, SigHandler::SigIgn);
        let _ = signal::signal(Signal::SIGTSTP, SigHandler::SigIgn);
        let _ = signal::signal(Signal::SIGQUIT, SigHandler::SigIgn);
        let _ = signal::signal(Signal::SIGTTIN, SigHandler::SigIgn);
        let _ = signal::signal(Signal::SIGTTOU, SigHandler::SigIgn);

        let sa = SigAction::new(
            SigHandler::Handler(sigchld_handler),
            SaFlags::empty(),
            SigSet::empty(),
        );
        let _ = signal::sigaction(Signal::SIGCHLD, &sa);
    }
}

extern "C" fn sigchld_handler(_: libc::c_int) {
    // Use a non-blocking, self-contained loop to reap children. Since this is
    // a signal handler, we avoid locks and other non-async-signal-safe calls.
    loop {
        let pid = unsafe { libc::waitpid(-1, std::ptr::null_mut(), libc::WNOHANG) };
        if pid <= 0 {
            break;
        }
    }
}
