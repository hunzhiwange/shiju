use super::Icon;
use iced::widget::svg;
use std::collections::HashMap;

pub(super) fn register_icons(m: &mut HashMap<Icon, svg::Handle>) {
    m.insert(
        Icon::Cursor,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/cursor.svg"
        )),
    );

    m.insert(
        Icon::Arrows,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/arrows.svg"
        )),
    );

    m.insert(
        Icon::ArrowsMove,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/arrows-move.svg"
        )),
    );

    m.insert(
        Icon::ArrowsFullscreen,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/arrows-fullscreen.svg"
        )),
    );

    m.insert(
        Icon::ArrowUp,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/arrow-up.svg"
        )),
    );

    m.insert(
        Icon::ArrowDown,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/arrow-down.svg"
        )),
    );

    m.insert(
        Icon::ListUl,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/list-ul.svg"
        )),
    );

    m.insert(
        Icon::Bezier,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/bezier.svg"
        )),
    );

    m.insert(
        Icon::Link,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/link.svg")),
    );

    m.insert(
        Icon::Link45Deg,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/link-45deg.svg"
        )),
    );

    m.insert(
        Icon::ChevronRight,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/chevron-right.svg"
        )),
    );

    m.insert(
        Icon::ChevronLeft,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/chevron-left.svg"
        )),
    );

    m.insert(
        Icon::ChevronDown,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/chevron-down.svg"
        )),
    );

    m.insert(
        Icon::Trash,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/trash.svg")),
    );

    m.insert(
        Icon::Square,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/square.svg"
        )),
    );

    m.insert(
        Icon::SquareHalf,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/square-half.svg"
        )),
    );

    m.insert(
        Icon::Plus,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/plus.svg")),
    );

    m.insert(
        Icon::Pencil,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/pencil.svg"
        )),
    );
    m.insert(
        Icon::PencilSquare,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/pencil-square.svg"
        )),
    );

    m.insert(
        Icon::Circle,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/circle.svg"
        )),
    );
    m.insert(
        Icon::CircleDashed,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/circle-dashed.svg")),
    );
    m.insert(
        Icon::CircleHalf,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/circle-half.svg"
        )),
    );
    m.insert(
        Icon::PauseCircle,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/feather/pause-circle.svg"
        )),
    );
    m.insert(
        Icon::XCircle,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/feather/x-circle.svg"
        )),
    );

    m.insert(
        Icon::Star,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/star.svg")),
    );
    m.insert(
        Icon::StarFill,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/star-fill.svg"
        )),
    );

    m.insert(
        Icon::Triangle,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/triangle.svg"
        )),
    );

    m.insert(
        Icon::Diamond,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/diamond.svg"
        )),
    );

    m.insert(
        Icon::Pentagon,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/pentagon.svg"
        )),
    );

    m.insert(
        Icon::Hexagon,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/hexagon.svg"
        )),
    );

    m.insert(
        Icon::Capsule,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/capsule.svg"
        )),
    );

    m.insert(
        Icon::Parallelogram,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/square.svg"
        )),
    );

    m.insert(
        Icon::Trapezoid,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/square.svg"
        )),
    );

    m.insert(
        Icon::Speedometer2,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/speedometer2.svg"
        )),
    );

    m.insert(
        Icon::Image,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/image.svg")),
    );
    m.insert(
        Icon::CameraVideo,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/camera-video.svg"
        )),
    );
    m.insert(
        Icon::Film,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/film.svg")),
    );
    m.insert(
        Icon::Soundwave,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/soundwave.svg"
        )),
    );
    m.insert(
        Icon::Microphone,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/mic.svg")),
    );

    m.insert(
        Icon::CloudDownload,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/cloud-download.svg"
        )),
    );

    m.insert(
        Icon::Pen,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/pen.svg")),
    );

    m.insert(
        Icon::PaintBucket,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/paint-bucket.svg"
        )),
    );

    m.insert(
        Icon::Type,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/fonts.svg")),
    );

    m.insert(
        Icon::LayoutTextWindow,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/layout-text-window.svg"
        )),
    );

    m.insert(
        Icon::Fullscreen,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/fullscreen.svg"
        )),
    );

    m.insert(
        Icon::FullscreenExit,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/fullscreen-exit.svg"
        )),
    );

    m.insert(
        Icon::FileText,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/file-text.svg"
        )),
    );

    m.insert(
        Icon::HandIndex,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/hand-index.svg"
        )),
    );

    m.insert(
        Icon::Sliders,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/sliders.svg"
        )),
    );

    m.insert(
        Icon::Palette,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/palette.svg"
        )),
    );

    m.insert(
        Icon::Keyboard,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/keyboard.svg"
        )),
    );

    m.insert(
        Icon::Gear,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/gear.svg")),
    );

    m.insert(
        Icon::Wrench,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/wrench.svg"
        )),
    );

    m.insert(
        Icon::GearWideConnected,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/gear-wide-connected.svg"
        )),
    );

    m.insert(
        Icon::HddNetwork,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/hdd-network.svg"
        )),
    );

    m.insert(
        Icon::Braces,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/braces.svg"
        )),
    );

    m.insert(
        Icon::Box,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/box.svg")),
    );

    m.insert(
        Icon::File,
        svg::Handle::from_memory(include_bytes!("../../../../../assets/icons/bootstrap/file.svg")),
    );

    m.insert(
        Icon::FolderClosed,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/folder2.svg"
        )),
    );

    m.insert(
        Icon::FolderOpen,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/folder2-open.svg"
        )),
    );

    m.insert(
        Icon::FileEarmarkPlus,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/file-earmark-plus.svg"
        )),
    );

    m.insert(
        Icon::ChatTextFill,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/chat-text-fill.svg"
        )),
    );

    m.insert(
        Icon::Journals,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/journals.svg"
        )),
    );

    m.insert(
        Icon::Sticky,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/sticky.svg"
        )),
    );

    m.insert(
        Icon::PinAngleFill,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/pin-angle-fill.svg"
        )),
    );

    m.insert(
        Icon::CloudUpload,
        svg::Handle::from_memory(include_bytes!(
            "../../../../../assets/icons/bootstrap/cloud-upload.svg"
        )),
    );
}
#[cfg(test)]
#[path = "icon_canvas_tests.rs"]
mod icon_canvas_tests;
