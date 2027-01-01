use super::{
    ThemeGalleryEntry, ThemeGallerySource, ThemesMessage, View, card_style, entry_is_active,
    highlight, parse_hex_color, preview,
};
use crate::system_settings_themes::editor_glass::glass_style_label;
use crate::system_settings_themes::state::ThemeGalleryBadge;
use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_theme::{
    GlassStyle, MONOCHROME_THEME_ID, SHIJU_THEME_ID, custom_theme_id_from_config, palette_for_mode,
    theme_pair,
};
use desktop_ui_controls::single_line_label::SingleLineLabel;
use desktop_ui_controls::system_settings_common::settings_select;
use iced::theme::Palette;
use iced::widget::{Space, Stack, button, column, container, image, row, text, tooltip};
use iced::{Alignment, ContentFit, Element, Length};

const CARD_CONTROL_ROW_HEIGHT: f32 = 26.0;
const CARD_SWATCH_ROW_HEIGHT: f32 = 78.0;

#[derive(Clone, Copy)]
pub(super) struct GalleryCard<'a> {
    pub(super) name: &'a str,
    pub(super) light: &'a ThemeGalleryEntry,
    pub(super) dark: &'a ThemeGalleryEntry,
}

impl ThemeGalleryEntry {
    fn colors(&self, dark: bool) -> Palette {
        let hex = &self.palette;
        palette_for_mode(
            Palette {
                background: parse_hex_color(&hex.background),
                text: parse_hex_color(&hex.text),
                primary: parse_hex_color(&hex.primary),
                success: parse_hex_color(&hex.success),
                warning: parse_hex_color(&hex.warning),
                danger: parse_hex_color(&hex.danger),
            },
            dark,
        )
    }

    pub(super) fn matches_key(&self, key: &str) -> bool {
        match self.source {
            ThemeGallerySource::Builtin => self.id == key,
            _ => custom_theme_id_from_config(key) == Some(self.id.as_str()),
        }
    }
}

/// Keep both catalog records available to editors, but page and display each pair once.
pub(super) fn gallery_cards(entries: &[ThemeGalleryEntry]) -> Vec<GalleryCard<'_>> {
    let mut cards = Vec::with_capacity(entries.len());
    for entry in entries {
        let pair = match entry.source {
            ThemeGallerySource::Builtin => theme_pair(&entry.id),
            ThemeGallerySource::Preset => theme_pair(&format!("custom:{}", entry.id)),
            ThemeGallerySource::Custom => None,
        };
        if let Some(pair) = pair
            && let Some(light) = entries.iter().find(|item| item.matches_key(pair.light))
            && let Some(dark) = entries.iter().find(|item| item.matches_key(pair.dark))
        {
            if entry.matches_key(pair.light) {
                cards.push(GalleryCard { name: pair.name, light, dark });
            }
            continue;
        }
        let card = GalleryCard { name: &entry.name, light: entry, dark: entry };
        if entry.source == ThemeGallerySource::Preset && entry.id == MONOCHROME_THEME_ID {
            cards.insert(
                usize::from(cards.first().is_some_and(|c| c.light.id == SHIJU_THEME_ID)),
                card,
            );
        } else {
            cards.push(card);
        }
    }
    cards
}

fn material_control<'a, Message: Clone + 'static>(
    app: &View<'a, Message>,
    entry: &ThemeGalleryEntry,
    badge: ThemeGalleryBadge,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    let id = entry.id.clone();
    let source = entry.source;
    let map = app.map;
    let select =
        settings_select(GlassStyle::ALL.iter().copied(), Some(badge.glass_style), move |style| {
            map(ThemesMessage::SelectGalleryGlassStyle { id: id.clone(), source, style })
        })
        .format_labels(|style| glass_style_label(i18n, *style).to_owned())
        .menu_icon(Icon::Palette, 0.0)
        .trigger_tooltip(i18n.__("玻璃材质风格"), tooltip::Position::Top)
        .attached_menu()
        .align_menu_right()
        .compact_tab_menu()
        .width(28)
        .height(CARD_CONTROL_ROW_HEIGHT);

    let label =
        SingleLineLabel::new(glass_style_label(i18n, badge.glass_style).to_owned(), 13.0).shrink();
    let controls = row![label, select].spacing(4).align_y(Alignment::Center);
    container(controls).align_right(Length::Fill).center_y(CARD_CONTROL_ROW_HEIGHT).into()
}

impl<'a> GalleryCard<'a> {
    pub(super) fn palettes(self) -> (Palette, Palette) {
        (self.light.colors(false), self.dark.colors(true))
    }

