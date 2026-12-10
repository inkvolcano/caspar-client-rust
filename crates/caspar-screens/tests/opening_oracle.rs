//! `caspar_screens::opening` against Qt's own `QPlatformWindow::initialGeometry`
//! (tests/golden/opening.golden, written by oracle/opening_geometry/build.sh):
//! where the C++ main window opens on each desk.

use caspar_screens::{opening, Point, Rect, Screen, Screens, Size, Units};

fn int(word: &str) -> i32 {
    word.parse()
        .unwrap_or_else(|_| panic!("not a number: {word}"))
}

#[test]
fn the_window_opens_where_qt_puts_it() {
    let golden = include_str!("golden/opening.golden");
    let mut cases = 0;
    for line in golden
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
    {
        let (case, expected) = line.split_once(" => ").expect("case => result");
        let (desk, cursor) = case.split_once('@').expect("screens @ cursor");
        let screens = Screens {
            screens: desk
                .split(';')
                .enumerate()
                .map(|(i, part)| {
                    let w: Vec<&str> = part.split_whitespace().collect();
                    let geometry = Rect::new(int(w[1]), int(w[2]), int(w[3]), int(w[4]));
                    Screen::whole(w[0], geometry, f64::from(int(w[5])) / 96.0, i == 0)
                })
                .collect(),
            units: Units::Physical,
        };
        let c: Vec<i32> = cursor.split_whitespace().map(int).collect();
        let (at, screen) = expected.split_once(' ').expect("x,y screen");
        let (x, y) = at.split_once(',').expect("x,y");
        let got = opening(Size::new(1460, 950), &screens, Some(Point::new(c[0], c[1])))
            .expect("a screen");
        assert_eq!(got.inside, Point::new(int(x), int(y)), "{line}");
        let chosen = caspar_screens::opening_screen(&screens, Some(Point::new(c[0], c[1])))
            .map(|s| s.name.as_str());
        assert_eq!(chosen, Some(screen), "{line}");
        cases += 1;
    }
    assert!(cases >= 20, "only {cases} cases");
}
