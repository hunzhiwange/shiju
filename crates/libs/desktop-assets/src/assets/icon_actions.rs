use super::Icon;
use iced::widget::svg;
use std::collections::HashMap;

pub(super) fn register_icons(m: &mut HashMap<Icon, svg::Handle>) {
    m.insert(
        Icon::Save,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/save.svg")),
    );
    m.insert(
        Icon::Download,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/download.svg"
        )),
    );
    m.insert(
        Icon::Play,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/play.svg")),
    );

    m.insert(
        Icon::ArrowCounterClockwise,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/arrow-counterclockwise.svg"
        )),
    );

    m.insert(
        Icon::ArrowClockwise,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/arrow-clockwise.svg"
        )),
    );

    m.insert(
        Icon::Search,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/search.svg"
        )),
    );

    m.insert(
        Icon::Replace,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/app/text-replace.svg")),
    );

    m.insert(
        Icon::Robot,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/robot.svg")),
    );

    m.insert(
        Icon::Person,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/person.svg")),
    );
    m.insert(
        Icon::PersonCircle,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/person-circle.svg"
        )),
    );
    m.insert(
        Icon::Bell,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/bell.svg")),
    );

    m.insert(
        Icon::Eraser,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/eraser.svg"
        )),
    );

    m.insert(
        Icon::SortAlphaDown,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/sort-alpha-down.svg"
        )),
    );

    m.insert(
        Icon::ArrowRepeat,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/arrow-repeat.svg"
        )),
    );

    m.insert(
        Icon::X,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/x-lg.svg")),
    );

    m.insert(
        Icon::Terminal,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/terminal.svg"
        )),
    );

    m.insert(
        Icon::Grid1x2,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/grid-1x2.svg"
        )),
    );

    m.insert(
        Icon::Columns,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/columns.svg"
        )),
    );

    m.insert(
        Icon::SymmetryHorizontal,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/symmetry-horizontal.svg"
        )),
    );

    m.insert(
        Icon::SymmetryVertical,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/symmetry-vertical.svg"
        )),
    );

    m.insert(
        Icon::ChevronUp,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/chevron-up.svg"
        )),
    );

    m.insert(
        Icon::Clipboard,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/clipboard.svg"
        )),
    );
    m.insert(
        Icon::ClipboardCheck,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/clipboard-check.svg"
        )),
    );

    m.insert(
        Icon::Check,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/check.svg")),
    );
    m.insert(
        Icon::CheckCircle,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/feather/check-circle.svg"
        )),
    );

    m.insert(
        Icon::CheckSquare,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/check-square.svg"
        )),
    );
}
#[cfg(test)]
#[path = "icon_actions_tests.rs"]
mod icon_actions_tests;
