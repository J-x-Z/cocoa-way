//! Update controls shared by the status menu, settings and offscreen AppKit tests.

use objc2::rc::Retained;
use objc2_app_kit::{NSButton, NSMenuItem};
use objc2_foundation::{MainThreadMarker, NSString};

use crate::i18n::{Language, tr, tr_for, tr_format};

pub(crate) fn checkbox(
    language: Language,
    enabled: bool,
    mtm: MainThreadMarker,
) -> Retained<NSButton> {
    let label = tr_for(language, "Check for Cocoa-Way updates at startup");
    unsafe {
        let button =
            NSButton::checkboxWithTitle_target_action(&NSString::from_str(&label), None, None, mtm);
        button.setState(isize::from(enabled));
        button
    }
}

pub(crate) fn render(item: &NSMenuItem, button: Option<&NSButton>, version: Option<&str>) {
    let title = version.map(|v| tr_format("Cocoa-Way {version} is available", &[("version", v)]));
    unsafe {
        if let Some(text) = &title {
            item.setTitle(&NSString::from_str(text));
        }
        item.setHidden(title.is_none());
        if let Some(button) = button {
            let short = match (version, button.image().is_some()) {
                (Some(n), _) if n.len() <= 10 => format!(" ↑ {n}"),
                (Some(_), _) => " ↑".to_string(),
                (None, true) => String::new(),
                (None, false) => "CW".to_string(),
            };
            let tooltip = title.unwrap_or_else(|| {
                tr("Cocoa-Way: applications, connections and diagnostics").into_owned()
            });
            button.setTitle(&NSString::from_str(&short));
            button.setToolTip(Some(&NSString::from_str(&tooltip)));
        }
    }
}
