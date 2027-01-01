//! Small, font-independent previews drawn from the same palettes as the desktop.
use config_ui::AppColorScheme;
use iced::theme::Palette;
use iced::widget::svg::{Handle, Svg};
use iced::{Color, Length};

use super::color_to_hex as hex;

fn miniature(palette: Palette) -> String {
    let bg = hex(palette.background);
    let ink = hex(palette.text);
    let accent = hex(palette.primary);
    let success = hex(palette.success);
    let warning = hex(palette.warning);
    format!(
        r##"
        <rect width="240" height="122" fill="{bg}"/>
        <rect width="52" height="122" fill="{ink}" opacity=".04"/>
        <path d="M52 0V122" stroke="{ink}" opacity=".17"/>
        <rect x="8" y="11" width="36" height="9" rx="4.5" fill="{bg}" stroke="{ink}" stroke-opacity=".18"/>
        <g fill="{accent}">
            <rect x="8" y="29" width="36" height="9" rx="4.5" opacity=".23"/>
            <rect x="114" y="14" width="56" height="12" rx="6" opacity=".34"/>
        </g>
        <g fill="{ink}" opacity=".14">
            <rect x="8" y="42" width="36" height="9" rx="4.5"/>
            <rect x="8" y="55" width="30" height="9" rx="4.5"/>
            <rect x="64" y="35" width="83" height="6" rx="3"/>
            <rect x="64" y="48" width="63" height="6" rx="3"/>
        </g>
        <rect x="178" y="12" width="48" height="56" rx="7" fill="#000" opacity=".06"/>
        <rect x="178" y="10" width="48" height="56" rx="7" fill="{bg}" stroke="{ink}" stroke-opacity=".16"/>
        <circle cx="185" cy="21" r="1.8" fill="{success}"/>
        <circle cx="185" cy="38" r="1.8" fill="{accent}"/>
        <circle cx="185" cy="55" r="1.8" fill="{warning}"/>
        <path d="M192 21h17M192 38h22M192 55h14" stroke="{ink}" stroke-linecap="round" stroke-width="3" opacity=".16"/>
        <rect x="62" y="94" width="164" height="18" rx="6" fill="none" stroke="{ink}" stroke-opacity=".16"/>
        <rect x="67" y="100.5" width="53" height="5" rx="2.5" fill="{ink}" opacity=".12"/>
        <circle cx="217" cy="103" r="5.5" fill="{accent}"/>"##
    )
}

pub(super) fn scheme(light: Palette, dark: Palette, mode: AppColorScheme) -> Svg<'static> {
    let content = match mode {
        AppColorScheme::Light => miniature(light),
        AppColorScheme::Dark => miniature(dark),
        AppColorScheme::System => format!(
            r#"<clipPath id="half"><rect x="120" width="120" height="122"/></clipPath>
            {}<g clip-path="url(#half)">{}</g>"#,
            miniature(light),
            miniature(dark),
        ),
    };
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="240" height="122" viewBox="0 0 240 122">
        <clipPath id="frame"><rect width="240" height="122" rx="7"/></clipPath>
        <g clip-path="url(#frame)">{content}</g>
        <rect x=".5" y=".5" width="239" height="121" rx="7" fill="none" stroke="#888" stroke-opacity=".32"/>
    </svg>"##
    );
    Svg::new(Handle::from_memory(svg.into_bytes())).width(Length::Fill).height(Length::Shrink)
}

fn orb(id: &str, palette: Palette, dark: bool) -> String {
    let base = hex(palette.background);
    let accent = hex(palette.primary);
    let tint = hex(palette.text);
    let (cx, cy, strength) = if dark { ("28%", "79%", ".82") } else { ("74%", "18%", ".91") };
    format!(
        r##"
        <radialGradient id="{id}" cx="{cx}" cy="{cy}" r="84%">
            <stop stop-color="{accent}" stop-opacity="{strength}"/>
            <stop offset=".42" stop-color="{accent}" stop-opacity=".46"/>
            <stop offset=".83" stop-color="{base}" stop-opacity=".12"/>
            <stop offset="1" stop-color="{tint}" stop-opacity=".18"/>
        </radialGradient>
        <circle r="26" fill="{base}"/>
        <circle r="26" fill="url(#{id})"/>
        <circle r="26" fill="url(#gloss)" stroke="#888" stroke-opacity=".18"/>"##
    )
}

pub(super) fn swatches(
    light: Palette,
    dark: Palette,
    selected: Option<bool>,
    ring: Color,
) -> Svg<'static> {
    let left = orb("day", light, false);
    let right = orb("night", dark, true);
    let marker = selected.map_or_else(String::new, |is_dark| {
        let (x, glyph) = if is_dark {
            (114, r#"<path d="M1 -5a5 5 0 1 0 4 7A5 5 0 0 1 1 -5Z" fill="currentColor"/>"#)
        } else {
            (36, r#"<circle r="2.6"/><path d="M0 -5.5v1M0 4.5v1M-5.5 0h1M4.5 0h1M-4 -4l.8 .8M3.2 3.2l.8 .8M-4 4l.8 -.8M3.2 -3.2l.8 -.8"/>"#)
        };
        let ring = hex(ring);
        format!(r##"<circle cx="{x}" cy="35" r="32" fill="none" stroke="{ring}" stroke-width="2"/>
            <g transform="translate({x} 35) translate(22 22)">
                <circle r="10" fill="#1c1c21" stroke="#85858c" stroke-width=".7"/>
                <g color="#fff" stroke="#fff" stroke-linecap="round" fill="none">{glyph}</g>
            </g>"##)
    });
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="150" height="70" viewBox="0 0 150 70">
        <radialGradient id="gloss" cx="42%" cy="38%" r="64%">
            <stop stop-color="#fff" stop-opacity=".09"/>
            <stop offset=".64" stop-color="#fff" stop-opacity="0"/>
            <stop offset="1" stop-color="#000" stop-opacity=".16"/>
        </radialGradient>
        <g transform="translate(36 35)">{left}</g>
        <g transform="translate(114 35)">{right}</g>
        {marker}
    </svg>"##
    );
    Svg::new(Handle::from_memory(svg.into_bytes())).width(150).height(70)
}
