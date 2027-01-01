use iced::advanced::Renderer as _;
use iced::advanced::widget::{Operation, Tree, operation, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay, renderer};
use iced::widget::pane_grid::{self, Pane, PaneGrid};
use iced::widget::{Id, responsive};
use iced::{Border, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector};

use super::drag::{TabDrag, TabHit, drop_target};
use super::{PANE_SPACING, TabPane, TabPanes};
use iced::widget::pane_grid::{Direction, Region, ResizeEvent, Target};

#[derive(Debug, Clone, Copy)]
pub enum GridAction {
    ResizePane(ResizeEvent),
    SwapTabs(u64, u64),
    DockTab(Pane, u64, Target),
    Split(Pane, Direction),
    TogglePaneMaximized(Pane),
}

type Shortcut<'a> = (&'a Id, fn(&iced::keyboard::Event) -> Option<Direction>);

pub fn tab_title_id(id: u64) -> iced::widget::Id {
    iced::widget::Id::from(format!("terminal-tab-title-{id}"))
}

pub fn tab_header_id(id: u64) -> iced::widget::Id {
    iced::widget::Id::from(format!("terminal-tab-header-{id}"))
}

pub const TAB_HEADER_HEIGHT: f32 = 34.0;
fn pane_divider_style(theme: &Theme) -> iced::widget::pane_grid::Style {
    let mut style = iced::widget::pane_grid::default(theme);
    style.picked_split.width = PANE_SPACING;
    style.hovered_split.width = PANE_SPACING;
    style
}

const DIVIDER_HIT_WIDTH: f32 = 9.0;
const DRAG_THRESHOLD: f32 = 5.0;

pub fn view<'a, M: Clone + 'a>(
    panes: &'a TabPanes,
    min_size: f32,
    shortcut_focus: Option<Shortcut<'a>>,
    on_click: Option<impl Fn(Pane) -> M + Clone + 'a>,
    on_message: impl Fn(GridAction) -> M + Clone + 'a,
    content: impl Fn(Pane, &TabPane, bool, f32) -> (Element<'a, M>, Element<'a, M>) + 'a,
) -> Element<'a, M> {
    responsive(move |size| {
        let grid = &panes.grid;
        let mut spacing = PANE_SPACING;
        let minimum =
            (size.width.min(size.height) / grid.len() as f32 - spacing).clamp(0.0, min_size);
        let mut regions = grid.layout().pane_regions(spacing, minimum, size);
        if regions.values().any(|region| region.width < 0.0 || region.height < 0.0) {
            spacing = 0.0;
            regions = grid.layout().pane_regions(spacing, minimum, size);
        }
        if let Some(pane) = grid.maximized() {
            regions = [(pane, Rectangle::with_size(size))].into();
        }
        let top_right = regions.iter().find_map(|(pane, region)| {
            (region.y == 0.0 && region.x + region.width >= size.width - 0.5).then_some(*pane)
        });
        let make_message = on_message.clone();
        let mut grid = PaneGrid::new(grid, |pane, state, _| {
            let width = regions.get(&pane).map_or(0.0, |region| region.width);
            let (header, body) = content(pane, state, Some(pane) == top_right, width);
            pane_grid::Content::new(body).title_bar(pane_grid::TitleBar::new(header))
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .spacing(spacing)
        .min_size(minimum)
        .style(pane_divider_style);
        if let Some(on_click) = on_click.clone() {
            grid = grid.on_click(on_click);
        }
        if panes.grid.len() > 1 && panes.grid.maximized().is_none() {
            grid = grid.on_resize(DIVIDER_HIT_WIDTH - spacing, move |event| {
                make_message(GridAction::ResizePane(event))
            });
        }

        Element::new(TabGrid {
            grid,
            panes,
            regions,
            shortcut_focus,
            on_message: Box::new(on_message.clone()),
        })
    })
    .into()
}

struct TabGrid<'a, M> {
    grid: PaneGrid<'a, M>,
    panes: &'a TabPanes,
    regions: std::collections::BTreeMap<Pane, Rectangle>,
    shortcut_focus: Option<Shortcut<'a>>,
    on_message: Box<dyn Fn(GridAction) -> M + 'a>,
}

struct GridMemory {
    instance: Id,
    grid: Tree,
    drag: Option<TabDrag>,
    title_click: Option<(u64, mouse::Click)>,
}

