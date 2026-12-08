/// Tags are `#word` tokens in a memo: lowercase, de-duplicated, in first-seen order.
/// The tag is the leading run of ASCII letters, digits, `-` and `_` after the `#`;
/// a token with an empty run is ignored.
pub fn extract_tags(memo: &str) -> Vec<String> {
    let mut tags: Vec<String> = Vec::new();
    for word in memo.split_whitespace() {
        let Some(rest) = word.strip_prefix('#') else { continue };
        let tag: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect::<String>()
            .to_ascii_lowercase();
        if !tag.is_empty() && !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    tags
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags() {
        assert_eq!(extract_tags("shop #Food, #food #a-b ## #"), vec!["food", "a-b"]);
        assert!(extract_tags("no tags here").is_empty());
    }
}
