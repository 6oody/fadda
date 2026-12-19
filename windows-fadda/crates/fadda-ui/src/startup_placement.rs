//! First-show geometry in screen pixels. No display probes or Win32 state.

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct StartupPlacement {
    pub(crate) width: i32,
    pub(crate) height: i32,
    /// `None` preserves the original Windows-selected origin.
    pub(crate) position: Option<(i32, i32)>,
}

pub(crate) struct StartupWorkArea {
    pub(crate) current_origin: (i32, i32),
    pub(crate) edges: [i32; 4],
}

pub(crate) fn fit_startup_window(
    width: i32,
    height: i32,
    area: Option<StartupWorkArea>,
) -> StartupPlacement {
    let fallback = StartupPlacement {
        width,
        height,
        position: None,
    };
    let Some(StartupWorkArea {
        current_origin: (x, y),
        edges: [left, top, right, bottom],
    }) = area
    else {
        return fallback;
    };
    let (Some(work_w), Some(work_h)) = (right.checked_sub(left), bottom.checked_sub(top)) else {
        return fallback;
    };
    if work_w <= 0 || work_h <= 0 || width <= 0 || height <= 0 {
        return fallback;
    }

    let width = width.min(work_w);
    let height = height.min(work_h);
    let next = (x.clamp(left, right - width), y.clamp(top, bottom - height));
    StartupPlacement {
        width,
        height,
        position: (next != (x, y)).then_some(next),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(origin: (i32, i32), edges: [i32; 4]) -> Option<StartupWorkArea> {
        Some(StartupWorkArea {
            current_origin: origin,
            edges,
        })
    }

    #[test]
    fn startup_fit_keeps_entire_high_dpi_window_on_left_monitor() {
        // 1080×720 DIP at 150% requests 1620×1080 physical pixels.
        assert_eq!(
            fit_startup_window(1620, 1080, area((-1360, 64), [-1440, 0, 0, 900])),
            StartupPlacement {
                width: 1440,
                height: 900,
                position: Some((-1440, 0)),
            }
        );
    }

    #[test]
    fn startup_fit_moves_only_axes_that_need_it_without_shrinking_an_already_fitting_size() {
        assert_eq!(
            fit_startup_window(1080, 720, area((1160, 42), [0, 0, 1920, 1040])),
            StartupPlacement {
                width: 1080,
                height: 720,
                position: Some((840, 42)),
            }
        );
    }

    #[test]
    fn startup_fit_preserves_desired_size_and_origin_when_they_already_fit_or_check_fails() {
        let normal = StartupPlacement {
            width: 1080,
            height: 720,
            position: None,
        };
        for bounds in [
            area((80, 80), [0, 0, 1920, 1040]),
            None,
            area((0, 0), [0, 0, 0, 600]),
            area((0, 0), [0, 1200, 1920, 1000]),
            area((0, 0), [i32::MIN, 0, i32::MAX, 900]),
        ] {
            assert_eq!(fit_startup_window(1080, 720, bounds), normal);
        }
    }
}
