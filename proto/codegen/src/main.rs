//! Writes one feature's Rust messages and handler trait, and its Kotlin client.
//! Called by scripts/proto, which also runs the Kotlin and TypeScript message generators.
//!
//! usage: proto-codegen <schema folder> <feature> <output folder> [--kotlin]

mod kotlin;
mod rust;
mod schema;

use std::path::PathBuf;
use std::process::ExitCode;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (folder, feature, out) = match args.as_slice() {
        [folder, feature, out, ..] => (PathBuf::from(folder), feature.as_str(), PathBuf::from(out)),
        _ => {
            return Err(
                "usage: proto-codegen <schema folder> <feature> <output folder> [--kotlin]".into(),
            );
        }
    };
    let files = schema::load(&folder, feature)?;
    rust::write(&files, feature, &out.join("rust"))?;
    if args.iter().any(|arg| arg == "--kotlin") {
        kotlin::write(&files, feature, &out.join("kotlin"))?;
    }
    Ok(())
}
