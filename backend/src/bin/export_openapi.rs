#![forbid(unsafe_code)]

use std::{path::PathBuf, process::ExitCode};

use rabistha_backend::app::openapi_spec;

fn default_output_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("openapi.json")
}

fn run() -> Result<bool, String> {
    let mut check_only = false;
    let mut output_path: Option<PathBuf> = None;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--check" => check_only = true,
            "--output" => {
                let path = args
                    .next()
                    .ok_or_else(|| "missing path after --output".to_owned())?;
                output_path = Some(PathBuf::from(path));
            }
            other => {
                return Err(format!(
                    "unknown argument '{other}'. usage: export_openapi [--check] [--output <path>]"
                ));
            }
        }
    }

    let path = output_path.unwrap_or_else(default_output_path);
    let spec = openapi_spec();
    let mut rendered =
        serde_json::to_string_pretty(&spec).map_err(|err| format!("serialize failed: {err}"))?;
    rendered.push('\n');

    if check_only {
        let existing = std::fs::read_to_string(&path).map_err(|err| {
            format!(
                "failed to read {}: {err} (run `cargo run --locked --bin export_openapi` to generate it)",
                path.display()
            )
        })?;
        if existing.replace("\r\n", "\n") != rendered {
            return Err(format!(
                "{} is out of date; run `cargo run --locked --bin export_openapi`",
                path.display()
            ));
        }
        return Ok(true);
    }

    std::fs::write(&path, rendered)
        .map_err(|err| format!("failed to write {}: {err}", path.display()))?;
    println!("Wrote OpenAPI schema to {}", path.display());
    Ok(false)
}

fn main() -> ExitCode {
    match run() {
        Ok(checked) => {
            if checked {
                println!("OpenAPI schema is up to date.");
            }
            ExitCode::SUCCESS
        }
        Err(msg) => {
            eprintln!("export_openapi error: {msg}");
            ExitCode::FAILURE
        }
    }
}
