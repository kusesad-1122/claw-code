//! Exact SHA-256 inventory and byte-for-byte verifier for all 58 extracted files.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::templates::ShellPageId;

/// Expected manifest record for a single file inside `codex-frontend-shell/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ShellFileEntry {
    pub path: &'static str,
    pub size: usize,
    pub sha256: &'static str,
}

/// Reference entry for `manifest.json`.
pub const MANIFEST_JSON: ShellFileEntry = ShellFileEntry {
    path: "manifest.json",
    size: 30693,
    sha256: "27257fcc95125dd1d4c1dcbd25d8eda2a438a96ac575a196bbe93f6c1497c508",
};

/// All 11 extracted HTML page templates.
pub const PAGE_ENTRIES: [ShellFileEntry; 11] = [
    ShellFileEntry {
        path: "pages/embedded/codex-sign-in-error.html",
        size: 4213,
        sha256: "cb6ddc8bcc2f832e61652fd5faf98758bab0408750623e57ff2a2b898d9aa5bf",
    },
    ShellFileEntry {
        path: "pages/embedded/embedded-266580266.html",
        size: 123,
        sha256: "5621f859528b7cf6277282a31c92b881633efa279d898ab3b90638b3b49c2c98",
    },
    ShellFileEntry {
        path: "pages/embedded/embedded-269207170.html",
        size: 310,
        sha256: "92f4530ce8aa9d7e5c28f251a33220046b995a69af802cf78215e985e53e9f21",
    },
    ShellFileEntry {
        path: "pages/embedded/embedded-269207744.html",
        size: 384,
        sha256: "d9bb0b3d8a2d7d551f93ca0e649fb4562755fd68e9b60800ccea3388ad8c8875",
    },
    ShellFileEntry {
        path: "pages/embedded/sign-into-codex.html",
        size: 7910,
        sha256: "d8cf1cfeabb7c3f4cd23901c0a262692872082a373f7a7c0c032fd989e8b4366",
    },
    ShellFileEntry {
        path: "pages/embedded/signed-in-to-codex.html",
        size: 8204,
        sha256: "b1b249f96769db4ecb4df68d5d6e1245db2752cfbae7156e26d66e9fb4f2f9ef",
    },
    ShellFileEntry {
        path: "pages/webview/assets/orbit-character-0c00b3b7469cd4fd/dc076f1e58d59c4e/frame.html",
        size: 593,
        sha256: "1c4358077e4fc3632386e352e1c77949ff56510bcaefa15fdb4fe18fa22cd19f",
    },
    ShellFileEntry {
        path: "pages/webview/assets/orbit-character-0c00b3b7469cd4fd/dc076f1e58d59c4e/nux-avatar.html",
        size: 1046,
        sha256: "9c58caa7079e2fc2aa2dea283a4f7ca29c8f483489f5eb77b2bef1809ebf72dc",
    },
    ShellFileEntry {
        path: "pages/webview/detached-window.html",
        size: 3591,
        sha256: "5b8ec5f00e4661aacca4397e746e1f21c8e35d458bae02f0aaa552dae2b6fdc1",
    },
    ShellFileEntry {
        path: "pages/webview/graphics-prewarmer.html",
        size: 2900,
        sha256: "018fdcf8ba9984a62c85134e6f687dec1590060c9d66dcfd12bd930a3e93c9a2",
    },
    ShellFileEntry {
        path: "pages/webview/index.html",
        size: 14713,
        sha256: "e586a326e2b52b9acc2921d13f4db0b106a43a343f7e3649b419f1cc5f671d1f",
    },
];

