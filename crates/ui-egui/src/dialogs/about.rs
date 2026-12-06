//! Help ▸ About: the framework's hosted About dialog over the app's info and the baked credits.

use craft::behavior::IconId;
use craft::ui::patterns::form_dialogs::{AboutInfo, AboutLink, AboutTab, HostedAbout};

use crate::PdfCraftApp;

/// The app's name, version, licenses and source repository.
fn info(embedded: bool) -> AboutInfo {
    let info = AboutInfo::new(
        "PdfCraft",
        tl!("A clean-room, open-source PDF application written in Rust. MIT OR Apache-2.0."),
        pdfcraft_engine::build_info::version(),
    )
    .built_with("Rendering: hayro (bootstrap) · UI: egui · Icons: Lucide (ISC) · Fonts: Inter, JetBrains Mono, Dancing Script (OFL)");
    if embedded {
        info
    } else {
        info.links([AboutLink::new(tl!("Source code on GitHub"), pdfcraft_engine::links::PROJECT_URL).icon(IconId::new("code-xml"))])
    }
}

impl PdfCraftApp {
    /// Opens the About window on `tab` (Help ▸ About, `help.about`).
    pub(crate) fn open_about(&mut self, tab: AboutTab) {
        crate::dialogs::host::open(self, HostedAbout::new(info(self.embedded), crate::credits_data::credits()).tab(tab));
    }

    /// Opens the source repository when the user activates the link in About.
    pub(crate) fn about_pass(&mut self, _ctx: &egui::Context) {
        let Some(url) = self.dialogs.get_mut::<HostedAbout>().and_then(HostedAbout::take_link) else {
            return;
        };
        self.open_url(&url);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn about_links_to_this_projects_source_only() {
        let info = super::info(false);
        assert_eq!(info.links.len(), 1);
        assert_eq!(info.links[0].url, pdfcraft_engine::links::PROJECT_URL);
        assert_eq!(info.links[0].icon, Some(craft::behavior::IconId::new("code-xml")));
    }
}
