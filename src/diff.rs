use crate::text::is_secret_key;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiffLine {
    Same(String),
    Add(String),
    Del(String),
    Skip(usize),
}

const MAX_CELLS: usize = 4_000_000;

pub fn lines(a: &str, b: &str) -> Option<Vec<DiffLine>> {
    let a_lines: Vec<&str> = a.lines().collect();
    let b_lines: Vec<&str> = b.lines().collect();
    let n = a_lines.len();
    let m = b_lines.len();
    if n.saturating_mul(m) > MAX_CELLS {
        return None;
    }
    let cols = m + 1;
    let mut dp = vec![0u32; (n + 1) * cols];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            dp[i * cols + j] = if a_lines[i] == b_lines[j] {
                dp[(i + 1) * cols + (j + 1)] + 1
            } else {
                dp[(i + 1) * cols + j].max(dp[i * cols + (j + 1)])
            };
        }
    }
    let mut raw = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if a_lines[i] == b_lines[j] {
            raw.push(DiffLine::Same(a_lines[i].to_owned()));
            i += 1;
            j += 1;
        } else if dp[(i + 1) * cols + j] >= dp[i * cols + (j + 1)] {
            raw.push(DiffLine::Del(a_lines[i].to_owned()));
            i += 1;
        } else {
            raw.push(DiffLine::Add(b_lines[j].to_owned()));
            j += 1;
        }
    }
    while i < n {
        raw.push(DiffLine::Del(a_lines[i].to_owned()));
        i += 1;
    }
    while j < m {
        raw.push(DiffLine::Add(b_lines[j].to_owned()));
        j += 1;
    }
    Some(fold_context(raw))
}

fn fold_context(raw: Vec<DiffLine>) -> Vec<DiffLine> {
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if matches!(raw[i], DiffLine::Same(_)) {
            let start = i;
            while i < raw.len() && matches!(raw[i], DiffLine::Same(_)) {
                i += 1;
            }
            let len = i - start;
            if len >= 7 {
                out.extend(raw[start..start + 3].iter().cloned());
                out.push(DiffLine::Skip(len - 6));
                out.extend(raw[i - 3..i].iter().cloned());
            } else {
                out.extend(raw[start..i].iter().cloned());
            }
        } else {
            out.push(raw[i].clone());
            i += 1;
        }
    }
    out
}

pub fn mask_line(line: &str, patterns: &[String]) -> String {
    let trimmed = line.trim_start();
    let indent_len = line.len() - trimmed.len();
    let (prefix, rest) = if let Some(after) = trimmed.strip_prefix("- ") {
        (&line[..indent_len + 2], after)
    } else {
        (&line[..indent_len], trimmed)
    };
    let rest_unquoted = rest.trim_start_matches(['"', '\'']);
    if let Some((key, _val)) = rest_unquoted.split_once('=') {
        let clean_key = key.trim();
        if !clean_key.is_empty() && is_secret_key(clean_key, patterns) {
            let eq_pos = rest.find('=').unwrap_or(0);
            return format!("{prefix}{}=••••••", &rest[..eq_pos]);
        }
    }
    if let Some((key, val)) = rest.split_once(':')
        && !val.trim().is_empty()
    {
        let clean_key = key.trim().trim_matches(['"', '\'']);
        if !clean_key.is_empty() && is_secret_key(clean_key, patterns) {
            return format!("{prefix}{key}: ••••••");
        }
    }
    line.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_del_and_fold() {
        let a = (1..=10)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let b = (1..=10)
            .map(|i| {
                if i == 10 {
                    "line 10 changed".into()
                } else {
                    format!("line {i}")
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        let diff = lines(&a, &b).unwrap();
        assert!(diff.contains(&DiffLine::Skip(3)));
        assert!(diff.contains(&DiffLine::Del("line 10".into())));
        assert!(diff.contains(&DiffLine::Add("line 10 changed".into())));
    }

    #[test]
    fn identical_and_too_large() {
        let s = "a\nb\nc";
        let diff = lines(s, s).unwrap();
        assert_eq!(
            diff,
            vec![
                DiffLine::Same("a".into()),
                DiffLine::Same("b".into()),
                DiffLine::Same("c".into()),
            ]
        );
        let big = "x\n".repeat(2001);
        assert!(lines(&big, &big).is_none());
    }

    #[test]
    fn masks_secret_lines() {
        let patterns = vec!["PASS".into(), "TOKEN".into(), "SECRET".into()];
        assert_eq!(
            mask_line("      - DB_PASSWORD=hunter2", &patterns),
            "      - DB_PASSWORD=••••••"
        );
        assert_eq!(
            mask_line("      API_TOKEN: my-token-123", &patterns),
            "      API_TOKEN: ••••••"
        );
        assert_eq!(mask_line("      PORT: 8080", &patterns), "      PORT: 8080");
        assert_eq!(mask_line("    secrets:", &patterns), "    secrets:");
    }
}