/// All 46 deduplicated extracted static assets.
pub const ASSET_ENTRIES: [ShellFileEntry; 46] = [
    ShellFileEntry {
        path: "assets/webview/assets/105517.67bef3ef8c.js",
        size: 73510,
        sha256: "ecdb5af95da0d756ddfa2bf9234ff3a9713a7a679b872a9fb8d8c475638d3494",
    },
    ShellFileEntry {
        path: "assets/webview/assets/111588.683f567b62.js",
        size: 5070,
        sha256: "dbc2c1ff8434810d90d00e6d3e3b436ba191a2a899185367c2224bf825339cd4",
    },
    ShellFileEntry {
        path: "assets/webview/assets/158624.0c6b1a38da.js",
        size: 65924,
        sha256: "d820c5ce5580e22e1f720401dbc83cf0fb69ab0f307a42bb252afe97147f7533",
    },
    ShellFileEntry {
        path: "assets/webview/assets/179010.f2a91868ac.js",
        size: 183,
        sha256: "17ba2faaa4b112ee5b62d090e49b4cb342b56b80d73b2d339e16b6a516f1ca8d",
    },
    ShellFileEntry {
        path: "assets/webview/assets/203305.48655869ec.js",
        size: 755,
        sha256: "9e059a06e04ffcaad1f99618974eb12d84e49f2ed07ba5f8849e800f495c0e8c",
    },
    ShellFileEntry {
        path: "assets/webview/assets/279225.13b6cbdbfd.js",
        size: 353,
        sha256: "5a4411d4593d2ee41399829505de29b2e3c1cc81677a17ac98b94b437501009a",
    },
    ShellFileEntry {
        path: "assets/webview/assets/29767.4eb257760a.js",
        size: 6793,
        sha256: "4a699cf0b24cad892e87e4a4f9c6c8486f7659220c9cd275252e687e77831500",
    },
    ShellFileEntry {
        path: "assets/webview/assets/311944.49a4b2a07b.js",
        size: 19066,
        sha256: "c0cd322ad9afdcdeb88d3add160440fae9ad4b710df3e29eb59cf5ef52da9070",
    },
    ShellFileEntry {
        path: "assets/webview/assets/313380.c4e33235ba.js",
        size: 973,
        sha256: "acc459cd73e1b5e9012fd9eea400dc60f748ecca91927cbac2982e7211bd7229",
    },
    ShellFileEntry {
        path: "assets/webview/assets/340765.f03a2a2256.js",
        size: 153,
        sha256: "ef9f914dc38e850698abbda9486e07319e9e3da2f9304a002501d8fec61c780c",
    },
    ShellFileEntry {
        path: "assets/webview/assets/348410.4edb6f9e22.js",
        size: 260414,
        sha256: "7d3cfe3c1b2eda59de610cc22b9031b261da2c72c02138adaa608a59c64bfa72",
    },
    ShellFileEntry {
        path: "assets/webview/assets/357055.81e18e2f01.js",
        size: 19335,
        sha256: "29520a79b1ad9c073675e45b2e7cc6473bf2a0f543f48e83968191911b0b92b9",
    },
    ShellFileEntry {
        path: "assets/webview/assets/375946.c9359374cf.js",
        size: 837,
        sha256: "746435921ca6b79a46e4aa966a56b32cb043fee89618d216f049595716aa8daa",
    },
    ShellFileEntry {
        path: "assets/webview/assets/446058.9c86ee8e7d.js",
        size: 243719,
        sha256: "50b523000b9b8d516b0c18f879867cbf9df833414fda9cdfd92560031d35afb5",
    },
    ShellFileEntry {
        path: "assets/webview/assets/467545.eb50620730.js",
        size: 5448,
        sha256: "14c19fe1219edfdb404f202cdf7b4bda58554fecc90aafd4b72ac1119d2806e2",
    },
    ShellFileEntry {
        path: "assets/webview/assets/523074.b88c658748.js",
        size: 3988,
        sha256: "7017078c9a78dbe3dce514fb60f8d042fe4f4115704705df240696b07118c452",
    },
    ShellFileEntry {
        path: "assets/webview/assets/542424.688a397e46.js",
        size: 210299,
        sha256: "fc9637036db25f1555c177a121d1b9a3da336ad56629b5125d83c152b6fbebe2",
    },
    ShellFileEntry {
        path: "assets/webview/assets/550727.784fc1384c.js",
        size: 379,
        sha256: "4fa6cbcd947f348ce645dc0c1e61cc9d191b0ca96b1f45d836c723f7b5d3bf19",
    },
    ShellFileEntry {
        path: "assets/webview/assets/595101.2901cd94ab.js",
        size: 690,
        sha256: "819f35916f37aa68126dba3e1f8dc80e030fb31872666d9e3c703d56d55e254e",
    },
    ShellFileEntry {
        path: "assets/webview/assets/639359.03a6164522.js",
        size: 65227,
        sha256: "696843536120f7c27d0cf64c6d3bf093868ddb22f1784a1f098260794afe1da8",
    },
    ShellFileEntry {
        path: "assets/webview/assets/662761.e099227582.js",
        size: 9687,
        sha256: "80b1627267c3b79d85f7322c67bbe77ace00b5e37df5fb90cc87ef0a0ce159bb",
    },
    ShellFileEntry {
        path: "assets/webview/assets/687775.1568daad6c.js",
        size: 2868,
        sha256: "45dc2e2ba36c27589d0b5fb55578a1e0fdbc3690c90dce4469d1ce8dd4e30933",
    },
    ShellFileEntry {
        path: "assets/webview/assets/717566.ddae900901.js",
        size: 4355,
        sha256: "7843baca126939bec73496b60877a5b9d27998a95c51c0b2b992cbe002836aff",
    },
    ShellFileEntry {
        path: "assets/webview/assets/724965.2cb39a5541.js",
        size: 990,
        sha256: "391d4a8beb9c86812901486e0d4d648d5ccf766a511e17e6c9843d62bc589203",
    },
    ShellFileEntry {
        path: "assets/webview/assets/816569.d7a6ceedcd.js",
        size: 1843,
        sha256: "dcbbf9c8e331e7f3c18b8b321465f119248fedd7b7ed75741d2a5b8f1bd32cb3",
    },
    ShellFileEntry {
        path: "assets/webview/assets/817210.58c2662652.js",
        size: 458,
        sha256: "af213dd8c0ff3fc7cbd05fd059e977ceefd0f37cd6bdf2878019f1b3b69f9876",
    },
    ShellFileEntry {
        path: "assets/webview/assets/836878.07ecf5d7c8.js",
        size: 8085,
        sha256: "2ffc262530f210987278437e519edfc57b67efe80cef591e4883d28073d67df6",
    },
    ShellFileEntry {
        path: "assets/webview/assets/841797.adba466f78.js",
        size: 1296,
        sha256: "7514874ea97a1a3342e76756d5db8b960aa0698935767d9176f1c96d85727e17",
    },
    ShellFileEntry {
        path: "assets/webview/assets/860747.f375593bc3.js",
        size: 188,
        sha256: "3b1235809aa7755ff98bcc781fc0c6f9ed23bb849b42c86d559d62a6fb6c70ca",
    },
    ShellFileEntry {
        path: "assets/webview/assets/883398.ea23aa2318.js",
        size: 7086,
        sha256: "258b8cb7901cffcc43f4c3a03ac9435aa88771856006ce327e7a772338788e42",
    },
    ShellFileEntry {
        path: "assets/webview/assets/947346.6e0f8b39b5.js",
        size: 962,
        sha256: "09bede6d6e5d95bd573916e530c027ba35f0a9123849c4788852fb24e9aff4fb",
    },
    ShellFileEntry {
        path: "assets/webview/assets/958602.f88d2249a1.js",
        size: 5229,
        sha256: "929da1c7fbc1856eb9d0d9c9f8b9110ad75336c9cc5e29af2999f1ee4e38ae5e",
    },
    ShellFileEntry {
        path: "assets/webview/assets/974128.943d34be61.js",
        size: 7771,
        sha256: "3cbbe731fb12578a03100a3b6c01266ceb340a593c3022cd32b7786b62a0af8b",
    },
    ShellFileEntry {
        path: "assets/webview/assets/977807.34de891029.js",
        size: 45550,
        sha256: "1c11131623db91aaba600f8b1e4722c113121a19e7d31c36084e661502076f59",
    },
    ShellFileEntry {
        path: "assets/webview/assets/9870.97a335cc9d.js",
        size: 3286,
        sha256: "2ba4d794c356d645b6a01ac9c8499f35ec8b5223a553a61d6772d4bff2704b2e",
    },
    ShellFileEntry {
        path: "assets/webview/assets/c1686baad7bb.css",
        size: 1793551,
        sha256: "0a034f7bde494e421a7230b9dc4740dfa463b01d020e6ec926623a1f5752a728",
    },
    ShellFileEntry {
        path: "assets/webview/assets/orbit-character-0c00b3b7469cd4fd/dc076f1e58d59c4e/THIRD_PARTY_NOTICES.txt",
        size: 80957,
        sha256: "3a651e393c7ae7f1c8e3f21971bce5bc47538d6b256a44fa2f0ff5f0c60f5efb",
    },
    ShellFileEntry {
        path: "assets/webview/assets/orbit-character-0c00b3b7469cd4fd/dc076f1e58d59c4e/avatar-framing.mjs",
        size: 1226,
        sha256: "7455ac20335c3a52f99b0bcb7a1bbc5ad6fa9f2c6d018316cd6d57e63c1726a7",
    },
    ShellFileEntry {
        path: "assets/webview/assets/orbit-character-0c00b3b7469cd4fd/dc076f1e58d59c4e/frame.css",
        size: 410,
        sha256: "cea95029ff21540848257a2767620ad9730e9106416f29708511867e90c009e4",
    },
    ShellFileEntry {
        path: "assets/webview/assets/orbit-character-0c00b3b7469cd4fd/dc076f1e58d59c4e/frame.mjs",
        size: 7952,
        sha256: "6500dbee7dc5ae609eee21a3bacdbf32af66c223db7d108b2127631b6b3ccebc",
    },
    ShellFileEntry {
        path: "assets/webview/assets/orbit-character-0c00b3b7469cd4fd/dc076f1e58d59c4e/nux-avatar.css",
        size: 309,
        sha256: "1eb89873e82b33593d231ecfbacf95761d302866c0d05d598d4757b6d399e823",
    },
    ShellFileEntry {
        path: "assets/webview/assets/orbit-character-0c00b3b7469cd4fd/dc076f1e58d59c4e/nux-avatar.mjs",
        size: 2950,
        sha256: "d13599b15735aa4e6bb909e4378294658ed5408b1aaeede793d52ac928598982",
    },
    ShellFileEntry {
        path: "assets/webview/assets/orbit-character-0c00b3b7469cd4fd/dc076f1e58d59c4e/nux-playlist.mjs",
        size: 9149,
        sha256: "c4e6cf5ecb56c104f5ed14907cd19adab9318ccd25f7b42b3a9513afb56c0d88",
    },
    ShellFileEntry {
        path: "assets/webview/assets/orbit-character-0c00b3b7469cd4fd/dc076f1e58d59c4e/runtime.mjs",
        size: 1812,
        sha256: "f9c0dfc8918f3f9f001958f2cc785147a3799eced562be1e25b77bb6addf1763",
    },
    ShellFileEntry {
        path: "assets/webview/assets/orbit-character-0c00b3b7469cd4fd/runtime/orbit-characters.data",
        size: 1826737,
        sha256: "788d0a82d45c53fb2f5e020fcac0f5dc0b3c619e553a1a25d4ee42d273fd2ddb",
    },
    ShellFileEntry {
        path: "assets/webview/assets/orbit-character-0c00b3b7469cd4fd/runtime/orbit-enums.mjs",
        size: 3013,
        sha256: "df397f78b0e5915a935a8dc0ae729e6d78be160407fdbacc495f6a0b5fc4e1da",
    },
];

