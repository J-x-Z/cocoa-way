#![allow(dead_code)]
#[path = "../src/i18n.rs"]
#[allow(unused_imports)] // This standalone harness does not run nested #[test] items.
mod i18n;
#[path = "../src/macos_preferences.rs"]
mod macos_preferences;
#[path = "../src/container_mode/native_layout.rs"]
mod native_layout;
#[path = "../src/app_update/controls.rs"]
mod update_controls;

use native_layout::{self as ui, ResponsiveActions, ScrollStack, TextStyle};
use objc2::rc::Retained;
use objc2::{msg_send, msg_send_id};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSButton,
    NSLayoutAttribute as Attribute, NSUserInterfaceLayoutOrientation, NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, NSString};

fn frame(width: f64, height: f64) -> NSRect {
    NSRect {
        origin: NSPoint { x: 0.0, y: 0.0 },
        size: NSSize { width, height },
    }
}

fn main() {
    let mtm =
        MainThreadMarker::new().expect("Native layout tests must run on the AppKit main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
    assert!(ui::symbol_image("cocoa.way.no.such.symbol", "Application").is_some());
    unsafe {
        let card = objc2_app_kit::NSBox::initWithFrame(mtm.alloc(), frame(180.0, 80.0));
        ui::surface(&card, 14.0, 0.27);
        assert!((card.fillColor().alphaComponent() - 0.27).abs() < 0.01);
        assert_eq!(card.cornerRadius(), 14.0);
    }
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            mtm.alloc::<NSWindow>(),
            frame(760.0, 600.0),
            NSWindowStyleMask::Titled | NSWindowStyleMask::Resizable,
            NSBackingStoreType::NSBackingStoreBuffered,
            false,
        )
    };
    let root = ui::view(mtm);
    unsafe {
        root.setFrame(frame(760.0, 600.0));
    }
    window.setContentView(Some(&root));
    unsafe {
        use objc2_app_kit::{NSVisualEffectBlendingMode, NSVisualEffectState};
        let material = ui::window_material(root.bounds(), mtm);
        root.addSubview(&material);
        assert_eq!(
            material.blendingMode(),
            NSVisualEffectBlendingMode::BehindWindow
        );
        assert_eq!(material.state(), NSVisualEffectState::Active);
        if ui::solid_background() {
            assert_eq!(material.alphaValue(), 1.0);
        } else {
            assert!((0.92..0.98).contains(&material.alphaValue()));
        }
        assert_eq!(root.alphaValue(), 1.0);
        for size in [(1100.0, 750.0), (760.0, 600.0)] {
            window.setContentSize(frame(size.0, size.1).size);
            assert_eq!(material.frame(), root.bounds());
        }
    }
    let mut page = ScrollStack::new(24.0, mtm);
    ui::attach(&root, &page.scroll);
    for edge in [
        Attribute::Leading,
        Attribute::Trailing,
        Attribute::Top,
        Attribute::Bottom,
    ] {
        ui::constrain(&page.scroll, edge, Some((&root, edge)), 0.0);
    }
    let mut labels = Vec::new();
    let mut viewer_buttons = Vec::new();
    for index in 0..20 {
        let body = ui::stack(true, 12.0, mtm);
        let title_text = if index % 2 == 0 {
            format!(
                "Application {index}: a long name that must wrap instead of colliding with the next row"
            )
        } else {
            format!("应用 {index}：用于检查中文长名称与中英混排的显示窗口，不应与下一行重叠")
        };
        let title = page.label(&title_text, TextStyle::Heading, mtm);
        let detail_text = if index % 2 == 0 {
            "A saved display policy with a long explanation. It must remain readable at narrow and wide logical widths without truncation or overlapping another card."
        } else {
            "已保存的显示策略仅在应用启动时生效，不会预先占用窗口。自动分配和独立原生窗口都必须在窄窗口与宽窗口中完整换行，不能超出卡片边界。"
        };
        let language = if index % 2 == 0 {
            i18n::Language::English
        } else {
            i18n::Language::SimplifiedChinese
        };
        let detail_text = match index {
            8 | 9 => {
                "Open Console. In Linux, copy the bridge from the read-only COCOA_WAY disk, then run an installed app, for example:\n./cocoa-way-bridge app /usr/bin/foot"
            }
            10 | 11 => {
                "Open Console. In Linux, use the kit bridge with an installed app, for example:\n./cocoa-way-bridge app /usr/bin/foot"
            }
            12 | 13 => {
                "Allow this Linux app to open windows and receive input while focused? Only accept a request you started."
            }
            _ => detail_text,
        };
        let detail = page.label(&i18n::tr_for(language, detail_text), TextStyle::Body, mtm);
        let socket = page.label(
            &format!(
                "/a/very/long/socket/path/{}/wayland-1",
                "subdirectory/".repeat(12)
            ),
            TextStyle::Mono,
            mtm,
        );
        let heading = ui::stack(false, 10.0, mtm);
        let icon = ui::symbol("display", "Display", mtm);
        ui::arranged(&heading, &icon, false);
        ui::arranged(&heading, &title, false);
        ui::arranged(&body, &heading, true);
        for label in [&detail, &socket] {
            ui::arranged(&body, label, true);
        }
        labels.extend([title, detail, socket]);
        if index < i18n::Language::ALL.len() - 1 {
            let language = i18n::Language::ALL[index + 1];
            let action_titles = if index < 2 {
                ["Focus Window", "Copy Connection", "Close Display"]
            } else {
                ["Launch", "Settings...", "Delete"]
            };
            let buttons: Vec<Retained<NSButton>> = action_titles
                .iter()
                .map(|title| unsafe {
                    NSButton::buttonWithTitle_target_action(
                        &NSString::from_str(&i18n::tr_for(language, title)),
                        None,
                        None,
                        mtm,
                    )
                })
                .collect();
            let actions = ResponsiveActions::new(&buttons, mtm);
            ui::arranged(&body, &actions.stack, true);
            page.actions.push(actions);
        } else if (10..14).contains(&index) {
            let titles: &[&str] = if index < 12 {
                &["Start", "Start + Guest Tools", "Start + App Windows"]
            } else {
                &["Allow Once", "Skip Request"]
            };
            let buttons: Vec<_> = titles
                .iter()
                .map(|text| unsafe {
                    let button = NSButton::buttonWithTitle_target_action(
                        &NSString::from_str(&i18n::tr_for(language, text)),
                        None,
                        None,
                        mtm,
                    );
                    button.setContentCompressionResistancePriority_forOrientation(
                        1000.0,
                        objc2_app_kit::NSLayoutConstraintOrientation::Horizontal,
                    );
                    button
                })
                .collect();
            let actions = ResponsiveActions::new(&buttons, mtm);
            ui::arranged(&actions.stack, &ui::view(mtm), false);
            ui::arranged(&body, &actions.stack, true);
            viewer_buttons.push((actions.stack.clone(), buttons));
            page.actions.push(actions);
        }
        let card = ui::card(&body, mtm);
        ui::arranged(&page.body, &card, true);
    }
    let mut heights = Vec::new();
    for width in [760.0, 360.0, 240.0, 1040.0, 360.0] {
        unsafe {
            root.setFrame(frame(width, 600.0));
            root.layoutSubtreeIfNeeded();
        }
        page.reflow();
        unsafe {
            for (bar, buttons) in &viewer_buttons {
                let mut last: Option<NSRect> = None;
                for button in buttons {
                    let b: NSRect =
                        msg_send![&**button, convertRect: button.bounds(), toView: &**bar];
                    assert!(
                        b.origin.x >= -1.0
                            && b.origin.x + b.size.width <= bar.bounds().size.width + 1.0,
                        "VM action overflow at {width}: {b:?}, bar={:?}",
                        bar.bounds()
                    );
                    if let Some(a) = last {
                        assert!(
                            b.origin.x >= a.origin.x + a.size.width
                                || b.origin.y >= a.origin.y + a.size.height
                                || a.origin.y >= b.origin.y + b.size.height,
                            "Overlapping VM actions at {width}"
                        );
                    }
                    last = Some(b);
                }
            }
            for label in &labels {
                let bounds = label.frame();
                let cell: Retained<objc2::runtime::AnyObject> = msg_send_id![&**label, cell];
                let measured: NSSize =
                    msg_send![&*cell, cellSizeForBounds: frame(bounds.size.width, f64::MAX)];
                assert!(
                    bounds.size.height + 1.0 >= measured.height,
                    "Clipped label at width {width}: actual {:?}, measured {:?}",
                    bounds.size,
                    measured
                );
            }
            let cards = page.body.arrangedSubviews();
            assert_eq!(cards.len(), 20, "Policies past row 16 must remain present");
            for (index, card) in cards.iter().enumerate() {
                for label in &labels[index * 3..index * 3 + 3] {
                    let inside: NSRect =
                        msg_send![&**label, convertRect: label.bounds(), toView: &**card];
                    assert!(
                        inside.origin.y >= 16.0
                            && inside.origin.y + inside.size.height
                                <= card.frame().size.height - 16.0,
                        "Text escaped card {index}: card={:?}, text={inside:?}",
                        card.frame()
                    );
                }
            }
            for (a, b) in cards.iter().zip(cards.iter().skip(1)) {
                assert!(
                    a.frame().origin.y >= b.frame().origin.y + b.frame().size.height + 15.0,
                    "Overlapping cards at width {width}"
                );
            }
            let height = page.body.fittingSize().height;
            heights.push(height);
            println!(
                "Native layout width={width:.0} root={:?} scroll={:?} actions={:?} height={height:.0}: labels fit, 20 cards retained",
                root.frame().size,
                page.scroll.contentSize(),
                page.actions[0].stack.frame().size
            );
            assert!(
                (root.frame().size.width - width).abs() < 1.0,
                "Controls unexpectedly raised the window minimum"
            );
            let expected = if width <= 360.0 {
                NSUserInterfaceLayoutOrientation::Vertical
            } else {
                NSUserInterfaceLayoutOrientation::Horizontal
            };
            assert_eq!(page.actions[0].stack.orientation(), expected);
        }
        page.restore(200.0);
        assert!(
            (page.distance_from_top() - 200.0).abs() < 1.0,
            "Scroll restoration failed at {width}"
        );
    }
    assert!(
        heights[1] > heights[0],
        "Narrowing the window must grow the document"
    );
    assert!(
        (heights[1] - heights[4]).abs() < 1.0,
        "Repeated resize must not accumulate height drift"
    );
    let before = page.distance_from_top();
    unsafe {
        root.setFrame(frame(360.0, 480.0));
        root.layoutSubtreeIfNeeded();
    }
    page.reflow();
    assert!(
        (page.distance_from_top() - before).abs() < 1.0,
        "Height resize moved the top scroll anchor"
    );
    unsafe {
        let _: () = msg_send![&*page.scroll, setScrollerStyle: 0isize];
        page.reflow();
        let document = page.scroll.documentView().unwrap();
        assert!(
            (document.frame().size.width - page.scroll.contentSize().width).abs() < 0.5,
            "Legacy scroller appearance left stale wrapping widths"
        );
        let cards = page.body.arrangedSubviews();
        for card in cards.iter().skip(1) {
            page.body.removeArrangedSubview(card);
            card.removeFromSuperview();
        }
        page.labels.truncate(3);
        page.restore(100_000.0);
        page.reflow();
        let document = page.scroll.documentView().unwrap();
        assert!(
            (document.frame().size.width - page.scroll.contentSize().width).abs() < 0.5,
            "Legacy scroller disappearance left stale wrapping widths"
        );
        assert!(
            document.frame().size.height >= page.scroll.contentSize().height,
            "Short sidebar documents must stay aligned to the top"
        );
        let top = page.body.frame().origin.y + page.body.frame().size.height;
        assert!((document.frame().size.height - top - 24.0).abs() < 1.0);
        assert_eq!(
            page.distance_from_top(),
            0.0,
            "Scroll offset must clamp after rows are removed"
        );
    }
    check_application_toolbar(mtm);
    check_update_controls(mtm);
    println!(
        "Native panel layout regression checks passed; no windows displayed or runtimes started."
    );
}

