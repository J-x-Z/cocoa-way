//! Passive discovery shared by CLI, MCP and the machine owner. This file
//! deliberately does not import process-launch or VM management code.
use std::fs::{self, OpenOptions};
use std::io::Read;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

// Match Install.swift and the native session supervisor on either APFS volume.
pub(crate) const RUNTIME_RESERVE_GIB: u64 = 32;

#[path = "game_preview/library.rs"]
pub(crate) mod library;

#[path = "game_preview/windows.rs"]
pub(crate) mod windows;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kit {
    Portable,
    Delta,
    Gamepad,
}

impl Kit {
    const ALL: [Kit; 3] = [Self::Portable, Self::Delta, Self::Gamepad];

    pub fn id(self) -> &'static str {
        match self {
            Self::Portable => "portable",
            Self::Delta => "q2",
            Self::Gamepad => "gamepad",
        }
    }

    pub fn transport(self) -> &'static str {
        match self {
            Self::Gamepad | Self::Portable => "portable",
            Self::Delta => "q2",
        }
    }

    pub fn manifest(self) -> &'static str {
        match self {
            Self::Portable => "e01e4f1d56951ae8c53132b3155c763daa8b61ed29d0309983f1a921fbc5c85f",
            Self::Delta => "bb7ee0be1f5e7725545bb87b53eb6e6263ceca759839b0e49c87778d5c1a426f",
            Self::Gamepad => "a2647d7226c5f6a46f80c719b25a330d3fbb51d2afe180a2e6cf7d2dd3ea56df",
        }
    }

    pub fn runner(self) -> Option<PathBuf> {
        if !cfg!(all(target_arch = "aarch64", target_os = "macos")) {
            return None;
        }
        locate(&std::env::current_exe().ok()?, self)
    }
}

