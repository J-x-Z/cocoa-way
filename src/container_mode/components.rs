//! Shared controls for the frame-based parts of the panel.
use super::*;
use objc2_app_kit::{NSImageSymbolConfiguration, NSImageView};

pub(super) fn symbol(
    parent: &NSView,
    name: &str,
    color: &NSColor,
    frame: NSRect,
    points: f64,
    mtm: MainThreadMarker,
) {
    unsafe {
        let Some(icon) = native_layout::symbol_image(name, "") else {
            return;
        };
        let view = NSImageView::imageViewWithImage(&icon, mtm);
        view.setFrame(frame);
        view.setContentTintColor(Some(color));
        view.setSymbolConfiguration(Some(
            &NSImageSymbolConfiguration::configurationWithPointSize_weight(points, 0.1),
        ));
        let _: () = msg_send![&*view, setAccessibilityElement: false];
        parent.addSubview(&view);
    }
}

pub(super) fn tile(
    parent: &NSView,
    name: &str,
    tint: &NSColor,
    frame: NSRect,
    mtm: MainThreadMarker,
) {
    let size = frame.size.width;
    unsafe {
        let box_ = NSBox::initWithFrame(mtm.alloc::<NSBox>(), frame);
        native_layout::surface(&box_, size * 0.29, 0.0);
        box_.setFillColor(&tint.colorWithAlphaComponent(0.13));
        box_.setBorderColor(&tint.colorWithAlphaComponent(0.23));
        parent.addSubview(&box_);
    }
    symbol(parent, name, tint, frame, size * 0.48, mtm);
}

pub(super) fn badge(
    parent: &NSView,
    status: &str,
    color: &NSColor,
    x: f64,
    y: f64,
    max_width: f64,
    mtm: MainThreadMarker,
) {
    let text = tr(status);
    unsafe {
        let title = native_layout::single_line(&text, TextStyle::Caption, mtm);
        let w = (title.intrinsicContentSize().width.ceil() + 26.0).min(max_width);
        let pill = NSBox::initWithFrame(mtm.alloc::<NSBox>(), rect(x, y, w, 21.0));
        native_layout::surface(&pill, 10.5, 0.0);
        pill.setFillColor(&color.colorWithAlphaComponent(0.11));
        pill.setBorderWidth(0.0);
        parent.addSubview(&pill);
        let dot = NSBox::initWithFrame(mtm.alloc::<NSBox>(), rect(x + 8.0, y + 7.5, 6.0, 6.0));
        native_layout::surface(&dot, 3.0, 0.0);
        dot.setFillColor(color);
        dot.setBorderWidth(0.0);
        parent.addSubview(&dot);
        title.setTranslatesAutoresizingMaskIntoConstraints(true);
        title.setFrame(rect(x + 17.0, y + 3.0, w - 22.0, 15.0));
        title.setTextColor(Some(&NSColor::labelColor()));
        parent.addSubview(&title);
    }
}

pub(super) fn runtime_mark(runtime: &str) -> (&'static str, Retained<NSColor>) {
    unsafe {
        match runtime_nav(runtime) {
            NAV_ORBSTACK => ("square.stack.3d.up.fill", NSColor::systemOrangeColor()),
            NAV_DOCKER => ("shippingbox.fill", NSColor::systemTealColor()),
            _ => ("shippingbox", NSColor::systemBlueColor()),
        }
    }
}

pub(super) fn section(
    parent: &NSView,
    title: &str,
    icon: &str,
    frame: NSRect,
    mtm: MainThreadMarker,
) {
    let x = frame.origin.x;
    let y = frame.origin.y;
    let accent = unsafe { NSColor::controlAccentColor() };
    symbol(
        parent,
        icon,
        &accent,
        rect(x, y, 20.0, frame.size.height),
        15.0,
        mtm,
    );
    add_label(
        parent,
        &tr(title),
        rect(x + 27.0, y, frame.size.width - 27.0, frame.size.height),
        mtm,
        TextStyle::Heading,
    );
}

pub(super) fn identify(button: &NSButton, label: &str, selected: bool) {
    unsafe {
        let title = NSString::from_str(label);
        let _: () = msg_send![button, setAccessibilityLabel: &*title];
        let _: () = msg_send![button, setAccessibilitySelected: selected];
        let _: () = msg_send![button, setToolTip: &*title];
    }
}

pub(super) fn inventory_header(
    parent: &NSView,
    runtime: &str,
    key: &str,
    width: f64,
    y: f64,
    mtm: MainThreadMarker,
) {
    let (mark, tint) = runtime_mark(key);
    symbol(parent, mark, &tint, rect(24.0, y, 20.0, 22.0), 16.0, mtm);
    add_label(
        parent,
        &tr(runtime),
        rect(51.0, y, width - 75.0, 22.0),
        mtm,
        TextStyle::Heading,
    );
}