fn check_update_controls(mtm: MainThreadMarker) {
    use objc2_app_kit::{NSMenu, NSMenuItem};

    unsafe {
        let menu = NSMenu::new(mtm);
        let item = NSMenuItem::initWithTitle_action_keyEquivalent(
            mtm.alloc(),
            &NSString::from_str(""),
            None,
            &NSString::from_str(""),
        );
        item.setSubmenu(Some(&NSMenu::new(mtm)));
        menu.addItem(&item);
        let badge =
            NSButton::buttonWithTitle_target_action(&NSString::from_str("CW"), None, None, mtm);
        update_controls::render(&item, Some(&badge), None);
        assert!(item.isHidden());
        assert_eq!(badge.title().to_string(), "CW");
        badge.setImage(Some(&ui::symbol_image("display", "Cocoa-Way").unwrap()));
        update_controls::render(&item, Some(&badge), Some("2.2.0"));
        assert!(!item.isHidden() && item.isEnabled());
        assert!(item.title().to_string().contains("2.2.0"));
        assert!(badge.title().to_string().contains("2.2.0"));
        assert!(badge.toolTip().unwrap().to_string().contains("2.2.0"));
        update_controls::render(&item, Some(&badge), None);
        assert!(item.isHidden());
        assert!(badge.title().to_string().is_empty());
        assert!(!badge.toolTip().unwrap().to_string().contains("2.2.0"));
        for language in i18n::Language::ALL {
            let toggle = update_controls::checkbox(language, true, mtm);
            assert_eq!(toggle.state(), 1);
            toggle.sizeToFit();
            let size = toggle.frame().size;
            assert!(
                size.width <= 440.0 && size.height <= 26.0,
                "{language:?}: {size:?}"
            );
            toggle.performClick(None);
            assert_eq!(toggle.state(), 0);
        }
    }
    println!("Update badge, dismissal and localized settings checkbox passed.");
}

