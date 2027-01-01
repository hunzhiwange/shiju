use super::{App, ClassicThemeChrome, Message, classic_theme_chrome};
use config_ui::DesktopLocale;
use iced::{
    Color, Element, Length, Rectangle,
    widget::{Space, column, container, image, responsive, row, text},
};

pub(super) const HEIGHT: f32 = 62.0;

pub(super) fn active(app: &App) -> bool {
    matches!(
        classic_theme_chrome(app),
        Some(
            ClassicThemeChrome::Dota1AncientsLight
                | ClassicThemeChrome::Dota1AncientsDark
                | ClassicThemeChrome::Dota2MapLight
                | ClassicThemeChrome::Dota2MapDark
        )
    )
}

pub(super) fn panel(app: &App, chrome: ClassicThemeChrome) -> Element<'static, Message> {
    let (gold, blue, red, ink) = if chrome.is_dark() {
        (
            Color::from_rgb8(255, 210, 123),
            Color::from_rgb8(132, 212, 255),
            Color::from_rgb8(255, 130, 104),
            Color::WHITE,
        )
    } else {
        (
            Color::from_rgb8(125, 78, 12),
            app.appearance.app_theme.palette().primary,
            Color::from_rgb8(168, 42, 30),
            app.appearance.app_theme.palette().text,
        )
    };
    if matches!(
        chrome,
        ClassicThemeChrome::Dota1AncientsLight | ClassicThemeChrome::Dota1AncientsDark
    ) {
        // CH vs Nirvana.cn, Warcraft III replay elapsed time. Compare
        // i.ytimg.com/vi/vf5XkWUSvKY/sd2.jpg and i.ytimg.com/vi_webp/vf5XkWUSvKY/sddefault.webp.
        // Cycle snapshots only. The intervening kill log is unavailable.
        let fight = chrono::Utc::now().timestamp().rem_euclid(12) < 6;
        let (ch, elapsed, nirvana) = if fight { (26, "42:39", 22) } else { (29, "44:35", 23) };
        let (replay, kill, hero) = match app.general_settings.desktop_locale {
            DesktopLocale::SimplifiedChinese => ("录像片段", "击杀", "影魔"),
            DesktopLocale::TraditionalChinese => ("錄影片段", "擊殺", "影魔"),
            DesktopLocale::English => ("Replay", "Kill", "Nevermore"),
        };
        let board = row![
            text(format!("CH  {ch}")).size(15).color(blue),
            text(elapsed).size(14).color(ink),
            text(format!("{nirvana}  Nirvana.cn")).size(15).color(red),
        ]
        .spacing(10)
        .align_y(iced::Center)
        .height(30);
        let mut feed =
            row![text(replay).size(11).color(gold), text("YaphetS").size(13).color(blue),]
                .spacing(10)
                .align_y(iced::Center);
        if fight {
            feed = feed
                .push(text(kill).size(14).color(gold))
                .push(text("Nirvana.insence").size(13).color(red));
        } else {
            feed =
                feed.push(text(hero).size(13).color(gold)).push(text("Lv. 21").size(13).color(ink));
        }
        return strip(chrome, board.into(), feed.into());
    }
    // OpenDota match 6226873670, kills_log for Yatoro and TORONTOTOKYO.
    // Shadow Demon bought back at 40:10 and died again at 40:26.
    let second = 6 + chrono::Utc::now().timestamp().rem_euclid(26).min(20);
    let times = [9, 16, 17, 19, 26];
    let kills = times.partition_point(|&time| time <= second);
    // Storm Spirit also killed Tiny at 40:19.
    let score = 23 + kills + usize::from(second >= 19);
    let (labels, victims) = match app.general_settings.desktop_locale {
        DesktopLocale::SimplifiedChinese => (
            ["回放", "击杀", "双杀", "三杀", "四杀", "五连绝世"],
            ["斯温", "暗影恶魔", "莉娜", "狼人", "上古巨神", "暗影恶魔"],
        ),
        DesktopLocale::TraditionalChinese => (
            ["重播", "擊殺", "雙殺", "三殺", "四殺", "五連絕世"],
            ["斯溫", "暗影惡魔", "莉娜", "狼人", "上古巨神", "暗影惡魔"],
        ),
        DesktopLocale::English => (
            ["Replay", "Kill", "Double Kill", "Triple Kill", "Ultra Kill", "Rampage"],
            ["Sven", "Shadow Demon", "Lina", "Lycan", "Elder Titan", "Shadow Demon"],
        ),
    };
    static TEAMS: std::sync::LazyLock<image::Handle> = std::sync::LazyLock::new(|| {
        image::Handle::from_bytes(include_bytes!("dota2_teams.webp").as_slice())
    });
    let board = responsive(move |size| {
        let scoreline = row![
            text(format!("Spirit  {score}")).size(15).color(blue),
            text(format!("40:{second:02}")).size(14).color(ink),
            text("13  Secret").size(15).color(red),
        ]
        .spacing(10)
        .align_y(iced::Center);
        if size.width >= 640.0 {
            let team = |x| {
                image(TEAMS.clone())
                    .crop(Rectangle { x, y: 0, width: 578, height: 100 })
                    .width(176)
                    .height(30)
            };
            return container(
                row![team(0), scoreline, team(578)].spacing(12).align_y(iced::Center),
            )
            .center_x(Length::Fill)
            .into();
        }
        container(scoreline).center_x(Length::Fill).into()
    })
    .height(30);
    let mut streak = row![].spacing(3);
    for index in 0..5 {
        let color = if index < kills { gold } else { Color::from_rgb8(68, 82, 104) };
        streak = streak.push(
            container(Space::new().width(12).height(5))
                .style(move |_| container::background(color)),
        );
    }
    let feed = row![
        text("TI10  ·  REPLAY").size(11).color(gold),
        text("Yatoro").size(13).color(blue),
        streak,
        text(labels[kills]).size(14).color(gold),
        text(victims[kills]).size(13).color(if kills == 0 { blue } else { red }),
    ]
    .spacing(10)
    .align_y(iced::Center);
    strip(chrome, board.into(), feed.into())
}

fn strip(
    chrome: ClassicThemeChrome,
    board: Element<'static, Message>,
    feed: Element<'static, Message>,
) -> Element<'static, Message> {
    let bg = match chrome {
        ClassicThemeChrome::Dota1AncientsLight => Color::from_rgb8(241, 245, 236),
        ClassicThemeChrome::Dota1AncientsDark => Color::from_rgb8(14, 29, 48),
        ClassicThemeChrome::Dota2MapLight => Color::from_rgb8(234, 245, 255),
        _ => Color::from_rgb8(12, 18, 31),
    };
    container(column![board, feed].spacing(3).align_x(iced::Center))
        .center_x(Length::Fill)
        .center_y(HEIGHT)
        .clip(true)
        .style(move |_| container::background(bg))
        .into()
}
