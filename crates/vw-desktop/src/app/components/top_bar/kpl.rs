use super::{App, ClassicThemeChrome, Message};
use config_ui::DesktopLocale;
use iced::{
    Color, Element, Length,
    widget::{Space, column, container, responsive, row, text},
};

pub(super) const HEIGHT: f32 = 62.0;

// Bird's Nest photographs: https://peking.bjd.com.cn/content/s691716e2e4b0221b9befa1be.html
// Game 6 recap: https://news.sina.com.cn/c/2025-11-08/doc-infwteum1104838.shtml
// These are series scores. The recap only times the fights approximately.
const FINAL_TIMES: [&str; 7] = ["00:00", "≈03:30", "≈03:30", "≈07:00", "≈10:00", "≈12:00", "FT"];

fn finals(locale: DesktopLocale, index: usize) -> (&'static str, &'static str, &'static str) {
    let (team, feed) = match locale {
        DesktopLocale::SimplifiedChinese => (
            "重庆狼队",
            [
                "鸟巢 · 年度总决赛第六局",
                "东皇太一越塔击杀蒙恬",
                "不知火舞支援击杀东皇太一",
                "龙坑交锋 · 东皇太一击杀少司缘",
                "AG 以二换四 · 反超经济",
                "后羿穿云箭命中 · 东皇太一阵亡",
                "AG 推破水晶 · 捧起圣龙杯",
            ],
        ),
        DesktopLocale::TraditionalChinese => (
            "重慶狼隊",
            [
                "鳥巢 · 年度總決賽第六局",
                "東皇太一越塔擊殺蒙恬",
                "不知火舞支援擊殺東皇太一",
                "龍坑交鋒 · 東皇太一擊殺少司緣",
                "AG 以二換四 · 反超經濟",
                "后羿穿雲箭命中 · 東皇太一陣亡",
                "AG 推破水晶 · 捧起聖龍盃",
            ],
        ),
        DesktopLocale::English => (
            "Wolves",
            [
                "Bird’s Nest · Grand Finals G6",
                "Donghuang dives and kills Meng Tian",
                "Mai Shiranui kills Donghuang",
                "Donghuang kills Dyadia",
                "AG win 4 for 2 · Gold lead",
                "Hou Yi lands his arrow · Donghuang falls",
                "AG destroy the crystal and win the title",
            ],
        ),
    };
    (team, FINAL_TIMES[index], feed[index])
}

// 2026-07-03, game 2. KPL timestamps mark fights, not individual deaths.
// https://www.sina.cn/news/detail/5316705068784102.html
// Wolves' report gives the trades and the last kill after the 1-for-4.
// https://www.sina.cn/news/detail/5316705400129385.html
const EVENTS: [(&str, u8, u8); 7] = [
    ("00:00", 0, 0),
    ("00:45", 1, 0),
    ("≈06:40", 1, 0),
    ("≈07:50", 2, 1),
    ("≈10:00", 4, 0),
    ("≈12:30", 4, 1),
    ("FT", 1, 0),
];

pub(super) fn panel(app: &App, chrome: ClassicThemeChrome) -> Element<'static, Message> {
    let summer = matches!(
        app.appearance.active_custom_theme_id.as_deref(),
        Some("fei-penta" | "fei-penta-dark")
    );
    let count = if summer { EVENTS.len() } else { FINAL_TIMES.len() };
    let index = chrono::Utc::now().timestamp().div_euclid(4).rem_euclid(count as i64) as usize;
    let (event, team, wolves, ag, time, headline) = if summer {
        let (time, _, _) = EVENTS[index];
        let (wolves, ag) =
            EVENTS[..=index].iter().fold((0, 0), |(w, a), &(_, x, y)| (w + x, a + y));
        let (team, headlines) = match app.general_settings.desktop_locale {
            DesktopLocale::SimplifiedChinese => (
                "重庆狼队",
                [
                    "夏季赛  ·  第二局开场",
                    "孙权击杀戈娅  ·  一血",
                    "赵云击杀小乔",
                    "清清关羽双杀  ·  1 换 2",
                    "孙权双杀  ·  0 换 4",
                    "高地推进  ·  1 换 4",
                    "戈娅阵亡  ·  狼队团灭对手获胜",
                ],
            ),
            DesktopLocale::TraditionalChinese => (
                "重慶狼隊",
                [
                    "夏季賽  ·  第二局開場",
                    "孫權擊殺戈婭  ·  首殺",
                    "趙雲擊殺小喬",
                    "清清關羽雙殺  ·  1 換 2",
                    "孫權雙殺  ·  0 換 4",
                    "高地推進  ·  1 換 4",
                    "戈婭陣亡  ·  狼隊團滅對手獲勝",
                ],
            ),
            DesktopLocale::English => (
                "Wolves",
                [
                    "Summer Split  ·  Game 2",
                    "Sun Quan kills Goya · First blood",
                    "Zilong kills Xiao Qiao",
                    "Guan Yu double kill · 2–1",
                    "Sun Quan double kill · 4–0",
                    "Base push · 4–1",
                    "Goya falls · Wolves win",
                ],
            ),
        };
        ("KPL   2026.07.03   G2", team, wolves, ag, time, headlines[index])
    } else {
        let (team, time, headline) = finals(app.general_settings.desktop_locale, index);
        (
            "KPL   2025.11.08   BO7 · G6",
            team,
            2,
            if index + 1 == count { 4 } else { 3 },
            time,
            headline,
        )
    };
    let gold = Color::from_rgb8(255, 220, 150);
    let blue = Color::from_rgb8(111, 220, 255);
    let red = Color::from_rgb8(255, 148, 136);
    let board = responsive(move |size| {
        let mut score = row![].spacing(12).align_y(iced::Center);
        if size.width >= 460.0 {
            score = score.push(text(event).size(11).color(gold));
        }
        let score = score
            .push(text("AG").size(14).color(red))
            .push(text(ag.to_string()).size(19).color(red))
            .push(text(time).size(14).color(Color::WHITE))
            .push(text(wolves.to_string()).size(19).color(blue))
            .push(text(team).size(14).color(blue));
        container(score).center_x(Length::Fill).into()
    })
    .height(24);
    let mut timeline = row![].spacing(4);
    for step in 0..count {
        let color = match step.cmp(&index) {
            std::cmp::Ordering::Less => blue,
            std::cmp::Ordering::Equal => gold,
            std::cmp::Ordering::Greater => blue.scale_alpha(0.2),
        };
        timeline = timeline.push(
            container(Space::new().width(26).height(3))
                .style(move |_| container::background(color)),
        );
    }
    let bg =
        if chrome.is_dark() { Color::from_rgb8(8, 22, 37) } else { Color::from_rgb8(26, 61, 78) };
    container(
        column![board, text(headline).size(13).color(gold), timeline]
            .spacing(4)
            .align_x(iced::Center),
    )
    .center_x(Length::Fill)
    .center_y(HEIGHT)
    .clip(true)
    .style(move |_| container::background(bg))
    .into()
}
