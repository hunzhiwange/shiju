use std::borrow::Cow;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::Duration;

use desktop_i18n::I18n;
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, clipboard, layout, renderer};
use iced::time::Instant;
use iced::widget::{button, container, text};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, mouse};

use crate::system_settings_common::rounded_action_btn_style;

pub fn code_copy<'a, M: 'a>(code: impl Into<Cow<'a, str>>, i18n: I18n) -> Element<'a, M> {
    let code = code.into();
    let buttons = ["复制", "已复制"].map(|label| {
        button(container(text(i18n.__(label)).size(12)).center_x(54))
            .padding([4, 6])
            .style(rounded_action_btn_style)
            .on_press_maybe((!code.is_empty()).then_some(()))
            .into()
    });
    container(Element::new(CodeCopy { code, buttons })).align_right(Length::Fill).into()
}

struct CodeCopy<'a> {
    code: Cow<'a, str>,
    buttons: [Element<'static, ()>; 2],
}

#[derive(Default)]
struct Feedback {
    until: Option<Instant>,
    copied_hash: u64,
}

impl CodeCopy<'_> {
    fn code_hash(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.code.hash(&mut hasher);
        hasher.finish()
    }
}

impl<M> Widget<M, Theme, Renderer> for CodeCopy<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Feedback>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(Feedback::default())
    }
    fn children(&self) -> Vec<Tree> {
        self.buttons.iter().map(Tree::new).collect()
    }
    fn diff(&self, tree: &mut Tree) {
        let feedback = tree.state.downcast_mut::<Feedback>();
        if feedback.until.is_some() && feedback.copied_hash != self.code_hash() {
            feedback.until = None;
        }
        tree.diff_children(&self.buttons);
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        // Lay out both labels so a redraw can switch them without moving the code.
        let nodes: Vec<_> = self
            .buttons
            .iter_mut()
            .zip(&mut tree.children)
            .map(|(button, child)| button.as_widget_mut().layout(child, renderer, limits))
            .collect();
        layout::Node::with_children(nodes[1].size(), nodes)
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
        let feedback = tree.state.downcast_mut::<Feedback>();
        let mut messages = Vec::new();
        let mut local = Shell::new(&mut messages);
        // Keep the same press target even when the feedback expires mid-click.
        self.buttons[0].as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout.children().next().unwrap(),
            cursor,
            renderer,
            clipboard,
            &mut local,
            viewport,
        );
        if matches!(event, Event::Window(iced::window::Event::RedrawRequested(_))) {
            self.buttons[1].as_widget_mut().update(
                &mut tree.children[1],
                event,
                layout.children().nth(1).unwrap(),
                cursor,
                renderer,
                clipboard,
                &mut local,
                viewport,
            );
        }
        if local.is_event_captured() {
            shell.capture_event();
        }
        shell.request_redraw_at(local.redraw_request());
        let now = Instant::now();
        if !local.is_empty() {
            clipboard.write(clipboard::Kind::Standard, self.code.to_string());
            feedback.copied_hash = self.code_hash();
            feedback.until = Some(now + Duration::from_secs(2));
            shell.request_redraw();
        }
        if let Some(until) = feedback.until {
            if now < until {
                shell.request_redraw_at(until);
            } else {
                feedback.until = None;
                shell.request_redraw();
            }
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
        let index = usize::from(tree.state.downcast_ref::<Feedback>().until.is_some());
        self.buttons[index].as_widget().draw(
            &tree.children[index],
            renderer,
            theme,
            style,
            layout.children().nth(index).unwrap(),
            cursor,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.buttons[0].as_widget().mouse_interaction(
            &tree.children[0],
            layout.children().next().unwrap(),
            cursor,
            viewport,
            renderer,
        )
    }
}
