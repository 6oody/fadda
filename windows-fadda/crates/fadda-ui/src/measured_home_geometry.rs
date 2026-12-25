//! Pure Home row geometry, independent of Scene, Builder, renderer, worker and OS.
//! Callers provide the exact canonical Home row strings; no route copies.
// Phase 1 is deliberately disconnected from every production scene.
#![allow(dead_code)]

use crate::layout::{Rect, UiAction};
use crate::measured_text_flow::{
    measure_text, FlowError, MeasureRequest, MeasuredTextRole, PlacedText, ReadoutText,
    TextMeasurement, TextScale,
};
use crate::state::HomeGoal;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HomeRowKind {
    Goal(HomeGoal),
    Disclosure,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct HomeRowInput<'a> {
    pub kind: HomeRowKind,
    pub title: &'a str,
    pub detail: &'a str,
    // Disclosure state is an explicit extra readout; goals have none.
    pub disclosure_state: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MeasuredHomeRow<'a> {
    pub rect: Rect,
    pub runs: Vec<PlacedText<'a>>,
    pub kind: HomeRowKind,
    pub current: bool,
}

impl MeasuredHomeRow<'_> {
    pub fn identity(&self) -> Option<UiAction> {
        if !self.current {
            return None;
        }
        Some(match self.kind {
            HomeRowKind::Goal(goal) => UiAction::OpenHomeGoal(goal),
            HomeRowKind::Disclosure => UiAction::ToggleHomeTasks,
        })
    }

    // A clipped sliver is never clickable. Keyboard reveal may scroll the
    // logical row, but activation still requires this exact fully visible row
    // and a current published native scene in the future host.
    pub fn pointer_identity(&self, viewport: Rect) -> Option<UiAction> {
        if ![
            viewport.x,
            viewport.y,
            viewport.w,
            viewport.h,
            viewport.right(),
            viewport.bottom(),
        ]
        .iter()
        .all(|v| v.is_finite())
            || viewport.w <= 0.0
            || viewport.h <= 0.0
            || viewport.intersect(self.rect) != Some(self.rect)
        {
            return None;
        }
        self.identity()
    }
}

