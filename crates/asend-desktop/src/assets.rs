use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/ui_assets.rs"));

pub(crate) fn style_css() -> &'static str {
    static STYLE_CSS: OnceLock<String> = OnceLock::new();
    STYLE_CSS.get_or_init(|| STYLE_CSS_PARTS.concat()).as_str()
}

pub(crate) fn app_js() -> &'static str {
    static APP_JS: OnceLock<String> = OnceLock::new();
    APP_JS.get_or_init(|| APP_JS_PARTS.concat()).as_str()
}