/// Result of checking one file or rendered Rust template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileCheckResult {
    pub path: String,
    pub expected_size: usize,
    pub actual_size: usize,
    pub expected_sha256: String,
    pub actual_sha256: String,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_diff_offset: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Complete verification report across all 11 Rust templates and all 58 extracted files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerificationReport {
    pub rendered_pages_ok: usize,
    pub rendered_pages_total: usize,
    pub disk_pages_ok: usize,
    pub disk_assets_ok: usize,
    pub manifest_ok: bool,
    pub extra_files: Vec<String>,
    pub checks: Vec<FileCheckResult>,
}

impl VerificationReport {
    /// Returns `true` only when every single template, asset, and manifest matches byte-for-byte
    /// and there are zero extra files.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.rendered_pages_ok == self.rendered_pages_total
            && self.disk_pages_ok == PAGE_ENTRIES.len()
            && self.disk_assets_ok == ASSET_ENTRIES.len()
            && self.manifest_ok
            && self.extra_files.is_empty()
    }
}

/// Computes lowercase hex SHA-256 of `bytes`.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

/// Compares actual bytes against an expected [`ShellFileEntry`] and optional reference bytes.
#[must_use]
pub fn check_bytes(
    label: &str,
    entry: &ShellFileEntry,
    actual: &[u8],
    reference: Option<&[u8]>,
) -> FileCheckResult {
    let actual_sha = sha256_hex(actual);
    let ok = actual.len() == entry.size && actual_sha == entry.sha256;
    let first_diff_offset = if ok {
        None
    } else {
        reference.and_then(|ref_bytes| {
            ref_bytes
                .iter()
                .zip(actual.iter())
                .position(|(a, b)| a != b)
                .or_else(|| {
                    (ref_bytes.len() != actual.len()).then_some(ref_bytes.len().min(actual.len()))
                })
        })
    };
    FileCheckResult {
        path: label.to_owned(),
        expected_size: entry.size,
        actual_size: actual.len(),
        expected_sha256: entry.sha256.to_owned(),
        actual_sha256: actual_sha,
        ok,
        first_diff_offset,
        error: None,
    }
}

