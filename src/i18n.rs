//! Resolve messages when they are created. File names, registry data and
//! third-party error descriptions are always passed through verbatim.
use serde::{Deserialize, Serialize};
use std::cell::Cell;

#[derive(Clone, Copy, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Preference {
    #[default]
    System,
    Ru,
    En,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Language {
    Ru,
    En,
}

impl Preference {
    pub fn resolve(self, system: Language) -> Language {
        match self {
            Self::System => system,
            Self::Ru => Language::Ru,
            Self::En => Language::En,
        }
    }
}

// IPC requests can overlap. A process-wide locale could change while a
// background scan or file operation is running.
thread_local! {
    static ACTIVE: Cell<Language> = const { Cell::new(Language::Ru) };
}

impl Language {
    // Only needed if the native window fails to start. Once WebView is
    // available it supplies the effective language with every IPC message.
    #[cfg(windows)]
    pub fn startup() -> Self {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetUserDefaultUILanguage() -> u16;
        }
        // SAFETY: this read-only Win32 call takes no arguments. The low ten
        // bits hold the primary language ID, independent of the sublanguage.
        let primary = unsafe { GetUserDefaultUILanguage() } & 0x03ff;
        if primary == 0x19 {
            Self::Ru
        } else {
            Self::En
        }
    }

    #[cfg(unix)]
    pub fn startup() -> Self {
        let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .filter_map(|key| std::env::var(key).ok())
            .find(|value| !value.is_empty())
            .unwrap_or_default();
        if locale
            .split(['_', '-', '.', '@'])
            .next()
            .is_some_and(|tag| tag.eq_ignore_ascii_case("ru"))
        {
            Self::Ru
        } else {
            Self::En
        }
    }

    pub fn from_tag(tag: Option<&str>) -> Self {
        match tag {
            Some("en") => Self::En,
            _ => Self::Ru,
        }
    }

    pub fn current() -> Self {
        ACTIVE.get()
    }

    pub fn with<T>(self, action: impl FnOnce() -> T) -> T {
        struct Reset(Language);
        impl Drop for Reset {
            fn drop(&mut self) {
                ACTIVE.set(self.0);
            }
        }
        let _reset = Reset(ACTIVE.replace(self));
        action()
    }
}

// Both variants are checked by the compiler, including captured format args.
macro_rules! tr {
    ($ru:expr, $en:expr $(,)?) => {
        match $crate::i18n::Language::current() {
            $crate::i18n::Language::Ru => $ru,
            $crate::i18n::Language::En => $en,
        }
    };
}

macro_rules! tr_format {
    ($ru:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        tr!(format!($ru $(, $arg)*), format!($en $(, $arg)*))
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_and_parallel_requests_keep_independent_languages() {
        let barrier = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            for lang in [Language::En, Language::Ru] {
                let barrier = &barrier;
                scope.spawn(move || {
                    lang.with(|| {
                        barrier.wait();
                        assert_eq!(Language::current(), lang);
                        Language::Ru.with(|| assert_eq!(tr!("да", "yes"), "да"));
                        assert_eq!(Language::current(), lang);
                    });
                    assert_eq!(Language::current(), Language::Ru);
                });
            }
        });
    }
}
