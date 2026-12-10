//! `Common/PanelFit.h`: keeping a column of panels inside the screen.
//!
//! A panel with a fixed height cannot shrink, so the stored heights in one
//! column form a floor the window can never go under. A panel dragged tall on
//! a large monitor kept that height, and opening the client on a laptop left a
//! window that would not fit and would not shrink.
//!
//! The fix is two steps: the whole column is measured first, then every panel
//! is reduced by the same proportion, which keeps their relative sizes and
//! makes the total fit. Deciding each panel on its own does not work.

/// What a panel needs to be worth showing at all.
pub const FLOOR: i32 = 80;

/// Room the window needs for itself: menu, status bar, borders, the rundown.
pub const CHROME: i32 = 120;

/// `panelColumnScale`: how much of what a column asked for it can have, as a
/// factor. `1.0` means everything fits and nothing is touched.
pub fn panel_column_scale(wanted_total: i32, available_height: i32) -> f64 {
    if available_height <= 0 || wanted_total <= 0 {
        return 1.0; // nothing to measure against, so do not guess
    }

    let budget = (available_height - CHROME).max(FLOOR);
    if wanted_total <= budget {
        return 1.0;
    }

    budget as f64 / wanted_total as f64
}

/// `fitPanelHeight`: one panel's height under that factor, never below the
/// floor (a panel already under it is raised to it).
pub fn fit_panel_height(stored: i32, scale: f64) -> i32 {
    if stored <= 0 {
        return stored; // nothing stored: the caller has its own default
    }
    if scale >= 1.0 {
        return stored;
    }
    let scaled = (stored as f64 * scale) as i32;
    FLOOR.max(stored.min(scaled))
}

#[cfg(test)]
mod tests {
    //! Ported from `tools/test-layout.cpp`. The numbers are from a real
    //! database: an Inspector stored at 962 px with a Clock, a Server Status
    //! and an Activity panel in the same column, opened on a 1080p screen.
    #![allow(clippy::assertions_on_constants)] // the original checks its own premises too

    use super::*;

    const LAPTOP: i32 = 1040; // 1080p with a taskbar
    const BIG: i32 = 1600; // a 1600p panel: 1415 px of stored heights fits inside it

    fn column_total(wanted: &[i32], screen: i32) -> i32 {
        let asked: i32 = wanted.iter().sum();
        let scale = panel_column_scale(asked, screen);
        wanted.iter().map(|&w| fit_panel_height(w, scale)).sum()
    }

    #[test]
    fn nothing_is_touched_when_it_already_fits() {
        assert_eq!(
            fit_panel_height(150, panel_column_scale(150, LAPTOP)),
            150,
            "one small panel"
        );
        assert_eq!(
            fit_panel_height(498, panel_column_scale(498, LAPTOP)),
            498,
            "one large panel"
        );
        assert_eq!(
            column_total(&[150, 153, 150, 201], LAPTOP),
            654,
            "a column that fits keeps every pixel"
        );
        assert_eq!(
            panel_column_scale(654, LAPTOP),
            1.0,
            "and is not scaled at all"
        );
    }

    #[test]
    fn the_column_from_the_real_database() {
        let total = column_total(&[962, 150, 153, 150], LAPTOP);
        assert!(
            962 + 150 + 153 + 150 > LAPTOP,
            "the stored heights really do not fit"
        );
        assert!(
            total <= LAPTOP,
            "the laid-out column fits: {total} <= {LAPTOP}"
        );
        // The version that decided each panel on its own produced 1160 here.
        assert!(
            total < 1160,
            "and beats deciding each panel alone: {total} < 1160"
        );
    }

    #[test]
    fn the_two_columns_from_that_machines_own_layout() {
        let total = column_total(&[962], LAPTOP);
        assert!(
            962 + CHROME > LAPTOP,
            "the Inspector alone really does not fit"
        );
        assert!(total <= LAPTOP - CHROME, "and is brought inside: {total}");
        assert!(total > 900, "giving up almost nothing: {total} of 962");

        let total = column_total(&[495, 150, 148, 153], LAPTOP);
        assert!(946 + CHROME > LAPTOP, "that column does not fit either");
        assert!(total <= LAPTOP - CHROME, "and is brought inside: {total}");
        let scale = panel_column_scale(946, LAPTOP);
        assert!(
            fit_panel_height(495, scale) >= 320,
            "Sheets stays above its designed 320"
        );
        assert!(
            fit_panel_height(150, scale) >= 58,
            "the Clock stays above its designed 58"
        );
        assert!(
            fit_panel_height(148, scale) >= 110,
            "Performance stays above its designed 110"
        );
        assert!(
            total > 900,
            "and the column gives up under 5 per cent: {total} of 946"
        );
    }

    #[test]
    fn everything_shrinks_together() {
        let scale = panel_column_scale(1415, LAPTOP);
        let inspector = fit_panel_height(962, scale);
        let clock = fit_panel_height(150, scale);
        assert!(
            inspector > clock * 3,
            "the Inspector is still much the largest"
        );
        assert!(
            clock >= FLOOR,
            "and the small ones are not crushed below the floor"
        );
        assert!(
            inspector < 962,
            "while the one that caused the problem did give something up"
        );
    }

    #[test]
    fn nothing_is_reduced_to_nothing() {
        assert_eq!(
            fit_panel_height(500, 0.01),
            FLOOR,
            "a savage factor still leaves the floor"
        );
        assert_eq!(
            fit_panel_height(40, 0.5),
            FLOOR,
            "a panel under the floor is raised to it, not halved"
        );
        assert_eq!(
            fit_panel_height(0, 0.5),
            0,
            "nothing stored stays nothing stored"
        );
    }

    #[test]
    fn when_there_is_nothing_to_measure_against() {
        assert_eq!(
            panel_column_scale(1415, 0),
            1.0,
            "an unknown screen height changes nothing"
        );
        assert_eq!(panel_column_scale(1415, -1), 1.0, "nor does a nonsense one");
        assert_eq!(
            panel_column_scale(0, LAPTOP),
            1.0,
            "nor does a column that wants nothing"
        );
        assert_eq!(
            fit_panel_height(962, 1.0),
            962,
            "a factor of one is a no-op"
        );
    }

    #[test]
    fn a_bigger_screen_gives_more_back() {
        let column = [962, 150, 153, 150];
        let on_laptop = column_total(&column, LAPTOP);
        let on_big = column_total(&column, BIG);
        assert!(on_big >= on_laptop, "a larger screen never allows less");
        assert_eq!(
            on_big, 1415,
            "and a big enough one leaves the stored heights alone"
        );
    }

    #[test]
    fn a_column_of_many_panels_still_fits() {
        let total = column_total(&[300; 10], LAPTOP);
        assert!(
            total <= LAPTOP,
            "ten panels wanting 3000 px fit in {LAPTOP}: got {total}"
        );
    }
}
