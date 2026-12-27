//! A read-only snapshot for one opted-in boot, never machine metadata.
use std::sync::Arc;

use objc2_foundation::{NSString, NSStringCompareOptions};
use serde::de::{MapAccess, Visitor, value::MapAccessDeserializer};
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

use super::{Boot, State};

#[derive(Deserialize)]
struct Envelope {
    #[serde(deserialize_with = "catalog_object")]
    guest_catalog: Wire,
}

// Serde's tagged enum also accepts a positional sequence. The worker sends
// only objects; retain duplicate keys for the derived decoder to reject.
fn catalog_object<'de, D: Deserializer<'de>>(de: D) -> Result<Wire, D::Error> {
    struct Object;
    impl<'de> Visitor<'de> for Object {
        type Value = Wire;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a guest catalog object")
        }

        fn visit_map<M: MapAccess<'de>>(self, map: M) -> Result<Wire, M::Error> {
            Wire::deserialize(MapAccessDeserializer::new(map))
        }
    }
    de.deserialize_map(Object)
}

#[derive(Deserialize)]
#[serde(tag = "phase", rename_all = "lowercase", deny_unknown_fields)]
enum Wire {
    Waiting {},
    Failed {},
    Ready {
        arch: String,
        names: Vec<String>,
        truncated: bool,
    },
}

pub(crate) enum GuestCatalog {
    Waiting,
    Failed,
    Ready { names: Vec<String>, truncated: bool },
}

impl GuestCatalog {
    pub(super) fn initial(boot: Boot) -> Option<Arc<Self>> {
        (boot == Boot::GuestTools).then(|| Arc::new(Self::Waiting))
    }

    pub(super) fn update(current: &mut Option<Arc<Self>>, state: State, next: Option<Self>) {
        if matches!(state, State::Stopped | State::Failed) {
            *current = None;
        } else if let (Some(slot), Some(next)) = (current, next) {
            *slot = Arc::new(next);
        }
    }

    pub(super) fn decode(line: &[u8], guest_arch: &str) -> Option<Self> {
        let event: Envelope = serde_json::from_slice(line).ok()?;
        match event.guest_catalog {
            Wire::Waiting {} => Some(Self::Waiting),
            Wire::Failed {} => Some(Self::Failed),
            Wire::Ready {
                arch,
                names,
                truncated,
            } => {
                if !matches!(
                    (guest_arch, arch.as_str()),
                    ("arm64", "arm64") | ("x86_64", "amd64")
                ) || names.len() > 64
                    || !valid_names(&names)
                {
                    return None;
                }
                Some(Self::Ready { names, truncated })
            }
        }
    }

    pub(super) fn summary(&self) -> Value {
        let (status, count, truncated) = match self {
            Self::Waiting => ("waiting", 0, false),
            Self::Failed => ("failed", 0, false),
            Self::Ready { names, truncated } => ("ready", names.len(), *truncated),
        };
        json!({"status":status, "count":count, "truncated":truncated})
    }
}

impl std::fmt::Debug for GuestCatalog {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.summary().fmt(f)
    }
}

fn valid_names(names: &[String]) -> bool {
    // Match GuestCatalog.swift's scalar categories, including combining marks.
    // A mark alone isn't a word. Only the fixed pattern is interpreted by ICU.
    objc2::rc::autoreleasepool(|_| {
        let pattern = NSString::from_str(r"\A(?=.*[\p{L}\p{Nd}])[\p{L}\p{Nd}\p{M} .+()&_-]+\z");
        names.iter().all(|name| {
            if name.is_empty()
                || name.len() > 96
                || name.starts_with([' ', '-'])
                || name.ends_with(' ')
                || name.contains(" -")
                || name.contains("..")
            {
                return false;
            }
            let text = NSString::from_str(name);
            unsafe {
                text.rangeOfString_options(
                    &pattern,
                    NSStringCompareOptions::NSRegularExpressionSearch,
                )
                .length
                    != 0
            }
        })
    })
}
