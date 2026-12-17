//! Interface languages: Russian and English.
//!
//! The language of a request: the `lang` cookie, then the browser's `Accept-Language`,
//! then Russian. A signed-in user's choice is stored in the profile and put into the
//! cookie at sign-in and whenever it changes, so pages never need a database lookup to
//! pick the language.
//!
//! Adding a language: copy `en.rs`, translate it, add a variant to [`Lang`], to
//! [`Lang::ALL`] and to [`Lang::strings`]. A missing string does not compile; an empty one
//! or a lost `{}` fails `cargo test`.

mod en;
mod ru;

use axum::{
    extract::FromRequestParts,
    http::{header, request::Parts, HeaderMap, HeaderValue},
};
use std::convert::Infallible;
use std::ops::Deref;

pub const COOKIE: &str = "lang";

macro_rules! strings {
    ($($name:ident),* $(,)?) => {
        /// Every piece of interface text in one language. `{}` marks where a value goes.
        pub struct Strings {
            $(pub $name: &'static str,)*
            /// Month names in a full date: "декабря" / "December".
            pub months: [&'static str; 12],
            /// `true`: "17 декабря 2026"; `false`: "December 17, 2026".
            pub day_first: bool,
        }

        impl Strings {
            #[allow(dead_code)]
            pub fn entries(&self) -> Vec<(&'static str, &'static str)> {
                vec![$((stringify!($name), self.$name)),*]
            }
        }
    };
}

strings! {
    code,
    lang_name,
    lang_short,
    app_name,
    nav_home,
    nav_profile,
    sign_out,
    home_title,
    home_empty_title,
    home_empty_text,
    profile_title,
    profile_id,
    profile_id_hint,
    profile_username,
    profile_username_hint,
    profile_since,
    profile_timezone,
    profile_language,
    lang_auto,
    profile_saved,
    profile_err_timezone,
    btn_save,
    signed_out_title,
    signed_out_text,
    sign_in_again,
    signin_error_title,
    signin_error_text,
    not_found_title,
    not_found_text,
    back_home,
    nav_api,
    api_title,
    api_intro,
    api_loading,
    api_load_error,
    api_platform,
    api_pick,
    api_parameters,
    api_request,
    api_responses,
    api_example,
    api_download,
    api_no_collections,
    api_required,
    nav_invitations,
    inv_title,
    inv_empty_title,
    inv_empty_text,
    inv_from,
    inv_sent,
    inv_expires,
    inv_accept,
    inv_decline,
    inv_accepted,
    inv_declined,
    inv_failed,
}

impl Strings {
    /// "17 декабря 2026" / "December 17, 2026" from an RFC 3339 timestamp; the input
    /// unchanged if it cannot be read.
    pub fn date(&self, iso: &str) -> String {
        let Ok(dt) = chrono::DateTime::parse_from_rfc3339(iso) else {
            return iso.to_string();
        };
        use chrono::Datelike;
        let month = self.months[dt.month0() as usize];
        if self.day_first {
            format!("{} {month} {}", dt.day(), dt.year())
        } else {
            format!("{month} {}, {}", dt.day(), dt.year())
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Ru,
    En,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::Ru, Lang::En];
    pub const DEFAULT: Lang = Lang::Ru;

    pub fn strings(self) -> &'static Strings {
        match self {
            Lang::Ru => &ru::STRINGS,
            Lang::En => &en::STRINGS,
        }
    }

    pub fn code(self) -> &'static str {
        self.strings().code
    }

    /// "ru", "ru-RU", "EN_us" → a language; anything else → `None`.
    pub fn from_tag(tag: &str) -> Option<Lang> {
        let primary = tag.split(['-', '_']).next()?.trim().to_ascii_lowercase();
        Lang::ALL.into_iter().find(|l| l.code() == primary)
    }

    /// The first supported language in an `Accept-Language` header, by preference.
    pub fn negotiate(accept: &str) -> Option<Lang> {
        let mut tags: Vec<(f32, &str)> = accept
            .split(',')
            .filter_map(|part| {
                let mut it = part.split(';');
                let tag = it.next()?.trim();
                let q = it
                    .find_map(|p| p.trim().strip_prefix("q="))
                    .and_then(|q| q.parse().ok())
                    .unwrap_or(1.0);
                Some((q, tag))
            })
            .collect();
        tags.sort_by(|a, b| b.0.total_cmp(&a.0));
        tags.into_iter().find_map(|(_, tag)| Lang::from_tag(tag))
    }

    pub fn from_headers(headers: &HeaderMap) -> Lang {
        cookie(headers)
            .and_then(Lang::from_tag)
            .or_else(|| {
                headers
                    .get(header::ACCEPT_LANGUAGE)
                    .and_then(|v| v.to_str().ok())
                    .and_then(Lang::negotiate)
            })
            .unwrap_or(Lang::DEFAULT)
    }
}

fn cookie(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|c| {
            let (k, v) = c.trim().split_once('=')?;
            (k == COOKIE).then_some(v)
        })
}

/// `Set-Cookie` for the chosen language, kept for a year.
pub fn set_cookie(lang: Lang, secure: bool) -> HeaderValue {
    let secure = if secure { "; Secure" } else { "" };
    HeaderValue::from_str(&format!(
        "{COOKIE}={}; Path=/; SameSite=Lax; Max-Age=31536000{secure}",
        lang.code()
    ))
    .expect("cookie header")
}

/// Interface text for this request, handed to templates as `t`.
pub struct Locale {
    pub lang: Lang,
}

impl Deref for Locale {
    type Target = Strings;
    fn deref(&self) -> &Strings {
        self.lang.strings()
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Locale {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Infallible> {
        Ok(Locale {
            lang: Lang::from_headers(&parts.headers),
        })
    }
}

/// Only local paths are followed after a redirect, never another site.
pub fn safe_next(next: Option<&str>) -> &str {
    match next {
        Some(p) if p.starts_with('/') && !p.starts_with("//") && !p.contains('\\') => p,
        _ => "/",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_is_complete_and_consistent() {
        let reference = Lang::En.strings().entries();
        for lang in Lang::ALL {
            let s = lang.strings();
            assert_eq!(Lang::from_tag(s.code), Some(lang));
            for ((key, value), (_, ref_value)) in s.entries().iter().zip(&reference) {
                assert!(!value.trim().is_empty(), "{lang:?}.{key} is empty");
                assert_eq!(
                    value.matches("{}").count(),
                    ref_value.matches("{}").count(),
                    "{lang:?}.{key}: placeholders differ from English"
                );
            }
            assert!(s.months.iter().all(|m| !m.is_empty()));
        }
    }

    #[test]
    fn negotiation() {
        assert_eq!(Lang::negotiate("en-US,en;q=0.9,ru;q=0.8"), Some(Lang::En));
        assert_eq!(Lang::negotiate("de;q=1,ru;q=0.5"), Some(Lang::Ru));
        assert_eq!(Lang::negotiate("de"), None);
    }

    #[test]
    fn dates() {
        assert_eq!(
            Lang::Ru.strings().date("2026-12-17T06:00:00Z"),
            "17 декабря 2026"
        );
        assert_eq!(
            Lang::En.strings().date("2026-12-17T06:00:00Z"),
            "December 17, 2026"
        );
    }

    #[test]
    fn next_is_local_only() {
        assert_eq!(safe_next(Some("/profile")), "/profile");
        assert_eq!(safe_next(Some("//evil.com")), "/");
        assert_eq!(safe_next(Some("https://evil.com")), "/");
        assert_eq!(safe_next(None), "/");
    }
}
