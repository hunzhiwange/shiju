use crate::apps_ui as ui;
use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
#[cfg(not(target_arch = "wasm32"))]
use desktop_i18n::apps::GitWorkbenchTab;

pub struct Bookmark<'a> {
    pub title: &'a str,
    pub url: &'a str,
    pub width: Option<i32>,
    pub height: Option<i32>,
}

#[derive(Debug, Clone)]
pub enum Event {
    None, OpenMostRecent, OpenFolder, OpenProjectsSettings, ToggleWebLinksMenu,
    OpenWebUrlWithTitleAndSize(String, String, Option<i32>, Option<i32>),
    OpenUrlExternal(String), WebBookmarkEditStart(usize), OpenKnowledge,
    OpenWorkflowTool, OpenThirdPartyAgents, AppsSearchChanged(String),
    #[cfg(not(target_arch = "wasm32"))]
    OpenCliWorkbench,
    #[cfg(not(target_arch = "wasm32"))]
    OpenGitWorkbench(GitWorkbenchTab),
    #[cfg(not(target_arch = "wasm32"))]
    OpenFileEditor,
}
use Event as Message;
use iced::widget::{Space, button, column, container, row, stack, text, text_input};
use iced::{Color, Element, Length, Theme};

fn compute_tile_columns(window_width: f32, tile_width: f32, gap: f32) -> usize {
    let available_width = (window_width - 48.0).max(tile_width);

    let mut cols = ((available_width + gap) / (tile_width + gap)).floor() as usize;

    if cols < 1 {
        cols = 1;
    }
    cols
}

#[cfg(test)]
fn builtin_tile_titles() -> Vec<&'static str> {
    vec![
        "项目管理",
        #[cfg(not(target_arch = "wasm32"))]
        "我的工作台",
        #[cfg(not(target_arch = "wasm32"))]
        GitWorkbenchTab::Combined.title(),
        #[cfg(not(target_arch = "wasm32"))]
        GitWorkbenchTab::Changes.title(),
        #[cfg(not(target_arch = "wasm32"))]
        GitWorkbenchTab::Files.title(),
        #[cfg(not(target_arch = "wasm32"))]
        "文件编辑器",
        "添加网址",
        "知识库",
        "工作流",
        "第三方智能体",
    ]
}

pub struct Tile {
    pub icon: Icon,
    pub title: String,
    accent: Color,
    pub primary: (&'static str, Event),
    pub more: Vec<(&'static str, Event)>,
}

pub fn tiles<'a>(
    query: &str,
    i18n: I18n,
    bookmarks: impl IntoIterator<Item = Bookmark<'a>>,
) -> Vec<Tile> {
    let q = query.trim().to_lowercase();
    let mut tiles = Vec::new();
    let builtin = |tiles: &mut Vec<Tile>, label: &'static str, icon, accent, primary, more| {
        if desktop_i18n::apps::matches_navigation(i18n, label, &q) {
            tiles.push(Tile { icon, title: i18n.__(label).to_owned(), accent, primary, more });
        }
    };
    builtin(
        &mut tiles,
        "项目管理",
        Icon::FolderOpen,
        Color::from_rgb8(0x94, 0x5B, 0xFF),
        ("项目管理", Event::OpenProjectsSettings),
        vec![("打开文件夹", Event::OpenFolder), ("打开最近", Event::OpenMostRecent)],
    );
    #[cfg(not(target_arch = "wasm32"))]
    {
        builtin(
            &mut tiles,
            "我的工作台",
            Icon::Terminal,
            Color::from_rgb8(0x15, 0x8E, 0xA5),
            ("打开", Event::OpenCliWorkbench),
            vec![],
        );
        for tab in GitWorkbenchTab::ALL {
            let icon = match tab {
                GitWorkbenchTab::Combined => Icon::GitBranch,
                GitWorkbenchTab::Changes => Icon::FileDiff,
                GitWorkbenchTab::Files => Icon::FolderClosed,
            };
            builtin(
                &mut tiles,
                tab.title(),
                icon,
                Color::from_rgb8(0x2B, 0x88, 0x77),
                ("打开", Event::OpenGitWorkbench(tab)),
                vec![],
            );
        }
        builtin(
            &mut tiles,
            "文件编辑器",
            Icon::FileText,
            Color::from_rgb8(0x65, 0x63, 0xC9),
            ("打开文件", Event::OpenFileEditor),
            vec![],
        );
    }
    builtin(
        &mut tiles,
        "添加网址",
        Icon::LayoutTextWindow,
        Color::from_rgb8(0xFF, 0x72, 0xB6),
        ("添加", Event::ToggleWebLinksMenu),
        vec![],
    );
    for (index, bookmark) in bookmarks.into_iter().enumerate() {
        let title = if bookmark.title.trim().is_empty() { bookmark.url } else { bookmark.title };
        if !q.is_empty()
            && !title.to_lowercase().contains(&q)
            && !bookmark.url.to_lowercase().contains(&q)
        {
            continue;
        }
        tiles.push(Tile {
            icon: Icon::LayoutTextWindow,
            title: title.to_owned(),
            accent: Color::from_rgb8(0x0D, 0x99, 0xFF),
            primary: (
                "独立窗口",
                Event::OpenWebUrlWithTitleAndSize(
                    bookmark.url.to_owned(),
                    title.to_owned(),
                    bookmark.width,
                    bookmark.height,
                ),
            ),
            more: vec![
                ("浏览器", Event::OpenUrlExternal(bookmark.url.to_owned())),
                ("编辑", Event::WebBookmarkEditStart(index)),
            ],
        });
    }
    builtin(
        &mut tiles,
        "知识库",
        Icon::Journals,
        Color::from_rgb8(0x35, 0x85, 0xD6),
        ("打开", Event::OpenKnowledge),
        vec![],
    );
    builtin(
        &mut tiles,
        "工作流",
        Icon::GitBranch,
        Color::from_rgb8(0x15, 0x8E, 0xA5),
        ("打开", Event::OpenWorkflowTool),
        vec![],
    );
    builtin(
        &mut tiles,
        "第三方智能体",
        Icon::Terminal,
        Color::from_rgb8(0x75, 0x68, 0xD8),
        ("打开", Event::OpenThirdPartyAgents),
        vec![],
    );
    tiles
}

