//! Tiny synthetic portable fixture: no installer, account, license, network or external app.
//! Only reads a bounded declared settings file adjacent to this executable.
use std::fs::File;
use std::io::Read;
use std::process::ExitCode;

fn main() -> ExitCode {
    let Some(directory) = std::env::current_exe().ok().and_then(|path| path.parent().map(|p| p.to_owned())) else {
        eprintln!("PORTABLE_FIXTURE_SETTINGS_UNAVAILABLE");
        return ExitCode::from(2);
    };
    let mut setting = Vec::new();
    if File::open(directory.join("fixture-settings.txt"))
        .and_then(|file| file.take(65).read_to_end(&mut setting))
        .is_err()
    {
        eprintln!("PORTABLE_FIXTURE_SETTINGS_UNAVAILABLE");
        return ExitCode::from(2);
    }
    let input = "fadda portable fixture";
    match setting.as_slice() {
        b"uppercase=true\r\n" => {
            println!("PORTABLE_FIXTURE_UPPERCASE={}", input.to_ascii_uppercase());
            ExitCode::SUCCESS
        }
        b"uppercase=false\r\n" => {
            println!("PORTABLE_FIXTURE_LOWERCASE={}", input.to_ascii_lowercase());
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("PORTABLE_FIXTURE_SETTINGS_UNSUPPORTED");
            ExitCode::from(3)
        }
    }
}
