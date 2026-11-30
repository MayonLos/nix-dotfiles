//! `mayon-mcp` entry point: a stdio MCP server with no terminal UI.
//!
//! stdout carries JSON-RPC frames only; every diagnostic goes to stderr. The
//! process exits cleanly on stdin EOF, which is how an MCP client shuts a stdio
//! server down.

use std::io::{self, BufRead, Write};
use std::process::ExitCode;

use mayon_mcp::protocol::encode;
use mayon_mcp::server::{Server, LATEST_PROTOCOL_VERSION};
use mayon_mcp::{USAGE, VERSION};

enum Args {
    Run,
    Help,
    Version,
    Invalid { argument: String },
}

fn parse_args(arguments: impl IntoIterator<Item = String>) -> Args {
    let mut help = false;
    let mut version = false;
    for argument in arguments {
        match argument.as_str() {
            "-h" | "--help" => help = true,
            "-V" | "--version" => version = true,
            _ => return Args::Invalid { argument },
        }
    }
    if help {
        Args::Help
    } else if version {
        Args::Version
    } else {
        Args::Run
    }
}

fn main() -> ExitCode {
    match parse_args(std::env::args().skip(1)) {
        Args::Run => {}
        Args::Help => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Args::Version => {
            println!("mayon-mcp {VERSION}");
            return ExitCode::SUCCESS;
        }
        Args::Invalid { argument } => {
            eprintln!("mayon-mcp: unknown argument: {argument}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    }
    match serve() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("mayon-mcp: {error}");
            ExitCode::FAILURE
        }
    }
}

fn serve() -> io::Result<()> {
    eprintln!("mayon-mcp {VERSION}: serving MCP over stdio (protocol {LATEST_PROTOCOL_VERSION})");
    let stdin = io::stdin();
    let mut input = stdin.lock();
    let stdout = io::stdout();
    let mut output = io::BufWriter::new(stdout.lock());
    let mut server = Server::new();
    let mut line = String::new();
    loop {
        line.clear();
        match input.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                let Some(response) = server.handle_line(&line) else {
                    continue;
                };
                let encoded = encode(&response).map_err(io::Error::other)?;
                match writeln!(output, "{encoded}").and_then(|()| output.flush()) {
                    Ok(()) => {}
                    // The client closed the pipe: a clean shutdown, not an error.
                    Err(error) if error.kind() == io::ErrorKind::BrokenPipe => return Ok(()),
                    Err(error) => return Err(error),
                }
            }
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(items: &[&str]) -> Args {
        parse_args(items.iter().map(|item| (*item).to_owned()))
    }

    #[test]
    fn flags_are_recognised() {
        assert!(matches!(args(&[]), Args::Run));
        assert!(matches!(args(&["-h"]), Args::Help));
        assert!(matches!(args(&["--help"]), Args::Help));
        assert!(matches!(args(&["-V"]), Args::Version));
        assert!(matches!(args(&["--version"]), Args::Version));
        assert!(matches!(args(&["-h", "--version"]), Args::Help));
    }

    #[test]
    fn unknown_arguments_are_rejected() {
        match args(&["--serve"]) {
            Args::Invalid { argument } => assert_eq!(argument, "--serve"),
            _ => panic!("unknown argument must be rejected"),
        }
    }
}
