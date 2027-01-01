use desktop_chat_tools::tool_selector::{AgentChoice, AgentPresentation, matches_query};
use desktop_i18n::I18n;
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE, rounded_action_btn_style,
    settings_muted_text_style, settings_text_input_style,
};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{button, column, container, row, scrollable, text, text_input, tooltip};
use iced::{Alignment, Background, Element, Length, Theme};

use super::execution_model_picker::{control_id, focusable_trigger, picker_scope};
use super::icons::icon_svg;
use super::styles::{popover_style, selectable_list_button_style, tooltip_dark_style};
use desktop_assets::assets::Icon;

/// Agent actions belong to the host so its directory, permissions and draft stay authoritative.
pub struct Agents<M> {
    choices: Vec<AgentChoice<M>>,
    search: Option<(String, Box<dyn Fn(String) -> M>)>,
    configure: Option<M>,
    locked: bool,
}

impl<M: Clone + 'static> Agents<M> {
    pub fn new(choices: impl IntoIterator<Item = AgentChoice<M>>) -> Self {
        Self {
            choices: choices.into_iter().collect(),
            search: None,
            configure: None,
            locked: false,
        }
    }

    pub fn fixed(key: &str, label: String, backend: Option<&str>) -> Self {
        Self::new([AgentChoice {
            key: key.to_owned(),
            label,
            presentation: AgentPresentation {
                backend: backend.map(str::to_owned),
                ..Default::default()
            },
            selected: true,
            on_pick: None,
        }])
        .locked(true)
    }

    pub fn search(mut self, query: &str, change: impl Fn(String) -> M + 'static) -> Self {
        self.search = Some((query.to_owned(), Box::new(change)));
        self
    }

    pub fn configure(mut self, action: M) -> Self {
        self.configure = Some(action);
        self
    }

    pub fn locked(mut self, locked: bool) -> Self {
        self.locked = locked;
        self
    }

    pub fn badge(&self) -> Option<AgentBadge<M>> {
        let current = self.choices.iter().find(|choice| choice.selected)?;
        Some(AgentBadge { icon: current.presentation.icon(&current.key), label: current.label.clone() })
    }

    /// Keep the modal surface and its Escape handler mounted while the gateway switches agents.
    pub fn loading(i18n: I18n, id: &str, label: String, close: M) -> Element<'static, M> {
        let agents = Self::new([AgentChoice {
            key: label.clone(),
            label: label.clone(),
            presentation: AgentPresentation::default(),
            selected: true,
            on_pick: None,
        }]);
        let trigger = super::panel::agent_toggle(true, label, None, None, close.clone());
        let status = container(text(i18n.__("加载中…")).size(13).style(settings_muted_text_style))
            .padding(14)
            .into();
        let panel = agents.panel(i18n, id, status);
        super::composer::Picker::new(Some(panel), close).align_right().view(trigger)
    }

    pub fn panel<'a>(self, i18n: I18n, id: &str, models: Element<'a, M>) -> Element<'a, M> {
        let Self { choices, search, configure, locked } = self;
        let search = search.filter(|_| !locked);
        let query = search.as_ref().map_or("", |(query, _)| query.trim());
        let mut items = column![].spacing(3).width(Length::Fill);
        let mut first = None;
        let mut empty = true;
        for choice in choices {
            if !matches_query(query, &[&choice.key, &choice.label, &choice.presentation.subtitle]) {
                continue;
            }
            let selected = choice.selected;
            let pick = choice.on_pick.filter(|_| !locked && !selected);
            if empty {
                first = pick.clone();
                empty = false;
            }
            let disabled = pick.is_none() && !selected;
            let mut line = row![
                choice.presentation.icon(&choice.key),
                SingleLineLabel::new(choice.label.clone(), 13.0),
            ]
            .spacing(7)
            .align_y(Alignment::Center);
            if selected {
                line = line.push(icon_svg(Icon::Check, 13.0));
            }
            let item = button(line)
                .width(Length::Fill)
                .padding([9, 7])
                .style(move |theme, status| {
                    let mut style = selectable_list_button_style(theme, status, selected);
                    if disabled {
                        style.text_color = theme.palette().text.scale_alpha(0.52);
                    }
                    style
                })
                .on_press_maybe(pick.clone());
            let item = if let Some(action) = pick {
                focusable_trigger(
                    item.into(),
                    control_id(id, &format!("agent:{}", choice.key)),
                    action,
                )
            } else {
                item.into()
            };
            let mut tip = choice.label;
            if !choice.presentation.subtitle.is_empty() {
                tip.push('\n');
                tip.push_str(&choice.presentation.subtitle);
            }
            if locked {
                tip.push('\n');
                tip.push_str(i18n.__("会话开始后无法更改。如需更换，请新建会话。"));
            }
            items = items.push(
                tooltip(
                    item,
                    container(text(tip).size(12).wrapping(text::Wrapping::WordOrGlyph))
                        .max_width(280),
                    tooltip::Position::Right,
                )
                .style(tooltip_dark_style)
                .padding(8)
                .gap(6),
            );
        }
        if empty {
            let label = if query.is_empty() {
                "没有可用的智能体"
            } else {
                "没有匹配的智能体。"
            };
            items = items.push(text(i18n.__(label)).size(12).style(settings_muted_text_style));
        }
        let header: Element<'_, M> = match search {
            Some((query, change)) => text_input(i18n.__("搜索智能体"), &query)
                .id(control_id(id, "agent-search"))
                .on_input(change)
                .on_submit_maybe(first)
                .padding(SETTINGS_CONTROL_PADDING)
                .size(SETTINGS_CONTROL_TEXT_SIZE)
                .style(settings_text_input_style)
                .into(),
            _ => container(text(i18n.__("智能体")).size(13).style(settings_muted_text_style))
                .padding([6, 7])
                .into(),
        };
        let list = scrollable(container(items).padding([0, 7]))
            .id(control_id(id, "agents"))
            .height(Length::Fill)
            .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)));
        let mut left = column![container(header).padding([0, 7]), list].spacing(9);
        if let Some(action) = configure {
            let configure = button(text(i18n.__("配置智能体")).size(12))
                .padding([5, 9])
                .style(rounded_action_btn_style)
                .on_press(action.clone());
            left = left.push(
                container(focusable_trigger(
                    configure.into(),
                    control_id(id, "configure-agent"),
                    action,
                ))
                .padding([0, 7]),
            );
        }
        let left = container(left)
            .padding([10, 3])
            .width(Length::FillPortion(1))
            .height(Length::Fill)
            .style(|theme: &Theme| container::Style {
                background: Some(theme.palette().text.scale_alpha(0.025).into()),
                border: iced::Border { radius: iced::border::left(18.0), ..Default::default() },
                ..Default::default()
            });
        let right = container(models).width(Length::FillPortion(2)).height(Length::Fill);
        picker_scope(
            container(row![left, divider(Length::Fill), right])
                .width(540)
                .height(500)
                .style(popover_style)
                .into(),
        )
    }
}

fn divider<'a, M: 'a>(height: Length) -> Element<'a, M> {
    container(iced::widget::Space::new())
        .width(1)
        .height(height)
        .style(|theme: &Theme| container::Style {
            background: Some(Background::Color(theme.palette().text.scale_alpha(0.12))),
            ..Default::default()
        })
        .into()
}

pub struct AgentBadge<M: 'static> {
    pub icon: Element<'static, M>,
    pub label: String,
}
