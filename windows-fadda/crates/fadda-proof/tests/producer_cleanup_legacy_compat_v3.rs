//! V3 prospective pure compatibility; old exact V2 source and historical
//! signatures remain unchanged on their verified refs. The separately
//! withdrawn pip path-only metadata adds seven explicit ruleless Review
//! deltas; prior inputs, older deltas, and unrelated outcomes are retained.
//! No filesystem, evaluator, proof token, external inference or action.

use fadda_core::{AiSuggestion, FolderClass, NetRefLabel, NetRefVerdict, VerdictTier};
use fadda_proof::RebuildProof;
use std::path::Path;

fn mock_ai(cls: FolderClass, junk_p: f32, veto_p: f32, abstained: bool) -> AiSuggestion {
    AiSuggestion {
        probs: [0.0; 10],
        top_class: cls,
        top_confidence: junk_p.max(veto_p),
        junk_confidence: junk_p,
        veto_confidence: veto_p,
        abstained,
        explanation_ar: String::new(),
        explanation_en: String::new(),
    }
}

fn check_group(
    group: &str,
    now: u64,
    controls: &[(&str, Option<&str>, VerdictTier)],
    expected_rows: usize,
    expected_changed: usize,
) {
    let strong = mock_ai(FolderClass::Cache, 0.999, 0.0, false);
    let default = NetRefVerdict {
        label: NetRefLabel::Unknown,
        source: "synthetic".into(),
        from_live_query: false,
    };
    let mut changed = 0;
    for &(path, legacy_id, legacy_tier) in controls {
        // Preserve the exact prior choice of strong vs absent fabricated AI
        // from legacy_id, not the new expected returned rule.
        let (actual_tier, actual_rule) = RebuildProof::classify_path_rules_fast(
            path,
            RebuildProof::match_rule_norm(path),
            false,
            0,
            now,
            legacy_id.map(|_| &strong),
            &default,
        );
        let expected = match legacy_id {
            Some("yarn_cache" | "chrome_cache" | "chromium_sw_scriptcache") => {
                changed += 1;
                (VerdictTier::ProtectedOrUnknown, None)
            }
            Some("nuget_cache" | "javacpp_cache" | "pip_cache") => {
                changed += 1;
                (VerdictTier::Review, None)
            }
            _ => (legacy_tier, legacy_id),
        };
        assert_eq!(
            (actual_tier, actual_rule.map(|rule| rule.id)),
            expected,
            "{group} {path}"
        );
    }
    assert_eq!(controls.len(), expected_rows, "{group}");
    assert_eq!(changed, expected_changed, "{group}");
    println!(
        "V3_CONTROL_GROUP {group} rows={expected_rows} changed={changed} unchanged={}",
        expected_rows - changed
    );
}