pub(crate) fn available() -> Vec<Kit> {
    Kit::ALL
        .into_iter()
        .filter(|kit| kit.runner().is_some())
        .collect()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LibreKits {
    pub play: bool,
    pub qa: bool,
    pub audio_qa: bool,
    pub x64_audio_qa: bool,
    pub x64_sustain_qa: bool,
    pub fte_play: Option<FteKit>,
    pub fte_qa: Option<FteKit>,
}

impl LibreKits {
    pub fn available() -> Self {
        let [fte_play, fte_qa] = FteKit::installed()
            .unwrap_or_default()
            .map(|x| x.map(|v| v.0));
        Self {
            play: libre_runner(false).is_some(),
            qa: libre_runner(true).is_some(),
            audio_qa: libre_audio_runner().is_ok(),
            x64_audio_qa: FteKit::StreamCadence.qa_runner().is_some(),
            x64_sustain_qa: FteKit::Sustain92.qa_runner().is_some(),
            fte_play,
            fte_qa,
        }
    }
}

// The two executables accept different profiles. Never use the scripted
// viewer for a player or send synthetic events to an interactive window.
pub(crate) struct LibrePin {
    folder: &'static str,
    executable: (u64, &'static str),
    installed: (u64, &'static str),
    pub manifest: (u64, &'static str),
}

pub(crate) fn libre_pin(qa: bool) -> LibrePin {
    if qa {
        LibrePin {
            folder: "QA/LibreQuakeLive",
            installed: (
                111968,
                "921c542d760506bf4d61ebef421c93a725fefd0e98c540dd28c028ae09e60b5c",
            ),
            executable: (
                111648,
                "4bb4b1aac178b9425c50983f3d1d21740d994b26faa2d24efa98a91d7e140235",
            ),
            manifest: (
                8189,
                "d1e8e69e6ccbfa49003ddf8e2ee5ac89690a03cbf2a47fb3fb63ef1bd398451e",
            ),
        }
    } else {
        LibrePin {
            folder: "LibreQuakeLive",
            installed: (
                94864,
                "75043e62056e76390d59e1e96d1c0e63b4464c3209d6f845e5d0240643791a98",
            ),
            executable: (
                94496,
                "177573ffb0643d406ddfa252baa6a9e008f34ab42c157ab753d9ef85e55c1fb4",
            ),
            manifest: (
                7841,
                "0bb1184a6c535742feafd5de69d6ccc628113b328e4089e460c7f6e9b133072b",
            ),
        }
    }
}

pub(crate) const AUDIO_MANIFEST: &str =
    "d3411c6b15c1bbf515f6dbdea1c8c1f51ea9360adcf0f92c367c2f80892c8e50";

// The muted QA runner references an existing, read-only base outside its
// inventory. Match its exact layout without opening or hashing 8 GiB during
// discovery. The runner still verifies the full binding before cloning.
fn audio_base(kit: &Path) -> Option<PathBuf> {
    Some(
        kit.ancestors()
            .nth(5)?
            .join("target/echo2-seat/LibreQuakeLive/kit/runtime/base.ext4"),
    )
}

pub(crate) fn libre_audio_runner() -> std::io::Result<PathBuf> {
    use std::io::Error;
    let unavailable = || Error::other("LibreQuake audio QA kit unavailable.");
    if !cfg!(all(target_arch = "aarch64", target_os = "macos")) {
        return Err(unavailable());
    }
    let bin = std::env::current_exe()?;
    let kit = bin
        .parent()
        .ok_or_else(unavailable)?
        .join("AudioQA/LibreQuakeLive/kit");
    let runner = pinned_entry(
        kit.clone(),
        "cw-libre",
        (
            128800,
            "c2abac5c938d91f40628ec04dbe2f40147fbc7963696464aa8954ab3df42e5ee",
        ),
        (9074, AUDIO_MANIFEST),
    )
    .ok_or_else(unavailable)?;
    let base = audio_base(&kit).ok_or_else(unavailable)?;
    if fs::canonicalize(&base).ok().as_ref() != Some(&base)
        || !fs::symlink_metadata(&base).is_ok_and(|m| {
            m.is_file()
                && m.mode() & 0o7777 == 0o400
                && m.nlink() == 1
                && m.uid() == unsafe { libc::geteuid() }
                && m.len() == 8 * 1024 * 1024 * 1024
        })
    {
        return Err(Error::other(
            "LibreQuake audio QA needs its original read-only echo2-seat base. Restore the complete external kit layout.",
        ));
    }
    Ok(runner)
}

pub(crate) fn libre_runner(qa: bool) -> Option<PathBuf> {
    if !cfg!(all(target_arch = "aarch64", target_os = "macos")) {
        return None;
    }
    let pin = libre_pin(qa);
    let kit = std::env::current_exe()
        .ok()?
        .parent()?
        .join(pin.folder)
        .join("kit");
    // Installed runners embed a verified base identity; both generations
    // require the exact same per-profile payload. No runtime override.
    pinned_entry(kit.clone(), "cw-libre", pin.installed, pin.manifest)
        .or_else(|| pinned_entry(kit, "cw-libre", pin.executable, pin.manifest))
}

// A Windows executable run by Proton is not the native Linux game. Keep
// the entry points disjoint, even when both editions share the same map.
pub(crate) struct FtePin {
    executable: (u64, &'static str),
    pub manifest: (u64, &'static str),
}

pub(crate) fn fte_pin(qa: bool) -> FtePin {
    if qa {
        FtePin {
            executable: (
                162224,
                "a5f4f59669de55c8f861c21c86baa8fb2eb5247e9d0c714856a87b188363bc15",
            ),
            manifest: (
                7538,
                "a4a825c56fbc1869f554664c7d12e445079c149f055342820c6a720a0ad41056",
            ),
        }
    } else {
        FtePin {
            executable: (
                145504,
                "42b3b65b79196ad4352804c7b77a058d5c0a1aea63af73f4d591552b4f808b91",
            ),
            manifest: (
                7542,
                "eca05cb8a9387be94e45d0684961ebbbac0e4624589fe55a797aa5b96284a1c8",
            ),
        }
    }
}

// The selected generation is part of the launch, not a property inferred from
// the receipt. A present but invalid update must never silently run the old kit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub(crate) enum ProtonKit {
    R24,
    R26,
}

impl ProtonKit {
    pub fn manifest(self) -> &'static str {
        match self {
            Self::R24 => "31c850e3d7072cdabba5a3eb9e8b7fb8a461b3accfed35f9bed691cebfa5b248",
            Self::R26 => "4484c05139f40c4bba0f4128b68c9d32f42324017f260ce6eb7be3b9c5a4d145",
        }
    }

    fn prefer(qa: &Path) -> Option<Self> {
        match fs::symlink_metadata(qa.join("SopwithProtonR26")) {
            Ok(_) => Some(Self::R26),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Self::R24),
            Err(_) => None,
        }
    }

    pub(crate) fn discover() -> Option<(Self, PathBuf)> {
        if !cfg!(all(target_arch = "aarch64", target_os = "macos")) {
            return None;
        }
        let qa = std::env::current_exe().ok()?.parent()?.join("QA");
        let kit = Self::prefer(&qa)?;
        let (folder, digest, size) = match kit {
            Self::R24 => (
                "SopwithProton",
                "8af74e33fa3372a85d0fdaf1dec20fab5207cb80dba03587ff2f95508b6ce5f5",
                1193,
            ),
            Self::R26 => (
                "SopwithProtonR26",
                "284ae1cee7697f9947f62527930b37ece51ba099d55dd12b475584444b5b1ce6",
                5403,
            ),
        };
        let entry = pinned_entry(
            qa.join(folder),
            "cw-sopwith-qa",
            (2222, digest),
            (size, kit.manifest()),
        )?;
        Some((kit, entry))
    }

    pub fn available() -> Option<Self> {
        Self::discover().map(|(kit, _)| kit)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub(crate) enum FteKit {
    ReadyJournal,
    Play358,
    GameCapacity24,
    GameSpool24,
    AetherVenus1,
    AetherVenus2,
    FTEPayload2,
    FTEPayload3,
    StreamCadence,
    Sustain92,
}

impl FteKit {
    pub(crate) fn requires_pair(self) -> bool {
        self.bounded_journal() || matches!(self, Self::Play358 | Self::GameCapacity24)
    }

    pub(crate) fn bounded_journal(self) -> bool {
        self == Self::GameSpool24 || self.aether_decoder()
    }

    pub(crate) fn aether_decoder(self) -> bool {
        matches!(self, Self::AetherVenus1 | Self::AetherVenus2) || self.projected()
    }

    pub(crate) fn projected(self) -> bool {
        matches!(self, Self::FTEPayload2 | Self::FTEPayload3)
    }

    pub(crate) fn pin(self, qa: bool) -> Option<FtePin> {
        Some(match (self, qa) {
            (Self::StreamCadence | Self::Sustain92, false) => return None,
            (Self::Sustain92, true) => FtePin {
                executable: (
                    196240,
                    "ca84a5bee92e31ae27ea52bcd8f89b88e3e66e5b4b7d25622ab32234cfdf9c3e",
                ),
                manifest: (
                    9466,
                    "39fd42d18ac8aef8ff5a43286625e22c1949963f918c278ed5c3105b7a588111",
                ),
            },
            (Self::StreamCadence, true) => FtePin {
                executable: (
                    212080,
                    "3e2e3f3b8849a04fb82d8ed7be5727c6f7af2adf4146d2bf4283cc06597ef62f",
                ),
                manifest: (
                    10470,
                    "91e4b2245d6ded7962af14889816ba0fc2dfc319d499d9a373aa19f80a7134b4",
                ),
            },
            (Self::ReadyJournal, _) => fte_pin(qa),
            // AetherVenus2 pins.json SHA-256: 6ebde4adf596750f30c34633950e73ad4d10e1f8c6d461df23307c5e922b2ac4.
            (Self::AetherVenus2, true) => FtePin {
                executable: (
                    179520,
                    "ff3bf44771adb7e49cce03a8edbc69e5e5d371d7c5bbbc15c3dc0a43002a569d",
                ),
                manifest: (
                    8471,
                    "0f4e6edb7da0a5af4b0fae2f524efb2e4f36a0af006d35411b8d4feabd8c4bc7",
                ),
            },
            (Self::AetherVenus2, false) => FtePin {
                executable: (
                    179216,
                    "bbd90c3874f4a7433fcf53b0babc0f2bf36a558d4f2da8cbbdfb9002ce9f6011",
                ),
                manifest: (
                    8475,
                    "59758a99adae23cd9475a3fb2897ae7f6b45bc15c151ea791b72ca25d29c0ea6",
                ),
            },
            // FTEPayload3 pins.json SHA-256: c6a4057d0988ba41361b73cd6cd8714d72c6e35cab35864296bef1566c27cab7.
            (Self::FTEPayload3, true) => FtePin {
                executable: (
                    180536,
                    "6638a55f689dd8662080a01d0084d7a86fd69cfabfd3a05247f0f6acdf46ced6",
                ),
                manifest: (
                    53610,
                    "cc771c21c88ce48c78a4963a5948c4db41b4d9ded1571cd86a671b8f7906d85a",
                ),
            },
            (Self::FTEPayload3, false) => FtePin {
                executable: (
                    180232,
                    "952eef1d58a72f90d2a94e12082aae23be26303b990f28a8403dfde2da72c6dc",
                ),
                manifest: (
                    53620,
                    "8570c2b6006b2b64e3d910d53b737f503288ffc70bf6af7d8df04cf4f47f824e",
                ),
            },
            // FTEPayload2 pins.json SHA-256: 26fdcc1c6beae44af72573899ffe10e4e35e66c47c13a69f43969194144895c1.
            (Self::FTEPayload2, true) => FtePin {
                executable: (
                    180504,
                    "e3bbf3e4ccf855ca6cf2a0d237deb025a97e37bb0c80d2412b1762425d11d282",
                ),
                manifest: (
                    53197,
                    "f4901f957b40980d1758672d1b5ea3c32216965e9e1c22f9feb39fdba1f90d5e",
                ),
            },
            (Self::FTEPayload2, false) => FtePin {
                executable: (
                    180200,
                    "f06dd69b558c63658fc9ad0a464c5e0c52f875ca0e42170c57367a6de9f5d469",
                ),
                manifest: (
                    53207,
                    "696e265b561644f1844537d9aedf24ebbcabf6dfe56fdcc20fbeb4ef910bf955",
                ),
            },
            // AetherVenus1 pins.json SHA-256: e3bd264580bff61f4f1174ce8690555781c540847a20ecc0c274494812897cad.
            (Self::AetherVenus1, true) => FtePin {
                executable: (
                    179520,
                    "3f190d5a730ec5342d0e70630e5c314107ef8ef4a3316eff6ffad0bc68cbaf1a",
                ),
                manifest: (
                    8471,
                    "3a18fda15d5b551d87ef1aca3effa263f40471a3fe05212e53cb9a529a40dce6",
                ),
            },
            (Self::AetherVenus1, false) => FtePin {
                executable: (
                    179216,
                    "1c49de3d14f08615b100aea79cddc151f5eb9be0460b1008f2d6b680dd959b34",
                ),
                manifest: (
                    8475,
                    "11c1afcb883e4b04f6c3f48d676c369fe73105f92b6848d85186ce9da65f4c75",
                ),
            },
            // GameSpool24 pins.json SHA-256: 0359e17437d235839a52a6f7291234931f40a04578a792b900d98b92cc1d9152.
            (Self::GameSpool24, true) => FtePin {
                executable: (
                    179520,
                    "c500e8223540e6af0084c9edd682ed378c9869a359af152b3a96f881f01048c8",
                ),
                manifest: (
                    8384,
                    "71fe5261b698bd3cd25eac80664c64a0dab5d728d4d3177a6524b7f750c16945",
                ),
            },
            (Self::GameSpool24, false) => FtePin {
                executable: (
                    179216,
                    "c83933ec896efaa65f28fdd938e1e411258a759f538e8f28e65053ae77953534",
                ),
                manifest: (
                    8388,
                    "de3e6620c8f597bb0e65b499f50f947335ad3fc67503c7feb5c168d0c11c2c98",
                ),
            },
            (Self::GameCapacity24, true) => FtePin {
                executable: (
                    179184,
                    "766c17ae5fc6a300c000eef3af796c03c3ed30e3abe89ca93e0bea2c23aa3bef",
                ),
                manifest: (
                    8116,
                    "bed0bfd5bec34e03da531911f2d44825cebf8e47dcdc21ee8b2a9b209bf4d1d6",
                ),
            },
            (Self::GameCapacity24, false) => FtePin {
                executable: (
                    162464,
                    "cbce0ed2c64b0542270a8bc07ec843826d79fb14265ad2278588f7a86aae66e4",
                ),
                manifest: (
                    8120,
                    "b0aa52856949a776b9ea1d505d7f089d63815bb0fd7f64b28951abf6598c3b3b",
                ),
            },
            (Self::Play358, true) => FtePin {
                executable: (
                    179152,
                    "4a9ac74f4a9f85e4edc2e03a5cb60eeea2660ed56f50a933f61a9efb9cd666cc",
                ),
                manifest: (
                    7876,
                    "55f4bd679f5718e94a1dfce5d94c6670e950710020467d591a38c127b9854f29",
                ),
            },
            (Self::Play358, false) => FtePin {
                executable: (
                    162432,
                    "fc602565efc39a0131208a221854b70e859db23ede65092c37ea3963a01021f2",
                ),
                manifest: (
                    7880,
                    "6ba6e843353f2391d479a18ae4df4e9c589b33ab21de58a8b4b29062174a8ab4",
                ),
            },
        })
    }

    // Dedicated diagnostics never replace the interactive pair or share its writable state.
    pub(crate) fn qa_runner(self) -> Option<PathBuf> {
        if !cfg!(all(target_arch = "aarch64", target_os = "macos")) {
            return None;
        }
        let kit = match self {
            Self::StreamCadence => "QA/FTEAudio/FTEReady/kit",
            Self::Sustain92 => "QA/FTESustain/FTEReady/kit",
            _ => return None,
        };
        let root = std::env::current_exe().ok()?.parent()?.join(kit);
        let pin = self.pin(true)?;
        pinned_entry(root, "cw-fte", pin.executable, pin.manifest)
    }

    pub(crate) fn select(play: Option<Self>, qa: Option<Self>) -> Option<Self> {
        match (play, qa) {
            (Some(Self::StreamCadence | Self::Sustain92), _)
            | (_, Some(Self::StreamCadence | Self::Sustain92)) => None,
            (Some(a), Some(b)) if a == b => Some(a),
            (Some(Self::ReadyJournal), None) | (None, Some(Self::ReadyJournal)) => {
                Some(Self::ReadyJournal)
            }
            _ => None,
        }
    }

    // Never combine generations. Only the original kits support a single seat.
    fn inspect(root: &Path, qa: bool) -> Option<Option<(Self, PathBuf)>> {
        let path = root.join(if qa { "QA/FTEReady" } else { "FTEReady" });
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(None),
            Ok(metadata) if metadata.is_dir() => {}
            _ => return None,
        }
        [Self::GameCapacity24, Self::Play358, Self::ReadyJournal]
            .into_iter()
            .find_map(|kit| {
                let pin = kit.pin(qa)?;
                let runner =
                    pinned_entry(path.join("kit"), "cw-fte", pin.executable, pin.manifest)?;
                Some(Some((kit, runner)))
            })
    }

    pub(crate) fn installed() -> Option<[Option<(Self, PathBuf)>; 2]> {
        if !cfg!(all(target_arch = "aarch64", target_os = "macos")) {
            return None;
        }
        Self::installed_at(std::env::current_exe().ok()?.parent()?)
    }

    // As in inspect(), only Some(None) means absent. Even a dangling link
    // must block legacy discovery, not look like an uninstalled update.
    fn journal_root(root: &Path, name: &str) -> Option<Option<PathBuf>> {
        let journal = root.join(name);
        match fs::symlink_metadata(&journal) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(None),
            Ok(m) if m.is_dir() => Some(Some(journal)),
            _ => None,
        }
    }

    fn installed_at(root: &Path) -> Option<[Option<(Self, PathBuf)>; 2]> {
        let priority: &[(&str, &[Self])] = &[
            ("FTEPayload3", &[Self::FTEPayload3]),
            ("FTEPayload2", &[Self::FTEPayload2]),
            ("FTEVenus", &[Self::AetherVenus2, Self::AetherVenus1]),
            ("FTEJournal", &[Self::GameSpool24]),
        ];
        for &(name, kits) in priority {
            let Some(journal) = Self::journal_root(root, name)? else {
                continue;
            };
            // A complete match is atomic: never mix releases or fall through
            // a broken higher-priority directory to an older runtime.
            return kits.iter().find_map(|&kit| {
                let play = journal_entry(&journal, false, kit.pin(false)?)?;
                let qa = journal_entry(&journal, true, kit.pin(true)?)?;
                if kit == Self::FTEPayload3 {
                    local_media(&play, false)?;
                    local_media(&qa, true)?;
                }
                Some([Some((kit, play)), Some((kit, qa))])
            });
        }
        let play = Self::inspect(root, false)?;
        let test = Self::inspect(root, true)?;
        Self::select(play.as_ref().map(|p| p.0), test.as_ref().map(|t| t.0))?;
        Some([play, test])
    }
}

// These constants contain no build-machine paths. A configured route replaces
// its stock binding, not just the first candidate in a runtime search.
include!(concat!(env!("OUT_DIR"), "/app_pins.rs"));

const LOCAL_PROTON: &str = "LocalProton-86968bb823487a40";

pub(crate) fn local_app_pin(dx12: bool) -> FtePin {
    if dx12 {
        FtePin {
            executable: (
                148008,
                "eb6e47c746f116223305144d6882f63b904eef839f2da443295f94956c6bff0a",
            ),
            manifest: (
                15438,
                "8924d0a01aba02651860b1ab46cf3d91194e7842b6b690deb4781a1174c25efe",
            ),
        }
    } else {
        FtePin {
            executable: (
                148008,
                "460d2c15a48cc79f29c9c036785affb23d6a9fdb92210d2763dbef47ae02891e",
            ),
            manifest: (
                14731,
                "37c7fb80eabb2d54b068c0a93c70b7f7005aade318fc865c70b0b79b51fe7c82",
            ),
        }
    }
}

const LOCAL_SESSION: &str = "LocalSession-192bff20503ad67a";

pub(crate) fn local_session_pin(dx12: bool) -> FtePin {
    if let Some((_, [eleven, twelve])) = BUILT_SESSION {
        return if dx12 { twelve } else { eleven };
    }
    if dx12 {
        FtePin {
            executable: (
                148168,
                "80312db13a575385d2a500fcc42c8fdbfae7cf5461ac5412dad75c2e6ef3f87e",
            ),
            manifest: (
                16318,
                "fdb440384c6d491bcb12cfacc5f2c2f0fced059add65f6326467320c692ea964",
            ),
        }
    } else {
        FtePin {
            executable: (
                148168,
                "ed88c4976cdc6ff1ef6c7480b6dfd3d492c719df504ff9b219d6b814a19c8f43",
            ),
            manifest: (
                15611,
                "832e6e0f0cbb70080083df46a500deb0ed34300d1c03cf370fedb89946a81fa3",
            ),
        }
    }
}

const LOCAL_WOW64: &str = "LocalWow64-2e8923abd3af2d40";

pub(crate) fn wow64_pin() -> FtePin {
    if let Some((_, [pin])) = BUILT_WOW64 {
        return pin;
    }
    FtePin {
        executable: (
            148168,
            "4abf26902578767c9f1412d2afb3d0d5d92f17407613fd56430e064450f943e8",
        ),
        manifest: (
            17160,
            "dc100751fc9f3ea4fcefd15212961d75bc498b8566d6e9bc3c8410ed7bca5477",
        ),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum AppRoute {
    Preview,
    Session,
    X86,
    Wow64,
}

impl AppRoute {
    fn built_folder(self) -> Option<&'static str> {
        match self {
            Self::Preview => None,
            Self::Session => BUILT_SESSION.map(|p| p.0),
            Self::X86 => BUILT_X86.map(|p| p.0),
            Self::Wow64 => BUILT_WOW64.map(|p| p.0),
        }
    }

    pub(crate) fn portable(self) -> bool {
        self.built_folder().is_some()
    }

    pub(crate) fn runner(self, bin: &Path, dx12: bool) -> Option<PathBuf> {
        self.checked_runner(bin, dx12).map(|(path, _)| path)
    }

    fn checked_runner(self, bin: &Path, dx12: bool) -> Option<(PathBuf, Vec<u8>)> {
        let name = match self {
            Self::Preview => LOCAL_PROTON,
            Self::Session => self.built_folder().unwrap_or(LOCAL_SESSION),
            Self::Wow64 if !dx12 => self.built_folder().unwrap_or(LOCAL_WOW64),
            Self::X86 if !dx12 => self.built_folder()?,
            Self::Wow64 | Self::X86 => return None,
        };
        let generation = bin.join(name);
        let (entry, manifest) = app_runner(&generation, dx12, self)?;
        if self.portable() {
            app_assets(&generation)?;
        } else {
            local_media(&bin.join("FTEPayload3/FTEReady/kit/cw-fte"), false)?;
            if self != Self::Preview {
                return Some((window_runner(entry)?, manifest));
            }
        }
        Some((entry, manifest))
    }

    pub(crate) fn pin(self, dx12: bool) -> Option<FtePin> {
        match self {
            Self::Preview => Some(local_app_pin(dx12)),
            Self::Session => Some(local_session_pin(dx12)),
            Self::Wow64 if !dx12 => Some(wow64_pin()),
            Self::X86 if !dx12 => BUILT_X86.map(|(_, [pin])| pin),
            Self::Wow64 | Self::X86 => None,
        }
    }
}

fn window_runner(entry: PathBuf) -> Option<PathBuf> {
    let generation = entry.ancestors().nth(4)?;
    let engine = generation.join("engine");
    let runtime = engine.join("runtime");
    for dir in [&engine, &runtime] {
        let m = fs::symlink_metadata(dir).ok()?;
        if !m.is_dir() || m.uid() != unsafe { libc::geteuid() } || m.mode() & 0o7777 != 0o700 {
            return None;
        }
    }
    // The controller verifies both complete engine hashes under its lease.
    for (name, size) in [("g2-host", 961696), ("cocoa-way-viewer", 1915920)] {
        let m = fs::symlink_metadata(runtime.join(name)).ok()?;
        if !m.is_file()
            || m.uid() != unsafe { libc::geteuid() }
            || m.mode() & 0o7777 != 0o500
            || m.nlink() != 1
            || m.len() != size
        {
            return None;
        }
    }
    Some(entry)
}

// Only inspect the fixed anchors. The pinned controller verifies the full
// inventory and hashes under its lease, including the guest inputs and disk.
fn app_assets(generation: &Path) -> Option<()> {
    let uid = unsafe { libc::geteuid() };
    let assets = generation.join("assets");
    let runtime = assets.join("runtime");
    for dir in [
        generation.parent()?,
        &assets,
        &runtime,
        &runtime.join("provider"),
    ] {
        let m = fs::symlink_metadata(dir).ok()?;
        if !m.is_dir() || m.uid() != uid || m.mode() & 0o7777 != 0o700 {
            return None;
        }
    }
    // Guest-visible input directories may also be readable by the guest.
    let inputs = fs::symlink_metadata(runtime.join("guest-inputs")).ok()?;
    if !inputs.is_dir() || inputs.uid() != uid || inputs.mode() & 0o7022 != 0 {
        return None;
    }
    for (name, mode) in [
        ("g2-host", 0o500),
        ("cocoa-way-viewer", 0o500),
        ("base.ext4", 0o400),
        ("g0-initramfs.img", 0o400),
        ("Image", 0o400),
        ("libvirglrenderer.1.dylib", 0o500),
        ("provider/libvulkan.dylib", 0o500),
    ] {
        let m = fs::symlink_metadata(runtime.join(name)).ok()?;
        if !m.is_file()
            || m.uid() != uid
            || m.mode() & 0o7777 != mode
            || m.nlink() != 1
            || m.len() == 0
        {
            return None;
        }
    }
    Some(())
}

fn addon_size(path: &Path) -> Option<u64> {
    let m = fs::symlink_metadata(path).ok()?;
    (m.is_file()
        && m.uid() == unsafe { libc::geteuid() }
        && m.mode() & 0o7777 == 0o400
        && m.nlink() == 1
        && m.len() != 0)
        .then_some(m.len())
}

fn app_runner(generation: &Path, dx12: bool, route: AppRoute) -> Option<(PathBuf, Vec<u8>)> {
    if !cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        return None;
    }
    let api = if dx12 { "dx12" } else { "dx11" };
    let (runner, manifest) = journal_files(&generation.join(api), false, route.pin(dx12)?)?;
    let addons = runner.parent()?.parent()?.join("addons");
    for dir in [generation, &addons] {
        let m = fs::symlink_metadata(dir).ok()?;
        if !m.is_dir() || m.uid() != unsafe { libc::geteuid() } || m.mode() & 0o7777 != 0o700 {
            return None;
        }
    }
    for name in [
        "cold.sh",
        "env.sh",
        "observe.sh",
        "payload.py",
        "primary.sh",
        "umu.sh",
        "winewayland.so",
    ]
    .into_iter()
    .chain(
        dx12.then_some(["d3d12.dll", "d3d12core.dll"])
            .into_iter()
            .flatten(),
    )
    .chain(
        (route != AppRoute::Preview)
            .then_some(["cw-pad", "wayland-umu.tar.zst", "wayland-umu.sha256"])
            .into_iter()
            .flatten(),
    )
    .chain(
        matches!(route, AppRoute::Wow64 | AppRoute::X86)
            .then_some(["wow64.tar.gz", "d3d11.dll", "dxgi.dll", "winewayland.drv"])
            .into_iter()
            .flatten(),
    ) {
        addon_size(&addons.join(name))?;
    }
    Some((runner, manifest))
}

// Scene12 borrows the same journal format, never FTE's app or its QA seat.
pub(crate) fn scene12_pin() -> FtePin {
    FtePin {
        executable: (
            180600,
            "ad5df0cafc46d923bb267fda9fea6de1e674a2432ee996a0346b8a4742a0c959",
        ),
        manifest: (
            64026,
            "dd3b753a20c8ef0c27ee3771355cb11f255a203be7d15ce2840eff3a964979ec",
        ),
    }
}

pub(crate) fn scene12_runner() -> Option<PathBuf> {
    if !cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        return None;
    }
    let root = std::env::current_exe()
        .ok()?
        .parent()?
        .join("Scene12Payload");
    journal_entry(&root, false, scene12_pin())
}

// The owner kit keeps the APFS base, renderer and monitor beside each
// launcher. Discovery checks their layout, never hashes an 8 GiB image in
// the GUI. The launcher still validates every input under its own lease.
fn local_media(runner: &Path, qa: bool) -> Option<()> {
    let host_bytes: u64 = if qa { 1043328 } else { 952368 };
    let media: [(&str, u64, u32); 3] = [
        ("donor/runtime/base.ext4", 8 << 30, 0o400),
        ("venus/runtime/g2-host", host_bytes, 0o500),
        (
            "monitor/runtime/guest-inputs/.build/metal-vz-graphics-app-fte-ready-a1/cocoa-way-bridge",
            7080776,
            0o400,
        ),
    ];
    let root = runner.parent()?.parent()?.join("inputs");
    let uid = unsafe { libc::geteuid() };
    for dir in [
        &root,
        &root.join("donor"),
        &root.join("venus"),
        &root.join("monitor"),
    ] {
        let m = fs::symlink_metadata(dir).ok()?;
        if !m.is_dir() || m.uid() != uid || m.mode() & 0o7777 != 0o700 {
            return None;
        }
    }
    for (path, size, mode) in media {
        let path = root.join(path);
        let m = fs::symlink_metadata(&path).ok()?;
        if !m.is_file()
            || m.len() != size
            || m.nlink() != 1
            || m.uid() != uid
            || m.mode() & 0o7777 != mode
            || fs::canonicalize(&path).ok()? != path
        {
            return None;
        }
    }
    Some(())
}

fn journal_entry(root: &Path, qa: bool, pin: FtePin) -> Option<PathBuf> {
    journal_files(root, qa, pin).map(|(runner, _)| runner)
}

// Discovery must parse exactly the bytes checked against the built-in pin.
fn journal_files(root: &Path, qa: bool, pin: FtePin) -> Option<(PathBuf, Vec<u8>)> {
    let kit = root.join(if qa {
        "QA/FTEReady/kit"
    } else {
        "FTEReady/kit"
    });
    if fs::canonicalize(&kit).ok()? != kit {
        return None;
    }
    for dir in kit.ancestors().take_while(|p| p.starts_with(root)) {
        let m = fs::symlink_metadata(dir).ok()?;
        if !m.is_dir() || m.mode() & 0o7777 != 0o700 || m.uid() != unsafe { libc::geteuid() } {
            return None;
        }
    }
    // runtime/ is borrowed only while the supervisor holds its lease.
    for entry in fs::read_dir(&kit).ok()? {
        if !matches!(
            entry.ok()?.file_name().to_str()?,
            "cw-fte" | "manifest.json"
        ) {
            return None;
        }
    }
    let runner = kit.join("cw-fte");
    pinned_bytes(&runner, pin.executable, true, Some(0o500))?;
    let manifest = pinned_bytes(&kit.join("manifest.json"), pin.manifest, false, Some(0o400))?;
    Some((runner, manifest))
}

pub(crate) fn pinned(path: &Path, size: u64, expected: &str, executable: bool) -> bool {
    pinned_bytes(path, (size, expected), executable, None).is_some()
}

fn pinned_bytes(
    path: &Path,
    (size, expected): (u64, &str),
    executable: bool,
    mode: Option<u32>,
) -> Option<Vec<u8>> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file()
        || meta.nlink() != 1
        || meta.uid() != unsafe { libc::geteuid() }
        || meta.mode() & 0o7022 != 0
        || mode.is_some_and(|exact| meta.mode() & 0o7777 != exact)
        || (executable && meta.mode() & 0o100 == 0)
        || meta.len() != size
    {
        return None;
    }
    let mut data = Vec::with_capacity(size as usize);
    file.take(size + 1).read_to_end(&mut data).ok()?;
    (data.len() as u64 == size && format!("{:x}", Sha256::digest(&data)) == expected)
        .then_some(data)
}

// An optional private sidecar, never a tool searched on PATH. The packaged
// helper revalidates every payload and its separate writable state at launch.
fn locate(exe: &Path, backend: Kit) -> Option<PathBuf> {
    let bin = exe.parent()?;
    let (sidecar, experiment, tool, size, digest, manifest_len) = match backend {
        Kit::Portable => (
            "SopwithLive/kit",
            "portable",
            "cw-sopwith",
            237064,
            "add63301898003a78b50c6adcb3f5cdde4567b6a0e5c81099c6383866cbadb62",
            3001,
        ),
        Kit::Delta => (
            "SopwithDelta/kit",
            "queue-v2/live",
            "cw-q2",
            240424,
            "222195af895f3e9c603dd3c1e7b5ade6bde9a31d86c29f7099dd6a772f4a2231",
            3126,
        ),
        Kit::Gamepad => (
            "SopwithGamepad/kit",
            "gamepad",
            "cw-sopwith",
            237064,
            "d93bcaed31699dca1f5ba696f4535e9ba38de0692c44e6d9eba1842482e982ba",
            3001,
        ),
    };
    let sidecar = bin.join(sidecar);
    let kit = if sidecar.try_exists().ok()? {
        sidecar
    } else {
        // A local checkout can use its existing external-volume kit in place.
        let target = bin.parent()?;
        if !matches!(bin.file_name()?.to_str(), Some("debug" | "release"))
            || target.file_name()? != "target"
        {
            return None;
        }
        target
            .parent()?
            .join("experiments/windows-graphics/vgpu-core")
            .join(experiment)
            .join("target/kit")
    };
    pinned_entry(
        kit,
        tool,
        (size, digest),
        (manifest_len, backend.manifest()),
    )
}

fn pinned_entry(
    kit: PathBuf,
    tool: &str,
    (size, digest): (u64, &str),
    (manifest_len, manifest): (u64, &str),
) -> Option<PathBuf> {
    if fs::canonicalize(&kit).ok()? != kit {
        return None;
    }
    for dir in [kit.parent()?, &kit] {
        let m = fs::symlink_metadata(dir).ok()?;
        if !m.is_dir() || m.mode() & 0o022 != 0 || m.uid() != unsafe { libc::geteuid() } {
            return None;
        }
    }
    let path = kit.join(tool);
    (pinned(&path, size, digest, true)
        && pinned(&kit.join("manifest.json"), manifest_len, manifest, false))
    .then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn audio_uses_the_sealed_base_not_an_adjacent_game_or_user_image() {
        let kit = Path::new("/lab/target/bin/AudioQA/LibreQuakeLive/kit");
        assert_eq!(
            audio_base(kit).as_deref(),
            Some(Path::new(
                "/lab/target/echo2-seat/LibreQuakeLive/kit/runtime/base.ext4"
            ))
        );
        assert!(audio_base(Path::new("/kit")).is_none());
    }

    #[test]
    fn fte_never_pairs_mixed_releases_or_admits_an_incomplete_update() {
        use FteKit::{
            AetherVenus1, AetherVenus2, FTEPayload2, FTEPayload3, GameCapacity24, GameSpool24,
            Play358, ReadyJournal, StreamCadence,
        };
        assert!(StreamCadence.pin(false).is_none());
        assert!(StreamCadence.pin(true).is_some());
        assert_eq!(
            FteKit::select(Some(StreamCadence), Some(StreamCadence)),
            None
        );
        assert_eq!(FteKit::select(None, Some(StreamCadence)), None);
        assert!(FteKit::Sustain92.pin(false).is_none());
        assert!(FteKit::Sustain92.pin(true).is_some());
        assert_eq!(
            FteKit::select(Some(FteKit::Sustain92), Some(FteKit::Sustain92)),
            None
        );
        for kit in [
            AetherVenus1,
            AetherVenus2,
            FTEPayload2,
            FTEPayload3,
            GameSpool24,
            GameCapacity24,
            Play358,
            ReadyJournal,
        ] {
            assert_eq!(FteKit::select(Some(kit), Some(kit)), Some(kit));
            for other in [
                None,
                Some(AetherVenus2),
                Some(FTEPayload2),
                Some(FTEPayload3),
                Some(AetherVenus1),
                Some(ReadyJournal),
                Some(Play358),
                Some(GameCapacity24),
                Some(GameSpool24),
            ] {
                if kit.requires_pair() && other != Some(kit) {
                    assert_eq!(FteKit::select(Some(kit), other), None);
                    assert_eq!(FteKit::select(other, Some(kit)), None);
                }
            }
        }
        assert_eq!(FteKit::select(None, Some(ReadyJournal)), Some(ReadyJournal));
        let root = tempfile::tempdir().unwrap();
        assert_eq!(FteKit::inspect(root.path(), false), Some(None));
        fs::create_dir(root.path().join("FTEReady")).unwrap();
        assert_eq!(FteKit::inspect(root.path(), false), None);
        fs::create_dir(root.path().join("QA")).unwrap();
        std::os::unix::fs::symlink("../FTEReady", root.path().join("QA/FTEReady")).unwrap();
        assert_eq!(FteKit::inspect(root.path(), true), None);
    }

    #[test]
    fn journal_pins_reproduce_the_owner_pairs() {
        use serde_json::json;
        for (kit, expected) in [
            (
                FteKit::GameSpool24,
                "0359e17437d235839a52a6f7291234931f40a04578a792b900d98b92cc1d9152",
            ),
            (
                FteKit::AetherVenus2,
                "6ebde4adf596750f30c34633950e73ad4d10e1f8c6d461df23307c5e922b2ac4",
            ),
            (
                FteKit::FTEPayload3,
                "c6a4057d0988ba41361b73cd6cd8714d72c6e35cab35864296bef1566c27cab7",
            ),
            (
                FteKit::FTEPayload2,
                "26fdcc1c6beae44af72573899ffe10e4e35e66c47c13a69f43969194144895c1",
            ),
            (
                FteKit::AetherVenus1,
                "e3bd264580bff61f4f1174ce8690555781c540847a20ecc0c274494812897cad",
            ),
        ] {
            let seat = |qa| {
                let p = kit.pin(qa).unwrap();
                json!({"executable":p.executable, "manifest":p.manifest})
            };
            let pins = json!({"interactive":seat(false), "qa":seat(true)});
            assert_eq!(
                format!("{:x}", Sha256::digest(format!("{pins:#}\n").as_bytes())),
                expected
            );
        }
    }

    #[test]
    fn spool24_only_accepts_private_thin_entries() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let temp = tempfile::tempdir().unwrap();
        let bin = temp.path().canonicalize().unwrap();
        let local = bin.join("FTEPayload3");
        symlink("missing", &local).unwrap();
        assert!(FteKit::installed_at(&bin).is_none());
        fs::remove_file(&local).unwrap();
        fs::create_dir(&local).unwrap();
        assert!(FteKit::installed_at(&bin).is_none());
        fs::remove_dir(&local).unwrap();
        let payload = bin.join("FTEPayload2");
        assert_eq!(FteKit::journal_root(&bin, "FTEPayload2"), Some(None));
        symlink("missing", &payload).unwrap();
        assert_eq!(FteKit::journal_root(&bin, "FTEPayload2"), None);
        assert!(FteKit::installed_at(&bin).is_none());
        fs::remove_file(&payload).unwrap();
        let newer = bin.join("FTEVenus");
        symlink("missing", &newer).unwrap();
        assert!(FteKit::installed_at(&bin).is_none());
        fs::remove_file(newer).unwrap();
        let root = bin.join("FTEJournal");
        assert_eq!(FteKit::journal_root(&bin, "FTEJournal"), Some(None));
        symlink("missing", &root).unwrap();
        assert_eq!(FteKit::journal_root(&bin, "FTEJournal"), None);
        assert!(FteKit::installed_at(&bin).is_none());
        fs::remove_file(&root).unwrap();
        fs::create_dir(&root).unwrap();
        assert_eq!(
            FteKit::journal_root(&bin, "FTEJournal"),
            Some(Some(root.clone()))
        );
        assert!(FteKit::installed_at(&bin).is_none());
        let pin = || FtePin {
            executable: (
                3,
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            ),
            manifest: (
                5,
                "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824",
            ),
        };
        for qa in [false, true] {
            let kit = root.join(if qa {
                "QA/FTEReady/kit"
            } else {
                "FTEReady/kit"
            });
            fs::create_dir_all(&kit).unwrap();
            for dir in kit.ancestors().take_while(|d| d.starts_with(&root)) {
                fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
            }
            let exe = kit.join("cw-fte");
            let manifest = kit.join("manifest.json");
            fs::write(&exe, b"abc").unwrap();
            fs::set_permissions(&exe, fs::Permissions::from_mode(0o500)).unwrap();
            assert!(journal_entry(&root, qa, pin()).is_none());
            fs::write(&manifest, b"hello").unwrap();
            fs::set_permissions(&manifest, fs::Permissions::from_mode(0o400)).unwrap();
            assert_eq!(
                journal_files(&root, qa, pin()),
                Some((exe.clone(), b"hello".to_vec()))
            );
            let mut wrong = pin();
            wrong.manifest.1 = wrong.executable.1;
            assert!(journal_entry(&root, qa, wrong).is_none());
            assert!(FteKit::installed_at(&bin).is_none()); // real pins, not the fixture
            fs::create_dir(kit.join("runtime")).unwrap();
            assert!(journal_entry(&root, qa, pin()).is_none());
            fs::remove_dir(kit.join("runtime")).unwrap();
            fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();
            assert!(journal_entry(&root, qa, pin()).is_none());
            fs::set_permissions(&exe, fs::Permissions::from_mode(0o500)).unwrap();
            let alias = bin.join("alias");
            fs::hard_link(&exe, &alias).unwrap();
            assert!(journal_entry(&root, qa, pin()).is_none());
            fs::remove_file(alias).unwrap();
            fs::set_permissions(&kit, fs::Permissions::from_mode(0o755)).unwrap();
            assert!(journal_entry(&root, qa, pin()).is_none());
        }
    }

    #[test]
    fn incomplete_or_linked_proton_update_never_downgrades() {
        let qa = tempfile::tempdir().unwrap();
        let new = qa.path().join("SopwithProtonR26");
        assert_eq!(ProtonKit::prefer(qa.path()), Some(ProtonKit::R24));
        std::os::unix::fs::symlink("absent", &new).unwrap();
        assert_eq!(ProtonKit::prefer(qa.path()), Some(ProtonKit::R26));
        fs::remove_file(&new).unwrap();
        fs::create_dir(&new).unwrap();
        assert_eq!(ProtonKit::prefer(qa.path()), Some(ProtonKit::R26));
        assert_ne!(ProtonKit::R24.manifest(), ProtonKit::R26.manifest());
    }

    #[test]
    fn no_guessing_kit_paths_or_accepting_partial_pins() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        for kit in Kit::ALL {
            assert!(locate(Path::new("/not-a-checkout/control"), kit).is_none());
            assert!(!pinned(&file, 1, kit.manifest(), true));
            assert!(!pinned(
                &file,
                fs::metadata(&file).unwrap().len(),
                kit.manifest(),
                false
            ));
        }
    }
}
