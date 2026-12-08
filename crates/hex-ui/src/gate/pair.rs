//! Pairing pages: the file page the opener shows, the page that makes the
//! device key, the lost-key page and the unpaired refusal.

use super::{PageError, frame};

const SCRIPT: &str = "gate-pair.js";

/// The `file://` page that submits the single-use code to the gate.
#[must_use]
pub fn pair_file_page() -> String {
    "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
<title>Pair this browser with hex-gate</title></head>\
<body><h1>Pair this browser with hex-gate</h1></body></html>\n"
        .to_owned()
}

/// The answer to `POST /pair`: the page that makes and stores the device key.
///
/// # Errors
/// [`PageError::Asset`] when the stylesheet or the script is not embedded.
pub fn pair_page() -> Result<String, PageError> {
    frame(
        "Pairing this browser",
        Some(SCRIPT),
        "<h1>Pairing this browser</h1>\
<p id=\"status\" role=\"status\">Making a key for this browser.</p>\
<form id=\"manual\" hidden>\
<p><label for=\"code\">Code from the terminal</label></p>\
<p><input id=\"code\" name=\"code\" autocomplete=\"off\" autocapitalize=\"characters\" \
spellcheck=\"false\" maxlength=\"16\" required>\
<button type=\"submit\">Pair this browser</button></p></form>\
<noscript><p>Pairing needs JavaScript.</p></noscript>",
    )
}

/// The page for a paired browser whose device key is gone.
///
/// # Errors
/// [`PageError::Asset`] when the stylesheet or the script is not embedded.
pub fn lost_key_page() -> Result<String, PageError> {
    frame(
        "This browser lost its key",
        Some(SCRIPT),
        "<h1>This browser lost its key</h1>\
<p>This browser is paired, but the key it proves itself with is gone. \
Pairing it again takes one click.</p>\
<p><button type=\"button\" id=\"repair\">Pair this browser again</button></p>\
<p id=\"status\" role=\"status\"></p>\
<noscript><p>Pairing needs JavaScript.</p></noscript>",
    )
}

/// The page a browser without a pairing gets on `GET /`. Its script renews the
/// cookie of a browser that kept its key, and the button asks for a pairing page.
///
/// # Errors
/// [`PageError::Asset`] when the stylesheet or the script is not embedded.
pub fn unauthorised_page() -> Result<String, PageError> {
    frame(
        "This browser is not paired",
        Some(SCRIPT),
        "<h1>This browser is not paired</h1>\
<p>Run <code>pair</code> in a terminal on this machine to pair it, or pair it here.</p>\
<p><button type=\"button\" id=\"request\">Pair this browser</button></p>\
<p id=\"status\" role=\"status\"></p>\
<noscript><p>Pairing needs JavaScript.</p></noscript>",
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_unpaired_page_has_the_request_button_and_a_status_line() {
        let html = unauthorised_page().expect("a page");
        assert!(html.contains("<button type=\"button\" id=\"request\">Pair this browser</button>"));
        assert!(html.contains("id=\"status\" role=\"status\""));
        assert!(html.contains("<noscript>"));
    }
}
