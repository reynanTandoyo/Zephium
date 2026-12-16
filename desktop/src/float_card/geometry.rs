//! Where the float card goes: pure placement maths, no windows involved.
//!
//! The card centres over a region of the main window's page area, or over the
//! whole window when there is none, and is kept inside three limits: the
//! work area of the monitor it lands on, the main window itself, and the band
//! at the top of the window the caption buttons use (DEC-023: the window
//! buttons never lie under content). The main window and the card can be on
//! displays of different scale, so each size is converted with its own scale
//! and the result is in physical pixels of the desktop.

/// The band at the top of the main window the card stays out of, in logical
/// pixels. Keep it in step with `CAPTION_HEIGHT` in
/// `frame/src/shared/lib/caption.ts`; it applies on every platform, so the
/// card sits at the same place relative to the page.
pub(crate) const CAPTION_RESERVE: f64 = 32.0;

/// A rectangle. Whether the numbers are logical or physical depends on where
/// it is used and is named there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rect {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
}

/// Everything placement needs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Input {
    /// The main window's client area top-left corner on the desktop, physical.
    pub(crate) origin: (f64, f64),
    /// The scale of the display the main window is on.
    pub(crate) main_scale: f64,
    /// The main window's client area size, logical.
    pub(crate) window: (f64, f64),
    /// The region to centre over, logical, from the client area's top-left
    /// corner; `None` centres over the whole window.
    pub(crate) region: Option<Rect>,
    /// The card's size, logical.
    pub(crate) card: (f64, f64),
    /// The scale of the display the card lands on.
    pub(crate) target_scale: f64,
    /// The usable area of that display, physical.
    pub(crate) work: Rect,
}

/// The float window's place and size on the desktop, physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Placed {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

/// Places the card, or returns `None` when the input cannot give a card a
/// place: a number that is not finite, a scale or size that is not positive,
/// or a main window with nothing of it on the work area.
pub(crate) fn place(input: &Input) -> Option<Placed> {
    let Input {
        origin,
        main_scale,
        window,
        region,
        card,
        target_scale,
        work,
    } = *input;
    let numbers = [
        origin.0,
        origin.1,
        main_scale,
        window.0,
        window.1,
        card.0,
        card.1,
        target_scale,
        work.x,
        work.y,
        work.width,
        work.height,
    ];
    if !numbers.iter().all(|value| value.is_finite())
        || main_scale <= 0.0
        || target_scale <= 0.0
        || window.0 <= 0.0
        || window.1 <= 0.0
        || card.0 <= 0.0
        || card.1 <= 0.0
        || work.width <= 0.0
        || work.height <= 0.0
    {
        return None;
    }
    if let Some(region) = region {
        let parts = [region.x, region.y, region.width, region.height];
        if !parts.iter().all(|value| value.is_finite()) {
            return None;
        }
    }

    // The room the card may take: the window below its caption band, cut to
    // the work area, in whole pixels so the card fits after rounding.
    let left = origin.0.max(work.x).ceil();
    let top = (origin.1 + CAPTION_RESERVE * main_scale).max(work.y).ceil();
    let right = (origin.0 + window.0 * main_scale)
        .min(work.x + work.width)
        .floor();
    let bottom = (origin.1 + window.1 * main_scale)
        .min(work.y + work.height)
        .floor();
    if right - left < 1.0 || bottom - top < 1.0 {
        return None;
    }

    let width = (card.0 * target_scale).round().min(right - left).max(1.0);
    let height = (card.1 * target_scale).round().min(bottom - top).max(1.0);

    let (centre_x, centre_y) = match region {
        Some(region) => (
            origin.0 + (region.x + region.width / 2.0) * main_scale,
            origin.1 + (region.y + region.height / 2.0) * main_scale,
        ),
        None => (
            origin.0 + window.0 * main_scale / 2.0,
            origin.1 + window.1 * main_scale / 2.0,
        ),
    };

    Some(Placed {
        x: fit(centre_x - width / 2.0, left, right, width) as i32,
        y: fit(centre_y - height / 2.0, top, bottom, height) as i32,
        width: width as u32,
        height: height as u32,
    })
}