impl<M: Clone> TabGrid<'_, M> {
    fn target(
        &mut self,
        tree: &mut Tree,
        drag: TabDrag,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
    ) -> Option<(GridAction, Rectangle)> {
        let grid = &self.panes.grid;
        let source = grid.get(drag.pane)?;
        let can_split_source = source.tabs.len() > 1;
        if !source.tabs.contains(&drag.tab) || (grid.len() == 1 && !can_split_source) {
            return None;
        }
        let bounds = layout.bounds();
        let position = cursor.position_over(bounds)?;
        let offset = Vector::new(bounds.x, bounds.y);
        let local = position - offset;
        if let Some((&pane, region)) = self
            .regions
            .iter()
            .find(|(_, region)| region.contains(local) && local.y < region.y + TAB_HEADER_HEIGHT)
        {
            let mut hit = TabHit::new(position, &grid.get(pane)?.tabs, tab_header_id);
            self.grid.operate(tree, layout, renderer, &mut hit);
            if let Some((other, header)) = hit.hit {
                return (other != drag.tab)
                    .then_some((GridAction::SwapTabs(drag.tab, other), header));
            }
            return (pane != drag.pane).then(|| {
                let target = Target::Pane(pane, Region::Center);
                (GridAction::DockTab(drag.pane, drag.tab, target), *region + offset)
            });
        }
        if grid.maximized().is_some() {
            return None;
        }
        let (target, preview) = drop_target(
            position,
            bounds,
            drag.pane,
            can_split_source,
            self.regions.iter().map(|(pane, region)| (*pane, *region + offset)),
        )?;
        Some((GridAction::DockTab(drag.pane, drag.tab, target), preview))
    }

    fn memory(&self) -> GridMemory {
        let mut grid =
            Tree { tag: self.grid.tag(), state: self.grid.state(), children: Vec::new() };
        self.grid.diff(&mut grid);
        GridMemory { instance: self.panes.instance.clone(), grid, drag: None, title_click: None }
    }
}

#[derive(Default)]
struct FocusedWidget(Option<Id>);

impl Operation for FocusedWidget {
    fn focusable(&mut self, id: Option<&Id>, _: Rectangle, state: &mut dyn operation::Focusable) {
        if state.is_focused() && id.is_some() {
            self.0 = id.cloned();
        }
    }

    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }
}