pub(super) fn inventory_notice(
    parent: &NSView,
    text: &str,
    icon: &str,
    width: f64,
    top: f64,
    mtm: MainThreadMarker,
) -> f64 {
    let (label, h) = measured(&tr(text), TextStyle::Caption, width - 102.0, mtm);
    let height = (h + 24.0).max(58.0);
    let mid = top - height / 2.0;
    add_card(parent, rect(20.0, top - height, width - 40.0, height), mtm);
    let tint = unsafe { NSColor::secondaryLabelColor() };
    symbol(
        parent,
        icon,
        &tint,
        rect(34.0, mid - 11.0, 22.0, 22.0),
        17.0,
        mtm,
    );
    unsafe {
        label.setFrame(rect(65.0, mid - h / 2.0, width - 102.0, h));
        parent.addSubview(&label);
    }
    height + 10.0
}

pub(super) fn resource_heading(
    parent: &NSView,
    title: &str,
    subtitle: &str,
    key: &str,
    icon: &str,
    frame: NSRect,
    mtm: MainThreadMarker,
) {
    let (_, tint) = runtime_mark(key);
    let (x, y, w) = (frame.origin.x, frame.origin.y, frame.size.width);
    tile(parent, icon, &tint, rect(x, y, 48.0, 48.0), mtm);
    let heading = add_label(
        parent,
        title,
        rect(x + 62.0, y + 19.0, w - 62.0, 30.0),
        mtm,
        TextStyle::Title,
    );
    unsafe {
        heading.setSelectable(true);
        let _: () = msg_send![&*heading, setToolTip: &*NSString::from_str(title)];
    }
    add_label(
        parent,
        &tr(subtitle),
        rect(x + 62.0, y - 2.0, w - 62.0, 18.0),
        mtm,
        TextStyle::Caption,
    );
}

pub(super) fn text_card(
    parent: &NSView,
    title: &str,
    icon: &str,
    body: &str,
    x: f64,
    top: f64,
    width: f64,
    mtm: MainThreadMarker,
) -> f64 {
    let (label, h) = measured(body, TextStyle::Mono, width - 44.0, mtm);
    let bottom = top - 68.0 - h;
    add_detail_card(parent, x, bottom, width, top - bottom, mtm);
    section(
        parent,
        title,
        icon,
        rect(x + 22.0, top - 38.0, width - 44.0, 22.0),
        mtm,
    );
    unsafe {
        label.setSelectable(true);
        label.setFrame(rect(x + 22.0, bottom + 18.0, width - 44.0, h));
        parent.addSubview(&label);
    }
    bottom
}

// Measure with the same AppKit font and line-break rules used to draw, including CJK.
pub(super) fn measured(
    text: &str,
    style: TextStyle,
    width: f64,
    mtm: MainThreadMarker,
) -> (Retained<NSTextField>, f64) {
    unsafe {
        let label = native_layout::wrapping_label(text, style, mtm);
        label.setTranslatesAutoresizingMaskIntoConstraints(true);
        let available = (width - 4.0).max(1.0);
        let _: () = msg_send![&*label, setPreferredMaxLayoutWidth: available];
        let cell: Retained<AnyObject> = msg_send_id![&*label, cell];
        let size: NSSize = msg_send![&*cell, cellSizeForBounds: rect(0.0,0.0,available,f64::MAX)];
        (
            label,
            (size.height.ceil() + 4.0).max(line_height_for_style(style)),
        )
    }
}

pub(super) fn button_icon(button: &NSButton, symbol: &str, label: &str, show_title: bool) {
    use objc2_app_kit::NSCellImagePosition;
    unsafe {
        let label = tr(label);
        let title = NSString::from_str(&label);
        let _: () = msg_send![button, setAccessibilityLabel: &*title];
        let _: () = msg_send![button, setToolTip: &*title];
        let Some(image) = native_layout::symbol_image(symbol, &label) else {
            return;
        };
        button.setImage(Some(&image));
        button.setImagePosition(if show_title {
            NSCellImagePosition::NSImageLeft
        } else {
            NSCellImagePosition::NSImageOnly
        });
        button.setImageHugsTitle(true);
        button.setSymbolConfiguration(Some(
            &NSImageSymbolConfiguration::configurationWithPointSize_weight(
                if show_title { 11.0 } else { 14.0 },
                0.12,
            ),
        ));
    }
}
