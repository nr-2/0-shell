use nix::sys::signal::Signal;

use crate::job_control::{lock_jobs, parse_job_spec, JobTarget};

use crate::scripting::ShellState;

pub fn run(args: &[String], _state: &mut ShellState) -> i32 {
    let mut signal = Signal::SIGTERM;
    let mut start = 0;

    if let Some(arg) = args.first() {
        if arg == "-l" {
            for (i, name) in [
                "SIGHUP", "SIGINT", "SIGQUIT", "SIGILL", "SIGTRAP", "SIGABRT",
                "SIGBUS", "SIGFPE", "SIGKILL", "SIGUSR1", "SIGSEGV", "SIGUSR2",
                "SIGPIPE", "SIGALRM", "SIGTERM", "SIGSTKFLT", "SIGCHLD", "SIGCONT",
                "SIGSTOP", "SIGTSTP", "SIGTTIN", "SIGTTOU", "SIGURG", "SIGXCPU",
                "SIGXFSZ", "SIGVTALRM", "SIGPROF", "SIGWINCH", "SIGIO", "SIGPWR",
                "SIGSYS",
            ]
            .iter()
            .enumerate()
            {
                if i > 0 {
                    print!(" ");
                }
                print!("{})", i + 1);
                print!("{}", name.strip_prefix("SIG").unwrap_or(name));
            }
            println!();
            return 0;
        }
        if arg.starts_with('-') && arg.len() > 1 {
            let sig_part = &arg[1..];
            signal = parse_signal(sig_part).unwrap_or_else(|| {
                eprintln!("0-shell: kill: {}: invalid signal specification", arg);
                Signal::SIGTERM
            });
            start = 1;
        }
    }

    if start >= args.len() {
        eprintln!("0-shell: kill: usage: kill [-sig] pid | %%job ...");
        return 1;
    }

    let mut status = 0;
    for target in &args[start..] {
        match parse_target(target) {
            Some(JobTarget::Pid(pid)) => {
                if let Err(e) = nix::sys::signal::kill(pid, signal) {
                    eprintln!("0-shell: kill: {}: {}", target, e);
                    status = 1;
                }
            }
            Some(target) => {
                let jobs = lock_jobs();
                if let Err(e) = jobs.kill(target, signal) {
                    eprintln!("0-shell: kill: {}: {}", target, e);
                    status = 1;
                }
            }
            None => {
                eprintln!("0-shell: kill: {}: arguments must be process or job IDs", target);
                status = 1;
            }
        }
    }

    status
}

fn parse_target(s: &str) -> Option<JobTarget> {
    if let Some(job_target) = parse_job_spec(s) {
        return Some(job_target);
    }
    s.parse::<i32>().ok().map(|pid| JobTarget::Pid(nix::unistd::Pid::from_raw(pid)))
}

fn parse_signal(s: &str) -> Option<Signal> {
    if let Ok(num) = s.parse::<i32>() {
        return Signal::try_from(num).ok();
    }
    let name = if s.starts_with("SIG") { s.to_string() } else { format!("SIG{}", s) };
    match name.as_str() {
        "SIGHUP" => Some(Signal::SIGHUP),
        "SIGINT" => Some(Signal::SIGINT),
        "SIGQUIT" => Some(Signal::SIGQUIT),
        "SIGILL" => Some(Signal::SIGILL),
        "SIGTRAP" => Some(Signal::SIGTRAP),
        "SIGABRT" => Some(Signal::SIGABRT),
        "SIGBUS" => Some(Signal::SIGBUS),
        "SIGFPE" => Some(Signal::SIGFPE),
        "SIGKILL" => Some(Signal::SIGKILL),
        "SIGUSR1" => Some(Signal::SIGUSR1),
        "SIGSEGV" => Some(Signal::SIGSEGV),
        "SIGUSR2" => Some(Signal::SIGUSR2),
        "SIGPIPE" => Some(Signal::SIGPIPE),
        "SIGALRM" => Some(Signal::SIGALRM),
        "SIGTERM" => Some(Signal::SIGTERM),
        "SIGCHLD" => Some(Signal::SIGCHLD),
        "SIGCONT" => Some(Signal::SIGCONT),
        "SIGSTOP" => Some(Signal::SIGSTOP),
        "SIGTSTP" => Some(Signal::SIGTSTP),
        "SIGTTIN" => Some(Signal::SIGTTIN),
        "SIGTTOU" => Some(Signal::SIGTTOU),
        "SIGURG" => Some(Signal::SIGURG),
        "SIGXCPU" => Some(Signal::SIGXCPU),
        "SIGXFSZ" => Some(Signal::SIGXFSZ),
        "SIGVTALRM" => Some(Signal::SIGVTALRM),
        "SIGPROF" => Some(Signal::SIGPROF),
        "SIGWINCH" => Some(Signal::SIGWINCH),
        "SIGIO" => Some(Signal::SIGIO),
        "SIGPWR" => Some(Signal::SIGPWR),
        "SIGSYS" => Some(Signal::SIGSYS),
        _ => None,
    }
}
