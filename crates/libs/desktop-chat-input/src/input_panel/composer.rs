use desktop_ui_controls::glass::{
    AmbientGlowStyle, GlassElevation, GlassSurfaceConfig, ResolvedGlassTokens, VisualQualityMode,
    ambient_glow_layer_from_tokens, glass_surface,
};
use desktop_ui_controls::overlays::BelowOverlay;
use iced::alignment::Vertical;
use iced::keyboard::Key;
use iced::widget::{Container, Space, Stack, column, container, image, row, scrollable};
use iced::{Alignment, Color, Element, Length, Padding};

pub use super::input_editor::{
    AgentEdit, AgentEditorEvent, ComposerEditor, build_input_editor_with_agents,
};

pub fn focusable_trigger<'a, M: Clone + 'a>(
    trigger: Element<'a, M>,
    id: iced::widget::Id,
    activation: M,
) -> Element<'a, M> {
    super::execution_model_picker::focusable_trigger(trigger, id, activation)
}

pub(super) const COMPOSER_HORIZONTAL_PADDING: f32 = 12.0;

type PickerKeyHandler<'a, M> = dyn Fn(&Key) -> Option<M> + 'a;

pub struct Picker<'a, M> {
    content: Option<Element<'a, M>>,
    close: M,
    keys: Option<Box<PickerKeyHandler<'a, M>>>,
    align_right: bool,
}

impl<'a, M: Clone + 'a> Picker<'a, M> {
    pub fn new(content: Option<Element<'a, M>>, close: M) -> Self {
        Self { content, close, keys: None, align_right: false }
    }

    pub fn on_key_press(mut self, handler: impl Fn(&Key) -> Option<M> + 'a) -> Self {
        self.keys = Some(Box::new(handler));
        self
    }

    pub fn align_right(mut self) -> Self {
        self.align_right = true;
        self
    }

    pub fn view(self, trigger: Element<'a, M>) -> Element<'a, M> {
        let open = self.content.is_some();
        let picker =
            BelowOverlay::new(trigger, self.content.unwrap_or_else(|| Space::new().into()))
                .show(open)
                .gap(7.0)
                .prefer_above()
                .align_right(self.align_right)
                .within_window()
                .on_close(self.close)
                .dismiss_on_escape()
                .capture_keyboard();
        match self.keys {
            Some(keys) => picker.on_key_press(keys).into(),
            None => picker.into(),
        }
    }
}

const AMBIENT_GLOW_BAND_HEIGHT: f32 = 76.0;

#[derive(Clone, Default)]
pub struct ComposerAppearance<'a> {
    pub hovered: bool,
    pub chrome: desktop_theme::ChromeStyleOverrides,
    pub background: Option<(&'a std::path::Path, desktop_theme::PanelImageFit)>,
    pub glass: Option<ResolvedGlassTokens>,
    pub rim_texture: Option<image::Handle>,
    pub ambient_phase: f32,
}

pub fn composer_has_ambient_glow(tokens: &ResolvedGlassTokens) -> bool {
    tokens.quality_mode != VisualQualityMode::ReducedTransparency
        && tokens.effective_ambient_glow != AmbientGlowStyle::None
}

fn composer_ambient_accent(tokens: &ResolvedGlassTokens) -> Color {
    if tokens.is_dark { Color::from_rgb8(148, 192, 255) } else { Color::from_rgb8(92, 138, 220) }
}

pub(super) fn ambient_glow_overlay<'a, Message: 'a>(
    tokens: &ResolvedGlassTokens,
    ambient_phase: f32,
) -> Element<'a, Message> {
    let accent = composer_ambient_accent(tokens);
    let glow = ambient_glow_layer_from_tokens(tokens, accent, ambient_phase);
    let glow_band =
        container(glow).width(Length::Fill).height(Length::Fixed(AMBIENT_GLOW_BAND_HEIGHT));
    container(glow_band).width(Length::Fill).height(Length::Fill).align_y(Vertical::Top).into()
}

