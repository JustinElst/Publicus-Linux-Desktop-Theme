//! A stand-in for the `sassc` command, backed by the libsass compiled into
//! this program. The theme's own install script calls `sassc`; while it runs,
//! a `sassc` symlink to this executable is first on PATH, so no Sass compiler
//! has to be installed on the machine.

use std::path::Path;

/// True when this process was started through a symlink called `sassc`.
pub fn invoked_as_sassc() -> bool {
    std::env::args_os()
        .next()
        .and_then(|a| Path::new(&a).file_name().map(|n| n == "sassc"))
        .unwrap_or(false)
}

/// Handles `sassc [options] input.scss [output.css]` and returns the exit code.
pub fn sassc_main() -> i32 {
    let mut files = Vec::new();
    // Same defaults as the sassc command, so the CSS matches a sassc build.
    let mut options = sass_rs::Options { precision: 10, ..Default::default() };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-t" | "--style" => {
                options.output_style = match args.next().as_deref() {
                    Some("compressed") => sass_rs::OutputStyle::Compressed,
                    Some("compact") => sass_rs::OutputStyle::Compact,
                    Some("nested") => sass_rs::OutputStyle::Nested,
                    _ => sass_rs::OutputStyle::Expanded,
                };
            }
            "-I" | "--load-path" => options.include_paths.extend(args.next()),
            "-p" | "--precision" => {
                if let Some(p) = args.next().and_then(|p| p.parse().ok()) {
                    options.precision = p;
                }
            }
            // Flags without a value (-M, --omit-map-comment, ...) change nothing here.
            flag if flag.starts_with('-') => {}
            _ => files.push(arg),
        }
    }
    let Some(input) = files.first() else {
        eprintln!("sassc: no input file");
        return 2;
    };
    match sass_rs::compile_file(input, options) {
        Ok(css) => match files.get(1) {
            Some(output) => match std::fs::write(output, css) {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("sassc: cannot write {output}: {e}");
                    1
                }
            },
            None => {
                print!("{css}");
                0
            }
        },
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}