/// Rounds a card edge to a whole pixel and moves it so `size` fits between
/// `low` and `high`, which are whole pixels with room for `size`.
fn fit(start: f64, low: f64, high: f64, size: f64) -> f64 {
    start.round().min(high - size).max(low)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESKTOP: Rect = Rect {
        x: 0.0,
        y: 0.0,
        width: 1920.0,
        height: 1080.0,
    };

    fn input() -> Input {
        Input {
            origin: (100.0, 50.0),
            main_scale: 1.0,
            window: (1000.0, 800.0),
            region: None,
            card: (300.0, 300.0),
            target_scale: 1.0,
            work: DESKTOP,
        }
    }

    fn placed(x: i32, y: i32, width: u32, height: u32) -> Option<Placed> {
        Some(Placed {
            x,
            y,
            width,
            height,
        })
    }

    #[test]
    fn centres_over_the_whole_window_without_a_region() {
        // Window centre is (600, 450).
        assert_eq!(place(&input()), placed(450, 300, 300, 300));
    }

    #[test]
    fn centres_over_the_region() {
        let mut input = input();
        // Region centre is (250, 232) in the window, (350, 282) on the desktop.
        input.region = Some(Rect {
            x: 0.0,
            y: 32.0,
            width: 500.0,
            height: 400.0,
        });
        assert_eq!(place(&input), placed(200, 132, 300, 300));
    }

    #[test]
    fn a_scaled_main_window_converts_the_region_to_physical() {
        let mut input = input();
        input.origin = (200.0, 100.0);
        input.main_scale = 2.0;
        input.window = (900.0, 600.0);
        input.target_scale = 2.0;
        input.region = Some(Rect {
            x: 100.0,
            y: 100.0,
            width: 400.0,
            height: 200.0,
        });
        // Centre (300, 200) logical -> (800, 500) physical; card 600 x 600.
        assert_eq!(place(&input), placed(500, 200, 600, 600));
    }

    #[test]
    fn stays_inside_the_window_edges() {
        let mut input = input();
        input.region = Some(Rect {
            x: -40.0,
            y: 700.0,
            width: 60.0,
            height: 200.0,
        });
        let placed = place(&input).unwrap();
        // Left edge of the window, bottom edge of the window.
        assert_eq!(placed.x, 100);
        assert_eq!(placed.y + placed.height as i32, 50 + 800);

        input.region = Some(Rect {
            x: 990.0,
            y: 0.0,
            width: 60.0,
            height: 60.0,
        });
        let placed = place(&input).unwrap();
        assert_eq!(placed.x + placed.width as i32, 100 + 1000);
    }

    #[test]
    fn stays_below_the_caption_band() {
        let mut input = input();
        input.region = Some(Rect {
            x: 400.0,
            y: 0.0,
            width: 100.0,
            height: 10.0,
        });
        let placed = place(&input).unwrap();
        assert_eq!(placed.y, 50 + CAPTION_RESERVE as i32);
    }

    #[test]
    fn the_caption_band_scales_with_the_main_window() {
        let mut input = input();
        input.main_scale = 2.0;
        input.window = (500.0, 400.0);
        input.region = Some(Rect {
            x: 0.0,
            y: 0.0,
            width: 10.0,
            height: 10.0,
        });
        let placed = place(&input).unwrap();
        assert_eq!(placed.y, 50 + 2 * CAPTION_RESERVE as i32);
    }

    #[test]
    fn stays_inside_the_work_area_when_the_window_spills_over() {
        let mut input = input();
        // The window reaches past the right and bottom of the work area.
        input.origin = (1500.0, 700.0);
        input.window = (800.0, 600.0);
        let placed = place(&input).unwrap();
        assert!(placed.x + placed.width as i32 <= 1920);
        assert!(placed.y + placed.height as i32 <= 1080);

        input.region = Some(Rect {
            x: 700.0,
            y: 500.0,
            width: 100.0,
            height: 100.0,
        });
        let placed = place(&input).unwrap();
        assert_eq!(placed.x + placed.width as i32, 1920);
        assert_eq!(placed.y + placed.height as i32, 1080);
    }

    #[test]
    fn a_work_area_with_a_taskbar_or_menu_bar_is_respected() {
        let mut input = input();
        input.origin = (0.0, 0.0);
        input.window = (1920.0, 1080.0);
        // A 40 px taskbar at the bottom and a 25 px menu bar at the top.
        input.work = Rect {
            x: 0.0,
            y: 25.0,
            width: 1920.0,
            height: 1015.0,
        };
        input.region = Some(Rect {
            x: 800.0,
            y: 1000.0,
            width: 100.0,
            height: 80.0,
        });
        let placed = place(&input).unwrap();
        assert_eq!(placed.y + placed.height as i32, 1040);
    }

    #[test]
    fn the_card_takes_the_scale_of_the_display_it_lands_on() {
        // The window sits on a 1x display and reaches into a 2x display to its
        // right: the card lands there at twice the physical size.
        let mut input = input();
        input.origin = (1800.0, 100.0);
        input.window = (1000.0, 800.0);
        input.target_scale = 2.0;
        input.work = Rect {
            x: 1920.0,
            y: 0.0,
            width: 2560.0,
            height: 1440.0,
        };
        // Centre (2300, 500); 300 logical is 600 physical there.
        assert_eq!(place(&input), placed(2000, 200, 600, 600));
    }

    #[test]
    fn a_high_density_window_gives_a_card_on_a_standard_display() {
        let mut input = input();
        input.origin = (0.0, 0.0);
        input.main_scale = 2.0;
        input.window = (800.0, 600.0);
        input.target_scale = 1.0;
        // Centre (800, 600) physical; the card stays 300 physical.
        assert_eq!(place(&input), placed(650, 450, 300, 300));
    }

    #[test]
    fn a_fractional_scale_rounds_to_whole_pixels_inside_the_limits() {
        let mut input = input();
        input.main_scale = 1.25;
        input.target_scale = 1.25;
        input.window = (777.0, 555.0);
        input.card = (301.0, 299.0);
        let placed = place(&input).unwrap();
        assert_eq!(placed.width, 376);
        assert_eq!(placed.height, 374);
        let right = 100.0 + 777.0 * 1.25;
        let bottom = 50.0 + 555.0 * 1.25;
        assert!(f64::from(placed.x) >= 100.0);
        assert!(f64::from(placed.x) + f64::from(placed.width) <= right);
        assert!(f64::from(placed.y) >= 50.0 + CAPTION_RESERVE * 1.25);
        assert!(f64::from(placed.y) + f64::from(placed.height) <= bottom);
    }

    #[test]
    fn a_card_larger_than_the_room_shrinks_to_it() {
        let mut input = input();
        input.window = (200.0, 150.0);
        input.card = (640.0, 720.0);
        let placed = place(&input).unwrap();
        assert_eq!(placed.x, 100);
        assert_eq!(placed.width, 200);
        assert_eq!(placed.y, 50 + CAPTION_RESERVE as i32);
        assert_eq!(placed.height, 150 - CAPTION_RESERVE as u32);
    }

    #[test]
    fn a_window_left_of_the_primary_display_gives_negative_coordinates() {
        let mut input = input();
        input.origin = (-1500.0, 100.0);
        input.window = (1000.0, 800.0);
        input.work = Rect {
            x: -1920.0,
            y: 0.0,
            width: 1920.0,
            height: 1080.0,
        };
        // Centre (-1000, 500).
        assert_eq!(place(&input), placed(-1150, 350, 300, 300));
    }

    #[test]
    fn nothing_is_placed_when_the_window_is_off_the_work_area() {
        let mut input = input();
        input.origin = (5000.0, 5000.0);
        assert_eq!(place(&input), None);
        // Only the caption band of the window is on the work area.
        input.origin = (100.0, 1070.0);
        assert_eq!(place(&input), None);
    }

    #[test]
    fn numbers_that_are_not_usable_place_nothing() {
        let bad = |change: &dyn Fn(&mut Input)| {
            let mut input = input();
            change(&mut input);
            assert_eq!(place(&input), None);
        };
        bad(&|i| i.origin.0 = f64::NAN);
        bad(&|i| i.origin.1 = f64::INFINITY);
        bad(&|i| i.main_scale = 0.0);
        bad(&|i| i.main_scale = -1.0);
        bad(&|i| i.target_scale = 0.0);
        bad(&|i| i.target_scale = f64::NAN);
        bad(&|i| i.window.0 = 0.0);
        bad(&|i| i.window.1 = -10.0);
        bad(&|i| i.card.0 = 0.0);
        bad(&|i| i.card.1 = f64::NAN);
        bad(&|i| i.work.width = 0.0);
        bad(&|i| i.work.height = f64::INFINITY);
        bad(&|i| {
            i.region = Some(Rect {
                x: f64::NAN,
                y: 0.0,
                width: 1.0,
                height: 1.0,
            })
        });
    }

    #[test]
    fn the_card_is_always_inside_the_limits() {
        // A sweep over scales, regions and window positions: whatever the
        // input, the card lies inside the work area, the window and below the
        // caption band.
        for main_scale in [1.0, 1.25, 1.5, 2.0, 3.0] {
            for target_scale in [1.0, 1.25, 2.0] {
                for origin in [(-300.0, -20.0), (0.0, 0.0), (900.0, 500.0), (1700.0, 900.0)] {
                    for region in [
                        None,
                        Some(Rect {
                            x: -100.0,
                            y: -100.0,
                            width: 50.0,
                            height: 50.0,
                        }),
                        Some(Rect {
                            x: 0.0,
                            y: 0.0,
                            width: 900.0,
                            height: 700.0,
                        }),
                        Some(Rect {
                            x: 5000.0,
                            y: 5000.0,
                            width: 10.0,
                            height: 10.0,
                        }),
                    ] {
                        let input = Input {
                            origin,
                            main_scale,
                            window: (900.0, 700.0),
                            region,
                            card: (320.0, 380.0),
                            target_scale,
                            work: DESKTOP,
                        };
                        let Some(placed) = place(&input) else {
                            continue;
                        };
                        let left = origin.0.max(DESKTOP.x);
                        let top = (origin.1 + CAPTION_RESERVE * main_scale).max(DESKTOP.y);
                        let right = (origin.0 + 900.0 * main_scale).min(1920.0);
                        let bottom = (origin.1 + 700.0 * main_scale).min(1080.0);
                        let context = format!("{input:?} -> {placed:?}");
                        assert!(f64::from(placed.x) >= left.ceil(), "{context}");
                        assert!(f64::from(placed.y) >= top.ceil(), "{context}");
                        assert!(
                            f64::from(placed.x) + f64::from(placed.width) <= right.floor(),
                            "{context}"
                        );
                        assert!(
                            f64::from(placed.y) + f64::from(placed.height) <= bottom.floor(),
                            "{context}"
                        );
                    }
                }
            }
        }
    }
}
