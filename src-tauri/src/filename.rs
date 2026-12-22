//! Clip filename helpers (matches frontend `src/lib/filename.ts` + `formatFilenameTime`).

/// Filename-safe time token, e.g. `01m12s` or `01h01m01s` (whole seconds).
pub fn format_filename_time(secs: f64) -> String {
    let whole = secs.max(0.0).floor() as u64;
    let hours = whole / 3600;
    let minutes = (whole % 3600) / 60;
    let seconds = whole % 60;

    if hours > 0 {
        format!("{hours:02}h{minutes:02}m{seconds:02}s")
    } else {
        format!("{minutes:02}m{seconds:02}s")
    }
}

/// Strip path-unsafe chars, collapse whitespace. Empty result becomes `"clip"`.
pub fn sanitize_title(title: &str) -> String {
    // Replace / \ ? % * : | " < > and control chars with space (matches TS).
    let cleaned: String = title
        .chars()
        .map(|c| match c {
            '/' | '\\' | '?' | '%' | '*' | ':' | '|' | '"' | '<' | '>' => ' ',
            c if (c as u32) <= 0x1f || c == '\u{7f}' => ' ',
            c => c,
        })
        .collect();

    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        "clip".to_string()
    } else {
        collapsed
    }
}

/// `{sanitized}_{start}-{end}.{ext}` using filename time tokens.
/// `ext` should be without a leading dot (e.g. `"mp4"`, `"m4a"`).
pub fn build_clip_filename(title: &str, start_secs: f64, end_secs: f64, ext: &str) -> String {
    let safe = sanitize_title(title);
    let start = format_filename_time(start_secs);
    let end = format_filename_time(end_secs);
    let ext = ext.trim_start_matches('.');
    let ext = if ext.is_empty() { "mp4" } else { ext };
    // Reserve room for duplicate numbering on filesystems with 255-byte names.
    let suffix = format!("_{start}-{end}.{ext}");
    let mut limit = safe.len().min(240usize.saturating_sub(suffix.len()));
    while !safe.is_char_boundary(limit) {
        limit -= 1;
    }
    format!("{}{suffix}", safe[..limit].trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_filename_time_tokens() {
        assert_eq!(format_filename_time(72.0), "01m12s");
        assert_eq!(format_filename_time(3661.0), "01h01m01s");
    }

    #[test]
    fn sanitize_strips_unsafe_and_collapses() {
        assert_eq!(
            sanitize_title(r#"My Video: "Cool"/Thing?"#),
            "My Video Cool Thing"
        );
        assert_eq!(sanitize_title("  a   b  "), "a b");
    }

    #[test]
    fn preserves_unicode_and_time_suffix_for_long_names() {
        let name = build_clip_filename(&"💎".repeat(90), 0.0, 60.0, "mp4");
        assert_eq!(name, format!("{}_00m00s-01m00s.mp4", "💎".repeat(55)));
    }

    #[test]
    fn build_clip_filename_format() {
        assert_eq!(
            build_clip_filename("Hello World", 72.0, 105.0, "mp4"),
            "Hello World_01m12s-01m45s.mp4"
        );
        assert_eq!(
            build_clip_filename("Hello World", 72.0, 105.0, "m4a"),
            "Hello World_01m12s-01m45s.m4a"
        );
    }
}
