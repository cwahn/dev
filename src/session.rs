use anstyle::Style;
use shellexpand::tilde;
use std::path::Path;
use std::process::{Command, Stdio};

pub fn cmd_ls() {
    let sessions = list_dev_sessions();
    if sessions.is_empty() {
        println!("(no dev sessions)");
        return;
    }

    let bold = Style::new().bold();
    println!(
        "{:<30} {:<12} {}",
        styled("NAME", bold),
        styled("PANES", bold),
        styled("PATH", bold)
    );
    println!("{:-<30} {:-<12} {:-<}", "", "", "");

    for (name, panes, path) in &sessions {
        println!("{:<30} {:<12} {}", name, panes, path);
    }
}

pub fn cmd_kill(name: &str) {
    if !session_exists(name) {
        eprintln!("dev: session '{}' not found", name);
        std::process::exit(1);
    }
    if !is_dev_session(name) {
        eprintln!(
            "dev: '{}' is not a dev session (use 'tmux kill-session -t {}' to force)",
            name, name
        );
        std::process::exit(1);
    }

    let output = Command::new("tmux")
        .args(["kill-session", "-t", name])
        .output();

    match output {
        Ok(o) if o.status.success() => {
            println!("dev: killed session '{}'", name);
        }
        _ => {
            eprintln!("dev: failed to kill session '{}'", name);
            std::process::exit(1);
        }
    }
}

pub fn cmd_create(target: &str, force_new: bool) {
    let expanded = tilde(target).into_owned();

    let abs_target = match std::fs::canonicalize(&expanded) {
        Ok(p) => p,
        Err(_) => {
            eprintln!("dev: '{}' does not exist", target);
            std::process::exit(1);
        }
    };

    let dir = if abs_target.is_file() {
        abs_target.parent().unwrap().to_path_buf()
    } else {
        abs_target.clone()
    };

    let name = derive_session_name(&dir);
    if name.is_empty() {
        eprintln!(
            "dev: could not derive session name from '{}'",
            dir.display()
        );
        std::process::exit(1);
    }

    let final_name = resolve_session_name(&name, force_new);

    let dir_str = dir.to_string_lossy().to_string();

    let status = Command::new("tmux")
        .args([
            "new-session",
            "-d",
            "-s",
            &final_name,
            "-c",
            &dir_str,
            "-n",
            &final_name,
        ])
        .status();

    match status {
        Ok(s) if s.success() => {}
        _ => {
            eprintln!("dev: failed to create tmux session '{}'", final_name);
            std::process::exit(1);
        }
    }

    Command::new("tmux")
        .args(["set-option", "-t", &final_name, "@dev-session", "1"])
        .status()
        .ok();

    let opencode_pane = Command::new("tmux")
        .args([
            "split-window",
            "-h",
            "-P",
            "-d",
            "-c",
            &dir_str,
            "-t",
            &format!("{}:0.0", final_name),
            "-p",
            "25",
            "-F",
            "#{pane_id}",
        ])
        .output();

    Command::new("tmux")
        .args([
            "split-window",
            "-v",
            "-d",
            "-c",
            &dir_str,
            "-t",
            &format!("{}:0.0", final_name),
            "-p",
            "33",
        ])
        .status()
        .ok();

    let nvim_cmd = if abs_target.is_file() {
        let escaped = shell_escape(&abs_target.to_string_lossy());
        format!("nvim {}", escaped)
    } else {
        "nvim .".to_string()
    };

    Command::new("tmux")
        .args([
            "send-keys",
            "-t",
            &format!("{}:0.0", final_name),
            &nvim_cmd,
            "Enter",
        ])
        .status()
        .ok();

    if let Ok(output) = opencode_pane {
        if output.status.success() {
            let pane_id = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !pane_id.is_empty() {
                Command::new("tmux")
                    .args(["send-keys", "-t", &pane_id, "opencode . --port", "Enter"])
                    .status()
                    .ok();
            }
        }
    }

    attach_session(&final_name);
}

pub fn get_session_names() -> Vec<String> {
    list_dev_sessions()
        .into_iter()
        .map(|(name, _, _)| name)
        .collect()
}

fn styled(text: &str, style: Style) -> String {
    format!("{}{}{}", style.render(), text, style.render_reset())
}

fn list_dev_sessions() -> Vec<(String, String, String)> {
    let output = Command::new("tmux")
        .args([
            "list-sessions",
            "-F",
            "#{session_name}|#{session_windows}|#{session_path}",
        ])
        .output();

    let stdout = match output {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).to_string(),
        _ => return vec![],
    };

    let mut sessions = Vec::new();
    for line in stdout.lines() {
        let parts: Vec<&str> = line.splitn(3, '|').collect();
        if parts.len() < 3 || parts[0].is_empty() {
            continue;
        }

        let dev_check = Command::new("tmux")
            .args(["show-options", "-t", parts[0], "-v", "@dev-session"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output();

        if let Ok(o) = dev_check {
            if o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == "1" {
                sessions.push((
                    parts[0].to_string(),
                    parts[1].to_string(),
                    parts[2].to_string(),
                ));
            }
        }
    }
    sessions
}

fn session_exists(name: &str) -> bool {
    Command::new("tmux")
        .args(["has-session", "-t", name])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn is_dev_session(name: &str) -> bool {
    let output = Command::new("tmux")
        .args(["show-options", "-t", name, "-v", "@dev-session"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output();

    match output {
        Ok(o) if o.status.success() => {
            String::from_utf8_lossy(&o.stdout).trim() == "1"
        }
        _ => false,
    }
}

fn resolve_session_name(name: &str, force_new: bool) -> String {
    if !session_exists(name) {
        return name.to_string();
    }

    if !force_new {
        attach_session(name);
        std::process::exit(0);
    }

    let mut i = 1;
    loop {
        let candidate = format!("{}-{}", name, i);
        if !session_exists(&candidate) {
            return candidate;
        }
        i += 1;
    }
}

fn attach_session(name: &str) {
    let inside_tmux = std::env::var("TMUX").is_ok();

    let result = if inside_tmux {
        Command::new("tmux")
            .args(["switch-client", "-t", name])
            .status()
    } else {
        Command::new("tmux")
            .args(["attach-session", "-t", name])
            .status()
    };

    match result {
        Ok(s) if s.success() => {}
        _ => {
            eprintln!("dev: failed to attach to session '{}'", name);
            std::process::exit(1);
        }
    }
}

fn derive_session_name(dir: &Path) -> String {
    dir.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect()
}

fn shell_escape(s: &str) -> String {
    if s.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-' || c == '/')
    {
        return s.to_string();
    }
    format!("'{}'", s.replace('\'', "'\\''"))
}