    pub(super) fn active<Message: Clone + 'static>(self, app: &View<'_, Message>) -> bool {
        entry_is_active(app, self.light) || entry_is_active(app, self.dark)
    }

    pub(super) fn view<Message: Clone + 'static>(
        self,
        app: &View<'a, Message>,
    ) -> Element<'a, Message> {
        let i18n = I18n::new(app.desktop_locale);
        let dark = app.app_theme.extended_palette().is_dark;
        let entry = if dark { self.dark } else { self.light };
        let active = self.active(app);
        let badge = app.themes_settings.entry_badges.get(&entry.id).copied().unwrap_or_default();
        let (light, night) = self.palettes();
        let swatches =
            preview::swatches(light, night, active.then_some(dark), highlight(app.app_theme));
        let target = |variant: &ThemeGalleryEntry, scheme| {
            let message = if active {
                ThemesMessage::SelectScheme(scheme)
            } else {
                let key = match variant.source {
                    ThemeGallerySource::Builtin => variant.id.clone(),
                    _ => format!("custom:{}", variant.id),
                };
                ThemesMessage::SelectVariant { key, scheme }
            };
            button(Space::new().width(75).height(70))
                .padding(0)
                .style(|_, _| button::Style::default())
                .on_press((app.map)(message))
        };
        let swatches = Stack::new().push(swatches).push(row![
            target(self.light, super::AppColorScheme::Light),
            target(self.dark, super::AppColorScheme::Dark),
        ]);
        let name = if entry.source == ThemeGallerySource::Preset
            && entry.id == MONOCHROME_THEME_ID
            && !entry.modified
        {
            i18n.__("黑白")
        } else if entry.source == ThemeGallerySource::Preset
            && (!entry.modified || self.light.id != self.dark.id)
        {
            i18n.__(self.name)
        } else {
            self.name
        };
        let title = tooltip(
            SingleLineLabel::new(name.to_owned(), 14.0),
            details(i18n, entry, active, badge),
            tooltip::Position::Top,
        )
        .gap(6)
        .padding(10)
        .style(desktop_ui_controls::tooltip::tooltip_dark_style);
        let footer = row![title, action_menu(app, entry)].spacing(6).align_y(Alignment::Center);
        let body = column![
            material_control(app, entry, badge),
            container(swatches).center_x(Length::Fill).center_y(CARD_SWATCH_ROW_HEIGHT),
            container(footer).width(Length::Fill).center_y(CARD_CONTROL_ROW_HEIGHT),
        ];
        let apply = match entry.source {
            ThemeGallerySource::Builtin => ThemesMessage::ApplyBuiltin(entry.id.clone()),
            _ => ThemesMessage::ApplyCustom(entry.id.clone()),
        };
        button(body)
            .width(Length::Fill)
            .padding([10, 13])
            .on_press_maybe((!active).then(|| (app.map)(apply)))
            .style(move |theme, status| card_style(theme, status, active))
            .into()
    }
}

fn details<'a, Message: 'a>(
    i18n: I18n,
    entry: &'a ThemeGalleryEntry,
    active: bool,
    badge: ThemeGalleryBadge,
) -> Element<'a, Message> {
    let source = match entry.source {
        ThemeGallerySource::Builtin => i18n.__("内置"),
        ThemeGallerySource::Preset => i18n.__("预设"),
        ThemeGallerySource::Custom => i18n.__("自定义"),
    };
    let mut labels = vec![source, glass_style_label(i18n, badge.glass_style)];
    if badge.has_custom_icons {
        labels.push(i18n.__("图标定制"));
    }
    if entry.modified {
        labels.push(i18n.__("已修改"));
    }
    if active {
        labels.push(i18n.__("当前应用"));
    }
    let display_name = if entry.source == ThemeGallerySource::Preset && !entry.modified {
        i18n.__(entry.name.as_str())
    } else {
        entry.name.as_str()
    };
    let mut body =
        column![text(display_name).size(13), text(labels.join(" · ")).size(11)].spacing(5);
    if let Some(tagline) = entry.tagline.as_deref() {
        let display_tagline = if entry.source == ThemeGallerySource::Preset && !entry.modified {
            i18n.__(tagline)
        } else {
            tagline
        };
        body = body.push(text(display_tagline).size(12));
    }
    if let Some(path) = &entry.cover_path {
        body = body.push(
            image::<image::Handle>(image::Handle::from_path(path))
                .width(196)
                .height(76)
                .content_fit(ContentFit::Cover),
        );
    }
    container(body).max_width(220).into()
}

fn action_menu<'a, Message: Clone + 'static>(
    app: &View<'a, Message>,
    entry: &ThemeGalleryEntry,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.desktop_locale);
    let id = &entry.id;
    let edit = if entry.source == ThemeGallerySource::Builtin {
        ThemesMessage::EditBuiltin(id.clone())
    } else {
        ThemesMessage::EditCustom(id.clone())
    };
    let mut actions = vec![
        (i18n.__("编辑"), edit),
        (
            i18n.__("复制"),
            ThemesMessage::Duplicate {
                id: id.clone(),
                source: entry.source,
                name: desktop_i18n::__!(i18n, "%s 副本", entry.name.clone())
                    .expect("valid theme copy template"),
            },
        ),
        (i18n.__("导出"), ThemesMessage::ExportPack(id.clone())),
    ];
    match entry.source {
        ThemeGallerySource::Builtin => {
            actions.push((i18n.__("恢复默认"), ThemesMessage::RestoreBuiltinDefault(id.clone())));
        }
        ThemeGallerySource::Preset => {
            actions.push((i18n.__("恢复默认"), ThemesMessage::RestorePresetDefault(id.clone())));
        }
        ThemeGallerySource::Custom => {
            actions.push((i18n.__("删除"), ThemesMessage::DeleteCustom(id.clone())));
        }
    }
    let (labels, messages): (Vec<_>, Vec<_>) = actions.into_iter().unzip();
    let map = app.map;
    settings_select(0..labels.len(), None, move |index| map(messages[index].clone()))
        .format_labels(|index| labels[*index].to_owned())
        .menu_icon(Icon::DotsThreeHorizontal, 158.0)
        .trigger_tooltip(i18n.__("更多操作"), tooltip::Position::Top)
        .align_menu_right()
        .compact_tab_menu()
        .width(28)
        .height(CARD_CONTROL_ROW_HEIGHT)
        .into()
}
