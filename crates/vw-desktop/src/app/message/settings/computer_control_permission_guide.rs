//! A native file drag carries the installed application into System Settings.
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSBackingStoreType, NSDragOperation, NSDraggingContext, NSDraggingItem, NSDraggingSession,
    NSDraggingSource, NSEvent, NSImage, NSImageView, NSPanel, NSScreen, NSTextField, NSWindowStyleMask,
    NSWorkspace,
};
use objc2_foundation::{NSArray, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL};
use std::cell::RefCell;
use std::path::Path;

thread_local! {
    static GUIDE: RefCell<Option<(Guide, Retained<NSPanel>)>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy)]
pub(super) enum Guide {
    Accessibility,
    ScreenRecording,
    AcpAccessibility,
}

#[derive(Clone)]
struct DragFile {
    url: Retained<NSURL>,
    image: Retained<NSImage>,
}

impl DragFile {
    fn new(i18n: desktop_i18n::I18n, path: &Path, is_directory: bool) -> Result<Self, String> {
        let path = NSString::from_str(path.to_str().ok_or(i18n.__("执行应用路径无法显示"))?);
        Ok(Self {
            url: NSURL::initFileURLWithPath_isDirectory(NSURL::alloc(), &path, is_directory),
            image: NSWorkspace::sharedWorkspace().iconForFile(&path),
        })
    }
}

struct DragRow {
    name: &'static str,
    hint: String,
    files: Vec<DragFile>,
}

pub(super) fn close() {
    GUIDE.with(|guide| {
        if let Some((_, panel)) = guide.take() {
            panel.close();
        }
    });
}

define_class!(
    // SAFETY: The NSImageView subclass and its URL are only used on the AppKit main thread.
    #[unsafe(super(NSImageView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Vec<DragFile>]
    struct ComputerUseDragIcon;

    unsafe impl NSObjectProtocol for ComputerUseDragIcon {}

    impl ComputerUseDragIcon {
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool { true }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {}

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            let point = self.convertPoint_fromView(event.locationInWindow(), None);
            let items: Vec<_> = self.ivars().iter().enumerate().map(|(index, file)| {
                let item = NSDraggingItem::initWithPasteboardWriter(
                    NSDraggingItem::alloc(), ProtocolObject::from_ref(&*file.url),
                );
                let offset = index as f64 * 5.0;
                let frame = NSRect::new(NSPoint::new(point.x - 20.0 + offset, point.y - 20.0 + offset), NSSize::new(40.0, 40.0));
                // SAFETY: AppKit accepts an NSImage as the drag image contents.
                unsafe { item.setDraggingFrame_contents(frame, Some(&file.image)) };
                item
            }).collect();
            let items = NSArray::from_retained_slice(&items);
            self.beginDraggingSessionWithItems_event_source(&items, event, ProtocolObject::from_ref(self));
        }
    }

    unsafe impl NSDraggingSource for ComputerUseDragIcon {
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn drag_operation(&self, _session: &NSDraggingSession, _context: NSDraggingContext) -> NSDragOperation {
            NSDragOperation::Copy
        }
    }
);

pub(super) fn show(i18n: desktop_i18n::I18n, guide: Guide) -> Result<(), String> {
    show_panel(i18n, guide, None)
}

