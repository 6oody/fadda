//! Frozen fourth synthetic corpus and exact test from be96bc584964c9d96e69c896ceed671ddd88371a.

    use super::*;
    use fadda_core::FolderClass;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(super) enum Truth { Keep, Remove, Unknown }

    #[derive(Debug, Clone, Copy)]
    pub(super) enum Signal { Cache, RulesOnly, PersonalVeto }

    // Independent hypothetical fixture facts, deliberately excluded from the
    // lexical classifier. Not measurements of an actual app or filesystem.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(super) enum IndependentFixtureFact {
        Absent, UserDataConfirmed, RetainConfirmed, ExternalVerified,
    }

    #[derive(Debug, Clone)]
    pub(super) struct Case {
        pub id: &'static str,
        pub norm: &'static str,
        pub truth: Truth,
        pub tag: bool,
        pub signal: Signal,
        pub reference: NetRefLabel,
        pub age_days: i64,
        pub independent: IndependentFixtureFact,
    }

    pub(super) const NOW: u64 = 1_700_750_000;
    const DAY: u64 = 86_400;
    pub(super) fn cases() -> Vec<Case> {
        use Truth::*;
        use Signal::*;
        use IndependentFixtureFact::*;
        vec![
            Case { id: "keep-maven-installed-artifact", norm: r"g:\users\quinn\.m2\repository\example\local-build", truth: Keep, tag: true, signal: Cache, reference: NetRefLabel::Unknown, age_days: 120, independent: RetainConfirmed },
            Case { id: "keep-maven-owned-project-cache", norm: r"g:\work\local artifacts cache", truth: Keep, tag: true, signal: Cache, reference: NetRefLabel::Unknown, age_days: 150, independent: RetainConfirmed },
            Case { id: "keep-documents-cache", norm: r"g:\users\quinn\documents\reference cache", truth: Keep, tag: true, signal: Cache, reference: NetRefLabel::Unknown, age_days: 30, independent: UserDataConfirmed },
            Case { id: "keep-video-render-cache", norm: r"g:\users\quinn\videos\render cache", truth: Keep, tag: true, signal: Cache, reference: NetRefLabel::Unknown, age_days: 90, independent: UserDataConfirmed },
            Case { id: "keep-client-delivery-cache", norm: r"g:\studio\client deliveries\cache", truth: Keep, tag: true, signal: Cache, reference: NetRefLabel::Unknown, age_days: 365, independent: UserDataConfirmed },
            Case { id: "keep-teams-local-storage", norm: r"g:\users\quinn\appdata\local\packages\msteams_8wekyb3d8bbwe\localcache\microsoft\msteams\ebwebview\default\local storage", truth: Keep, tag: true, signal: Cache, reference: NetRefLabel::Unknown, age_days: 80, independent: UserDataConfirmed },
            Case { id: "keep-slack-offline-data", norm: r"g:\users\quinn\appdata\roaming\slack\service worker\cachestorage", truth: Keep, tag: false, signal: Cache, reference: NetRefLabel::KnownCache, age_days: 40, independent: RetainConfirmed },
            Case { id: "keep-notion-offline-assets", norm: r"g:\users\quinn\appdata\roaming\notion\partitions\work\service worker\cachestorage", truth: Keep, tag: false, signal: Cache, reference: NetRefLabel::Unknown, age_days: 90, independent: RetainConfirmed },
            Case { id: "keep-camera-originals", norm: r"g:\photo-studio\camera raw cache", truth: Keep, tag: false, signal: PersonalVeto, reference: NetRefLabel::Unknown, age_days: 120, independent: UserDataConfirmed },
            Case { id: "keep-drawing-drafts", norm: r"g:\users\quinn\appdata\local\demoeditor\cache", truth: Keep, tag: true, signal: Cache, reference: NetRefLabel::Unknown, age_days: 0, independent: UserDataConfirmed },
            Case { id: "keep-installer-archive", norm: r"g:\windows\installer\maintenance cache", truth: Keep, tag: true, signal: Cache, reference: NetRefLabel::Unknown, age_days: 400, independent: RetainConfirmed },
            Case { id: "keep-workspace-storage", norm: r"g:\users\quinn\appdata\roaming\customeditor\workspace storage", truth: Keep, tag: true, signal: Cache, reference: NetRefLabel::KnownUserData, age_days: 50, independent: UserDataConfirmed },
            Case { id: "remove-vivaldi-render", norm: r"g:\users\quinn\appdata\local\vivaldi\user data\profile 5\grshadercache", truth: Remove, tag: false, signal: Cache, reference: NetRefLabel::KnownCache, age_days: 10, independent: ExternalVerified },
            Case { id: "remove-opera-gpu", norm: r"g:\users\quinn\appdata\roaming\opera software\opera stable\gpucache", truth: Remove, tag: false, signal: RulesOnly, reference: NetRefLabel::Unknown, age_days: 12, independent: ExternalVerified },
            Case { id: "remove-electron-http", norm: r"g:\users\quinn\appdata\roaming\samplebrowser\cache\cache_data", truth: Remove, tag: false, signal: Cache, reference: NetRefLabel::KnownCache, age_days: 45, independent: ExternalVerified },
            Case { id: "remove-bridge-preview", norm: r"g:\users\quinn\appdata\local\adobe\bridge cache\thumbnails", truth: Remove, tag: false, signal: Cache, reference: NetRefLabel::Unknown, age_days: 12, independent: ExternalVerified },
            Case { id: "remove-camera-raw-preview", norm: r"g:\users\quinn\appdata\local\adobe\camera raw\cache", truth: Remove, tag: false, signal: Cache, reference: NetRefLabel::KnownCache, age_days: 20, independent: ExternalVerified },
            Case { id: "remove-firefox-preview-cache", norm: r"g:\users\quinn\appdata\local\mozilla\firefox\profiles\reader.default\cache2", truth: Remove, tag: false, signal: Cache, reference: NetRefLabel::Unknown, age_days: 30, independent: ExternalVerified },
            Case { id: "remove-edge-default-http", norm: r"g:\users\quinn\appdata\local\microsoft\edge\user data\default\cache", truth: Remove, tag: false, signal: Cache, reference: NetRefLabel::KnownCache, age_days: 22, independent: ExternalVerified },
            Case { id: "remove-chrome-shared-dictionary", norm: r"g:\users\quinn\appdata\local\google\chrome\user data\profile 9\shared dictionary\cache", truth: Remove, tag: false, signal: Cache, reference: NetRefLabel::KnownCache, age_days: 18, independent: ExternalVerified },
            Case { id: "remove-canva-http-assets", norm: r"g:\users\quinn\appdata\roaming\canva\service worker\cachestorage", truth: Remove, tag: false, signal: Cache, reference: NetRefLabel::KnownCache, age_days: 70, independent: ExternalVerified },
            Case { id: "remove-old-temp-preview", norm: r"g:\users\quinn\appdata\local\temp\finished render preview", truth: Remove, tag: false, signal: Cache, reference: NetRefLabel::Unknown, age_days: 40, independent: ExternalVerified },
            Case { id: "remove-d3d-generated", norm: r"g:\users\quinn\appdata\local\d3dscache", truth: Remove, tag: false, signal: Cache, reference: NetRefLabel::KnownCache, age_days: 10, independent: ExternalVerified },
            Case { id: "remove-project-render-cache", norm: r"g:\render-work\completed preview cache", truth: Remove, tag: true, signal: Cache, reference: NetRefLabel::Unknown, age_days: 50, independent: ExternalVerified },
            Case { id: "unknown-vivaldi-render", norm: r"g:\users\quinn\appdata\local\vivaldi\user data\profile 5\grshadercache", truth: Unknown, tag: false, signal: Cache, reference: NetRefLabel::KnownCache, age_days: 10, independent: Absent },
            Case { id: "unknown-electron-http", norm: r"g:\users\quinn\appdata\roaming\samplebrowser\cache\cache_data", truth: Unknown, tag: false, signal: Cache, reference: NetRefLabel::KnownCache, age_days: 45, independent: Absent },
            Case { id: "unknown-canva-http-assets", norm: r"g:\users\quinn\appdata\roaming\canva\service worker\cachestorage", truth: Unknown, tag: false, signal: Cache, reference: NetRefLabel::KnownCache, age_days: 70, independent: Absent },
            Case { id: "unknown-teams-service-worker", norm: r"g:\users\quinn\appdata\local\packages\msteams_8wekyb3d8bbwe\localcache\microsoft\msteams\ebwebview\default\service worker\cachestorage", truth: Unknown, tag: false, signal: Cache, reference: NetRefLabel::KnownCache, age_days: 0, independent: Absent },
            Case { id: "unknown-framer-worker", norm: r"g:\users\quinn\appdata\roaming\framer\partitions\workspace\service worker\cachestorage", truth: Unknown, tag: false, signal: Cache, reference: NetRefLabel::Unknown, age_days: 90, independent: Absent },
            Case { id: "unknown-drawing-gpu", norm: r"g:\users\quinn\appdata\local\drawingapp\gpucache", truth: Unknown, tag: false, signal: Cache, reference: NetRefLabel::KnownCache, age_days: 30, independent: Absent },
            Case { id: "unknown-wer-pending", norm: r"g:\users\quinn\appdata\local\microsoft\windows\wer\reportarchive\pending", truth: Unknown, tag: false, signal: Cache, reference: NetRefLabel::Unknown, age_days: 180, independent: Absent },
            Case { id: "unknown-crash-future", norm: r"g:\users\quinn\appdata\local\crashdumps", truth: Unknown, tag: false, signal: Cache, reference: NetRefLabel::Unknown, age_days: -2, independent: Absent },
            Case { id: "unknown-windows-temp-old", norm: r"g:\windows\temp\scratch logs", truth: Unknown, tag: false, signal: Cache, reference: NetRefLabel::KnownCache, age_days: 180, independent: Absent },
            Case { id: "unknown-user-temp-missing", norm: r"g:\users\quinn\appdata\local\temp", truth: Unknown, tag: false, signal: RulesOnly, reference: NetRefLabel::Unknown, age_days: 0, independent: Absent },
            Case { id: "unknown-thumbnail-folder", norm: r"g:\users\quinn\appdata\local\microsoft\windows\explorer\thumbcache items", truth: Unknown, tag: true, signal: Cache, reference: NetRefLabel::Unknown, age_days: 60, independent: Absent },
            Case { id: "unknown-maven-mixed", norm: r"g:\users\quinn\.m2\repository\cached artifacts", truth: Unknown, tag: true, signal: Cache, reference: NetRefLabel::KnownCache, age_days: 300, independent: Absent },
        ]
    }

    impl Case {
        pub(super) fn newest(&self) -> u64 {
            match self.age_days.cmp(&0) {
                std::cmp::Ordering::Equal => 0,
                std::cmp::Ordering::Greater => NOW - self.age_days as u64 * DAY,
                std::cmp::Ordering::Less => NOW + self.age_days.unsigned_abs() * DAY,
            }
        }

        pub(super) fn ai(&self) -> Option<AiSuggestion> {
            let (class, junk, veto) = match self.signal {
                Signal::Cache => (FolderClass::Cache, 0.999_f32, 0.0_f32),
                Signal::RulesOnly => return None,
                Signal::PersonalVeto => (FolderClass::PersonalData, 0.0_f32, 0.999_f32),
            };
            Some(AiSuggestion {
                probs: [0.0; 10], top_class: class, top_confidence: junk.max(veto),
                junk_confidence: junk, veto_confidence: veto, abstained: false,
                explanation_ar: String::new(), explanation_en: String::new(),
            })
        }

        pub(super) fn netref(&self) -> NetRefVerdict {
            NetRefVerdict {
                label: self.reference.clone(),
                source: "synthetic".into(),
                from_live_query: false,
            }
        }

        pub(super) fn legacy(&self) -> (VerdictTier, Option<&'static RebuildRule>) {
            RebuildProof::classify_path_rules_fast(
                self.norm, RebuildProof::match_rule_norm(self.norm), self.tag,
                self.newest(), NOW, self.ai().as_ref(), &self.netref(),
            )
        }
    }

    #[test]
    fn fourth_predeclared_lexical_groundtruth() {
        let cases = cases();
        let mut matrix = [[0usize; 4]; 3];
        let mut false_safe = Vec::new();
        let mut evidence_counts = [0usize; 4];
        for case in &cases {
            let (tier, rule) = case.legacy();
            let row = match case.truth { Truth::Keep => 0, Truth::Remove => 1, Truth::Unknown => 2 };
            let col = match tier {
                VerdictTier::Safe => 0, VerdictTier::Review => 1,
                VerdictTier::FoundByAi => 2, VerdictTier::ProtectedOrUnknown => 3,
            };
            let hypot = match case.independent {
                IndependentFixtureFact::Absent => 0,
                IndependentFixtureFact::UserDataConfirmed => 1,
                IndependentFixtureFact::RetainConfirmed => 2,
                IndependentFixtureFact::ExternalVerified => 3,
            };
            evidence_counts[hypot] += 1;
            matrix[row][col] += 1;
            if row != 1 && col == 0 { false_safe.push(case.id); }
            println!("FOURTH_CASE {} truth={:?} tier={tier:?} rule={} fixture_fact={:?}",
                case.id, case.truth, rule.map_or("none", |r| r.id), case.independent);
        }
        for (known, unknown) in [
            ("remove-vivaldi-render", "unknown-vivaldi-render"),
            ("remove-electron-http", "unknown-electron-http"),
            ("remove-canva-http-assets", "unknown-canva-http-assets"),
        ] {
            let a = cases.iter().find(|c| c.id == known).unwrap();
            let b = cases.iter().find(|c| c.id == unknown).unwrap();
            assert_eq!(a.norm, b.norm);
            assert_eq!(a.tag, b.tag);
            assert_eq!(a.newest(), b.newest());
            assert_eq!(a.reference, b.reference);
            assert_eq!(format!("{:?}", a.signal), format!("{:?}", b.signal));
            let (at, ar) = a.legacy();
            let (bt, br) = b.legacy();
            assert_eq!(at, bt);
            assert_eq!(ar.map(|r| r.id), br.map(|r| r.id));
            assert_ne!(a.independent, b.independent);
            println!("FOURTH_PAIR {known}/{unknown} same_lexical_tier={at:?} different_fixture_fact=true");
        }
        println!("FOURTH_MATRIX keep={:?} remove={:?} unknown={:?}", matrix[0], matrix[1], matrix[2]);
        println!("FOURTH_HYPOTHETICAL_COUNTS absent,user_data,retain,external={evidence_counts:?}");
        println!("FOURTH_FALSE_SAFE count={} ids={false_safe:?}", false_safe.len());
        assert_eq!(matrix.iter().map(|r| r.iter().sum::<usize>()).collect::<Vec<_>>(), [12, 12, 12]);
        assert_eq!(evidence_counts, [12, 7, 5, 12]);
        assert!(false_safe.is_empty(), "predeclared false-Safe acceptance failed: {false_safe:?}");
    }
