//! Busca de programas no PATH do sistema aínda que se instalasen coa app aberta.
//!
//! Un proceso de Windows herda o PATH ao arrancar e non se entera de que despois se instalou algo (o instalador de FFmpeg,
//! winget, Scoop...). Por iso, se un programa non aparece, volve ler o PATH do sistema e o do usuario desde o rexistro e
//! tenta de novo, sen pedir que se reinicie a app.

use std::path::PathBuf;

/// Xunta os PATH do sistema, do usuario e o actual sen repetir cartafoles (en Windows non importan as maiúsculas).
pub fn merge_paths(machine: &str, user: &str, current: &str) -> String {
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<&str> = Vec::new();
    for dir in [machine, user, current].iter().flat_map(|p| p.split(';')) {
        let dir = dir.trim();
        if dir.is_empty() {
            continue;
        }
        let key = if cfg!(windows) { dir.trim_end_matches('\\').to_lowercase() } else { dir.to_string() };
        if seen.insert(key) {
            out.push(dir);
        }
    }
    out.join(";")
}

/// Expande as variables `%NOME%` dun valor do rexistro.
pub fn expand_vars(v: &str) -> String {
    let mut out = String::new();
    let mut rest = v;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 1..];
        match tail.find('%') {
            Some(j) => {
                out.push_str(&std::env::var(&tail[..j]).unwrap_or_default());
                rest = &tail[j + 1..];
            }
            None => {
                out.push('%');
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Volve ler o PATH de Windows e póneo no proceso. Non fai nada noutros sistemas.
#[cfg(windows)]
pub fn refresh() {
    fn read(key: &str) -> String {
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new("reg");
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let Ok(out) = cmd.args(["query", key, "/v", "Path"]).output() else { return String::new() };
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        text.lines()
            .find(|l| l.trim_start().starts_with("Path"))
            .and_then(|l| l.split("REG_EXPAND_SZ").nth(1).or_else(|| l.split("REG_SZ").nth(1)))
            .map(|v| expand_vars(v.trim()))
            .unwrap_or_default()
    }
    let machine = read(r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment");
    let user = read(r"HKCU\Environment");
    let current = std::env::var("PATH").unwrap_or_default();
    std::env::set_var("PATH", merge_paths(&machine, &user, &current));
}
#[cfg(not(windows))]
pub fn refresh() {}

/// Como `which::which`, pero se non o atopa volve ler o PATH do sistema (como moito unha vez cada dous segundos, que isto lanza `reg`).
pub fn which(name: &str) -> Option<PathBuf> {
    if let Ok(p) = ::which::which(name) {
        return Some(p);
    }
    if !cfg!(windows) {
        return None;
    }
    static LAST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
    {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if last.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(2)) {
            return None;
        }
        *last = Some(std::time::Instant::now());
    }
    refresh();
    ::which::which(name).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xunta_sen_repetir_e_respecta_a_orde() {
        let m = merge_paths("C:\\a;C:\\b\\", "C:\\c;;C:\\A", "C:\\b;C:\\d");
        let items: Vec<&str> = m.split(';').collect();
        if cfg!(windows) {
            assert_eq!(items, ["C:\\a", "C:\\b\\", "C:\\c", "C:\\d"]);
        } else {
            assert_eq!(items, ["C:\\a", "C:\\b\\", "C:\\c", "C:\\A", "C:\\b", "C:\\d"]);
        }
    }

    #[test]
    fn expande_variables() {
        std::env::set_var("TRASNO_SYSPATH_T", "X");
        assert_eq!(expand_vars("%TRASNO_SYSPATH_T%\\bin;100%"), "X\\bin;100%");
    }

    #[test]
    fn repetir_a_chamada_non_enche_o_path() {
        let a = merge_paths("C:\\a", "C:\\b", "C:\\c");
        let b = merge_paths("C:\\a", "C:\\b", &a);
        assert_eq!(a, b);
    }
}
