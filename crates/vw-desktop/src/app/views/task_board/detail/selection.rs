use crate::app::{Message, i18n::I18n};
use desktop_ui_controls::selectable_text::markdown_selection::{
    FragmentId, FragmentStyle, Selection, fragment_with_layout, read_only_block,
};
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::settings_muted_text_style;
use iced::widget::{container, span, text};
use iced::{Element, Font, Length, Theme};
use std::borrow::Cow;
use std::cell::Cell;

#[derive(Default)]
pub(super) struct TextBlock {
    selection: Selection,
    next_row: Cell<usize>,
}

impl TextBlock {
    pub(super) fn row(&self) -> TextRow {
        let row = self.next_row.get();
        self.next_row.set(row + 1);
        self.row_at(row, 0)
    }

    pub(super) fn row_at(&self, row: usize, column: usize) -> TextRow {
        TextRow { selection: self.selection.clone(), row, column: Cell::new(column) }
    }

    pub(super) fn view<'a>(
        &self,
        i18n: I18n,
        content: impl Into<Element<'a, Message>>,
    ) -> Element<'a, Message> {
        read_only_block(content.into(), self.selection.clone(), i18n)
    }
}

pub(super) struct TextRow {
    selection: Selection,
    row: usize,
    column: Cell<usize>,
}

impl TextRow {
    fn next_id(&self) -> FragmentId {
        let column = self.column.get();
        self.column.set(column + 1);
        FragmentId { section: 0, row: self.row, column }
    }

    pub(super) fn single_line(&self, label: SingleLineLabel) -> SingleLineLabel {
        label.selectable(self.selection.clone(), self.next_id())
    }

    pub(super) fn text<'a>(
        &self,
        label: impl Into<Cow<'a, str>>,
        size: f32,
        width: Length,
    ) -> Element<'a, Message> {
        self.formatted(label, size, width, Font::DEFAULT, text::LineHeight::default())
    }

    pub(super) fn muted<'a>(
        &self,
        label: impl Into<Cow<'a, str>>,
        size: f32,
        width: Length,
    ) -> Element<'a, Message> {
        self.styled(label, size, width, settings_muted_text_style)
    }

    pub(super) fn styled<'a>(
        &self,
        label: impl Into<Cow<'a, str>>,
        size: f32,
        width: Length,
        style: impl Fn(&Theme) -> text::Style + 'a,
    ) -> Element<'a, Message> {
        container(self.text(label, size, width))
            .width(width)
            .style(move |theme| container::Style {
                text_color: style(theme).color,
                ..Default::default()
            })
            .into()
    }

    pub(super) fn heading<'a>(
        &self,
        label: impl Into<Cow<'a, str>>,
        size: f32,
        width: Length,
    ) -> Element<'a, Message> {
        let font = Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT };
        self.formatted(label, size, width, font, text::LineHeight::default())
    }

    pub(super) fn formatted<'a>(
        &self,
        label: impl Into<Cow<'a, str>>,
        size: f32,
        width: Length,
        font: Font,
        line_height: text::LineHeight,
    ) -> Element<'a, Message> {
        let label: Cow<'a, str> = label.into();
        fragment_with_layout(
            self.selection.clone(),
            self.next_id(),
            vec![span(label)],
            FragmentStyle { size, color: None, font, width, align: text::Alignment::Left },
            line_height,
            text::Wrapping::WordOrGlyph,
            |()| Message::None,
        )
    }
}
