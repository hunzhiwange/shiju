use super::{Beat, ClassicThemeChrome::*, active, height};

#[test]
fn battle_alternates_every_eight_beats() {
    for (ms, index, reply) in
        [(0, 0, false), (3999, 7, false), (4000, 0, true), (7999, 7, true), (8000, 0, false)]
    {
        let beat = Beat::at(ms, true);
        assert_eq!((beat.index, beat.reply), (index, reply));
        assert_eq!(beat.stage_index(), (ms / 500 % 16) as usize);
        assert!(!Beat::at(ms, false).reply);
    }
}

#[test]
fn only_dance_themes_get_the_beat_lane() {
    for chrome in [AuditionLight, AuditionDark] {
        assert!(active(chrome));
        assert_eq!(height(chrome), 48.0);
    }
    for chrome in [QqXuanwuLight, QqXuanwuDark] {
        assert!(active(chrome));
        assert_eq!(height(chrome), 54.0);
    }
    assert!(!active(Qq2009Light));
}

#[test]
fn each_solo_covers_the_full_sheet_before_switching() {
    use super::{FRAMES, choreography, pose};
    for (start, right) in [(0, false), (4000, true)] {
        for frame in 0..FRAMES {
            let ms = start + (frame as i64 * 1000 + 23) / 24;
            let timing = choreography(ms);
            assert_eq!(pose(right, timing), frame);
            assert!(pose(!right, timing) <= 12);
        }
    }
    assert_eq!(choreography(0), choreography(8000));
}
