use std::path::Path;

fn leading_digits(text: &str) -> Option<String> {
    let digits: String = text
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    (!digits.is_empty()).then(|| format!("{digits:0>4}"))
}

/// Return the episode number prefix from a document name or its parent episode directory,
/// padded to four digits. Numbers longer than four digits are kept intact.
pub fn episode_number(document: &Path) -> Option<String> {
    if let Some(stem) = document.file_stem().and_then(|s| s.to_str()) {
        if let Some(found) = leading_digits(stem) {
            return Some(found);
        }
    }
    let parent = document.parent()?.file_name()?.to_str()?;
    leading_digits(parent)
}

#[cfg(test)]
mod tests {
    use super::episode_number;
    use std::path::Path;

    #[test]
    fn pads_short_episode_numbers_without_truncating_long_ones() {
        for (document, expected) in [
            ("01 集名.md", Some("0001")),
            ("episodes/2 集名.md", Some("0002")),
            ("episodes/0001-殿前归信/剧本.md", Some("0001")),
            ("episodes/12-夜雨/剧本.md", Some("0012")),
            ("0123 集名.md", Some("0123")),
            ("10000 集名.md", Some("10000")),
            ("episodes/集名.md", None),
        ] {
            assert_eq!(
                episode_number(Path::new(document)).as_deref(),
                expected,
                "{document}"
            );
        }
    }
}