pub fn render_tiles_grid<'a>(
    window_width: f32,
    query: &str,
    i18n: I18n,
    bookmarks: impl IntoIterator<Item = Bookmark<'a>>,
    blocked: bool,
) -> Element<'static, Event> {
    let msg = |event| if blocked { Event::None } else { event };
    let tiles = tiles(query, i18n, bookmarks).into_iter().map(|tile| {
        let primary = msg(tile.primary.1);
        let mut actions = vec![(tile.primary.0, primary.clone())];
        actions.extend(tile.more.into_iter().map(|(label, event)| (label, msg(event))));
        ui::tile(i18n, tile.icon, tile.title, tile.accent, actions, primary)
    });

    let tile_width = 168.0;
    let gap = 20.0;
    let cols = compute_tile_columns(window_width, tile_width, gap);

    let mut grid = column![].spacing(26);
    let mut row_acc = row![].spacing(16).align_y(iced::Alignment::Center);
    let mut cur = 0usize;

    for t in tiles {
        row_acc = row_acc.push(t);
        cur += 1;

        if cur == cols {
            grid = grid.push(row_acc);
            row_acc = row![].spacing(16).align_y(iced::Alignment::Center);
            cur = 0;
        }
    }

    if cur > 0 {
        grid = grid.push(row_acc);
    }

    grid.into()
}

pub fn render_header(query: &str, i18n: I18n, blocked: bool) -> Element<'static, Message> {
    let search_input = text_input(
        i18n.__("搜索工具、网址或动作"),
        query,
    )
    .on_input(move |s| {
        if blocked { Message::None } else { Message::AppsSearchChanged(s) }
    })
    .width(Length::Fill)
    .padding(iced::Padding { top: 10.0, right: 40.0, bottom: 10.0, left: 14.0 })
    .size(14)
    .style(ui::figma_text_input_style);

    let clear_btn_size = 26.0;

    let clear_btn: Element<'static, Message> = if blocked || query.trim().is_empty()
    {
        Space::new()
            .width(Length::Fixed(clear_btn_size))
            .height(Length::Fixed(clear_btn_size))
            .into()
    } else {
        button(ui::icon_svg(Icon::X, 14.0).style(|theme: &Theme, _| iced::widget::svg::Style {
            color: Some(theme.palette().text),
        }))
        .on_press(Message::AppsSearchChanged(String::new()))
        .style(ui::icon_button_style)
        .padding(5)
        .width(Length::Fixed(clear_btn_size))
        .height(Length::Fixed(clear_btn_size))
        .into()
    };

    let clear_overlay: Element<'static, Message> = container(clear_btn)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(iced::alignment::Horizontal::Right)
        .align_y(iced::alignment::Vertical::Center)
        .padding(iced::Padding { top: 0.0, right: 8.0, bottom: 0.0, left: 0.0 })
        .into();

    let search_box: Element<'static, Message> =
        stack(vec![search_input.into(), clear_overlay]).width(Length::Fixed(280.0)).into();

    row![
        column![
            text(i18n.__("应用中心"))
                .size(20)
                .font(iced::Font { weight: iced::font::Weight::Bold, ..Default::default() }),
            text(
                i18n
                    .__("统一浏览内置工具、网址书签与常用动作入口。")
            )
            .size(12)
            .style(|theme: &Theme| {
                iced::widget::text::Style { color: Some(theme.palette().text.scale_alpha(0.66)) }
            }),
        ]
        .spacing(4),
        Space::new().width(Length::Fill),
        search_box
    ]
    .align_y(iced::Alignment::Center)
    .into()
}

#[cfg(test)]
#[path = "tiles_tests.rs"]
mod tiles_tests;
