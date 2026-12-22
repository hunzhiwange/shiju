use super::Icon;
use iced::widget::svg;
use std::collections::HashMap;

pub(super) fn register_icons(m: &mut HashMap<Icon, svg::Handle>) {
    m.insert(
        Icon::Archive,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/archive.svg"
        )),
    );
    m.insert(
        Icon::Monitor,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/feather/monitor.svg"
        )),
    );
    m.insert(
        Icon::Paperclip,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/feather/paperclip.svg"
        )),
    );
    m.insert(
        Icon::Signpost,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/signpost.svg"
        )),
    );
    m.insert(
        Icon::EmojiSmile,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/emoji-smile.svg"
        )),
    );
    m.insert(
        Icon::BarChartFill,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/bar-chart-fill.svg"
        )),
    );
    m.insert(
        Icon::ArrowLeft,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/arrow-left.svg"
        )),
    );
    m.insert(
        Icon::ArrowRight,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/arrow-right.svg"
        )),
    );
    m.insert(
        Icon::Globe,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/globe.svg")),
    );

    m.insert(
        Icon::QuestionCircle,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/question-circle.svg"
        )),
    );

    m.insert(
        Icon::Back,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/back.svg")),
    );

    m.insert(
        Icon::Home,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/house.svg")),
    );

    m.insert(
        Icon::GitBranch,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/git.svg")),
    );

    m.insert(
        Icon::Clock,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/clock.svg")),
    );

    m.insert(
        Icon::Calendar,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/calendar3.svg")),
    );

    m.insert(
        Icon::ShieldLock,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/shield-lock.svg"
        )),
    );

    m.insert(
        Icon::TypeBold,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/type-bold.svg"
        )),
    );

    m.insert(
        Icon::TypeItalic,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/type-italic.svg"
        )),
    );

    m.insert(
        Icon::TypeUnderline,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/type-underline.svg"
        )),
    );

    m.insert(
        Icon::TypeStrikethrough,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/type-strikethrough.svg"
        )),
    );
    let markdown_icons: [(Icon, &[u8]); 7] = [
        (Icon::Superscript, include_bytes!("../../../../../assets/icons/bootstrap/superscript.svg")),
        (Icon::Subscript, include_bytes!("../../../../../assets/icons/bootstrap/subscript.svg")),
        (Icon::Quote, include_bytes!("../../../../../assets/icons/bootstrap/quote.svg")),
        (Icon::Table, include_bytes!("../../../../../assets/icons/bootstrap/table.svg")),
        (Icon::ListOl, include_bytes!("../../../../../assets/icons/bootstrap/list-ol.svg")),
        (Icon::ListTask, include_bytes!("../../../../../assets/icons/bootstrap/list-task.svg")),
        (Icon::Dash, include_bytes!("../../../../../assets/icons/bootstrap/dash.svg")),
    ];
    for (icon, svg) in markdown_icons {
        m.insert(icon, svg::Handle::from_memory(svg));
    }

    m.insert(
        Icon::TextLeft,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/text-left.svg"
        )),
    );

    m.insert(
        Icon::TextCenter,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/text-center.svg"
        )),
    );

    m.insert(
        Icon::TextRight,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/text-right.svg"
        )),
    );

    m.insert(
        Icon::AlignTop,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/align-top.svg"
        )),
    );

    m.insert(
        Icon::AlignMiddle,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/align-middle.svg"
        )),
    );

    m.insert(
        Icon::AlignBottom,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/align-bottom.svg"
        )),
    );

    m.insert(
        Icon::BorderStyle,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/border-style.svg"
        )),
    );

    m.insert(
        Icon::Code,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/code.svg")),
    );

    m.insert(
        Icon::LayoutSidebar,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/layout-sidebar.svg"
        )),
    );

    m.insert(
        Icon::LayoutSidebarReverse,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/layout-sidebar-reverse.svg"
        )),
    );
    m.insert(
        Icon::LayoutThreeColumns,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/layout-three-columns.svg"
        )),
    );

    m.insert(
        Icon::Funnel,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/funnel.svg"
        )),
    );

    m.insert(
        Icon::Eye,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/eye.svg")),
    );

    m.insert(
        Icon::EyeSlash,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/eye-slash.svg"
        )),
    );
}
#[cfg(test)]
#[path = "icon_ui_tests.rs"]
mod icon_ui_tests;
