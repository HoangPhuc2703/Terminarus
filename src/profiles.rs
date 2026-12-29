//! Các loại shell để chọn khi mở tab.
use std::path::PathBuf;

use serde::Deserialize;

#[derive(Deserialize, serde::Serialize, Clone, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub name: String,
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
}

fn find(program: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join(program)).find(|p| p.is_file())
}

/// Những shell có sẵn trên máy, dùng khi người dùng không khai `[[profiles]]`.
pub fn detect() -> Vec<Profile> {
    let mut out = Vec::new();
    let mut add = |name: &str, program: Option<PathBuf>, args: &[&str]| {
        if let Some(program) = program {
            out.push(Profile {
                name: name.into(),
                program: program.to_string_lossy().into_owned(),
                args: args.iter().map(|a| a.to_string()).collect(),
            });
        }
    };
    if cfg!(windows) {
        add("PowerShell", find("pwsh.exe"), &["-NoLogo"]);
        add("Windows PowerShell", find("powershell.exe"), &["-NoLogo"]);
        add("Command Prompt", find("cmd.exe"), &[]);
        // bash.exe trong System32 là WSL, nên tìm Git Bash theo nơi cài.
        let git = ["ProgramFiles", "ProgramFiles(x86)", "LocalAppData"]
            .iter()
            .filter_map(std::env::var_os)
            .flat_map(|d| [PathBuf::from(&d).join(r"Git\bin\bash.exe"), PathBuf::from(d).join(r"Programs\Git\bin\bash.exe")])
            .find(|p| p.is_file());
        add("Git Bash", git, &["--login", "-i"]);
        add("WSL", find("wsl.exe"), &[]);
    } else {
        for name in ["bash", "zsh", "fish", "nu", "pwsh"] {
            add(name, find(name), &[]);
        }
    }
    out
}
