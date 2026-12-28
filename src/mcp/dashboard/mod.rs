//! Browser dashboard assets, embedded at compile time.

const INDEX_HTML: &str = include_str!("index.html");
const STYLE_CSS: &str = include_str!("style.css");
const APP_JS: &str = include_str!("app.js");

pub(super) fn dashboard_html() -> String {
    INDEX_HTML.to_string()
}

pub(super) fn style_css() -> &'static str {
    STYLE_CSS
}

pub(super) fn app_js() -> &'static str {
    APP_JS
}
