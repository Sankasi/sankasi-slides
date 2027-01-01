use craft::ui::dialog::{DialogHost, DialogId};
use craft::ui::patterns::form_dialogs::{AboutImage, AboutInfo, AboutLayout, AboutLink, AboutTab, HostedAbout};
use deckcraft_engine::links;
use serde_json::Value;

use crate::SlideApp;

/// Product information shared by every opening of About.
fn about_info(show_community: bool) -> AboutInfo {
    let info = AboutInfo::new(
        crate::flavor::app_name(),
        format!(
            "{}\n{}",
            tl!("Presentations and slide shows, rebuilt from scratch in pure Rust."),
            tl!("An open-source, clean-room project. Not affiliated with Microsoft.")
        ),
        build_version(),
    )
    .mark(AboutImage::svg(crate::flavor::app_name(), include_bytes!("../../../../assets/app-icon/deckcraft-mark.svg")));
    let _ = (show_community, links::DISCORD, AboutLink::new("", ""));
    info.built_with(tl!("MIT OR Apache-2.0 · © 2026 Sankasi"))
}

/// "Version X.Y.Z", with the build of [`build_version`].
pub fn version_line() -> String {
    format!("Version {}", build_version())
}

/// "X.Y.Z" plus, for release builds, the short commit and build date. The version comes from
/// `[workspace.package] version` (the single source of truth, `cargo xtask version`); the release
/// workflow sets `DECKCRAFT_BUILD_SHA` / `DECKCRAFT_BUILD_DATE` at build time.
fn build_version() -> String {
    let mut s = crate::flavor::version().to_string();
    let sha = option_env!("DECKCRAFT_BUILD_SHA").map(|s| s.get(..9).unwrap_or(s)).filter(|s| !s.is_empty());
    let date = option_env!("DECKCRAFT_BUILD_DATE").filter(|s| !s.is_empty());
    match (sha, date) {
        (Some(sha), Some(date)) => s.push_str(&format!(" ({sha}, {date})")),
        (Some(x), None) | (None, Some(x)) => s.push_str(&format!(" ({x})")),
        (None, None) => {}
    }
    s
}

/// Opens the product information or the requested credits tab.
pub(crate) fn open(app: &mut SlideApp, _ctx: &egui::Context, host: &mut DialogHost, params: &Value) -> Result<Option<DialogId>, String> {
    let tab = match params.get("tab").and_then(Value::as_str) {
        Some("contributors") => AboutTab::Contributors,
        Some("models") => AboutTab::About,
        _ => AboutTab::About,
    };
    Ok(Some(host.open(HostedAbout::new(about_info(!app.hide_about_community_link), super::credits::credits()).layout(AboutLayout::Column).tab(tab))))
}

/// Opens each activated product or contributor link once, including across passes of a frame.
pub(crate) fn pump(app: &mut SlideApp, _ctx: &egui::Context, host: &mut DialogHost) {
    if let Some(url) = host.get_mut::<HostedAbout>().and_then(HostedAbout::take_link) {
        app.open_url(&url);
    }
}

#[cfg(test)]
mod tests {
    use egui_kittest::kittest::Queryable as _;
    use serde_json::json;

    use super::about_info;
    use crate::{Services, SlideApp};

    fn about(hide_community: bool) -> egui_kittest::Harness<'static, SlideApp> {
        let mut harness = crate::test_harness::harness(deckcraft_engine::Session::with_new(), Services::default());
        if hide_community {
            harness.state_mut().hide_about_community_link();
        }
        harness.state_mut().run("app.about", json!({})).unwrap();
        harness.run_steps(3);
        harness
    }

    #[test]
    fn about_info_names_only_sankasi() {
        let info = about_info(false);
        assert_eq!(info.app_name.as_str(), crate::flavor::app_name());
        assert_eq!(info.built_with.as_str(), "MIT OR Apache-2.0 · © 2026 Sankasi");
        for text in [info.blurb.as_str(), info.built_with.as_str()] {
            assert!(!text.contains("ArtCraft"), "upstream name in {text:?}");
            assert!(!text.contains("DeckCraft"), "upstream name in {text:?}");
        }
        assert!(info.links.is_empty(), "About has no upstream links");
    }

    #[test]
    fn about_has_no_upstream_links() {
        // Sankasi Slides has no account, community or updater links: the About page
        // names no upstream site in either mode.
        for hide in [false, true] {
            let h = about(hide);
            assert!(h.query_by_label("Join our community on Discord").is_none());
            assert!(h.query_by_label("getartcraft.com/apps/deckcraft").is_none());
            assert!(h.query_by_label("Source on GitHub").is_none());
        }
    }
}
