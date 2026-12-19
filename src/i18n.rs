//! One locale for the window and its background workers. Only app-owned
//! labels are translated. Never run user data through a string dictionary.
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};

static FRENCH: AtomicBool = AtomicBool::new(false);

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[default]
    #[serde(rename = "en")]
    English,
    #[serde(rename = "fr")]
    French,
}

impl Language {
    pub fn current() -> Self {
        if FRENCH.load(Ordering::Relaxed) {
            Self::French
        } else {
            Self::English
        }
    }
    pub fn activate(self) {
        FRENCH.store(self == Self::French, Ordering::Relaxed);
    }
    pub fn for_profile(saved: Option<Self>, existing: bool) -> Self {
        saved.unwrap_or(if existing {
            Self::French
        } else {
            Self::English
        })
    }
}

// Both variants are checked by rustc, including format arguments. Literal
// labels need no allocation or lookup table.
#[macro_export]
macro_rules! tr {
    ($en:expr,$fr:expr $(,)?) => {
        if $crate::i18n::Language::current() == $crate::i18n::Language::English {
            $en
        } else {
            $fr
        }
    };
}
#[macro_export]
macro_rules! tr_format {
    ($en:literal,$fr:literal $(,$arg:expr)* $(,)?) => {
        $crate::tr!(format!($en $(,$arg)*), format!($fr $(,$arg)*))
    };
}
#[macro_export]
macro_rules! tr_bail {
    ($($tokens:tt)*) => { anyhow::bail!($crate::tr_format!($($tokens)*)) };
}