impl<M: Clone> Widget<M, Theme, Renderer> for TabGrid<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<GridMemory>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(self.memory())
    }

    fn diff(&self, tree: &mut Tree) {
        let memory = tree.state.downcast_mut::<GridMemory>();
        if memory.instance == self.panes.instance {
            self.grid.diff(&mut memory.grid);
        } else {
            *memory = self.memory();
        }
    }

    fn size(&self) -> Size<Length> {
        self.grid.size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.grid.layout(&mut tree.state.downcast_mut::<GridMemory>().grid, renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.grid.operate(
            &mut tree.state.downcast_mut::<GridMemory>().grid,
            layout,
            renderer,
            operation,
        );
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        use iced::{keyboard, touch, window};
        use mouse::{Button, Event as Mouse, Interaction};

        let GridMemory { grid, drag, title_click, .. } = tree.state.downcast_mut();
        if let Event::Keyboard(event @ keyboard::Event::KeyPressed { repeat, .. }) = event
            && let Some((id, shortcut)) = self.shortcut_focus
            && let Some(direction) = shortcut(event)
        {
            let mut focused = FocusedWidget::default();
            self.grid.operate(grid, layout, renderer, &mut focused);
            if focused.0.as_ref() == Some(id) {
                if !repeat {
                    shell.publish((self.on_message)(GridAction::Split(
                        self.panes.focused,
                        direction,
                    )));
                }
                shell.capture_event();
                return;
            }
        }

        let escape = matches!(
            event,
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            })
        );
        let cancel = escape
            || matches!(
                event,
                Event::Window(window::Event::Unfocused)
                    | Event::Touch(touch::Event::FingerLost { .. })
            );
        let release = Event::Mouse(Mouse::ButtonReleased(Button::Left));
        let resizing = |interaction| {
            matches!(
                interaction,
                Interaction::ResizingHorizontally | Interaction::ResizingVertically
            )
        };
        let mut focused = FocusedWidget::default();
        let mut cursor = cursor;
        if cancel {
            *title_click = None;
        }
        if matches!(event, Event::Mouse(Mouse::ButtonPressed(button)) if *button != Button::Left) {
            *title_click = None;
        }
        if cancel
            && (drag.is_some()
                || resizing(self.grid.mouse_interaction(
                    grid,
                    layout,
                    mouse::Cursor::Unavailable,
                    viewport,
                    renderer,
                )))
        {
            *drag = None;
            self.grid.update(
                grid,
                &release,
                layout,
                mouse::Cursor::Unavailable,
                renderer,
                clipboard,
                shell,
                viewport,
            );
            shell.request_redraw();
            if escape {
                shell.capture_event();
                return;
            }
        } else if matches!(event, Event::Mouse(Mouse::ButtonPressed(Button::Left))) {
            let interaction = self.grid.mouse_interaction(grid, layout, cursor, viewport, renderer);
            *drag = None;
            if !resizing(interaction)
                && let Some(origin) = cursor.position_over(layout.bounds())
            {
                let local = origin - Vector::new(layout.bounds().x, layout.bounds().y);
                if let Some((&pane, _)) = self.regions.iter().find(|(_, region)| {
                    region.contains(local) && local.y < region.y + TAB_HEADER_HEIGHT
                }) && let Some(state) = self.panes.grid.get(pane)
                {
                    let mut hit = TabHit::new(origin, &state.tabs, tab_title_id);
                    self.grid.operate(grid, layout, renderer, &mut hit);
                    *drag = hit.hit.map(|(tab, _)| TabDrag {
                        pane,
                        tab,
                        origin,
                        moving: false,
                        preview: None,
                    });
                }
            }
            if drag.is_none() {
                *title_click = None;
            }
            if drag.is_some() || resizing(interaction) {
                self.grid.operate(grid, layout, renderer, &mut focused);
            }
        } else if let Event::Mouse(Mouse::CursorMoved { position }) = event
            && let Some(drag) = drag.as_mut()
        {
            drag.moving |= drag.origin.distance(*position) >= DRAG_THRESHOLD;
            if drag.moving {
                *title_click = None;
                drag.preview =
                    self.target(grid, *drag, layout, cursor, renderer).map(|(_, rect)| rect);
                shell.request_redraw();
                shell.capture_event();
                return;
            }
        } else if *event == release
            && let Some(pressed) = drag.take()
        {
            if pressed.moving {
                if let Some((message, _)) = self.target(grid, pressed, layout, cursor, renderer) {
                    shell.publish((self.on_message)(message));
                }
                cursor = mouse::Cursor::Unavailable;
                shell.request_redraw();
            } else if let Some(position) = cursor.position_over(layout.bounds())
                && pressed.origin.distance(position) < DRAG_THRESHOLD
            {
                let previous =
                    title_click.filter(|(tab, _)| *tab == pressed.tab).map(|(_, click)| click);
                let click = mouse::Click::new(position, Button::Left, previous);
                if click.kind() == mouse::click::Kind::Double {
                    shell.publish((self.on_message)(GridAction::TogglePaneMaximized(pressed.pane)));
                    *title_click = None;
                } else {
                    *title_click = Some((pressed.tab, click));
                }
            }
        }

        self.grid.update(grid, event, layout, cursor, renderer, clipboard, shell, viewport);
        if let Some(id) = focused.0 {
            self.grid.operate(grid, layout, renderer, &mut operation::focusable::focus(id));
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let memory = tree.state.downcast_ref::<GridMemory>();
        let drag = memory.drag.filter(|drag| drag.moving);
        self.grid.draw(
            &memory.grid,
            renderer,
            theme,
            style,
            layout,
            if drag.is_some() { mouse::Cursor::Unavailable } else { cursor },
            viewport,
        );
        if let Some(bounds) = drag.and_then(|drag| drag.preview)
            && cursor.is_over(layout.bounds())
            && let Some(bounds) = bounds.intersection(viewport)
        {
            let accent = theme.extended_palette().primary.base.color;
            renderer.fill_quad(
                renderer::Quad {
                    bounds,
                    border: Border::default().width(1).color(accent),
                    ..Default::default()
                },
                accent.scale_alpha(0.19),
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let memory = tree.state.downcast_ref::<GridMemory>();
        if let Some(drag) = memory.drag {
            return if drag.moving {
                mouse::Interaction::Grabbing
            } else {
                mouse::Interaction::Grab
            };
        }
        self.grid.mouse_interaction(&memory.grid, layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        self.grid.overlay(
            &mut tree.state.downcast_mut::<GridMemory>().grid,
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}