fn check_application_toolbar(mtm: MainThreadMarker) {
    let root = ui::view(mtm);
    let title = ui::single_line("Applications", TextStyle::Title, mtm);
    let actions = ui::stack(false, 6.0, mtm);
    let buttons: Vec<Retained<NSButton>> = ["+", "↻"]
        .iter()
        .map(|title| unsafe {
            NSButton::buttonWithTitle_target_action(&NSString::from_str(title), None, None, mtm)
        })
        .collect();
    for button in &buttons {
        unsafe {
            button.setBordered(false);
        }
        ui::constrain(button, Attribute::Width, None, 32.0);
        ui::constrain(button, Attribute::Height, None, 30.0);
        ui::arranged(&actions, button, false);
    }
    let toolbar = ui::toolbar(&title, &actions, mtm);
    ui::attach(&root, &toolbar);
    ui::constrain(
        &toolbar,
        Attribute::Leading,
        Some((&root, Attribute::Leading)),
        20.0,
    );
    ui::constrain(
        &toolbar,
        Attribute::Trailing,
        Some((&root, Attribute::Trailing)),
        -20.0,
    );
    ui::constrain(
        &toolbar,
        Attribute::CenterY,
        Some((&root, Attribute::CenterY)),
        0.0,
    );
    for width in [344.0, 380.0, 470.0, 344.0] {
        unsafe {
            root.setFrame(frame(width, 64.0));
            root.layoutSubtreeIfNeeded();
            assert!((root.frame().size.width - width).abs() < 0.5);
            assert!(
                title.frame().origin.x + title.frame().size.width + 9.5 <= actions.frame().origin.x,
                "Insufficient toolbar gap at width {width}: title={:?}, actions={:?}",
                title.frame(),
                actions.frame()
            );
            assert!(actions.frame().size.width <= width - 40.0);
            for button in &buttons {
                let bounds: NSRect =
                    msg_send![&**button, convertRect: button.bounds(), toView: &*root];
                assert!(
                    bounds.origin.x >= 18.0 && bounds.origin.x + bounds.size.width <= width - 18.0
                );
                assert!(bounds.origin.y >= 10.0 && bounds.origin.y + bounds.size.height <= 54.0);
                assert!((bounds.origin.y + bounds.size.height * 0.5 - 32.0).abs() <= 1.0);
            }
        }
    }
    println!(
        "Applications toolbar: compact title and actions fit panes 344, 380, 470 logical pixels."
    );
}
