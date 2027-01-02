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
mod ui_en;
mod ui_ru;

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
            /// Weekday names, Monday first: "понедельник" / "Monday".
            pub weekdays: [&'static str; 7],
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
    tokens_title,
    tokens_hint,
    tokens_name,
    tokens_space,
    tokens_all_spaces,
    tokens_read_only,
    tokens_expiry,
    tokens_days_30,
    tokens_days_90,
    tokens_days_365,
    tokens_no_expiry,
    tokens_create,
    tokens_new,
    tokens_copy,
    tokens_copied,
    tokens_none,
    tokens_used,
    tokens_never,
    tokens_until,
    tokens_forever,
    tokens_revoke,
    tokens_revoke_ask,
    tokens_cancel,
    tokens_error,
    btn_save,
    auth_login_title,
    auth_login,
    auth_login_hint,
    auth_password,
    auth_password_hint,
    auth_password_repeat,
    auth_name,
    auth_name_hint,
    auth_sign_in,
    auth_no_account,
    auth_register_link,
    auth_have_account,
    auth_register_title,
    auth_register,
    auth_first_admin,
    auth_forgot,
    auth_signed_out,
    auth_err_wrong,
    auth_err_too_many,
    auth_err_blocked,
    auth_err_login,
    auth_err_taken,
    auth_err_name,
    auth_err_password,
    auth_err_repeat,
    auth_err_register_limit,
    auth_join_title,
    auth_join_text,
    auth_join_from,
    auth_join_as,
    auth_join_button,
    auth_join_register,
    auth_join_register_button,
    auth_link_gone_title,
    auth_link_gone_text,
    auth_reset_title,
    auth_reset_for,
    auth_reset_button,
    profile_password_title,
    profile_password_current,
    profile_password_new,
    profile_password_change,
    profile_password_hint,
    profile_password_saved,
    profile_err_current,
    profile_sessions_title,
    profile_sessions_count,
    profile_sessions_close,
    profile_sessions_closed,
    nav_admin,
    admin_title,
    admin_state,
    admin_created,
    admin_last_login,
    admin_never,
    admin_is_admin,
    admin_is_blocked,
    admin_no_password,
    admin_you,
    admin_reset,
    admin_block,
    admin_unblock,
    admin_make_admin,
    admin_remove_admin,
    admin_new_title,
    admin_new_hint,
    admin_create,
    admin_link_for,
    admin_link_text,
    admin_done,
    admin_err_yourself,
    admin_log_title,
    admin_log_empty,
    admin_by_server,
    admin_did_block,
    admin_did_unblock,
    admin_did_admin,
    admin_did_unadmin,
    admin_did_reset,
    admin_did_create,
    admin_did_other,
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
    home_new,
    home_new_name,
    home_new_template,
    home_template_none,
    home_template_none_text,
    home_collection_empty,
    home_find_market,
    home_template_sections,
    home_create,
    home_limit,
    home_mine,
    home_member,
    home_created,
    home_archived,
    home_restore,
    home_delete,
    home_delete_text,
    home_delete_go,
    home_err_limit,
    home_err_name,
    home_err_other,
    home_load,
    home_load_text,
    home_load_file,
    home_load_name,
    home_load_name_hint,
    home_load_button,
    home_load_err_file,
    home_load_err_size,
    home_load_err_no_file,
    nav_workspaces,
    ws_sections,
    ws_loading,
    ws_noscript,
    nav_wiki,
    nav_market,
    nav_collection,
    market_title,
    collection_title,
    market_noscript,
    sw_open,
    wiki_title,
    wiki_intro,
    wiki_all,
    wiki_search,
    wiki_none,
    wiki_kind_field_type,
    wiki_kind_view_kind,
    wiki_kind_interface,
    wiki_kind_process,
    wiki_group_field_type,
    wiki_group_view_kind,
    wiki_group_interface,
    wiki_group_process,
    wiki_fields,
    wiki_field_id,
    wiki_field_title,
    wiki_optional,
    wiki_field_type,
    wiki_ops,
    wiki_kind_access,
    wiki_group_access,
    wiki_reads,
    wiki_read_by,
    wiki_events,
    wiki_atoms,
    wiki_level_workspace,
    wiki_level_section,
    wiki_level_table,
    wiki_level_field,
    wiki_kind_rule,
    wiki_group_rule,
    wiki_kind_action,
    wiki_group_action,
    wiki_kind_widget_kind,
    wiki_group_widget_kind,
    export_from,
    export_to,
    export_weekday,
    export_hour,
    export_item,
    export_value,
    export_goal,
    export_total,
    export_denied,
    export_failed,
    export_summary,
    export_workspace,
    export_section,
    export_page,
    export_range,
    export_range_own,
    export_range_all,
    export_at,
    export_by,
    export_sheet,
    export_block,
    export_skipped,
    export_planned,
    export_done,
    export_done_pct,
    export_missed,
    export_pending,
    export_no_group,
    export_hidden,
    export_previous,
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

    /// Strings of the interface scripts (`web/js`), `{name}` marks where a value goes.
    pub fn ui(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Lang::Ru => ui_ru::UI,
            Lang::En => ui_en::UI,
        }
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
mod tests;
