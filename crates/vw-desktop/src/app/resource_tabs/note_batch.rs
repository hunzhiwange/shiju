use super::{Message, ui::quiet_button_style};
use desktop_assets::assets::{self, Icon};
use desktop_i18n::I18n;
use desktop_ui_controls::{overlays::PointBelowOverlay, right_click_area::RightClickArea};
use desktop_workspace::views::project::layout::work_resources::resource_tooltip;
use iced::widget::{button, column, container, row, svg, text};
use iced::{Alignment, Element, Length, Point, Theme};
use std::collections::BTreeSet;

type View = Element<'static, Message>;
pub(super) type Item = (Icon, &'static str, Message);

#[derive(Clone, Copy)]
pub enum Command {
    Clear,
    Toggle(usize),
    All,
    Invert,
    Cancel,
    Delete,
    Confirm,
}

#[derive(Default)]
pub(super) struct Batch {
    pub active: bool,
    pub selected: BTreeSet<usize>,
    pub(super) confirming: bool,
}

impl Batch {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn shifted(&mut self) {
        self.selected = self.selected.iter().map(|&i| i + 1).collect();
    }

    pub fn right_click(&mut self, index: usize) {
        self.confirming = false;
        if self.active && !self.selected.contains(&index) {
            self.selected = BTreeSet::from([index]);
        }
    }

    // Return targets only after a second, explicit delete confirmation.
    pub fn update(&mut self, command: Command, visible: &[usize]) -> Vec<usize> {
        let confirmed = std::mem::take(&mut self.confirming);
        match command {
            Command::Clear => self.selected.clear(),
            Command::Toggle(index) if visible.contains(&index) => {
                self.active = true;
                if !self.selected.remove(&index) {
                    self.selected.insert(index);
                }
            }
            Command::All | Command::Invert => {
                self.active = true;
                self.selected = visible
                    .iter()
                    .copied()
                    .filter(|i| matches!(command, Command::All) || !self.selected.contains(i))
                    .collect();
            }
            Command::Cancel => self.reset(),
            Command::Delete => self.confirming = !self.selected.is_empty(),
            Command::Confirm if confirmed => return self.take(visible),
            _ => {}
        }
        Vec::new()
    }

    pub fn take(&mut self, visible: &[usize]) -> Vec<usize> {
        let selected = std::mem::take(self).selected;
        let mut indices: Vec<_> =
            visible.iter().copied().filter(|i| selected.contains(i)).collect();
        indices.sort_unstable_by(|a, b| b.cmp(a));
        indices
    }

    pub fn toolbar(
        &self,
        i18n: I18n,
        send: fn(Command) -> Message,
        actions: Vec<Item>,
        trash: bool,
        total: usize,
    ) -> View {
        let mut bar = row![].align_y(Alignment::Center).spacing(1);
        if self.confirming {
            let label = if trash { "永久删除" } else { "确认删除" };
            bar = bar
                .push(text(i18n.__(label)).size(13))
                .push(control(i18n, (Icon::Trash, label, send(Command::Confirm))));
        } else {
            let (icon, label, command) = match self.selected.len() {
                0 => (Icon::Square, "未选中，点击全选当前列表", Command::All),
                count if count == total => {
                    (Icon::CheckSquare, "已全选，点击取消当前列表的所有选择", Command::Clear)
                }
                _ => (Icon::SquareHalf, "部分选中，点击全选当前列表", Command::All),
            };
            if total == 0 {
                bar = bar.push(container(glyph(icon)).padding(5));
            } else {
                bar = bar.push(control(i18n, (icon, label, send(command))));
            }
            if !self.selected.is_empty() {
                for item in actions {
                    bar = bar.push(control(i18n, item));
                }
            }
        }
        if self.active {
            let count = self.selected.len().to_string();
            let width = (count.len() as f32 * 7.0 + 8.0).max(20.0);
            let badge = container(text(count).size(11)).center_x(width).center_y(20).style(
                |theme: &Theme| {
                    let primary = theme.extended_palette().primary.base;
                    container::Style {
                        background: Some(primary.color.into()),
                        text_color: Some(primary.text),
                        border: iced::Border { radius: 10.0.into(), ..Default::default() },
                        ..Default::default()
                    }
                },
            );
            bar = bar
                .push(control(i18n, (Icon::X, "取消", send(Command::Cancel))))
                .push(container(badge).padding(iced::Padding::default().left(5)));
        }
        bar.into()
    }
}

fn selection_items(send: fn(Command) -> Message) -> [Item; 2] {
    [
        (Icon::CheckSquare, "全选", send(Command::All)),
        (Icon::SquareHalf, "反选", send(Command::Invert)),
    ]
}

fn glyph(kind: Icon) -> svg::Svg<'static> {
    svg::Svg::new(assets::get_icon(kind)).width(15).height(15).style(move |theme: &Theme, _| {
        svg::Style {
            color: Some(if kind == Icon::Trash {
                theme.palette().danger
            } else {
                theme.palette().text
            }),
        }
    })
}

fn control(i18n: I18n, (kind, label, msg): Item) -> View {
    resource_tooltip(
        button(glyph(kind)).padding(5).style(quiet_button_style).on_press(msg),
        i18n.__(label),
        None,
    )
}

pub(super) fn menu(
    content: View,
    point: Option<Point>,
    open: impl Fn(Point) -> Message + 'static,
    close: Message,
    i18n: I18n,
    send: fn(Command) -> Message,
    items: impl FnOnce() -> Vec<Item>,
) -> View {
    let content: View =
        RightClickArea::new(content, Box::new(open)).preserve_on_right_click().into();
    let Some(point) = point else { return content };
    let entries =
        column(items().into_iter().chain(selection_items(send)).map(|(kind, label, msg)| {
            button(
                row![glyph(kind), text(i18n.__(label)).size(13)]
                    .spacing(8)
                    .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([7, 10])
            .style(quiet_button_style)
            .on_press(msg)
            .into()
        }));
    let menu = container(entries).width(180).padding(4).style(container::bordered_box);
    PointBelowOverlay::new(content, menu)
        .anchor(point)
        .within_window()
        .on_close(close)
        .context_menu()
        .show(true)
        .into()
}