#[derive(Default)]
pub enum Toolbar<'a, Message> {
    #[default]
    Hidden,
    Desktop {
        leading: Option<Element<'a, Message>>,
        tools: Vec<Element<'a, Message>>,
        actions: Vec<Element<'a, Message>>,
    },
    Compact(Vec<Element<'a, Message>>),
    Mobile(Element<'a, Message>),
}

impl<'a, Message: 'a> Toolbar<'a, Message> {
    pub fn desktop(
        leading: Option<Element<'a, Message>>,
        tools: impl IntoIterator<Item = Element<'a, Message>>,
        actions: impl IntoIterator<Item = Element<'a, Message>>,
    ) -> Self {
        Self::Desktop {
            leading,
            tools: tools.into_iter().collect(),
            actions: actions.into_iter().collect(),
        }
    }

    pub(super) fn compact(self) -> Self {
        match self {
            Self::Desktop { leading, tools, actions } => {
                Self::Compact(leading.into_iter().chain(tools).chain(actions).collect())
            }
            other => other,
        }
    }

    pub fn view(self) -> Element<'a, Message> {
        match self {
            Self::Hidden => Space::new().into(),
            Self::Mobile(controls) => controls,
            // Wrap the whole strip so the trailing actions cannot squeeze the tools.
            Self::Compact(controls) => {
                let strip = row(controls)
                    .spacing(5)
                    .align_y(Alignment::Center)
                    .wrap()
                    .align_x(iced::alignment::Horizontal::Center)
                    .vertical_spacing(5);
                container(strip).padding([7, 10]).center_x(Length::Fill).into()
            }
            Self::Desktop { leading, tools, actions } => {
                if leading.is_none() && tools.is_empty() {
                    return container(row(actions).spacing(6).align_y(Alignment::Center).wrap())
                        .width(Length::Fill)
                        .align_x(Alignment::End)
                        .padding([7, 13])
                        .into();
                }
                let tools = row(tools).spacing(5).align_y(Alignment::Center).width(Length::Fill);
                let actions =
                    row(actions).spacing(6).align_y(Alignment::Center).width(Length::Shrink);
                row(leading)
                    .push(tools.wrap().vertical_spacing(5))
                    .push(actions)
                    .width(Length::Fill)
                    .spacing(8)
                    .align_y(Alignment::Center)
                    .padding([7, 13])
                    .into()
            }
        }
    }
}

pub struct Composer<'a, Message> {
    input: Element<'a, Message>,
    pub appearance: ComposerAppearance<'a>,
    pub toolbar: Toolbar<'a, Message>,
    pub context: Vec<Element<'a, Message>>,
    pub context_max_height: Option<f32>,
    pub attachment_strip: Option<Element<'a, Message>>,
    pub file_refs: Option<Element<'a, Message>>,
    pub header: Option<Element<'a, Message>>,
    pub context_card: Option<Element<'a, Message>>,
    pub todo_panel: Option<Element<'a, Message>>,
    pub queue_panel: Option<Element<'a, Message>>,
}