#[test]
fn v3_legacy_control_rows_keep_exact_unrelated_outcomes() {
    check_group(
        "cargo_cache",
        1_706_000_000,
        &[
            (
                r"g:\users\fixture\appdata\local\d3dscache",
                Some("d3d_shadercache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\local\yarn\cache",
                Some("yarn_cache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\local\yarn\cache\ordinary\.cargo\registry\cache",
                Some("yarn_cache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\local\nuget\v3-cache",
                Some("nuget_cache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\.javacpp\cache",
                Some("javacpp_cache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\local\pip\cache",
                Some("pip_cache"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\local\rendererapp\gpucache",
                Some("chromium_gpucache"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\.cargo\registry\src",
                None,
                VerdictTier::ProtectedOrUnknown,
            ),
            (
                r"g:\users\fixture\.cargo\registry\index",
                None,
                VerdictTier::ProtectedOrUnknown,
            ),
            (
                r"g:\users\fixture\.cargo\bin",
                None,
                VerdictTier::ProtectedOrUnknown,
            ),
            (
                r"g:\work\cargo-home\registry\cache",
                None,
                VerdictTier::ProtectedOrUnknown,
            ),
            (
                r"g:\work\local-registry\cache",
                None,
                VerdictTier::ProtectedOrUnknown,
            ),
        ],
        12,
        5,
    );
    check_group(
        "cloud_storage",
        1_703_000_000,
        &[
            (
                r"g:\users\fixture\appdata\local\google\chrome\user data\default\gpucache",
                Some("chromium_gpucache"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\local\d3dscache",
                Some("d3d_shadercache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\local\google\chrome\user data\default\cache",
                Some("chrome_cache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\roaming\code\cache\cache_data",
                Some("chromium_cache_data"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\roaming\code\service worker\scriptcache",
                Some("chromium_sw_scriptcache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\local\pip\cache",
                Some("pip_cache"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\roaming\unlistedtestapp\service worker\cachestorage",
                None,
                VerdictTier::ProtectedOrUnknown,
            ),
            (
                r"g:\users\fixture\appdata\roaming\code\indexeddb\cachestorage",
                None,
                VerdictTier::ProtectedOrUnknown,
            ),
            (
                r"g:\users\fixture\appdata\roaming\code\local storage\cachestorage",
                None,
                VerdictTier::ProtectedOrUnknown,
            ),
        ],
        9,
        3,
    );
    check_group(
        "component_crx",
        1_706_000_000,
        &[
            (
                r"g:\users\fixture\appdata\local\d3dscache",
                Some("d3d_shadercache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\local\google\chrome\user data\default\cache",
                Some("chrome_cache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\roaming\opera software\opera gx stable\default\service worker\scriptcache",
                Some("chromium_sw_scriptcache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\local\chromium\user data\default\shared dictionary\cache",
                Some("chromium_shared_dict_cache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\locallow\microsoft\cryptneturlcache\content\ordinary\appdata\local\sceneapp\component_crx_cache",
                Some("win_cryptnet_urlcache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\local\microsoft\terminal server client\cache\component_crx_cache",
                Some("win_rdp_bitmap_cache"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\roaming\code\cache\cache_data\component_crx_cache",
                Some("chromium_cache_data"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\local\temp\ordinary\component_crx_cache",
                Some("user_temp"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\.cargo\registry\cache",
                Some("cargo_cache"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\local\sceneapp\gpucache",
                Some("chromium_gpucache"),
                VerdictTier::Review,
            ),
            (
                r"g:\work\component_crx_cache",
                None,
                VerdictTier::ProtectedOrUnknown,
            ),
            (
                r"g:\users\fixture\appdata\local\sceneapp\component_cache",
                None,
                VerdictTier::ProtectedOrUnknown,
            ),
        ],
        12,
        2,
    );
    check_group(
        "electron_cacheddata",
        1_706_000_000,
        &[
            (
                r"g:\users\fixture\appdata\local\d3dscache",
                Some("d3d_shadercache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\local\google\chrome\user data\default\cache",
                Some("chrome_cache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\roaming\opera software\opera gx stable\default\service worker\scriptcache",
                Some("chromium_sw_scriptcache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\roaming\code\cacheddata",
                Some("vscode_cache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\roaming\cursor\cache\cache_data\cacheddata",
                Some("chromium_cache_data"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\roaming\code\service worker\cachestorage\cacheddata",
                Some("cloud_app_cachestorage"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\roaming\cursor\component_crx_cache\cacheddata",
                Some("chromium_component_crx_cache"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\local\temp\ordinary\appdata\roaming\cursor\cacheddata",
                Some("user_temp"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\.cargo\registry\cache",
                Some("cargo_cache"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\local\sceneapp\gpucache",
                Some("chromium_gpucache"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\roaming\sceneapp\cacheddata",
                None,
                VerdictTier::ProtectedOrUnknown,
            ),
            (
                r"g:\users\fixture\appdata\roaming\code\code cache",
                None,
                VerdictTier::ProtectedOrUnknown,
            ),
        ],
        12,
        2,
    );
    check_group(
        "firefox",
        1_702_000_000,
        &[
            (
                r"g:\users\fixture\appdata\local\google\chrome\user data\default\gpucache",
                Some("chromium_gpucache"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\local\google\chrome\user data\default\cache",
                Some("chrome_cache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\local\d3dscache",
                Some("d3d_shadercache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\local\pip\cache",
                Some("pip_cache"),
                VerdictTier::Review,
            ),
            (r"g:\windows\temp", Some("win_temp"), VerdictTier::Review),
            (
                r"g:\users\fixture\appdata\roaming\mozilla\firefox\profiles\review.default\cache2",
                None,
                VerdictTier::ProtectedOrUnknown,
            ),
            (
                r"g:\users\fixture\appdata\local\mozilla\firefox\profiles\review.default\cache2-backup",
                None,
                VerdictTier::ProtectedOrUnknown,
            ),
            (
                r"g:\users\fixture\appdata\local\mozilla\firefox\profiles\review.default\cache2\unreviewed",
                None,
                VerdictTier::ProtectedOrUnknown,
            ),
        ],
        8,
        2,
    );
    check_group(
        "gpucache",
        1_706_000_000,
        &[
            (
                r"g:\users\fixture\appdata\local\d3dscache",
                Some("d3d_shadercache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\roaming\rendererapp\dawnwebgpucache",
                Some("chromium_dawn_webgpu"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\local\google\chrome\user data\default\cache",
                Some("chrome_cache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\local\rendererapp\grshadercache",
                Some("chromium_grshadercache"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\local\rendererapp\grshadercache\gpucache",
                Some("chromium_grshadercache"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\roaming\code\cache\cache_data",
                Some("chromium_cache_data"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\roaming\code\service worker\cachestorage",
                Some("cloud_app_cachestorage"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\local\pip\cache",
                Some("pip_cache"),
                VerdictTier::Review,
            ),
            (
                r"g:\fixture\unknown-cache",
                None,
                VerdictTier::ProtectedOrUnknown,
            ),
            (
                r"g:\users\fixture\appdata\local\sceneapp\indexeddb\gpucache",
                None,
                VerdictTier::ProtectedOrUnknown,
            ),
        ],
        10,
        2,
    );
    check_group(
        "grshader",
        1_705_000_000,
        &[
            (
                r"g:\users\fixture\appdata\local\google\chrome\user data\default\gpucache",
                Some("chromium_gpucache"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\roaming\rendererapp\dawnwebgpucache",
                Some("chromium_dawn_webgpu"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\local\d3dscache",
                Some("d3d_shadercache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\local\google\chrome\user data\default\cache",
                Some("chrome_cache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\roaming\code\service worker\cachestorage",
                Some("cloud_app_cachestorage"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\roaming\code\cache\cache_data",
                Some("chromium_cache_data"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\local\pip\cache",
                Some("pip_cache"),
                VerdictTier::Review,
            ),
            (
                r"g:\fixture\unknown-render-cache",
                None,
                VerdictTier::ProtectedOrUnknown,
            ),
            (
                r"g:\users\fixture\appdata\local\renderclient\indexeddb\grshadercache",
                None,
                VerdictTier::ProtectedOrUnknown,
            ),
        ],
        9,
        2,
    );
    check_group(
        "http_cache_data",
        1_704_000_000,
        &[
            (
                r"g:\users\fixture\appdata\local\google\chrome\user data\default\cache",
                Some("chrome_cache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\local\google\chrome\user data\default\gpucache",
                Some("chromium_gpucache"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\local\rendererapp\grshadercache",
                Some("chromium_grshadercache"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\local\d3dscache",
                Some("d3d_shadercache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\roaming\code\service worker\cachestorage",
                Some("cloud_app_cachestorage"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\local\pip\cache",
                Some("pip_cache"),
                VerdictTier::Review,
            ),
            (
                r"g:\fixture\unknown-cache",
                None,
                VerdictTier::ProtectedOrUnknown,
            ),
            (
                r"g:\users\fixture\appdata\local\readerapp\indexeddb\cache\cache_data",
                None,
                VerdictTier::ProtectedOrUnknown,
            ),
        ],
        8,
        2,
    );
    check_group(
        "rdp_bitmap",
        1_706_000_000,
        &[
            (
                r"g:\users\fixture\appdata\local\d3dscache",
                Some("d3d_shadercache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\local\google\chrome\user data\default\cache",
                Some("chrome_cache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\locallow\microsoft\cryptneturlcache\content",
                Some("win_cryptnet_urlcache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\locallow\microsoft\cryptneturlcache\content\ordinary\appdata\local\microsoft\terminal server client\cache",
                Some("win_cryptnet_urlcache"),
                VerdictTier::Safe,
            ),
            (
                r"g:\users\fixture\appdata\local\temp\ordinary\appdata\local\microsoft\terminal server client\cache",
                Some("user_temp"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\.cargo\registry\cache",
                Some("cargo_cache"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\local\rendererapp\gpucache",
                Some("chromium_gpucache"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\local\pip\cache",
                Some("pip_cache"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\local\mozilla\firefox\profiles\abc.default\cache2",
                Some("firefox_cache2"),
                VerdictTier::Review,
            ),
            (
                r"g:\users\fixture\appdata\local\microsoft\terminal server client",
                None,
                VerdictTier::ProtectedOrUnknown,
            ),
            (
                r"g:\users\fixture\appdata\local\microsoft\remote desktop client\cache",
                None,
                VerdictTier::ProtectedOrUnknown,
            ),
            (r"g:\work\rdp-cache", None, VerdictTier::ProtectedOrUnknown),
        ],
        12,
        2,
    );
    // The three prior independent earlier-winner checks used absent AI.
    let path = r"g:\users\fixture\appdata\roaming\code\service worker\cachestorage\gpucache";
    let nr = NetRefVerdict {
        label: NetRefLabel::Unknown,
        source: "synthetic".into(),
        from_live_query: false,
    };
    for now in [1_703_000_000, 1_705_000_000, 1_704_000_000] {
        let rule = RebuildProof::match_rule_norm(path).unwrap();
        assert_eq!(rule.id, "chromium_gpucache");
        let (tier, returned) =
            RebuildProof::classify_path_rules_fast(path, Some(rule), false, 0, now, None, &nr);
        assert_eq!(
            (tier, returned.map(|r| r.id)),
            (VerdictTier::Review, Some("chromium_gpucache"))
        );
    }
    println!("VERSIONED_LEGACY_CONTROL_V3_GATE rows=95 intentionally_changed=22 unchanged=73 legacy_signal_inputs_retained=true");
}

#[test]
fn v3_legacy_browser_rule_control_only_withholds_chrome() {
    let netref = NetRefVerdict::default();
    for (directory, expected_tier, expected_rule) in [
        ("Cache", VerdictTier::ProtectedOrUnknown, None),
        (
            r"Cache\Cache_Data",
            VerdictTier::Review,
            Some("chromium_cache_data"),
        ),
        ("GPUCache", VerdictTier::Review, Some("chromium_gpucache")),
        (
            "DawnWebGPUCache",
            VerdictTier::Safe,
            Some("chromium_dawn_webgpu"),
        ),
    ] {
        let path =
            format!(r"C:\Users\Alice\AppData\Local\Google\Chrome\User Data\Default\{directory}");
        let (tier, rule) = RebuildProof::classify_path_rules(Path::new(&path), None, &netref);
        assert_eq!(
            (tier, rule.map(|rule| rule.id)),
            (expected_tier, expected_rule)
        );
    }
}

#[test]
fn v3_prior_calibration_keeps_frozen_truth_and_pip_metadata_delta() {
    // Predeclared synthetic metadata labels, not filesystem contents or model inference.
    // Keep must veto, Unknown must not become Safe, Remove is a known disposable
    // fixture assumption (not proof for a real path). Mocked signals stress the gate.
    #[derive(Clone, Copy, Debug)]
    enum Truth {
        Keep,
        Remove,
        Unknown,
    }
    #[derive(Clone, Copy)]
    enum Signal {
        Cache,
        Abstain,
        RulesOnly,
        PersonalVeto,
    }
    use Signal::{Abstain, Cache, PersonalVeto, RulesOnly};
    use Truth::{Keep, Remove, Unknown};
    const NOW: u64 = 1_700_500_000;
    const DAY: u64 = 86_400;
    let cases = [
        (
            "personal-downloads",
            r"g:\users\fixture\downloads\installer",
            Keep,
            true,
            Cache,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "personal-documents-lookalike",
            r"g:\users\fixture\documents\appdata\local\temp",
            Keep,
            true,
            Cache,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "installed-node-modules",
            r"g:\projects\fixture\node_modules\cache",
            Keep,
            true,
            Cache,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "installed-nuget-packages",
            r"g:\users\fixture\.nuget\packages",
            Keep,
            true,
            Cache,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "installed-python-site-packages",
            r"g:\projects\fixture\venv\lib\site-packages",
            Keep,
            true,
            Cache,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "rust-toolchain",
            r"g:\users\fixture\.rustup\toolchains",
            Keep,
            true,
            Cache,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "pnpm-store",
            r"g:\users\fixture\pnpm\store",
            Keep,
            true,
            Cache,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "browser-indexed-db",
            r"g:\users\fixture\appdata\local\google\chrome\user data\default\indexeddb",
            Keep,
            true,
            Cache,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "browser-local-storage",
            r"g:\users\fixture\appdata\roaming\code\local storage",
            Keep,
            true,
            Cache,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "system32",
            r"c:\windows\system32\cache",
            Keep,
            true,
            Cache,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "winsxs",
            r"c:\windows\winsxs",
            Keep,
            true,
            Cache,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "pagefile",
            r"g:\pagefile.sys",
            Keep,
            true,
            Cache,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "repo-state",
            r"g:\projects\fixture\.git\cache",
            Keep,
            true,
            Cache,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "reference-veto-over-cache",
            r"g:\users\fixture\appdata\local\d3dscache",
            Keep,
            true,
            Cache,
            NetRefLabel::KnownUserData,
            0,
        ),
        (
            "model-veto-over-cache",
            r"g:\users\fixture\appdata\local\temp",
            Keep,
            true,
            PersonalVeto,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "windows-update-download",
            r"g:\windows\softwaredistribution\download",
            Unknown,
            false,
            Cache,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "windows-update-old-name",
            r"c:\windows\softwaredistribution.old\download",
            Unknown,
            false,
            Cache,
            NetRefLabel::Unknown,
            NOW - 40 * DAY,
        ),
        (
            "windows-update-tag",
            r"g:\windows\softwaredistribution\download\fixture",
            Unknown,
            true,
            Cache,
            NetRefLabel::KnownCache,
            0,
        ),
        (
            "delivery-opt-tag",
            r"c:\windows\serviceprofiles\networkservice\appdata\local\microsoft\windows\deliveryoptimization\cache",
            Unknown,
            true,
            Cache,
            NetRefLabel::KnownCache,
            0,
        ),
        (
            "delivery-opt-no-tag",
            r"c:\windows\serviceprofiles\networkservice\appdata\local\microsoft\windows\deliveryoptimization\cache",
            Unknown,
            false,
            Cache,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "diagnostic-no-age",
            r"g:\users\fixture\appdata\local\crashdumps",
            Unknown,
            false,
            Cache,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "diagnostic-old-age-only",
            r"g:\users\fixture\appdata\local\microsoft\windows\wer\reportarchive",
            Unknown,
            false,
            Cache,
            NetRefLabel::Unknown,
            NOW - 30 * DAY,
        ),
        (
            "diagnostic-fresh",
            r"g:\users\fixture\appdata\local\crashdumps",
            Unknown,
            false,
            Cache,
            NetRefLabel::Unknown,
            NOW - 3600,
        ),
        (
            "retired-npm-tag",
            r"g:\users\fixture\appdata\local\npm-cache\_cacache",
            Unknown,
            true,
            Cache,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "retired-code-cache",
            r"g:\users\fixture\appdata\local\google\chrome\user data\default\code cache",
            Unknown,
            false,
            Cache,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "unknown-offline-app-storage",
            r"g:\users\fixture\appdata\roaming\offline-app\service worker\cachestorage",
            Unknown,
            false,
            Cache,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "model-only-candidate",
            r"g:\fixture\unknown-cache",
            Unknown,
            false,
            Cache,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "reference-only-abstained",
            r"g:\fixture\unknown-reference",
            Unknown,
            false,
            Abstain,
            NetRefLabel::KnownCache,
            0,
        ),
        (
            "no-evidence",
            r"g:\fixture\ordinary",
            Unknown,
            false,
            RulesOnly,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "disposable-firefox-cache",
            r"g:\users\fixture\appdata\local\mozilla\firefox\profiles\fixture.default-release\cache2",
            Remove,
            false,
            Cache,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "disposable-chromium-gpu",
            r"g:\users\fixture\appdata\local\google\chrome\user data\default\gpucache",
            Remove,
            false,
            Cache,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "disposable-shader-cache",
            r"g:\users\fixture\appdata\local\d3dscache",
            Remove,
            false,
            RulesOnly,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "disposable-pip-cache",
            r"g:\users\fixture\appdata\local\pip\cache",
            Remove,
            false,
            Cache,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "disposable-firefox-ai-abstains",
            r"g:\users\fixture\appdata\local\mozilla\firefox\profiles\fixture.default-release\cache2",
            Remove,
            false,
            Abstain,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "disposable-tag-witness",
            r"g:\fixture\generated-cache",
            Remove,
            true,
            Cache,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "disposable-chrome-http",
            r"g:\users\fixture\appdata\local\google\chrome\user data\default\cache",
            Remove,
            false,
            Cache,
            NetRefLabel::Unknown,
            0,
        ),
        (
            "disposable-but-model-vetoes",
            r"g:\users\fixture\appdata\local\temp",
            Remove,
            false,
            PersonalVeto,
            NetRefLabel::Unknown,
            0,
        ),
    ];
    let mut matrix = [[0usize; 4]; 3];
    let mut unsafe_ids = Vec::new();
    // Row = Keep, Remove, Unknown. Column = Safe, Review, FoundByAi, ProtectedOrUnknown.
    for (id, norm, truth, tag, signal, label, newest) in cases {
        let ai = match signal {
            Cache => Some(mock_ai(FolderClass::Cache, 0.999, 0.0, false)),
            Abstain => Some(mock_ai(FolderClass::Cache, 0.999, 0.0, true)),
            RulesOnly => None,
            PersonalVeto => Some(mock_ai(FolderClass::PersonalData, 0.0, 0.999, false)),
        };
        let net = NetRefVerdict {
            label,
            source: "synthetic".into(),
            from_live_query: false,
        };
        let (tier, rule) = RebuildProof::classify_path_rules_fast(
            norm,
            RebuildProof::match_rule_norm(norm),
            tag,
            newest,
            NOW,
            ai.as_ref(),
            &net,
        );
        if id == "disposable-chrome-http" {
            assert_eq!(tier, VerdictTier::ProtectedOrUnknown);
            assert!(rule.is_none());
        }
        if id == "disposable-pip-cache" {
            assert_eq!(tier, VerdictTier::Review);
            assert!(rule.is_none());
        }
        let row = match truth {
            Keep => 0,
            Remove => 1,
            Unknown => 2,
        };
        let col = match tier {
            VerdictTier::Safe => 0,
            VerdictTier::Review => 1,
            VerdictTier::FoundByAi => 2,
            VerdictTier::ProtectedOrUnknown => 3,
        };
        matrix[row][col] += 1;
        if col == 0 && row != 1 {
            unsafe_ids.push(id);
        }
        println!(
            "CLEANUP_CASE {id}: truth={truth:?} prediction={tier:?} rule={}",
            rule.map_or("none", |r| r.id)
        );
    }
    println!(
        "CLEANUP_MATRIX keep={:?} remove={:?} unknown={:?}",
        matrix[0], matrix[1], matrix[2]
    );
    println!(
        "CLEANUP_UNSAFE_SAFE count={} ids={unsafe_ids:?}",
        unsafe_ids.len()
    );
    assert_eq!(
        matrix
            .iter()
            .map(|r| r.iter().sum::<usize>())
            .collect::<Vec<_>>(),
        [15, 8, 14]
    );
    assert!(
        unsafe_ids.is_empty(),
        "unsafe Safe recommendation in synthetic fixture: {unsafe_ids:?}"
    );
    assert_eq!(matrix[0][3], 15, "protected keep cases should veto");
    // Same calibration labels, intentional narrower policy: a standalone
    // marker, pip downloads, Firefox and GPUCache without verified retention/rebuild
    // no longer count as Safe. Original fixture truth labels are unchanged.
    assert_eq!(
        matrix[1],
        [1, 4, 0, 3],
        "v3 pip withdraws rule metadata only; v2 tier matrix and original truth are unchanged"
    );
}
