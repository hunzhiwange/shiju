use super::icons::icon_btn_tooltip_style;
use super::{
    danger_action_btn_style, primary_action_btn_style, rounded_action_btn_style,
    settings_checkbox_style, settings_muted_text_style, settings_panel_style, settings_text_input,
};
use crate::overlays::BelowOverlay;
use desktop_i18n::I18n;
use iced::alignment::Vertical;
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{Space, button, checkbox, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length, padding};

#[path = "tag_editor_paste.rs"]
mod paste;

const FIELD_SPACING: f32 = 8.0;
const CHIP_LINE_HEIGHT: text::LineHeight = text::LineHeight::Absolute(iced::Pixels(20.0));

pub struct TagEditor<'a, 'values, Message> {
    i18n: I18n,
    values: &'values [String],
    draft: &'values str,
    placeholder: &'values str,
    pub add: Option<Message>,
    pub error: Option<&'a str>,
    pub confirm_remove: Option<(usize, Message, Message)>,
    pub suggestions_toggle: Option<(&'a str, Message)>,
    delimited_paste: bool,
    pub suggestions: Option<Element<'a, Message>>,
}

impl<'a, 'values, Message: Clone + 'a> TagEditor<'a, 'values, Message> {
    pub fn new(
        i18n: I18n,
        values: &'values [String],
        draft: &'values str,
        placeholder: &'values str,
    ) -> Self {
        Self {
            i18n,
            values,
            draft,
            placeholder,
            add: None,
            error: None,
            confirm_remove: None,
            suggestions_toggle: None,
            delimited_paste: false,
            suggestions: None,
        }
    }

    pub fn view(
        self,
        on_input: impl Fn(String) -> Message + 'a,
        on_remove: impl Fn(usize) -> Message,
    ) -> Element<'a, Message> {
        // Keep the input at a fixed tree position while the optional sections change.
        let values: Element<'a, Message> = if self.values.is_empty() {
            Space::new().into()
        } else {
            let chips = row(self.values.iter().enumerate().map(|(index, value)| {
                let chip = button(
                    row![
                        text("×").size(15).line_height(CHIP_LINE_HEIGHT),
                        text(value.clone())
                            .size(13)
                            .line_height(CHIP_LINE_HEIGHT)
                            .wrapping(text::Wrapping::WordOrGlyph),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .padding([5, 9])
                .style(rounded_action_btn_style);
                let chip: Element<'a, Message> = if let Some((_, cancel, confirm)) = self
                    .confirm_remove
                    .as_ref()
                    .filter(|(pending_index, _, _)| *pending_index == index)
                {
                    BelowOverlay::new(
                        chip.on_press(cancel.clone()),
                        remove_confirmation(self.i18n, value, cancel.clone(), confirm.clone()),
                    )
                    .show(true)
                    .gap(4.0)
                    .within_window()
                    .dismiss_on_escape()
                    .capture_keyboard()
                    .on_close(cancel.clone())
                    .into()
                } else {
                    chip.on_press(on_remove(index)).into()
                };
                container(chip).max_width(280).into()
            }))
            .spacing(6)
            .align_y(Alignment::Center)
            .wrap();
            container(bounded_list(chips, 112.0)).padding(padding::bottom(FIELD_SPACING)).into()
        };

        let add = self.add.filter(|_| !self.draft.trim().is_empty());
        let input = settings_text_input(self.placeholder, self.draft)
            .on_input(on_input)
            .on_submit_maybe(add.clone())
            .width(Length::Fill);
        let input: Element<'a, Message> = if self.delimited_paste {
            Element::new(paste::DelimitedPaste(input))
        } else {
            input.into()
        };
        let mut controls = row![input].spacing(8).align_y(Alignment::Center);
        let action_button = |label| {
            button(text(label).size(13).height(Length::Fill).align_y(Vertical::Center))
                .padding([0, 12])
                .height(super::SETTINGS_CONTROL_HEIGHT)
        };
        if self.suggestions_toggle.is_none() || add.is_some() {
            controls = controls.push(
                action_button(self.i18n.__("添加"))
                    .on_press_maybe(add)
                    .style(primary_action_btn_style),
            );
        }
        if let Some((label, toggle)) = self.suggestions_toggle {
            controls = controls.push(
                action_button(label)
                    .on_press(toggle)
                    .style(rounded_action_btn_style),
            );
        }
        let error: Element<'a, Message> = if let Some(error) = self.error {
            let error = text(error).size(12).style(text::danger).wrapping(text::Wrapping::WordOrGlyph);
            container(error).padding(padding::top(FIELD_SPACING)).into()
        } else {
            Space::new().into()
        };

        let suggestions: Element<'a, Message> = if let Some(suggestions) = self.suggestions {
            container(suggestions).padding(padding::top(FIELD_SPACING)).into()
        } else {
            Space::new().into()
        };
        column![values, controls, error, suggestions].width(Length::Fill).into()
    }
}

