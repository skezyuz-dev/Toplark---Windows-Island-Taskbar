//! Where Claude Code keeps its files and its program.
use std::ffi::OsString;
use std::path::PathBuf;

/// Reads one environment variable. Everything that depends on the surroundings goes through this,
/// so tests can never reach the real Claude folder.
pub type Env = dyn Fn(&str) -> Option<OsString> + Send + Sync;

pub fn system_env(name: &str) -> Option<OsString> {
    std::env::var_os(name)
}

fn var(env: &Env, name: &str) -> Option<PathBuf> {
    env(name).filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn home(env: &Env) -> Option<PathBuf> {
    var(env, if cfg!(windows) { "USERPROFILE" } else { "HOME" })
}

/// `~/.claude`, or where `CLAUDE_CONFIG_DIR` moved it.
pub fn claude_dir(env: &Env) -> Option<PathBuf> {
    var(env, "CLAUDE_CONFIG_DIR").or_else(|| Some(home(env)?.join(".claude")))
}

fn on_path(env: &Env, names: &[&str]) -> Option<PathBuf> {
    let path = env("PATH")?;
    std::env::split_paths(&path).flat_map(|d| names.iter().map(move |n| d.join(n))).find(|p| p.is_file())
}

pub fn installed(env: &Env) -> bool {
    let names: &[&str] = if cfg!(windows) { &["claude.exe", "claude.cmd"] } else { &["claude"] };
    let known = [
        home(env).map(|h| h.join(".local").join("bin").join(names[0])),
        var(env, "APPDATA").map(|a| a.join("npm").join("claude.cmd")),
    ];
    known.into_iter().flatten().any(|p| p.is_file()) || on_path(env, names).is_some()
}

/// Claude Code runs status line commands through Git Bash when it finds one, else through PowerShell.
pub fn git_bash(env: &Env) -> bool {
    if !cfg!(windows) || var(env, "CLAUDE_CODE_GIT_BASH_PATH").is_some_and(|p| p.is_file()) {
        return true;
    }
    let bash = |root: PathBuf| root.join("bin").join("bash.exe").is_file();
    let programs = [var(env, "ProgramFiles"), var(env, "ProgramW6432"), var(env, "ProgramFiles(x86)"), var(env, "LOCALAPPDATA").map(|l| l.join("Programs"))];
    programs.into_iter().flatten().any(|p| bash(p.join("Git")))
        || on_path(env, &["git.exe"]).and_then(|g| Some(g.parent()?.parent()?.to_path_buf())).is_some_and(bash)
}
