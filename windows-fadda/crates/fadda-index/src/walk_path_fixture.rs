//! A test-only sink for the ordinary fixture grid, not an entry point for a walk.
//! The future hosted caller must prove and hold ownership independently. Path
//! prefix matching here only projects a row; it is not volume or mount proof.

use crate::scoped_path_witness::{grid_index_components, End, Receipt, Witness};
use std::path::{Component, Path, PathBuf};

pub(super) struct Probe {
    grid_root: PathBuf,
    witness: Witness,
}

impl Probe {
    fn new(grid_root: PathBuf) -> Self {
        Self {
            grid_root,
            witness: Witness::new(),
        }
    }

    pub(super) fn accepted_file(&mut self, path: &Path, logical_len: u64) {
        let slot = path
            .strip_prefix(&self.grid_root)
            .ok()
            .and_then(|relative| {
                let mut parts = relative.components();
                match (parts.next()?, parts.next()?, parts.next()) {
                    (Component::Normal(group), Component::Normal(file), None) => {
                        grid_index_components(group.to_str()?, file.to_str()?)
                    }
                    _ => None,
                }
            });
        self.witness.observe_index(slot, logical_len);
    }

    pub(super) fn record_input_errors(&mut self, count: usize) {
        self.witness.record_input_errors(count);
    }

    fn finish(self, end: End) -> Receipt {
        self.witness.finish(end)
    }
}

#[test]
fn accepted_walk_rows_reuse_the_grid_witness_without_io() {
    use crate::{scoped_path_witness::EXPECTED, WalkStats};

    let root = PathBuf::from("mock-volume-a").join("owned-grid");
    let replay = |wrong_root: bool, input_error: bool| {
        let mut stats = WalkStats {
            walk_path_witness: Some(Probe::new(root.clone())),
            ..WalkStats::default()
        };
        let other = PathBuf::from("mock-volume-b").join("owned-grid");
        for slot in 0..EXPECTED {
            let base = if wrong_root && slot == 500 {
                &other
            } else {
                &root
            };
            let accepted = base
                .join(format!("g{:03}", slot / 100))
                .join(format!("item-{:03}.bin", slot % 100));
            stats.witnessed_accepted_file(&accepted, 1024);
        }
        if input_error {
            stats.witnessed_input_errors(1);
        }
        stats
            .walk_path_witness
            .take()
            .unwrap()
            .finish(End::Exhausted)
    };

    let good = replay(false, false);
    assert_eq!(good.matched, 50_000);
    assert!(good.verified());
    let misplaced = replay(true, false);
    assert_eq!((misplaced.missing, misplaced.unexpected), (1, 1));
    assert!(!misplaced.verified());
    let errored = replay(false, true);
    assert_eq!((errored.missing, errored.input_errors), (0, 1));
    assert!(!errored.verified());
}
