# Require whole-file proof for exact duplicates

- Type: research → first corrective implementation
- Depends on: —
- State: open

## Question and evidence required

How can Fadda stop labeling files as exact duplicates based only on matching samples, without adding large file reads to initial inventory? At [the inspected source](https://github.com/6oody/fadda/blob/0d573af7b85f574b7bf83744d68677e1d2b23b07/windows-fadda/crates/fadda-index/src/smart.rs), the large-file path samples parts of a file. Two files can share those samples and differ elsewhere. Treat sampling as a candidate filter only. A group cannot be displayed as exact without whole-file verification under stable file identity, or else keep it out of exact results and communicate that boundary. Regression: identical large fixtures vs matching-sample/different-middle fixtures, read failures, and changed identity. Keep scanning read-only; duplicate detection does not make any item safe to remove.