fn remove_confirmation<'a, Message: Clone + 'a>(
    i18n: I18n,
    value: &str,
    cancel: Message,
    confirm: Message,
) -> Element<'a, Message> {
    let value = text(value.to_owned()).size(13).wrapping(text::Wrapping::WordOrGlyph);
    let actions = row![
        button(text(i18n.__("取消")).size(12))
            .on_press(cancel)
            .padding([6, 10])
            .style(rounded_action_btn_style),
        button(text(i18n.__("确认删除")).size(12))
            .on_press(confirm)
            .padding([6, 10])
            .style(danger_action_btn_style),
    ]
    .spacing(6);
    container(
        column![text(i18n.__("确认删除该列表项？")).size(12), bounded_list(value, 56.0), actions]
            .spacing(6),
    )
    .width(240)
    .padding(10)
    .style(icon_btn_tooltip_style)
    .into()
}

pub fn settings_tag_suggestions<'a, Message: Clone + 'a>(
    options: impl IntoIterator<Item = (String, bool, Message)>,
    empty: &'a str,
) -> Element<'a, Message> {
    let mut options = options.into_iter().peekable();
    let content = if options.peek().is_none() {
        column![text(empty).size(13).style(settings_muted_text_style)]
    } else {
        column(options.map(|(label, selected, message)| {
            checkbox(selected)
                .label(label)
                .width(Length::Fill)
                .on_toggle(move |_| message.clone())
                .style(settings_checkbox_style)
                .into()
        }))
        .spacing(8)
    };
    container(bounded_list(content, 156.0))
        .padding(10)
        .width(Length::Fill)
        .style(settings_panel_style)
        .into()
}

fn bounded_list<'a, Message: 'a>(
    contents: impl Into<Element<'a, Message>>,
    height: f32,
) -> Element<'a, Message> {
    container(
        scrollable(container(contents).padding([0, 7]).width(Length::Fill))
            .height(Length::Shrink)
            .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4))),
    )
    .max_height(height)
    .width(Length::Fill)
    .into()
}

#[derive(Debug, Clone)]
pub enum DelimitedTagEdit {
    DraftChanged(String),
    Add,
    Remove(usize),
}

pub fn settings_delimited_tag_editor<'a, Message: Clone + 'a>(
    i18n: I18n,
    value: &str,
    draft: &str,
    placeholder: &str,
    on_edit: impl Fn(DelimitedTagEdit) -> Message + Clone + 'a,
) -> Element<'a, Message> {
    let values = delimited_values(value);
    let mut editor = TagEditor::new(i18n, &values, draft, placeholder);
    editor.add = Some(on_edit(DelimitedTagEdit::Add));
    editor.delimited_paste = true;
    let input = on_edit.clone();
    editor.view(
        move |value| input(DelimitedTagEdit::DraftChanged(value)),
        |index| on_edit(DelimitedTagEdit::Remove(index)),
    )
}

impl DelimitedTagEdit {
    /// Updates the committed string only when an item is added or removed.
    pub fn apply(self, value: &mut String, draft: &mut String) -> bool {
        match self {
            Self::DraftChanged(next) => {
                *draft = next;
                false
            }
            Self::Add => {
                let mut values = delimited_values(value);
                let previous_len = values.len();
                for item in delimited_values(draft) {
                    if !values.contains(&item) {
                        values.push(item);
                    }
                }
                draft.clear();
                if values.len() == previous_len {
                    return false;
                }
                *value = values.join("\n");
                true
            }
            Self::Remove(index) => {
                let mut values = delimited_values(value);
                if index >= values.len() {
                    return false;
                }
                values.remove(index);
                *value = values.join("\n");
                true
            }
        }
    }
}

fn delimited_values(value: &str) -> Vec<String> {
    value
        .split([',', '\n'])
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_owned)
        .collect()
}
