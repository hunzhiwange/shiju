use std::f32::consts::TAU;
use std::sync::LazyLock;
use std::time::Duration;

use iced::time::Instant;
use iced::widget::{canvas, container, image, image::Handle, stack};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme, mouse, window};

pub struct DeskColors {
    pub signal: Color,
    pub muted: Color,
    pub header: Color,
    pub surface: Color,
    pub border: Color,
}

pub fn employee_desk<'a, Message: 'a>(
    identity: &str,
    manager: bool,
    height: f32,
    working: bool,
    animate: bool,
    colors: impl Fn(&Theme) -> DeskColors + 'a,
) -> Element<'a, Message> {
    let portraits = if manager { &*SEATED_MANAGERS } else { &*SEATED_WORKERS };
    desk_scene(office_avatar(identity, portraits), height, working, animate, colors)
}

pub fn task_board_desk<'a, Message: 'a>(
    identity: &str,
    height: f32,
    working: bool,
    colors: impl Fn(&Theme) -> DeskColors + 'a,
) -> Element<'a, Message> {
    let portrait = match identity.parse::<usize>() {
        Ok(seat) => BOARD_PORTRAITS[seat % BOARD_PORTRAITS.len()].clone(),
        Err(_) => office_avatar(identity, &*BOARD_PORTRAITS),
    };
    desk_scene(portrait, height, working, false, colors)
}

fn desk_scene<'a, Message: 'a>(
    portrait: Handle,
    height: f32,
    working: bool,
    animate: bool,
    colors: impl Fn(&Theme) -> DeskColors + 'a,
) -> Element<'a, Message> {
    let picture = image(portrait).width(height * 0.75).height(height * 0.75);
    stack![
        container(container(picture).padding(iced::Padding::ZERO.top(6)))
            .center_x(Length::Fill)
            .height(height),
        canvas(Furniture { colors, working, animate }).width(Length::Fill).height(height),
    ]
    .into()
}

macro_rules! seated {
    ($name:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../assets/digital-employees/office-portraits/",
            $name,
            ".webp"
        ))
        .as_slice()
    };
}

static SEATED_MANAGERS: LazyLock<[Handle; 3]> = LazyLock::new(|| {
    [seated!("lead-navy"), seated!("lead-charcoal"), seated!("lead-indigo")].map(Handle::from_bytes)
});
static SEATED_WORKERS: LazyLock<[Handle; 3]> = LazyLock::new(|| {
    [seated!("staff-teal"), seated!("staff-cream"), seated!("staff-slate")].map(Handle::from_bytes)
});

static BOARD_PORTRAITS: LazyLock<[Handle; 12]> = LazyLock::new(|| {
    macro_rules! portrait {
        ($name:literal) => {
            include_bytes!(concat!("../../../../assets/task-board/portraits/", $name, ".webp"))
                .as_slice()
        };
    }
    [
        portrait!("cloud"),
        portrait!("apricot"),
        portrait!("bamboo"),
        portrait!("magnolia"),
        portrait!("tiger"),
        portrait!("butterfly"),
        portrait!("brocade"),
        portrait!("peony"),
        portrait!("crane"),
        portrait!("coral"),
        portrait!("vermillion"),
        portrait!("plum"),
    ]
    .map(Handle::from_bytes)
});

fn office_avatar(identity: &str, portraits: &[Handle]) -> Handle {
    let seed = identity
        .trim()
        .chars()
        .fold(0_u32, |seed, ch| seed.wrapping_mul(31).wrapping_add(u32::from(ch)));
    portraits[seed as usize % portraits.len()].clone()
}

struct Furniture<F> {
    colors: F,
    working: bool,
    animate: bool,
}

#[derive(Default)]
struct DeskMotion {
    started: Option<Instant>,
    phase: f32,
}

