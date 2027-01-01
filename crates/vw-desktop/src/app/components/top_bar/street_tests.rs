use super::step;

#[test]
fn soloists_trade_the_center_and_return_to_their_marks() {
    for tick in 0..192 {
        let (a, x) = step(tick, false);
        let (b, y) = step(tick, true);
        assert!(a < 96 && b < 96);
        assert!(x == 0.0 || y == 0.0);
        assert_eq!(step(tick, false), step(tick + 192, false));
    }
    for (start, right) in [(0, false), (96, true)] {
        assert_eq!(step(start, right), (0, 0.0));
        assert_eq!(step(start + 48, right), (48, 1.0));
        assert_eq!(step(start + 95, right), (95, 0.0));
    }
}