impl<'a, Message: 'a> Composer<'a, Message> {
    pub fn new(input: Element<'a, Message>, appearance: ComposerAppearance<'a>) -> Self {
        Self {
            input,
            appearance,
            toolbar: Toolbar::Hidden,
            context: Vec::new(),
            context_max_height: None,
            attachment_strip: None,
            file_refs: None,
            header: None,
            context_card: None,
            todo_panel: None,
            queue_panel: None,
        }
    }

    /// Keep compact and mobile controls together where horizontal space is limited.
    pub fn tools_above_input(mut self) -> Self {
        if let Toolbar::Desktop { leading, tools, actions } = self.toolbar {
            let strip = row(leading.into_iter().chain(tools))
                .spacing(6)
                .align_y(Alignment::Center)
                .wrap()
                .vertical_spacing(4);
            let strip = container(strip).width(Length::Fill).padding([5, 12]);
            self.input = column![strip, self.input].spacing(4).into();
            self.toolbar = Toolbar::Desktop { leading: None, tools: Vec::new(), actions };
        }
        self
    }

    pub fn view(self) -> Container<'a, Message> {
        self.view_with_body(std::convert::identity)
    }

    pub(crate) fn view_with_body(
        self,
        decorate_body: impl FnOnce(Element<'a, Message>) -> Element<'a, Message>,
    ) -> Container<'a, Message> {
        self.view_with_body_glow(true, decorate_body)
    }

    pub(crate) fn view_with_body_glow(
        self,
        include_ambient_glow: bool,
        decorate_body: impl FnOnce(Element<'a, Message>) -> Element<'a, Message>,
    ) -> Container<'a, Message> {
        self.view_with_surface(|body, context, appearance| {
            composer_surface_with_appearance_inner(
                decorate_body(body),
                context,
                appearance,
                include_ambient_glow,
            )
        })
    }

    pub fn view_with_surface(
        self,
        surface: impl FnOnce(
            Element<'a, Message>,
            Option<Element<'a, Message>>,
            ComposerAppearance<'a>,
        ) -> Container<'a, Message>,
    ) -> Container<'a, Message> {
        let context = (!self.context.is_empty()).then(|| {
            let controls = container(
                row(self.context).spacing(10).align_y(Alignment::Center).wrap().vertical_spacing(4),
            )
            .padding([4, 10]);
            match self.context_max_height {
                Some(height) => container(
                    scrollable(controls)
                        .direction(scrollable::Direction::Vertical(
                            scrollable::Scrollbar::new().width(4).scroller_width(4),
                        ))
                        .height(Length::Shrink),
                )
                .max_height(height)
                .into(),
                None => controls.into(),
            }
        });
        let body = content(Content {
            input: self.input,
            bottom_bar: container(self.toolbar.view())
                .style(|theme: &iced::Theme| {
                    use desktop_theme::chat_skin::{ChatSkinKind, chat_skin_kind};
                    if chat_skin_kind(theme) != Some(ChatSkinKind::Qq2009) {
                        return container::Style::default();
                    }
                    let (top, bottom) = if theme.extended_palette().is_dark {
                        (Color::from_rgb8(37, 69, 103), Color::from_rgb8(21, 46, 74))
                    } else {
                        (Color::from_rgb8(228, 244, 255), Color::from_rgb8(191, 218, 242))
                    };
                    let gradient = iced::gradient::Linear::new(iced::Degrees(180.0))
                        .add_stop(0.0, top)
                        .add_stop(1.0, bottom);
                    container::Style {
                        background: Some(iced::Background::Gradient(iced::Gradient::Linear(gradient))),
                        ..Default::default()
                    }
                })
                .into(),
            attachment_strip: self.attachment_strip,
            file_refs: self.file_refs,
            task_mode_form: self.header,
            context_card: self.context_card,
            todo_panel: self.todo_panel,
            queue_panel: self.queue_panel,
        });
        surface(body, context, self.appearance)
    }
}

pub struct Content<'a, Message> {
    pub attachment_strip: Option<Element<'a, Message>>,
    pub file_refs: Option<Element<'a, Message>>,
    pub task_mode_form: Option<Element<'a, Message>>,
    pub input: Element<'a, Message>,
    pub bottom_bar: Element<'a, Message>,
    pub context_card: Option<Element<'a, Message>>,
    pub todo_panel: Option<Element<'a, Message>>,
    pub queue_panel: Option<Element<'a, Message>>,
}

pub fn content<'a, Message: 'a>(parts: Content<'a, Message>) -> Element<'a, Message> {
    let Content {
        attachment_strip,
        file_refs,
        task_mode_form,
        input,
        bottom_bar,
        context_card,
        todo_panel,
        queue_panel,
    } = parts;
    let file_padding = [0.0, COMPOSER_HORIZONTAL_PADDING];
    let attachment_strip = attachment_strip.map(|strip| container(strip).padding(file_padding));
    let file_refs = file_refs.map(|refs| container(refs).padding(file_padding));

    let (spacing, queue_panel, input_block) = if let Some(todo_panel) = todo_panel {
        let todo_panel = container(todo_panel).padding([0, 8]);
        (3, None, column![todo_panel, input, bottom_bar])
    } else {
        (6, queue_panel, column![input, bottom_bar])
    };
    let above_input = [
        queue_panel,
        attachment_strip.map(Element::from),
        file_refs.map(Element::from),
        task_mode_form,
    ];
    let has_content_above =
        above_input.iter().flatten().any(|item| !item.as_widget().size_hint().is_void());
    let above_input = column(above_input.into_iter().flatten()).spacing(spacing);
    let body =
        column![above_input, input_block].spacing(if has_content_above { spacing } else { 0 });
    let body = container(body).padding(Padding::ZERO.top(4));
    if let Some(context_card) = context_card {
        column![context_card, body].into()
    } else {
        body.into()
    }
}

pub fn composer_surface<'a, Message: 'a>(
    body: impl Into<Element<'a, Message>>,
    context: Option<Element<'a, Message>>,
    hovered: bool,
    chrome: desktop_theme::ChromeStyleOverrides,
    background: Option<(&std::path::Path, desktop_theme::PanelImageFit)>,
) -> Container<'a, Message> {
    let body_chrome = chrome.clone();
    let has_context = context.is_some();
    let body = container(body).width(Length::Fill).style(move |theme| {
        let mut style = super::surface_styles::composer_body_style(theme, hovered, &body_chrome);
        if !has_context {
            style.border.radius = super::surface_styles::composer_inner_radius(&body_chrome).into();
        }
        style
    });
    let body = match background {
        Some((path, fit)) => desktop_theme::with_panel_background(body.into(), Some(path), fit),
        None => body.into(),
    };
    let mut content = column![body];
    if let Some(context) = context {
        let context_chrome = chrome.clone();
        content = content.push(container(context).width(Length::Fill).style(move |theme| {
            super::surface_styles::composer_context_style(theme, &context_chrome)
        }));
    }
    container(content)
        .width(Length::Fill)
        .padding(super::surface_styles::COMPOSER_RIM)
        .style(move |theme| super::surface_styles::chat_composer_style(theme, hovered, &chrome))
}

