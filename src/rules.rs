// SPDX-License-Identifier: GPL-3.0-or-later
//! Review comments turned into lasting project rules: appended as bullets under a
//! "Review rules" heading of CLAUDE.md (or the configured `rules_file`), so the agent
//! follows them in every later session, not just this turn.

use std::path::Path;

/// The heading project rules are added under.
pub const HEADING: &str = "## Review rules";

/// One bullet per rule, on one line.
fn bullet(rule: &str) -> String {
    format!(
        "- {}",
        rule.split_whitespace().collect::<Vec<_>>().join(" ")
    )
}

/// `text` with `rules` added under the heading, which is created at the end if
/// missing. Rules already there are skipped. Keeps the file's line endings.
pub fn add_to(text: &str, rules: &[String]) -> String {
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    let new: Vec<String> = rules
        .iter()
        .filter(|r| !r.trim().is_empty())
        .map(|r| bullet(r))
        .filter(|b| !lines.iter().any(|l| l.trim() == b))
        .collect();
    if new.is_empty() {
        return text.to_owned();
    }
    match lines.iter().position(|l| l.trim() == HEADING) {
        Some(h) => {
            // The section ends at the next heading of the same or a higher level.
            let end = lines[h + 1..]
                .iter()
                .position(|l| l.starts_with("# ") || l.starts_with("## "))
                .map_or(lines.len(), |p| h + 1 + p);
            let mut at = end;
            while at > h + 1 && lines[at - 1].trim().is_empty() {
                at -= 1;
            }
            let mut insert = if at == h + 1 {
                vec![String::new()]
            } else {
                Vec::new()
            };
            insert.extend(new);
            if end < lines.len() && at == end {
                insert.push(String::new());
            }
            lines.splice(at..at, insert);
        }
        None => {
            while lines.last().is_some_and(|l| l.trim().is_empty()) {
                lines.pop();
            }
            if !lines.is_empty() {
                lines.push(String::new());
            }
            lines.push(HEADING.to_owned());
            lines.push(String::new());
            lines.extend(new);
        }
    }
    let mut out = lines.join(nl);
    out.push_str(nl);
    out
}

/// Add `rules` to `file` (relative to `repo`).
pub fn append(repo: &Path, file: &str, rules: &[String]) -> Result<(), String> {
    let path = repo.join(file);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let out = add_to(&text, rules);
    if out != text {
        std::fs::write(&path, out).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn adds_a_section_or_extends_it() {
        assert_eq!(
            add_to("", &r(&["Never unwrap"])),
            "## Review rules\n\n- Never unwrap\n"
        );
        let t = "# Proj\n\nIntro.\n\n";
        assert_eq!(
            add_to(t, &r(&["a  b\nc"])),
            "# Proj\n\nIntro.\n\n## Review rules\n\n- a b c\n"
        );
        let t = "# P\n\n## Review rules\n\n- old\n\n## Other\nx\n";
        assert_eq!(
            add_to(t, &r(&["new", "old"])),
            "# P\n\n## Review rules\n\n- old\n- new\n\n## Other\nx\n"
        );
        // Nothing new: unchanged, byte for byte. CRLF files stay CRLF.
        assert_eq!(add_to(t, &r(&["old", " "])), t);
        assert_eq!(
            add_to("x\r\n", &r(&["y"])),
            "x\r\n\r\n## Review rules\r\n\r\n- y\r\n"
        );
    }
}
