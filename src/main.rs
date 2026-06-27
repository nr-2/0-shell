mod builtins;
mod executor;
mod job_control;
mod lexer;
mod parser;
mod process;
mod scripting;
mod shell;

fn main() {
    shell::run();
}
