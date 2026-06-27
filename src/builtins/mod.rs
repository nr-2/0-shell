pub mod bg;
pub mod cat;
pub mod cd;
pub mod cp;
pub mod echo;
pub mod exit;
pub mod fg;
pub mod jobs;
pub mod kill;
pub mod ls;
pub mod mkdir;
pub mod mv;
pub mod pwd;
pub mod read;
pub mod rm;
pub mod test;

use std::fmt::Display;

pub fn print_error<T: Display>(err: T) {
    eprintln!("0-shell: {}", err);
}