pub(crate) fn measure_home_row<'a>(
    input: HomeRowInput<'a>,
    scale: TextScale,
    x: f32,
    y: f32,
    width: f32,
    current: bool,
    measure: &mut impl FnMut(MeasureRequest<'_>) -> Option<TextMeasurement>,
) -> Result<MeasuredHomeRow<'a>, FlowError> {
    use MeasuredTextRole::*;
    if !x.is_finite() || !y.is_finite() || !width.is_finite() || width <= 100.0 || width > 8192.0 {
        return Err(FlowError::InvalidMeasurement);
    }
    let (left, reserve, title_role, detail_role, extra) = match (input.kind, input.disclosure_state)
    {
        (HomeRowKind::Goal(_), None) => (32.0, 75.0, HomeTaskTitle, HomeTaskDetail, None),
        (HomeRowKind::Disclosure, Some(state)) => (
            36.0,
            50.0,
            HomeDisclosureTitle,
            HomeDisclosureDetail,
            Some(state),
        ),
        _ => return Err(FlowError::InvalidText),
    };
    let label_width = width - reserve;
    let title = measure_text(
        ReadoutText {
            role: title_role,
            text: input.title,
        },
        scale,
        label_width,
        x + left,
        y + 8.0,
        measure,
    )?;
    let detail = measure_text(
        ReadoutText {
            role: detail_role,
            text: input.detail,
        },
        scale,
        label_width,
        x + left,
        title.rect.bottom() + 2.0,
        measure,
    )?;
    let mut runs = vec![title, detail];
    let height = if let Some(state) = extra {
        let marker = measure_text(
            ReadoutText {
                role: HomeDisclosureState,
                text: state,
            },
            scale,
            label_width,
            x + left,
            runs[1].rect.bottom() + 2.0,
            measure,
        )?;
        let height = marker.rect.bottom() - y + 8.0;
        runs.push(marker);
        height
    } else {
        (runs[1].rect.bottom() - y + 8.0).max(58.0)
    };
    if !height.is_finite() || height <= 0.0 || height > 1_000_000.0 || !(y + height).is_finite() {
        return Err(FlowError::FlowTooTall);
    }
    Ok(MeasuredHomeRow {
        rect: Rect::new(x, y, width, height),
        runs,
        kind: input.kind,
        current,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage7_home_pure_row_readouts_preserve_exact_identity_and_fully_visible_hit_gate() {
        use HomeGoal::*;
        let goals = [
            Clean,
            InspectDrives,
            RecoverDeleted,
            ArchiveFiles,
            MoveApps,
            BrowseIndexedFiles,
            VerifyDuplicates,
            MoveFolders,
            InspectDiskHealth,
            ProtectFiles,
            CopyFromOfflineDisk,
            ProductKeys,
            Settings,
        ];
        for percent in [100.0, 150.0, 225.0] {
            let scale = TextScale::from_percent(percent).unwrap();
            for goal in goals {
                let input = HomeRowInput {
                    kind: HomeRowKind::Goal(goal),
                    title: "اسم مهمة صناعية",
                    detail: "شرح للمراجعة فقط. لا تبدأ أي عملية.",
                    disclosure_state: None,
                };
                let mut measure = |r: MeasureRequest<'_>| {
                    Some(TextMeasurement {
                        used_width: r.width,
                        occupied_height: r.style.size_dip() * 2.0,
                        complete: true,
                    })
                };
                let row =
                    measure_home_row(input, scale, 28.0, 24.0, 320.0, true, &mut measure).unwrap();
                assert_eq!(row.runs[0].text, input.title);
                assert_eq!(row.runs[1].text, input.detail);
                assert!(row.runs[0].rect.bottom() < row.runs[1].rect.y);
                assert!(row
                    .runs
                    .iter()
                    .all(|r| row.rect.intersect(r.rect) == Some(r.rect)));
                assert_eq!(row.identity(), Some(UiAction::OpenHomeGoal(goal)));
                assert_eq!(
                    row.pointer_identity(Rect::new(0.0, 0.0, 408.0, row.rect.bottom())),
                    row.identity()
                );
                for clipped_or_invalid in [
                    Rect::new(0.0, 0.0, 408.0, row.rect.bottom() - 0.5),
                    Rect::new(row.rect.x + 0.5, 0.0, 408.0, row.rect.bottom()),
                    Rect::new(f32::NAN, 0.0, 408.0, row.rect.bottom()),
                    Rect::new(0.0, 0.0, f32::INFINITY, row.rect.bottom()),
                ] {
                    assert_eq!(row.pointer_identity(clipped_or_invalid), None);
                }
                let stale =
                    measure_home_row(input, scale, 28.0, 24.0, 320.0, false, &mut measure).unwrap();
                assert_eq!(stale.rect, row.rect);
                assert!(stale.identity().is_none() && stale.pointer_identity(row.rect).is_none());
            }
        }
    }

    #[test]
    fn stage7_home_pure_disclosure_never_activates_on_incomplete_or_missing_state() {
        use MeasuredTextRole::*;
        let scale = TextScale::from_percent(225.0).unwrap();
        let input = HomeRowInput {
            kind: HomeRowKind::Disclosure,
            title: "مهام تانية",
            detail: "الملفات المتكررة، حالة الأقراص، والإعدادات.",
            disclosure_state: Some("المهام الإضافية مخفية"),
        };
        let mut seen = Vec::new();
        let row = measure_home_row(input, scale, 28.0, 24.0, 320.0, true, &mut |r| {
            seen.push(r.role);
            Some(TextMeasurement {
                used_width: r.width,
                occupied_height: 44.0,
                complete: true,
            })
        })
        .unwrap();
        assert_eq!(
            seen,
            [
                HomeDisclosureTitle,
                HomeDisclosureDetail,
                HomeDisclosureState
            ]
        );
        assert_eq!(row.identity(), Some(UiAction::ToggleHomeTasks));
        for failed in seen {
            let stopped = measure_home_row(input, scale, 28.0, 24.0, 320.0, true, &mut |r| {
                Some(TextMeasurement {
                    used_width: r.width,
                    occupied_height: 44.0,
                    complete: r.role != failed,
                })
            });
            assert_eq!(stopped, Err(FlowError::IncompleteMeasurement));
        }
        let invalid = HomeRowInput {
            disclosure_state: None,
            ..input
        };
        assert_eq!(
            measure_home_row(
                invalid,
                scale,
                28.0,
                24.0,
                320.0,
                true,
                &mut |_| unreachable!()
            ),
            Err(FlowError::InvalidText)
        );
    }
}
