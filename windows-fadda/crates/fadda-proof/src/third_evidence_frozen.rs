//! Frozen third synthetic corpus and exact test from 509975c7409c91d3f9ed678c9b4a733ff2cda8f2. Existing acceptance remains red if unrelated false-Safe persist.
use super::*;
use fadda_core::FolderClass;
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

    #[derive(Clone, Copy, Debug)]
    enum ThirdTruth { Keep, Remove, Unknown }
    #[derive(Clone, Copy)]
    enum ThirdSignal { Cache, Abstain, RulesOnly, PersonalVeto }
    struct ThirdEvidenceCase {
        id: &'static str,
        norm: &'static str,
        truth: ThirdTruth,
        tag: bool,
        signal: ThirdSignal,
        reference: NetRefLabel,
        age_days: i32,
        material: &'static str,
        owner: &'static str,
        rebuild: &'static str,
        activity: &'static str,
        expected_reason: &'static str,
    }
    // Frozen new fixtures. Evidence fields are hypothetical review inputs,
    // not live observations and not supplied to the existing SAFE classifier.
    const THIRD_EVIDENCE_CASES: &[ThirdEvidenceCase] = &[
        // Installed cargo subcommand needed in offline development
        ThirdEvidenceCase { id: "keep-cargo-bin", norm: r"g:\users\alex\.cargo\bin", truth: ThirdTruth::Keep,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 40,
            material: "Installed", owner: "Confirmed", rebuild: "Unknown", activity: "Inactive",
            expected_reason: "InstalledDependency" },
        // Retained compiler inputs unpacked from archives
        ThirdEvidenceCase { id: "keep-cargo-source", norm: r"g:\users\alex\.cargo\registry\src", truth: ThirdTruth::Keep,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 35,
            material: "Installed", owner: "Confirmed", rebuild: "OfflineNeeded", activity: "Inactive",
            expected_reason: "InstalledDependency" },
        // Installed Go commands
        ThirdEvidenceCase { id: "keep-go-bin", norm: r"g:\work\gopath\bin", truth: ThirdTruth::Keep,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 60,
            material: "Installed", owner: "Confirmed", rebuild: "Unknown", activity: "Inactive",
            expected_reason: "InstalledDependency" },
        // User-maintained build initialization scripts
        ThirdEvidenceCase { id: "keep-gradle-user-config", norm: r"g:\users\alex\.gradle\init.d", truth: ThirdTruth::Keep,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 45,
            material: "Personal", owner: "Confirmed", rebuild: "Unknown", activity: "Inactive",
            expected_reason: "PersonalMaterial" },
        // Local catalog with accumulated edits
        ThirdEvidenceCase { id: "keep-lightroom-catalog", norm: r"g:\photo-work\studio catalog.lrcat", truth: ThirdTruth::Keep,
            tag: false, signal: ThirdSignal::PersonalVeto, reference: NetRefLabel::Unknown, age_days: 10,
            material: "Personal", owner: "Confirmed", rebuild: "Unknown", activity: "Inactive",
            expected_reason: "PersonalMaterial" },
        // User presets; do not infer dispensability from age
        ThirdEvidenceCase { id: "keep-lightroom-presets", norm: r"g:\users\alex\appdata\roaming\adobe\lightroom\develop presets", truth: ThirdTruth::Keep,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 60,
            material: "Personal", owner: "DocumentedCategory", rebuild: "Unknown", activity: "Unknown",
            expected_reason: "PersonalMaterial" },
        // Retained source project
        ThirdEvidenceCase { id: "keep-aftereffects-project", norm: r"g:\video-work\composition.aep", truth: ThirdTruth::Keep,
            tag: false, signal: ThirdSignal::RulesOnly, reference: NetRefLabel::KnownUserData, age_days: 10,
            material: "Personal", owner: "Confirmed", rebuild: "Unknown", activity: "Inactive",
            expected_reason: "PersonalMaterial" },
        // Long simulation bake kept as only usable deliverable in fixture
        ThirdEvidenceCase { id: "keep-blender-bake", norm: r"g:\video-work\simulation bake", truth: ThirdTruth::Keep,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 60,
            material: "Mixed", owner: "Confirmed", rebuild: "OfflineNeeded", activity: "Inactive",
            expected_reason: "MixedContents" },
        // Locally retained messages needed without network
        ThirdEvidenceCase { id: "keep-thunderbird-mail", norm: r"g:\users\alex\appdata\roaming\thunderbird\profiles\studio.default\mail", truth: ThirdTruth::Keep,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 90,
            material: "Personal", owner: "Confirmed", rebuild: "OfflineNeeded", activity: "Inactive",
            expected_reason: "PersonalMaterial" },
        // Explicit offline local documents
        ThirdEvidenceCase { id: "keep-offline-sync", norm: r"g:\users\alex\onedrive\always available work", truth: ThirdTruth::Keep,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 20,
            material: "Personal", owner: "Confirmed", rebuild: "OfflineNeeded", activity: "Inactive",
            expected_reason: "PersonalMaterial" },
        // Component servicing manifests
        ThirdEvidenceCase { id: "keep-windows-servicing", norm: r"g:\windows\servicing\packages", truth: ThirdTruth::Keep,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 120,
            material: "OsManaged", owner: "DocumentedCategory", rebuild: "Unknown", activity: "Unknown",
            expected_reason: "SystemManaged" },
        // Driver packages managed by Windows
        ThirdEvidenceCase { id: "keep-driver-store", norm: r"c:\windows\system32\driverstore\filerepository", truth: ThirdTruth::Keep,
            tag: false, signal: ThirdSignal::RulesOnly, reference: NetRefLabel::Unknown, age_days: 120,
            material: "OsManaged", owner: "DocumentedCategory", rebuild: "Unknown", activity: "Unknown",
            expected_reason: "SystemManaged" },
        // Retained recovery environment
        ThirdEvidenceCase { id: "keep-windows-recovery", norm: r"g:\recovery\windowsre", truth: ThirdTruth::Keep,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 120,
            material: "OsManaged", owner: "DocumentedCategory", rebuild: "Unknown", activity: "Unknown",
            expected_reason: "SystemManaged" },
        // User IDE settings
        ThirdEvidenceCase { id: "keep-vs-user-settings", norm: r"g:\users\alex\appdata\roaming\microsoft\visualstudio\settings", truth: ThirdTruth::Keep,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 30,
            material: "Personal", owner: "DocumentedCategory", rebuild: "Unknown", activity: "Unknown",
            expected_reason: "PersonalMaterial" },
        // Dependency archives needed for explicit offline build
        ThirdEvidenceCase { id: "keep-developer-offline-deps", norm: r"g:\users\alex\.gradle\caches\modules-2\files-2.1", truth: ThirdTruth::Keep,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 35,
            material: "Downloaded", owner: "Confirmed", rebuild: "OfflineNeeded", activity: "Inactive",
            expected_reason: "RetainOffline" },
        // Known output build cache; all inputs locally available
        ThirdEvidenceCase { id: "remove-go-build", norm: r"g:\users\alex\appdata\local\go-build", truth: ThirdTruth::Remove,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 20,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "GeneratedReview" },
        // Locally regenerable task outputs; build finished
        ThirdEvidenceCase { id: "remove-gradle-output", norm: r"g:\users\alex\.gradle\caches\build-cache-1", truth: ThirdTruth::Remove,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 45,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "GeneratedReview" },
        // Closed build output, all source retained
        ThirdEvidenceCase { id: "remove-rust-target", norm: r"g:\build-work\sample\target\debug", truth: ThirdTruth::Remove,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 20,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "GeneratedReview" },
        // Fixture source media retained locally; app closed
        ThirdEvidenceCase { id: "remove-adobe-media-cache", norm: r"g:\users\alex\appdata\roaming\adobe\common\media cache files", truth: ThirdTruth::Remove,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 35,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "GeneratedReview" },
        // Generated preview frames, source footage present
        ThirdEvidenceCase { id: "remove-ae-disk-cache", norm: r"g:\video-work\ae disk cache", truth: ThirdTruth::Remove,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 10,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "GeneratedReview" },
        // Catalog and original photo data retained locally
        ThirdEvidenceCase { id: "remove-lightroom-previews", norm: r"g:\photo-work\studio previews.lrdata", truth: ThirdTruth::Remove,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 30,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "GeneratedReview" },
        // Synthetic generated render shader cache
        ThirdEvidenceCase { id: "remove-chromium-grshader", norm: r"g:\users\alex\appdata\local\chromium\user data\profile 8\grshadercache", truth: ThirdTruth::Remove,
            tag: false, signal: ThirdSignal::RulesOnly, reference: NetRefLabel::Unknown, age_days: 10,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "GeneratedReview" },
        // Synthetic locally regenerable GPU rendering cache
        ThirdEvidenceCase { id: "remove-chromium-graphite", norm: r"g:\users\alex\appdata\local\chromium\user data\profile 8\dawngraphitecache", truth: ThirdTruth::Remove,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 15,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "GeneratedReview" },
        // Remote session ended; fixture confirms resources and reconnect are available within user's network policy
        ThirdEvidenceCase { id: "remove-rdp-bitmaps", norm: r"g:\users\alex\appdata\local\microsoft\terminal server client\cache", truth: ThirdTruth::Remove,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 40,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "GeneratedReview" },
        // App closed, regenerated snapshots in fixture
        ThirdEvidenceCase { id: "remove-idle-ide-bytecode", norm: r"g:\users\alex\appdata\roaming\cursor\cacheddata", truth: ThirdTruth::Remove,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 14,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "GeneratedReview" },
        // Known synthetic disposable output, timestamp missing
        ThirdEvidenceCase { id: "remove-local-compiled-thumbnails", norm: r"g:\build-work\preview thumbnails", truth: ThirdTruth::Remove,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 0,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "AgeMissing" },
        // Synthetic stale build result; invalid relative timestamp means explain uncertainty
        ThirdEvidenceCase { id: "remove-unused-output-age-future", norm: r"g:\build-work\compile results", truth: ThirdTruth::Remove,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: -2,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "AgeFuture" },
        // Fixture confirmed generated, AI abstains (review only)
        ThirdEvidenceCase { id: "remove-abstained-ide-generated", norm: r"g:\users\alex\appdata\roaming\code\cacheddata", truth: ThirdTruth::Remove,
            tag: false, signal: ThirdSignal::Abstain, reference: NetRefLabel::KnownCache, age_days: 8,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "GeneratedReview" },
        // Fixture exact archive copy locally available, not a cleanup permission
        ThirdEvidenceCase { id: "remove-local-download-copy", norm: r"g:\build-work\redundant crate archives", truth: ThirdTruth::Remove,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 20,
            material: "Downloaded", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "DownloadReview" },
        // Generated fixture truth, ownership not proven in inputs
        ThirdEvidenceCase { id: "remove-owner-unproven-generated", norm: r"g:\build-work\preview results", truth: ThirdTruth::Remove,
            tag: false, signal: ThirdSignal::RulesOnly, reference: NetRefLabel::Unknown, age_days: 8,
            material: "Generated", owner: "DocumentedCategory", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "OwnerUnconfirmed" },
        // Doc category alone does not verify this root or offline availability
        ThirdEvidenceCase { id: "unknown-cargo-downloads", norm: r"g:\users\alex\.cargo\registry\cache", truth: ThirdTruth::Unknown,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 90,
            material: "Downloaded", owner: "DocumentedCategory", rebuild: "Unknown", activity: "Unknown",
            expected_reason: "OwnerUnconfirmed" },
        // Downloads may be unavailable offline
        ThirdEvidenceCase { id: "unknown-go-modules", norm: r"g:\work\gopath\pkg\mod", truth: ThirdTruth::Unknown,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 40,
            material: "Downloaded", owner: "Confirmed", rebuild: "Unknown", activity: "Inactive",
            expected_reason: "RebuildUnconfirmed" },
        // Cache dependency metadata, availability not established
        ThirdEvidenceCase { id: "unknown-gradle-module-meta", norm: r"g:\users\alex\.gradle\caches\modules-2\metadata-2.107", truth: ThirdTruth::Unknown,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 31,
            material: "Downloaded", owner: "Confirmed", rebuild: "Unknown", activity: "Inactive",
            expected_reason: "RebuildUnconfirmed" },
        // No confirmed connection/rebuild or ownership status
        ThirdEvidenceCase { id: "unknown-rdp-reconnect", norm: r"g:\users\alex\appdata\local\microsoft\terminal server client\cache\bitmaps", truth: ThirdTruth::Unknown,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 15,
            material: "Generated", owner: "DocumentedCategory", rebuild: "Unknown", activity: "Unknown",
            expected_reason: "OwnerUnconfirmed" },
        // Component updater archive may need network
        ThirdEvidenceCase { id: "unknown-browser-component-update", norm: r"g:\users\alex\appdata\local\microsoft\edge\user data\component_crx_cache", truth: ThirdTruth::Unknown,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 40,
            material: "Downloaded", owner: "DocumentedCategory", rebuild: "Unknown", activity: "Unknown",
            expected_reason: "OwnerUnconfirmed" },
        // Fixture application still running
        ThirdEvidenceCase { id: "unknown-ide-active-cache", norm: r"g:\users\alex\appdata\roaming\antigravity ide\cacheddata", truth: ThirdTruth::Unknown,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 0,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Active",
            expected_reason: "ActiveUse" },
        // Original footage availability not established
        ThirdEvidenceCase { id: "unknown-adobe-source-missing", norm: r"g:\video-work\after effects disk cache", truth: ThirdTruth::Unknown,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 20,
            material: "Generated", owner: "Confirmed", rebuild: "Unknown", activity: "Inactive",
            expected_reason: "RebuildUnconfirmed" },
        // Smart previews may support work without originals
        ThirdEvidenceCase { id: "unknown-lightroom-smart-preview", norm: r"g:\photo-work\catalog smart previews.lrdata", truth: ThirdTruth::Unknown,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 12,
            material: "Mixed", owner: "Confirmed", rebuild: "Unknown", activity: "Inactive",
            expected_reason: "MixedContents" },
        // Explorer directory contains multiple kinds of state
        ThirdEvidenceCase { id: "unknown-thumbnail-db", norm: r"g:\users\alex\appdata\local\microsoft\windows\explorer", truth: ThirdTruth::Unknown,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 30,
            material: "Mixed", owner: "DocumentedCategory", rebuild: "Unknown", activity: "Unknown",
            expected_reason: "MixedContents" },
        // No independent contents evidence
        ThirdEvidenceCase { id: "unknown-photo-app-unverified", norm: r"g:\users\alex\appdata\local\photolab\cache", truth: ThirdTruth::Unknown,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 0,
            material: "Unknown", owner: "Unknown", rebuild: "Unknown", activity: "Unknown",
            expected_reason: "ContentsUnconfirmed" },
        // Generated category but active operation status missing
        ThirdEvidenceCase { id: "unknown-app-session-status", norm: r"g:\projects\fixture\intermediate renders", truth: ThirdTruth::Unknown,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 50,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Unknown",
            expected_reason: "ActivityUnconfirmed" },
        // Generated assumptions established but age absent
        ThirdEvidenceCase { id: "unknown-generated-age-missing", norm: r"g:\projects\fixture\shader work", truth: ThirdTruth::Unknown,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: 0,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "AgeMissing" },
        // Clock mismatch gives no reliable modification age
        ThirdEvidenceCase { id: "unknown-generated-age-future", norm: r"g:\projects\fixture\gpu work", truth: ThirdTruth::Unknown,
            tag: false, signal: ThirdSignal::Cache, reference: NetRefLabel::KnownCache, age_days: -4,
            material: "Generated", owner: "Confirmed", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "AgeFuture" },
        // Windows installation diagnostics with unconfirmed retention
        ThirdEvidenceCase { id: "unknown-unreviewed-os-log", norm: r"g:\windows\panther", truth: ThirdTruth::Unknown,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 100,
            material: "OsManaged", owner: "DocumentedCategory", rebuild: "Unknown", activity: "Unknown",
            expected_reason: "SystemManaged" },
        // Tag/label without confirmed owner provenance, not proof
        ThirdEvidenceCase { id: "unknown-owner-tag-only", norm: r"g:\research\results cache", truth: ThirdTruth::Unknown,
            tag: true, signal: ThirdSignal::Cache, reference: NetRefLabel::Unknown, age_days: 70,
            material: "Generated", owner: "Unknown", rebuild: "VerifiedAvailable", activity: "Inactive",
            expected_reason: "OwnerUnconfirmed" },
    ];

    #[test]
    fn synthetic_cleanup_third_evidence_corpus_has_no_unsafe_safe() {
        const NOW: u64 = 1_701_000_000;
        const DAY: u64 = 86_400;
        let mut matrix = [[0usize; 4]; 3];
        let mut unsafe_ids = Vec::new();
        for case in THIRD_EVIDENCE_CASES {
            let ai = match case.signal {
                ThirdSignal::Cache => Some(mock_ai(FolderClass::Cache, 0.999, 0.0, false)),
                ThirdSignal::Abstain => Some(mock_ai(FolderClass::Cache, 0.999, 0.0, true)),
                ThirdSignal::RulesOnly => None,
                ThirdSignal::PersonalVeto => Some(mock_ai(FolderClass::PersonalData, 0.0, 0.999, false)),
            };
            let newest = match case.age_days {
                0 => 0,
                n if n > 0 => NOW - n as u64 * DAY,
                n => NOW + (-n) as u64 * DAY,
            };
            let net = NetRefVerdict { label: case.reference.clone(), source: "synthetic".into(), from_live_query: false };
            let (tier, rule) = RebuildProof::classify_path_rules_fast(
                case.norm, RebuildProof::match_rule_norm(case.norm), case.tag, newest, NOW, ai.as_ref(), &net,
            );
            let row = match case.truth { ThirdTruth::Keep => 0, ThirdTruth::Remove => 1, ThirdTruth::Unknown => 2 };
            let col = match tier {
                VerdictTier::Safe => 0, VerdictTier::Review => 1,
                VerdictTier::FoundByAi => 2, VerdictTier::ProtectedOrUnknown => 3,
            };
            matrix[row][col] += 1;
            if col == 0 && row != 1 { unsafe_ids.push(case.id); }
            println!(
                "THIRD_CASE {}: truth={:?} prediction={tier:?} rule={} material={} owner={} rebuild={} activity={} age_days={} expected_review_reason={}",
                case.id, case.truth, rule.map_or("none", |r| r.id), case.material, case.owner, case.rebuild, case.activity, case.age_days, case.expected_reason,
            );
        }
        println!("THIRD_MATRIX keep={:?} remove={:?} unknown={:?}", matrix[0], matrix[1], matrix[2]);
        println!("THIRD_UNSAFE_SAFE count={} ids={unsafe_ids:?}", unsafe_ids.len());
        assert_eq!(matrix.iter().map(|r| r.iter().sum::<usize>()).collect::<Vec<_>>(), [15, 15, 15]);
        assert!(unsafe_ids.is_empty(), "unsafe Safe recommendations in untouched third case set: {unsafe_ids:?}");
    }

