//! Local read-only paging of the active Recovery preview's recorded text.
//! No path authority, filesystem/provider access, or selection dispatch.

use crate::archive_path_reader::{
    display_fragment, visit_recorded_text_ranges, OpaqueDisplayRange, RECORDED_TEXT_DISPLAY_UNITS,
};

// Explicit presentation budget, not a Windows path validity/length rule.
pub(crate) const RECORDED_TEXT_BYTE_BUDGET: usize = 131_072;

// The list and normal preview are single-line summaries, not the full reader.
// Bound input inspected and output produced independently of the full raw text.
const RECORDED_PATH_SUMMARY_PREFIX_BYTES: usize = 1024;

pub(crate) fn recorded_path_summary(raw: &str) -> String {
    let mut prefix_end = raw.len().min(RECORDED_PATH_SUMMARY_PREFIX_BYTES);
    while !raw.is_char_boundary(prefix_end) {
        prefix_end -= 1;
    }
    let prefix = &raw[..prefix_end];
    // Stop after one opaque range. The range engine's existing 80-unit
    // budget and escaping also apply here; no path syntax or identity inference.
    let visit = visit_recorded_text_ranges(prefix, |_| false);
    let mut shown = display_fragment(&prefix[..visit.delivered_end]);
    if visit.delivered_end < raw.len() {
        shown.push('…');
    }
    shown
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryTextCommand {
    Open,
    First,
    Previous,
    Next,
    Last,
    Back,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryTextAction {
    pub(crate) id: String,
    pub(crate) revision: u64,
    pub(crate) page: Option<usize>,
    pub(crate) command: RecoveryTextCommand,
}

#[derive(Debug, Clone)]
struct RecoveryTextPager {
    ranges: Vec<OpaqueDisplayRange>,
    current: usize,
}

#[derive(Debug, Clone)]
pub(crate) struct RecoveryTextBinding {
    id: String,
    raw: String,
    revision: u64,
    pager: Option<RecoveryTextPager>,
}

#[derive(Debug, Clone, Copy)]
enum Transition {
    Open,
    Back,
    Page(usize),
}

impl RecoveryTextBinding {
    #[cfg(any(windows, test))]
    pub(crate) fn can_bind(raw: &str) -> bool {
        raw.len() <= RECORDED_TEXT_BYTE_BUDGET && !raw.trim().is_empty()
    }

    #[cfg(any(windows, test))]
    pub(crate) fn new(id: String, raw: String, revision: u64) -> Self {
        debug_assert!(Self::can_bind(&raw));
        Self {
            id,
            raw,
            revision,
            pager: None,
        }
    }

    pub(crate) fn matches(&self, id: &str, raw: &str) -> bool {
        self.id == id && self.raw == raw
    }

    pub(crate) fn current_page(&self) -> Option<usize> {
        self.pager.as_ref().map(|p| p.current)
    }

    fn transition(&self, command: RecoveryTextCommand) -> Option<Transition> {
        use RecoveryTextCommand::*;
        let Some(pager) = &self.pager else {
            return (command == Open).then_some(Transition::Open);
        };
        let target = match command {
            Open => return None,
            Back => return Some(Transition::Back),
            First => 0,
            Previous => pager.current.checked_sub(1)?,
            Next => pager.current.checked_add(1)?,
            Last => pager.ranges.len().checked_sub(1)?,
        };
        (target < pager.ranges.len() && target != pager.current).then_some(Transition::Page(target))
    }

    pub(crate) fn action(&self, command: RecoveryTextCommand) -> RecoveryTextAction {
        RecoveryTextAction {
            id: self.id.clone(),
            revision: self.revision,
            page: self.current_page(),
            command,
        }
    }

    pub(crate) fn can_action(&self, action: &RecoveryTextAction) -> bool {
        action.id == self.id
            && action.revision == self.revision
            && action.page == self.current_page()
            && self.transition(action.command).is_some()
    }

    // The AppState caller must independently admit the current scoped report
    // entry and compare its exact raw text before invoking this local transition.
    #[cfg(any(windows, test))]
    pub(crate) fn apply(&mut self, action: &RecoveryTextAction, next_revision: u64) -> bool {
        if next_revision <= self.revision || !self.can_action(action) {
            return false;
        }
        match self
            .transition(action.command)
            .expect("validated local transition")
        {
            Transition::Open => {
                let mut ranges = Vec::new();
                let visit = visit_recorded_text_ranges(&self.raw, |range| {
                    ranges.push(range);
                    true
                });
                if !visit.complete || visit.delivered_end != self.raw.len() || ranges.is_empty() {
                    return false;
                }
                self.pager = Some(RecoveryTextPager { ranges, current: 0 });
            }
            Transition::Back => self.pager = None,
            Transition::Page(current) => {
                self.pager.as_mut().expect("validated local pager").current = current;
            }
        }
        self.revision = next_revision;
        true
    }

    pub(crate) fn displayed_page(&self) -> Option<(usize, usize, String)> {
        let pager = self.pager.as_ref()?;
        let range = pager.ranges.get(pager.current)?;
        let text = display_fragment(self.raw.get(range.start..range.end)?);
        let units = text.encode_utf16().count();
        if units != range.display_units || units > RECORDED_TEXT_DISPLAY_UNITS {
            return None;
        }
        Some((pager.current + 1, pager.ranges.len(), text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recorded_path_summary_uses_bounded_escaped_original_prefix() {
        for raw in [
            "",
            "relative-text",
            r"Q:\مجلد\صورة🙂.png",
            "ع\u{0651}\u{064e}",
        ] {
            assert_eq!(recorded_path_summary(raw), raw);
        }
        let controls = "rel\u{061c}\u{200e}\u{200f}\u{202e}\u{2069}";
        assert_eq!(
            recorded_path_summary(controls),
            r"rel\u{61c}\u{200e}\u{200f}\u{202e}\u{2069}"
        );
        assert_eq!(recorded_path_summary("ع\u{064e}\u{064e}\u{064e}tail"), "ع…");
        assert_eq!(
            recorded_path_summary(&"x".repeat(RECORDED_TEXT_DISPLAY_UNITS)),
            "x".repeat(RECORDED_TEXT_DISPLAY_UNITS)
        );
        assert_eq!(
            recorded_path_summary(&"x".repeat(RECORDED_TEXT_DISPLAY_UNITS + 1)),
            format!("{}…", "x".repeat(RECORDED_TEXT_DISPLAY_UNITS))
        );
        assert_eq!(recorded_path_summary(&"🙂".repeat(40)), "🙂".repeat(40));
        assert_eq!(
            recorded_path_summary(&"🙂".repeat(41)),
            format!("{}…", "🙂".repeat(40))
        );

        // A UTF-8 scalar crosses the input cap; the raw summary prefix is
        // still a valid original slice, and a very large input stays bounded.
        let boundary = format!(
            "{}🙂tail",
            "x".repeat(RECORDED_PATH_SUMMARY_PREFIX_BYTES - 1)
        );
        let large = format!("{}TAIL", "x".repeat(RECORDED_TEXT_BYTE_BUDGET + 17));
        for raw in [boundary, large] {
            let before = raw.clone();
            assert_eq!(
                recorded_path_summary(&raw),
                format!("{}…", "x".repeat(RECORDED_TEXT_DISPLAY_UNITS))
            );
            assert_eq!(raw, before);
        }
        let dense = "\u{064e}".repeat(RECORDED_PATH_SUMMARY_PREFIX_BYTES * 4);
        let shown = recorded_path_summary(&dense);
        assert!(shown.starts_with(r"\u{64e}"));
        assert!(shown.ends_with('…'));
        assert!(!shown.contains('\u{064e}'));
        assert!(shown.encode_utf16().count() <= RECORDED_TEXT_DISPLAY_UNITS + 1);
    }

    #[test]
    fn recorded_text_binding_rejects_old_page_revisions_and_changed_exact_raw() {
        use RecoveryTextCommand::*;
        let raw = format!("relative\\{}ع\u{64e}tail", "x".repeat(260));
        let changed = raw.replace("tail", "TAIL");
        let mut binding = RecoveryTextBinding::new("candidate".into(), raw.clone(), 1);
        assert!(binding.matches("candidate", &raw));
        assert!(!binding.matches("candidate", &changed));
        assert!(!binding.matches("foreign", &raw));
        let open = binding.action(Open);
        assert!(binding.apply(&open, 2));
        assert!(binding.displayed_page().unwrap().1 > 2);
        let next = binding.action(Next);
        assert!(!binding.can_action(&binding.action(Previous)));
        assert!(binding.apply(&next, 3));
        assert!(!binding.apply(&next, 4));
        let first = binding.action(First);
        assert!(binding.apply(&first, 4));
        assert!(!binding.apply(&next, 5));
        let back = binding.action(Back);
        assert!(binding.apply(&back, 5));
        assert!(binding.displayed_page().is_none());
        assert!(!binding.apply(&open, 6));
        let reopen = binding.action(Open);
        assert!(binding.apply(&reopen, 6));
        assert!(!binding.apply(&next, 7));
    }

    #[test]
    fn recorded_text_binding_budget_is_presentation_only() {
        assert!(RecoveryTextBinding::can_bind(
            r"relative\not-a-validation-request"
        ));
        assert!(RecoveryTextBinding::can_bind("ع"));
        assert!(!RecoveryTextBinding::can_bind(""));
        assert!(!RecoveryTextBinding::can_bind("  "));
        assert!(!RecoveryTextBinding::can_bind(
            &"x".repeat(RECORDED_TEXT_BYTE_BUDGET + 1)
        ));
        assert!(RecoveryTextBinding::can_bind(
            &"x".repeat(RECORDED_TEXT_BYTE_BUDGET)
        ));
    }
}