pub fn composer_surface_with_appearance<'a, Message: 'a>(
    body: impl Into<Element<'a, Message>>,
    context: Option<Element<'a, Message>>,
    appearance: ComposerAppearance<'a>,
) -> Container<'a, Message> {
    composer_surface_with_appearance_inner(body, context, appearance, true)
}

fn composer_surface_with_appearance_inner<'a, Message: 'a>(
    body: impl Into<Element<'a, Message>>,
    context: Option<Element<'a, Message>>,
    appearance: ComposerAppearance<'a>,
    include_ambient_glow: bool,
) -> Container<'a, Message> {
    let Some(tokens) = appearance.glass else {
        return composer_surface(
            body,
            context,
            appearance.hovered,
            appearance.chrome,
            appearance.background,
        );
    };

    let radius = appearance.chrome.radius_px.unwrap_or(tokens.radius_composer);
    let body: Element<'a, Message> = match appearance.background {
        Some((path, fit)) => desktop_theme::with_panel_background(body.into(), Some(path), fit),
        None => body.into(),
    };
    let inner_content: Element<'a, Message> = if let Some(context) = context {
        let context_style = super::surface_styles::composer_context_glass_style(&tokens, radius);
        let context_bar = container(context).width(Length::Fill).style(move |_| context_style);
        column![container(body).width(Length::Fill), context_bar].width(Length::Fill).into()
    } else {
        container(body).width(Length::Fill).into()
    };

    let glass_shell = glass_surface(
        inner_content,
        &tokens,
        GlassSurfaceConfig {
            elevation: GlassElevation::Composer,
            radius,
            show_top_specular: true,
            frosted_bg: None,
            rim_texture: appearance.rim_texture,
            padding: Padding::from(super::surface_styles::COMPOSER_RIM),
        },
    );

    let shell: Element<'a, Message> = if appearance.hovered {
        let horizontal_inset = (radius * 0.35).clamp(0.0, 12.0);
        let drop_rim = container(Space::new().width(Length::Fill).height(Length::Fixed(1.5)))
            .width(Length::Fill)
            .height(Length::Fixed(1.5))
            .style(move |theme| super::surface_styles::composer_drop_specular_style(theme, radius));
        let drop_rim_layer = container(drop_rim)
            .padding(Padding {
                top: 0.0,
                right: horizontal_inset,
                bottom: 0.0,
                left: horizontal_inset,
            })
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(Vertical::Top);
        let bordered = container(glass_shell)
            .width(Length::Fill)
            .style(move |theme| super::surface_styles::composer_drop_halo_style(theme, radius));
        Stack::new().push(bordered).push(drop_rim_layer).into()
    } else {
        glass_shell
    };

    if include_ambient_glow && composer_has_ambient_glow(&tokens) {
        let glow_layer = ambient_glow_overlay(&tokens, appearance.ambient_phase);
        container(Stack::new().push(shell).push_under(glow_layer)).width(Length::Fill)
    } else {
        container(shell).width(Length::Fill)
    }
}