/// Verifies all 11 Rust-rendered templates against the pinned SHA-256 table and verifies every
/// file on disk inside `shell_dir`.
#[must_use]
pub fn verify_shell_dir(shell_dir: &Path) -> VerificationReport {
    let mut checks = Vec::with_capacity(PAGE_ENTRIES.len() * 2 + ASSET_ENTRIES.len() + 1);
    let mut rendered_pages_ok = 0usize;
    let mut disk_pages_ok = 0usize;
    let mut disk_assets_ok = 0usize;

    for page_id in ShellPageId::ALL {
        let rel = page_id.manifest_path();
        let entry = PAGE_ENTRIES
            .iter()
            .find(|e| e.path == rel)
            .copied()
            .unwrap_or(ShellFileEntry {
                path: rel,
                size: 0,
                sha256: "",
            });
        let disk_bytes = fs::read(shell_dir.join(rel)).ok();
        let rendered = page_id.render_raw_bytes();
        let render_check = check_bytes(
            &format!("rust:{rel}"),
            &entry,
            &rendered,
            disk_bytes.as_deref(),
        );
        if render_check.ok {
            rendered_pages_ok += 1;
        }
        checks.push(render_check);

        match disk_bytes {
            Some(bytes) => {
                let disk_check = check_bytes(rel, &entry, &bytes, None);
                if disk_check.ok {
                    disk_pages_ok += 1;
                }
                checks.push(disk_check);
            }
            None => checks.push(FileCheckResult {
                path: rel.to_owned(),
                expected_size: entry.size,
                actual_size: 0,
                expected_sha256: entry.sha256.to_owned(),
                actual_sha256: String::new(),
                ok: false,
                first_diff_offset: None,
                error: Some("missing file on disk".to_owned()),
            }),
        }
    }

    for entry in ASSET_ENTRIES {
        match fs::read(shell_dir.join(entry.path)) {
            Ok(bytes) => {
                let result = check_bytes(entry.path, &entry, &bytes, None);
                if result.ok {
                    disk_assets_ok += 1;
                }
                checks.push(result);
            }
            Err(err) => checks.push(FileCheckResult {
                path: entry.path.to_owned(),
                expected_size: entry.size,
                actual_size: 0,
                expected_sha256: entry.sha256.to_owned(),
                actual_sha256: String::new(),
                ok: false,
                first_diff_offset: None,
                error: Some(err.to_string()),
            }),
        }
    }

    let manifest_ok = match fs::read(shell_dir.join(MANIFEST_JSON.path)) {
        Ok(bytes) => {
            let result = check_bytes(MANIFEST_JSON.path, &MANIFEST_JSON, &bytes, None);
            let ok = result.ok;
            checks.push(result);
            ok
        }
        Err(err) => {
            checks.push(FileCheckResult {
                path: MANIFEST_JSON.path.to_owned(),
                expected_size: MANIFEST_JSON.size,
                actual_size: 0,
                expected_sha256: MANIFEST_JSON.sha256.to_owned(),
                actual_sha256: String::new(),
                ok: false,
                first_diff_offset: None,
                error: Some(err.to_string()),
            });
            false
        }
    };

    let mut expected_set = std::collections::BTreeSet::new();
    expected_set.insert(MANIFEST_JSON.path);
    for e in PAGE_ENTRIES {
        expected_set.insert(e.path);
    }
    for e in ASSET_ENTRIES {
        expected_set.insert(e.path);
    }
    let mut extra_files = Vec::new();
    collect_extra_files(shell_dir, shell_dir, &expected_set, &mut extra_files);
    extra_files.sort();

    VerificationReport {
        rendered_pages_ok,
        rendered_pages_total: ShellPageId::ALL.len(),
        disk_pages_ok,
        disk_assets_ok,
        manifest_ok,
        extra_files,
        checks,
    }
}

fn collect_extra_files(
    root: &Path,
    dir: &Path,
    expected: &std::collections::BTreeSet<&str>,
    extras: &mut Vec<String>,
) {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };
    for item in read_dir.flatten() {
        let path = item.path();
        if path.is_dir() {
            collect_extra_files(root, &path, expected, extras);
        } else if let Ok(rel) = path.strip_prefix(root) {
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if !expected.contains(rel_str.as_str()) {
                extras.push(rel_str);
            }
        }
    }
}