impl<Message, F> canvas::Program<Message> for Furniture<F>
where
    F: Fn(&Theme) -> DeskColors,
{
    type State = DeskMotion;

    fn update(
        &self,
        motion: &mut DeskMotion,
        event: &iced::Event,
        _bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        if !self.animate {
            *motion = DeskMotion::default();
            return None;
        }
        let iced::Event::Window(window::Event::RedrawRequested(now)) = event else {
            return None;
        };
        let started = *motion.started.get_or_insert(*now);
        let elapsed = now.saturating_duration_since(started).as_secs_f32();
        motion.phase = (elapsed / 3.2).min(1.0);
        (motion.phase < 1.0)
            .then(|| canvas::Action::request_redraw_at(*now + Duration::from_millis(40)))
    }

    fn draw(
        &self,
        motion: &DeskMotion,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let colors = (self.colors)(theme);
        let scale = (bounds.width / 220.0).min(bounds.height / 180.0);
        if scale <= 0.0 {
            return Vec::new();
        }
        frame.translate(iced::Vector::new(
            (bounds.width - 220.0 * scale) / 2.0,
            bounds.height - 180.0 * scale,
        ));
        frame.scale(scale);
        let signal = colors.signal;
        let trace = canvas::Path::new(|path| {
            path.move_to(Point::new(16.0, 55.0));
            path.line_to(Point::new(34.0, 55.0));
            path.line_to(Point::new(51.0, 72.0));
            path.line_to(Point::new(51.0, 98.0));
            path.move_to(Point::new(204.0, 78.0));
            path.line_to(Point::new(186.0, 78.0));
            path.line_to(Point::new(169.0, 95.0));
        });
        frame.stroke(&trace, canvas::Stroke::default().with_color(signal.scale_alpha(0.24)));
        for node in [Point::new(16.0, 55.0), Point::new(204.0, 78.0)] {
            frame.fill(&canvas::Path::circle(node, 2.0), signal.scale_alpha(0.55));
        }
        frame.fill_rectangle(
            Point::new(21.0, 170.0),
            Size::new(178.0, 1.0),
            signal.scale_alpha(0.25),
        );
        frame.fill_rectangle(
            Point::new(40.0, 146.0),
            Size::new(4.0, 22.0),
            colors.muted.scale_alpha(0.58),
        );
        frame.fill_rectangle(
            Point::new(176.0, 146.0),
            Size::new(4.0, 22.0),
            colors.muted.scale_alpha(0.58),
        );
        let chair = canvas::Path::new(|path| {
            path.move_to(Point::new(110.0, 146.0));
            path.line_to(Point::new(110.0, 164.0));
            path.line_to(Point::new(89.0, 169.0));
            path.move_to(Point::new(110.0, 164.0));
            path.line_to(Point::new(131.0, 169.0));
        });
        frame.stroke(&chair, canvas::Stroke::default().with_width(4.0).with_color(colors.muted));
        frame.fill_rectangle(Point::new(25.0, 141.0), Size::new(170.0, 6.0), colors.header);
        let top = canvas::Path::new(|path| {
            path.move_to(Point::new(25.0, 141.0));
            path.line_to(Point::new(43.0, 126.0));
            path.line_to(Point::new(177.0, 126.0));
            path.line_to(Point::new(195.0, 141.0));
            path.close();
        });
        frame.fill(&top, colors.surface);
        frame.stroke(&top, canvas::Stroke::default().with_color(colors.border));
        frame.fill_rectangle(
            Point::new(27.0, 143.0),
            Size::new(166.0, 2.0),
            signal.scale_alpha(if self.working { 0.7 } else { 0.36 }),
        );
        if self.animate {
            let strength = 0.5 - 0.5 * (motion.phase * TAU).cos();
            frame.fill_rectangle(
                Point::new(28.0 + 138.0 * motion.phase, 142.5),
                Size::new(26.0, 3.0),
                signal.scale_alpha(strength),
            );
        }
        frame.fill_rectangle(
            Point::new(58.0, 124.0),
            Size::new(12.0, 14.0),
            signal.scale_alpha(0.64),
        );
        let laptop = canvas::Path::new(|path| {
            path.move_to(Point::new(89.0, 111.0));
            path.line_to(Point::new(145.0, 111.0));
            path.line_to(Point::new(142.0, 138.0));
            path.line_to(Point::new(93.0, 138.0));
            path.close();
        });
        frame.fill(&laptop, colors.header);
        frame.stroke(&laptop, canvas::Stroke::default().with_color(colors.border));
        frame.fill_rectangle(Point::new(86.0, 138.0), Size::new(62.0, 3.0), colors.border);
        frame.fill_rectangle(
            Point::new(98.0, 120.0),
            Size::new(30.0, 2.0),
            signal.scale_alpha(0.65),
        );
        frame.fill_rectangle(
            Point::new(98.0, 126.0),
            Size::new(18.0, 2.0),
            signal.scale_alpha(0.38),
        );
        vec![frame.into_geometry()]
    }
}
