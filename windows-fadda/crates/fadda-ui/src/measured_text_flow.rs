//! Pure measurement contract for the explicitly injected Home review. No live OS provider.
// Phase 1 is deliberately disconnected from every production scene.
#![allow(dead_code)]

use crate::layout::{Rect, TextAlign, TextWeight};

const MAX_FLOW_DIP: f32 = 1_000_000.0;

/// OS text-only size, independent from monitor DPI. This candidate supports
/// 100..=225%; unknown or unsupported observations are not silently 100%.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextScale(f32);

impl TextScale {
    pub fn from_percent(percent: f32) -> Option<Self> {
        (percent.is_finite() && (100.0..=225.0).contains(&percent)).then_some(Self(percent))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasuredTextRole {
    SidebarBrand,
    SidebarSubtitle,
    SidebarNav,
    SidebarActiveNav,
    SidebarActiveMarker,
    SidebarUtility,
    SidebarStatus,
    SidebarVersion,
    SidebarUnavailable,
    HomePageTitle,
    HomeScopeNotice,
    HomeGroupHeading,
    HomeTaskTitle,
    HomeTaskDetail,
    HomeDisclosureTitle,
    HomeDisclosureDetail,
    HomeDisclosureState,
    HomeStatusNotice,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeasuredTextStyle {
    /// Use the same tenth-DIP font size as the native TextFormatKey.
    pub size_tenths: u32,
    pub weight: TextWeight,
    pub rtl: bool,
    pub align: TextAlign,
    /// Full text must wrap/reflow (including a long unbroken path component),
    /// never trim, ellipsize, shrink, or drop content.
    pub full_wrap: bool,
}

impl MeasuredTextStyle {
    pub fn size_dip(self) -> f32 {
        self.size_tenths as f32 / 10.0
    }
}

impl MeasuredTextRole {
    pub fn style(self, scale: TextScale) -> MeasuredTextStyle {
        use MeasuredTextRole::*;
        let factor = f64::from(scale.0) / 100.0;
        // Held hierarchy policy, not a claim of Windows/WinUI's exact scaling.
        // Titles grow less; body, warnings, paths and action labels scale fully.
        let (base, growth, weight, rtl, align) = match self {
            SidebarBrand => (20.0, 0.5, TextWeight::Bold, true, TextAlign::Right),
            SidebarSubtitle => (11.5, 1.0, TextWeight::Regular, true, TextAlign::Right),
            SidebarNav => (13.5, 1.0, TextWeight::Regular, true, TextAlign::Right),
            SidebarActiveNav => (13.5, 1.0, TextWeight::SemiBold, true, TextAlign::Right),
            SidebarActiveMarker => (10.5, 1.0, TextWeight::SemiBold, true, TextAlign::Right),
            SidebarUtility => (12.5, 1.0, TextWeight::SemiBold, true, TextAlign::Right),
            SidebarStatus | SidebarUnavailable => {
                (12.0, 1.0, TextWeight::Regular, true, TextAlign::Right)
            }
            SidebarVersion => (10.5, 1.0, TextWeight::Regular, false, TextAlign::Center),
            HomePageTitle => (24.0, 0.5, TextWeight::Bold, true, TextAlign::Right),
            HomeScopeNotice => (13.5, 1.0, TextWeight::Regular, true, TextAlign::Right),
            HomeGroupHeading => (12.5, 1.0, TextWeight::SemiBold, true, TextAlign::Right),
            HomeTaskTitle => (15.0, 1.0, TextWeight::SemiBold, true, TextAlign::Right),
            HomeTaskDetail | HomeDisclosureDetail => {
                (12.0, 1.0, TextWeight::Regular, true, TextAlign::Right)
            }
            HomeDisclosureTitle => (14.5, 1.0, TextWeight::SemiBold, true, TextAlign::Right),
            HomeDisclosureState => (11.5, 1.0, TextWeight::SemiBold, true, TextAlign::Right),
            HomeStatusNotice => (12.5, 1.0, TextWeight::Regular, true, TextAlign::Right),
        };
        MeasuredTextStyle {
            size_tenths: (base * (1.0 + growth * (factor - 1.0)) * 10.0).round() as u32,
            weight,
            rtl,
            align,
            full_wrap: true,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ReadoutText<'a> {
    pub role: MeasuredTextRole,
    pub text: &'a str,
}

#[derive(Debug, Clone, Copy)]
pub struct MeasureRequest<'a> {
    pub role: MeasuredTextRole,
    pub text: &'a str,
    pub style: MeasuredTextStyle,
    pub width: f32,
}

/// Provider must measure the entire original text with the supplied style and
/// available width. A native implementation must establish that none of the
/// text is trimmed or clipped; merely counting UTF-16 units is insufficient.
#[derive(Debug, Clone, Copy)]
pub struct TextMeasurement {
    pub used_width: f32,
    pub occupied_height: f32,
    pub complete: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowError {
    InvalidText,
    MeasurementUnavailable,
    IncompleteMeasurement,
    InvalidMeasurement,
    FlowTooTall,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlacedText<'a> {
    pub role: MeasuredTextRole,
    pub text: &'a str,
    pub style: MeasuredTextStyle,
    /// Logical, unscrolled geometry.
    pub rect: Rect,
}

pub(crate) fn measure_text<'a>(
    text: ReadoutText<'a>,
    scale: TextScale,
    width: f32,
    x: f32,
    y: f32,
    measure: &mut impl FnMut(MeasureRequest<'_>) -> Option<TextMeasurement>,
) -> Result<PlacedText<'a>, FlowError> {
    if !width.is_finite()
        || width <= 0.0
        || width > 8192.0
        || !x.is_finite()
        || !y.is_finite()
        || x.abs() > MAX_FLOW_DIP
        || y.abs() > MAX_FLOW_DIP
    {
        return Err(FlowError::InvalidMeasurement);
    }
    if text.text.trim().is_empty() {
        return Err(FlowError::InvalidText);
    }
    let style = text.role.style(scale);
    let result = measure(MeasureRequest {
        role: text.role,
        text: text.text,
        style,
        width,
    })
    .ok_or(FlowError::MeasurementUnavailable)?;
    if !result.complete {
        return Err(FlowError::IncompleteMeasurement);
    }
    if !result.used_width.is_finite()
        || result.used_width <= 0.0
        || result.used_width > width
        || !result.occupied_height.is_finite()
        || result.occupied_height <= 0.0
    {
        return Err(FlowError::InvalidMeasurement);
    }
    let height = result.occupied_height.ceil();
    if height > MAX_FLOW_DIP || y + height > MAX_FLOW_DIP || x + width > MAX_FLOW_DIP {
        return Err(FlowError::FlowTooTall);
    }
    Ok(PlacedText {
        role: text.role,
        text: text.text,
        style,
        rect: Rect::new(x, y, width, height),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage7_home_role_hierarchy_and_scale_refuse_unsupported_values() {
        use MeasuredTextRole::*;
        for bad in [0.0, 99.0, 226.0, f32::NAN, f32::INFINITY] {
            assert!(TextScale::from_percent(bad).is_none());
        }
        for (percent, title, body) in [(100.0, 240, 120), (150.0, 300, 180), (225.0, 390, 270)] {
            let scale = TextScale::from_percent(percent).unwrap();
            let title_style = HomePageTitle.style(scale);
            let body_style = HomeTaskDetail.style(scale);
            assert_eq!(
                (title_style.size_tenths, body_style.size_tenths),
                (title, body)
            );
            assert!(
                title_style.rtl && body_style.rtl && title_style.full_wrap && body_style.full_wrap
            );
            assert!(!SidebarVersion.style(scale).rtl);
            for role in [
                SidebarBrand,
                SidebarSubtitle,
                SidebarNav,
                SidebarActiveNav,
                SidebarActiveMarker,
                SidebarUtility,
                SidebarStatus,
                SidebarVersion,
                SidebarUnavailable,
                HomePageTitle,
                HomeScopeNotice,
                HomeGroupHeading,
                HomeTaskTitle,
                HomeTaskDetail,
                HomeDisclosureTitle,
                HomeDisclosureDetail,
                HomeDisclosureState,
                HomeStatusNotice,
            ] {
                let style = role.style(scale);
                assert!(style.full_wrap && style.size_tenths > 0);
                assert_eq!(style.rtl, role != SidebarVersion);
            }
        }
    }

    #[test]
    fn stage7_home_measurement_fails_closed_and_preserves_exact_text() {
        let scale = TextScale::from_percent(225.0).unwrap();
        let row = ReadoutText {
            role: MeasuredTextRole::HomeTaskDetail,
            text: "افتح صفحة المهمة من غير ما تبدأها.",
        };
        assert_eq!(
            measure_text(row, scale, 200.0, 0.0, 0.0, &mut |_| None),
            Err(FlowError::MeasurementUnavailable)
        );
        for (used_width, occupied_height, complete) in [
            (200.0, 40.0, false),
            (201.0, 40.0, true),
            (200.0, f32::NAN, true),
            (200.0, 1_000_001.0, true),
        ] {
            assert!(measure_text(row, scale, 200.0, 0.0, 0.0, &mut |_| {
                Some(TextMeasurement {
                    used_width,
                    occupied_height,
                    complete,
                })
            })
            .is_err());
        }
        for (width, x, y) in [
            (f32::NAN, 0.0, 0.0),
            (0.0, 0.0, 0.0),
            (8193.0, 0.0, 0.0),
            (200.0, f32::INFINITY, 0.0),
            (200.0, 0.0, f32::NAN),
        ] {
            assert_eq!(
                measure_text(row, scale, width, x, y, &mut |_| unreachable!()),
                Err(FlowError::InvalidMeasurement)
            );
        }
        let placed = measure_text(row, scale, 200.0, 2.0, 4.0, &mut |request| {
            assert_eq!(request.text, row.text);
            assert_eq!(request.role, row.role);
            assert_eq!(request.style, row.role.style(scale));
            Some(TextMeasurement {
                used_width: 200.0,
                occupied_height: 40.2,
                complete: true,
            })
        })
        .unwrap();
        assert_eq!(placed.text, row.text);
        assert_eq!(placed.rect, Rect::new(2.0, 4.0, 200.0, 41.0));
    }
}