fn show_panel(
    i18n: desktop_i18n::I18n,
    guide: Guide,
    previous_origin: Option<NSPoint>,
) -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or(i18n.__("授权窗口须在主线程打开"))?;
    let click = NSEvent::mouseLocation();
    let workspace = NSWorkspace::sharedWorkspace();
    let (pane, title, rows) = match guide {
        Guide::Accessibility | Guide::ScreenRecording => {
            let (pane, hint) = match guide {
                Guide::ScreenRecording => ("Privacy_ScreenCapture", "拖入「录屏与系统录音」列表"),
                _ => ("Privacy_Accessibility", "拖入「辅助功能」列表"),
            };
            let path = desktop_config::config_cli_bootstrap::installed_computer_use_app()?;
            (pane, "电脑操控授权", vec![DragRow {
                name: "ShiJu Computer Use",
                hint: i18n.__(hint).into(),
                files: vec![DragFile::new(i18n, &path, true)?],
            }])
        }
        Guide::AcpAccessibility => {
            let script_path = Path::new("/usr/bin/osascript");
            if !script_path.is_file() {
                return Err(i18n.__("找不到系统的 osascript 程序。").into());
            }
            let gateway_path = desktop_config::config_cli_bootstrap::installed_gateway_executable()?;
            let script = DragFile::new(i18n, script_path, false)?;
            let gateway = DragFile::new(i18n, &gateway_path, false)?;
            ("Privacy_Accessibility", "ACP 脚本授权", vec![
                DragRow {
                    name: i18n.__("将两项拖入「辅助功能」"),
                    hint: i18n.__("若系统只接收一项，请分别拖入下方两个图标。").into(),
                    files: vec![script.clone(), gateway.clone()],
                },
                DragRow {
                    name: "osascript",
                    hint: script_path.display().to_string(),
                    files: vec![script],
                },
                DragRow {
                    name: i18n.__("ShiJu 本机网关"),
                    hint: gateway_path.display().to_string(),
                    files: vec![gateway],
                },
            ])
        }
    };
    let url = NSString::from_str(&format!(
        "x-apple.systempreferences:com.apple.preference.security?{pane}"
    ));
    let url = NSURL::URLWithString(&url).ok_or(i18n.__("无法定位系统权限设置"))?;
    if !workspace.openURL(&url) {
        return Err(i18n.__("无法打开系统权限设置").into());
    }

    let panel_width = 460.0;
    let row_height = 88.0;
    let panel_height = row_height * rows.len() as f64;
    let frame = NSRect::new(NSPoint::ZERO, NSSize::new(panel_width, panel_height));
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(mtm),
        frame,
        NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::NonactivatingPanel,
        NSBackingStoreType::Buffered,
        false,
    );
    panel.setTitle(&NSString::from_str(i18n.__(title)));
    panel.setFloatingPanel(true);
    panel.setHidesOnDeactivate(false);
    // SAFETY: GUIDE retains the panel until it is closed or replaced.
    unsafe { panel.setReleasedWhenClosed(false) };
    let content = panel.contentView().ok_or(i18n.__("无法显示授权窗口"))?;

    for (index, row) in rows.into_iter().enumerate() {
        let y = panel_height - row_height * (index + 1) as f64;
        let icon_frame = NSRect::new(NSPoint::new(12.0, y + 12.0), NSSize::new(64.0, 64.0));
        let image = row.files[0].image.clone();
        let icon = ComputerUseDragIcon::alloc(mtm).set_ivars(row.files);
        // SAFETY: The ivars are initialized and NSImageView implements initWithFrame:.
        let icon: Retained<ComputerUseDragIcon> =
            unsafe { msg_send![super(icon), initWithFrame: icon_frame] };
        icon.setImage(Some(&image));
        content.addSubview(&icon);

        let name = NSTextField::labelWithString(&NSString::from_str(row.name), mtm);
        name.setFrame(NSRect::new(NSPoint::new(84.0, y + 48.0), NSSize::new(panel_width - 96.0, 20.0)));
        content.addSubview(&name);
        let hint = NSTextField::labelWithString(&NSString::from_str(&row.hint), mtm);
        hint.setFrame(NSRect::new(NSPoint::new(84.0, y + 22.0), NSSize::new(panel_width - 96.0, 20.0)));
        content.addSubview(&hint);
    }

    let origin = previous_origin.unwrap_or_else(|| origin_near_click(mtm, click, panel.frame()));
    panel.setFrameOrigin(origin);
    close();
    GUIDE.with(|active| active.replace(Some((guide, panel.clone()))));
    panel.orderFrontRegardless();
    Ok(())
}

fn origin_near_click(mtm: MainThreadMarker, click: NSPoint, panel_frame: NSRect) -> NSPoint {
    let screens = NSScreen::screens(mtm);
    let screen = (0..screens.count())
        .map(|index| screens.objectAtIndex(index))
        .find(|screen| {
            let frame = screen.frame();
            (frame.origin.x..frame.origin.x + frame.size.width).contains(&click.x)
                && (frame.origin.y..frame.origin.y + frame.size.height).contains(&click.y)
        });
    let screen = screen.or_else(|| NSScreen::mainScreen(mtm));
    let Some(screen) = screen else {
        return panel_frame.origin;
    };

    let visible = screen.visibleFrame();
    let width = panel_frame.size.width;
    let height = panel_frame.size.height;
    let gap = 8.0;
    // AppKit uses a bottom-left origin. Prefer below the click, then try above.
    let below = click.y - gap - height;
    let y = if below >= visible.origin.y {
        below
    } else {
        click.y + gap
    };
    let max_x = visible.origin.x + (visible.size.width - width).max(0.0);
    let max_y = visible.origin.y + (visible.size.height - height).max(0.0);
    NSPoint::new(
        click.x.clamp(visible.origin.x, max_x),
        y.clamp(visible.origin.y, max_y),
    )
}

pub(super) fn refresh_locale(i18n: desktop_i18n::I18n) {
    let active = GUIDE.with(|guide| guide.borrow().as_ref().map(|(kind, panel)| (*kind, panel.frame().origin)));
    if let Some((guide, origin)) = active {
        if let Err(error) = show_panel(i18n, guide, Some(origin)) {
            tracing::warn!(%error, "failed to refresh computer control permission guide");
        }
    }
}
