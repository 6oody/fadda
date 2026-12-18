# Require full reads of the main data stream for confirmed matches

- Type: research → first corrective implementation
- Depends on: —
- State: open

## Question and evidence required

How can Fadda stop labeling files as exact duplicates based only on matching samples, without adding large file reads to initial inventory? At [the inspected source](https://github.com/6oody/fadda/blob/0d573af7b85f574b7bf83744d68677e1d2b23b07/windows-fadda/crates/fadda-index/src/smart.rs), the large-file path samples parts of a file. Two files can share those samples and differ elsewhere. Treat sampling as a candidate filter only. A confirmed main-data match requires comparing the full default data streams under stable file identities. Sampled matches are not confirmed, and even full default-stream matches are not whole NTFS object equality. Regression: identical large fixtures vs matching-sample/different-middle fixtures, read failures, and changed identity. Keep scanning read-only; duplicate detection does not make any item safe to remove.

## First implementation slice

Confirmed groups now require a full default-data-stream SHA-256 match within the explicit 128 MiB-per-file and 256 MiB cumulative full-read budgets. Large, unreadable and budget-excluded candidates are disclosed instead of implied to be unique. Matches are review-only. Synthetic Linux tests cover identical files, indexed size mismatch, budget exhaustion and two legacy sample collisions with different middle bytes. Windows runtime validation follows on the exact commit. A scalable opt-in lane for verifying the default stream of larger candidates remains open.

## Second implementation slice

Initial inventory is metadata-only for duplicate work. The native result explicitly indicates that content verification was deferred. On Windows, `--verify-duplicates <ABS_FILE> <ABS_FILE> [...]` is the opt-in local-file path with bounded default-stream verification on held read-only handles, no cache or cleanup, and no paths written to output (arguments are identified by position). The native selection-and-verify action remains open. The scan must not gain hidden duplicate reads to make the provisional UI look more complete.

## Native review slice

An independent Windows Cleaner view now asks the user to select explicit local files and then request bounded content comparison. It shares the CLI verifier, labels coverage and rejected inputs, discards results after selection/scan changes, and grants no quarantine authorization. Unit and cross-target checks are separate from an interactive Windows picker test.

## NTFS additional data gate

[Windows documents](https://learn.microsoft.com/en-us/windows/win32/fileio/using-streams) that ordinary file size is for the default stream; NTFS may also store independent named streams. Limit the CLI and native confirmation to the main data and state explicitly that other streams and file metadata were not compared. This does not add extra reads or authority to remove anything. On an owned NTFS fixture, compare two files with matching default streams and different named streams: an observed main-data match is expected; the UI and CLI must not label it whole-file equality. Hosted fixture execution is a separate evidence gate.
