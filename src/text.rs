use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
pub fn truncate_width(s: &str, w: usize) -> String {
    if s.width() <= w {
        return s.into();
    }
    if w == 0 {
        return String::new();
    }
    let mut width = 0;
    let mut text: String = s
        .chars()
        .take_while(|c| {
            width += c.width().unwrap_or_default();
            width < w
        })
        .collect();
    text.push('…');
    text
}
pub fn column(s: &str, w: usize) -> String {
    let mut out = truncate_width(s, w);
    out.push_str(&" ".repeat(w.saturating_sub(out.width())));
    out
}
#[test]
fn widths() {
    assert_eq!(truncate_width("한글ab", 4), "한…");
    assert_eq!(column("한", 3), "한 ");
    assert_eq!(truncate_width("abc", 0), "")
}
pub fn fmt_bytes(n: u64) -> String {
    let mut v = n as f64;
    let mut unit = "B";
    for u in ["KiB", "MiB", "GiB", "TiB"] {
        if v < 1024. {
            break;
        }
        v /= 1024.;
        unit = u;
    }
    format!("{v:.1}{unit}")
}
#[test]
fn bytes() {
    assert_eq!(fmt_bytes(1536), "1.5KiB");
    assert_eq!(fmt_bytes(0), "0.0B")
}
pub fn plain(input: &str) -> String {
    sanitize_ansi(input).1
}
pub fn is_secret_key(key: &str, patterns: &[String]) -> bool {
    let key = key.to_uppercase();
    patterns.iter().any(|p| key.contains(&p.to_uppercase()))
}
pub fn sanitize_ansi(input: &str) -> (String, String) {
    let mut styled = String::new();
    let mut out = String::new();
    let mut chars = input.chars();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' => match chars.next() {
                Some('[') => {
                    let mut params = String::new();
                    for b in chars.by_ref() {
                        if ('@'..='~').contains(&b) {
                            if b == 'm'
                                && params
                                    .chars()
                                    .all(|c| c.is_ascii_digit() || c == ';' || c == ':')
                            {
                                styled.push_str("\x1b[");
                                styled.push_str(&params);
                                styled.push('m');
                            }
                            break;
                        }
                        params.push(b);
                    }
                }
                Some(']' | 'P' | '_' | '^') => {
                    let mut esc = false;
                    for b in chars.by_ref() {
                        if b == '\x07' || (esc && b == '\\') {
                            break;
                        }
                        esc = b == '\x1b'
                    }
                }
                _ => {}
            },
            '\t' => {
                out.push_str("    ");
                styled.push_str("    ")
            }
            _ if !c.is_control() => {
                out.push(c);
                styled.push(c)
            }
            _ => {}
        }
    }
    (styled, out)
}
#[test]
fn strip_controls() {
    assert_eq!(plain("\x1b[31mred\x1b[2K\t!\n"), "red    !")
}
#[test]
fn ansi() {
    let (styled, plain) = sanitize_ansi("\x1b[31mred\x1b[0m\x1b[2K\t\x1b]0;bad\x07!");
    assert_eq!(styled, "\x1b[31mred\x1b[0m    !");
    assert_eq!(plain, "red    !")
}
