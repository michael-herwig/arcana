//! The gate daemon's pages, built over the console's stylesheet and the
//! per-page scripts `assets/gate-<name>.js`. Each page area owns one module
//! and one script bundle, so no two areas write the same file.

mod confirm;
mod overview;
mod pair;

pub use confirm::confirm_page;
pub use overview::overview_page;
pub use pair::{lost_key_page, pair_file_page, pair_page, unauthorised_page};

use crate::asset_url;

/// A gate page that cannot be built.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PageError {
    #[error("asset `{0}` is not embedded")]
    Asset(String),
}

/// The page frame: the stylesheet, the page's own script when it has one, and
/// `body` inside `<main>`.
pub(crate) fn frame(title: &str, script: Option<&str>, body: &str) -> Result<String, PageError> {
    let asset = |file: &str| asset_url(file).ok_or_else(|| PageError::Asset(file.to_owned()));
    let style = asset("hex.css")?;
    let script = match script {
        Some(file) => format!("<script type=\"module\" src=\"{}\"></script>", asset(file)?),
        None => String::new(),
    };
    Ok(format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
<title>{title}</title><link rel=\"stylesheet\" href=\"{style}\">{script}</head>\
<body><main id=\"main\" tabindex=\"-1\">{body}</main></body></html>\n"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_stub_page_builds_and_scripted_pages_link_their_bundle() {
        let scripted = [
            (pair_page(), "gate-pair.js"),
            (lost_key_page(), "gate-pair.js"),
            (unauthorised_page(), "gate-pair.js"),
            (overview_page(), "gate-overview.js"),
            (confirm_page(), "gate-confirm.js"),
        ];
        for (page, bundle) in scripted {
            let html = page.expect("a page");
            assert!(html.starts_with("<!doctype html>"), "{bundle}");
            let url = asset_url(bundle).expect("bundle is embedded");
            assert!(html.contains(&url), "{bundle}");
        }
        assert!(pair_file_page().starts_with("<!doctype html>"));
    }

    #[test]
    fn a_missing_asset_is_named() {
        assert_eq!(
            frame("t", Some("gate-none.js"), ""),
            Err(PageError::Asset("gate-none.js".to_owned()))
        );
    }
}
