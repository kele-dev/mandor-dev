//! A web address that an agent wrote or that a program's maker has, opened in the user's own browser.
//! The window shows the whole address first and asks again here only after a second click.

use tauri::Url;

/// The address as the browser gets it, or `None` when it is not a plain web page: no files, no other
/// programs (`mandor:`, `ms-settings:`), and no name in front of the site that hides where it goes.
fn web_page(address: &str) -> Option<Url> {
    if address.len() > 2000 || address.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let url = Url::parse(address).ok()?;
    let plain = matches!(url.scheme(), "http" | "https")
        && url.host_str().is_some_and(|host| !host.is_empty())
        && url.username().is_empty()
        && url.password().is_none();
    plain.then_some(url)
}

#[tauri::command(async)]
pub fn open_address(address: String) -> Result<(), String> {
    let url = web_page(&address).ok_or_else(|| {
        mandor_core::tr(
            "Only web addresses with http or https can be opened",
            "Hanya alamat web dengan http atau https yang bisa dibuka",
        )
        .to_string()
    })?;
    mandor_proc::open_in_browser(url.as_str()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::web_page;

    #[test]
    fn only_plain_web_pages_open() {
        for good in [
            "https://example.com/a?b=c#d",
            "http://localhost:3000/",
            "https://xn--mnchen-3ya.example/",
        ] {
            assert_eq!(web_page(good).map(String::from).as_deref(), Some(good));
        }
        // A name in other letters goes to the browser in the plain ones, as the window showed it.
        assert_eq!(
            web_page("https://münchen.example/")
                .map(String::from)
                .as_deref(),
            Some("https://xn--mnchen-3ya.example/")
        );
        let long = format!("https://example.com/{}", "a".repeat(2000));
        for bad in [
            "",
            "example.com",
            "file:///C:/Windows/System32/calc.exe",
            "C:\\Windows\\System32\\calc.exe",
            "\\\\server\\share",
            "javascript:alert(1)",
            "mandor://open-task?task=1",
            "ms-settings:privacy",
            "mailto:a@b.example",
            "https://bank.example@evil.example/",
            "https://a.example/ --flag",
            "https://a.example/\nb",
            "https://",
            &long,
        ] {
            assert!(web_page(bad).is_none(), "{bad}");
        }
    }
}
