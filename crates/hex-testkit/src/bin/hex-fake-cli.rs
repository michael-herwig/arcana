//! A native stand-in for a script fake on Windows, which runs no `#!` script.
//!
//! Copied as `<name>.exe` beside a script `<name>`, it runs that script with the
//! interpreter its `#!` line names (the whole rest of the line, one path), passes its
//! arguments on, and exits with the script's code. Exit 127 when it cannot.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// The script beside `exe` and the interpreter its first line names.
fn script_and_interpreter(exe: &Path) -> Result<(PathBuf, String), String> {
    let script = exe.with_extension("");
    let text = std::fs::read_to_string(&script)
        .map_err(|error| format!("{}: {error}", script.display()))?;
    let interpreter = text
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("#!"))
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .ok_or_else(|| format!("{}: no #! line", script.display()))?;
    Ok((script, interpreter.to_owned()))
}

fn main() -> ExitCode {
    let found = std::env::current_exe()
        .map_err(|error| error.to_string())
        .and_then(|exe| script_and_interpreter(&exe));
    let (script, interpreter) = match found {
        Ok(pair) => pair,
        Err(message) => {
            eprintln!("hex-fake-cli: {message}");
            return ExitCode::from(127);
        }
    };
    match Command::new(&interpreter)
        .arg(&script)
        .args(std::env::args_os().skip(1))
        .status()
    {
        Ok(status) => ExitCode::from(
            status
                .code()
                .and_then(|code| u8::try_from(code).ok())
                .unwrap_or(1),
        ),
        Err(error) => {
            eprintln!("hex-fake-cli: {interpreter}: {error}");
            ExitCode::from(127)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::script_and_interpreter;

    #[test]
    fn the_script_beside_the_exe_names_its_interpreter() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("gh"), "#!/opt/py/python3 \nprint(1)\n").expect("write");
        let (script, interpreter) =
            script_and_interpreter(&dir.path().join("gh.exe")).expect("found");
        assert_eq!(script, dir.path().join("gh"));
        assert_eq!(interpreter, "/opt/py/python3");
    }

    #[test]
    fn a_missing_script_or_shebang_is_an_error_naming_the_script() {
        let dir = tempfile::tempdir().expect("tempdir");
        let exe = dir.path().join("glab.exe");
        assert!(script_and_interpreter(&exe).is_err_and(|e| e.contains("glab")));
        std::fs::write(dir.path().join("glab"), "print(1)\n").expect("write");
        assert!(script_and_interpreter(&exe).is_err_and(|e| e.ends_with("no #! line")));
    }
}
