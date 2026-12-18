# Decide when estimated reclaim can be shown

- Type: research
- Depends on: Trustworthy cleanup recommendations
- State: open

## Question and evidence required

Is indexed allocation enough, or should verified selected objects get a bounded metadata probe? Compare against ordinary, sparse, compressed, alternate-stream and hardlink fixtures; union ancestor/child selections. Record same-volume vs cross-volume quarantine and signed observed free-space changes. With partial or unsupported data, show logical size and withhold the forecast. Do not add per-file opens to the scan hot path by default.
