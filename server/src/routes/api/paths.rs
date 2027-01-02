//! Every method of `/api/v1` and its handler.

use axum::{
    extract::DefaultBodyLimit,
    routing::{delete, get, patch, post, put},
    Router,
};

use super::{
    access, actions, builder, catalog, discovery, export, files, interfaces, live, locks, market,
    me, members, metrics, org, own_logic, processes, records, rules, stopwatch, structure, today,
    transfer, workspaces,
};
use crate::error::ApiError;
use crate::AppState;

pub fn router() -> Router<AppState> {
    let ws = "/workspaces/{ws}";
    Router::new()
        .route("/me", get(me::me))
        .route("/me/stopwatches", get(stopwatch::of_user))
        .route("/ws", get(live::connect))
        .route("/tokens", get(me::tokens).post(me::create_token))
        .route("/tokens/{id}", delete(me::revoke_token))
        .route("/market/me", get(market::me))
        .route(
            "/market/categories",
            get(market::categories).post(market::create_category),
        )
        .route("/market/categories/{id}", patch(market::update_category))
        .route("/market/builds", get(market::list).post(market::create))
        .route("/market/mine", get(market::mine))
        .route(
            "/market/builds/{id}",
            get(market::get).patch(market::about).delete(market::delete),
        )
        .route("/market/builds/{id}/content", put(market::retake))
        .route("/market/builds/{id}/publish", post(market::publish))
        .route("/market/builds/{id}/hide", post(market::hide))
        .route("/market/builds/{id}/show", post(market::show))
        .route("/market/builds/{id}/install", post(market::install))
        .route("/market/builds/{id}/fit", get(market::fit))
        .route("/market/builds/{id}/plan", put(market::plan))
        .route("/market/builds/{id}/preview", post(market::preview))
        .route("/market/collection", get(market::collection))
        .route(
            "/market/collection/{id}",
            put(market::collect).delete(market::uncollect),
        )
        .route("/market/publishers", get(market::publishers))
        .route(
            "/market/publishers/{user}",
            put(market::grant).delete(market::revoke),
        )
        .route(
            "/workspaces",
            get(workspaces::list).post(workspaces::create),
        )
        .route(
            "/workspaces/import",
            post(transfer::import).layer(DefaultBodyLimit::disable()),
        )
        .route(
            ws,
            get(workspaces::get)
                .patch(workspaces::rename)
                .delete(workspaces::delete),
        )
        .route(&format!("{ws}/export"), get(transfer::export))
        .route(&format!("{ws}/copy"), post(transfer::copy))
        .route(&format!("{ws}/archive"), post(workspaces::archive))
        .route(&format!("{ws}/restore"), post(workspaces::restore))
        .route(&format!("{ws}/transfer"), post(workspaces::transfer))
        .route(&format!("{ws}/template"), post(workspaces::apply_template))
        .route(&format!("{ws}/convert"), post(workspaces::convert))
        .route(&format!("{ws}/leave"), post(members::leave))
        .route(
            &format!("{ws}/members"),
            get(members::list).post(members::invite),
        )
        .route(
            &format!("{ws}/members/{{id}}"),
            get(members::get).patch(members::update),
        )
        .route(
            &format!("{ws}/members/{{id}}/revoke"),
            post(members::revoke),
        )
        .route(
            &format!("{ws}/members/{{id}}/remove"),
            post(members::remove),
        )
        .route(
            &format!("{ws}/invite-links"),
            get(members::links).post(members::create_link),
        )
        .route(
            &format!("{ws}/invite-links/{{id}}/revoke"),
            post(members::revoke_link),
        )
        .route("/invitations", get(members::invitations))
        .route("/invitations/{id}/accept", post(members::accept))
        .route("/invitations/{id}/decline", post(members::decline))
        .route(
            &format!("{ws}/positions"),
            get(org::positions).post(org::create_position),
        )
        .route(
            &format!("{ws}/positions/{{id}}"),
            get(org::position).patch(org::update_position),
        )
        .route(
            &format!("{ws}/positions/{{id}}/archive"),
            post(org::archive_position),
        )
        .route(
            &format!("{ws}/positions/{{id}}/restore"),
            post(org::restore_position),
        )
        .route(
            &format!("{ws}/roles"),
            get(org::roles).post(org::create_role),
        )
        .route(&format!("{ws}/roles/{{id}}"), patch(org::update_role))
        .route(
            &format!("{ws}/roles/{{id}}/archive"),
            post(org::archive_role),
        )
        .route(
            &format!("{ws}/roles/{{id}}/restore"),
            post(org::restore_role),
        )
        .route(&format!("{ws}/access"), get(access::all))
        .route(&format!("{ws}/access/explain"), get(access::explain))
        .route(&format!("{ws}/access/mine"), get(access::mine))
        .route(
            &format!("{ws}/assignments"),
            get(access::assignments).post(access::assign),
        )
        .route(
            &format!("{ws}/assignments/{{id}}"),
            delete(access::unassign),
        )
        .route(
            &format!("{ws}/grants"),
            get(access::grants).post(access::grant),
        )
        .route(&format!("{ws}/grants/{{id}}"), delete(access::ungrant))
        .route(
            &format!("{ws}/visibility"),
            get(access::visibility).post(access::rule),
        )
        .route(&format!("{ws}/visibility/{{id}}"), delete(access::unrule))
        .route(&format!("{ws}/changes"), get(workspaces::changes))
        .route(&format!("{ws}/locks"), get(locks::list).post(locks::take))
        .route(&format!("{ws}/locks/{{id}}"), delete(locks::release))
        .route(&format!("{ws}/locks/{{id}}/renew"), post(locks::renew))
        .route(
            &format!("{ws}/sections"),
            get(structure::sections).post(structure::create_section),
        )
        .route(
            &format!("{ws}/sections/{{id}}"),
            get(structure::section).patch(structure::update_section),
        )
        .route(
            &format!("{ws}/sections/{{id}}/archive"),
            post(structure::archive_section),
        )
        .route(
            &format!("{ws}/sections/{{id}}/restore"),
            post(structure::restore_section),
        )
        .route(
            &format!("{ws}/sections/from-template"),
            post(builder::from_template),
        )
        .route(
            &format!("{ws}/sections/{{id}}/compatible"),
            get(builder::compatible),
        )
        .route(
            &format!("{ws}/sections/{{id}}/pages"),
            get(builder::pages).post(builder::create_page),
        )
        .route(
            &format!("{ws}/pages/{{id}}"),
            get(builder::page).patch(builder::update_page),
        )
        .route(
            &format!("{ws}/pages/{{id}}/blocks/{{n}}/move"),
            post(builder::move_block),
        )
        .route(
            &format!("{ws}/pages/{{id}}/archive"),
            post(builder::archive_page),
        )
        .route(
            &format!("{ws}/pages/{{id}}/restore"),
            post(builder::restore_page),
        )
        .route(
            &format!("{ws}/collections/{{id}}/forms"),
            get(builder::forms).post(builder::create_form),
        )
        .route(
            &format!("{ws}/forms/{{id}}"),
            get(builder::form).patch(builder::update_form),
        )
        .route(
            &format!("{ws}/forms/{{id}}/archive"),
            post(builder::archive_form),
        )
        .route(
            &format!("{ws}/forms/{{id}}/restore"),
            post(builder::restore_form),
        )
        .route(
            &format!("{ws}/collections"),
            get(structure::collections).post(structure::create_collection),
        )
        .route(
            &format!("{ws}/collections/{{id}}"),
            get(structure::collection).patch(structure::update_collection),
        )
        .route(
            &format!("{ws}/collections/{{id}}/archive"),
            post(structure::archive_collection),
        )
        .route(
            &format!("{ws}/collections/{{id}}/restore"),
            post(structure::restore_collection),
        )
        .route(
            &format!("{ws}/collections/{{id}}/fields"),
            post(structure::add_field),
        )
        .route(
            &format!("{ws}/collections/{{id}}/fields/{{field}}"),
            patch(structure::update_field).delete(structure::remove_field),
        )
        .route(
            &format!("{ws}/collections/{{id}}/fields/{{field}}/restore"),
            post(structure::restore_field),
        )
        .route(
            &format!("{ws}/collections/{{id}}/fields/{{field}}/move"),
            post(structure::move_field),
        )
        .route(
            &format!("{ws}/collections/{{id}}/fields/{{field}}/type"),
            post(structure::retype_field),
        )
        .route(
            &format!("{ws}/collections/{{id}}/interfaces"),
            post(interfaces::declare),
        )
        .route(
            &format!("{ws}/collections/{{id}}/interfaces/{{interface}}"),
            delete(interfaces::undeclare),
        )
        .route(
            &format!("{ws}/collections/{{id}}/records"),
            get(records::list).post(records::create),
        )
        .route(
            &format!("{ws}/records/{{id}}"),
            get(records::get)
                .patch(records::update)
                .delete(records::delete),
        )
        .route(
            &format!("{ws}/records/{{id}}/restore"),
            post(records::restore),
        )
        .route(
            &format!("{ws}/records/{{id}}/owner"),
            post(records::reassign),
        )
        .route(
            &format!("{ws}/records/{{id}}/history"),
            get(records::history),
        )
        .route(
            &format!("{ws}/records/{{id}}/transitions"),
            get(processes::available).post(processes::take),
        )
        .route(
            &format!("{ws}/collections/{{id}}/processes"),
            post(processes::attach),
        )
        .route(
            &format!("{ws}/collections/{{id}}/processes/{{process}}"),
            delete(processes::detach).put(own_logic::update_process),
        )
        .route(
            &format!("{ws}/collections/{{id}}/own-processes"),
            post(own_logic::create_process),
        )
        .route(
            &format!("{ws}/collections/{{id}}/own-actions"),
            post(own_logic::create_action),
        )
        .route(
            &format!("{ws}/collections/{{id}}/actions"),
            get(actions::available).post(actions::attach),
        )
        .route(
            &format!("{ws}/collections/{{id}}/actions/{{action}}"),
            post(actions::run_on_collection)
                .delete(actions::detach)
                .put(own_logic::update_action),
        )
        .route(
            &format!("{ws}/records/{{id}}/actions/{{action}}"),
            post(actions::run_on_record),
        )
        .route(
            &format!("{ws}/collections/{{id}}/metrics/{{metric}}"),
            get(metrics::of_collection),
        )
        .route(
            &format!("{ws}/collections/{{id}}/query"),
            post(metrics::query_collection),
        )
        .route(
            &format!("{ws}/pages/{{id}}/blocks/{{n}}/data"),
            get(metrics::block_data),
        )
        .route(&format!("{ws}/collections/{{id}}/export"), get(export::csv))
        .route(
            &format!("{ws}/collections/{{id}}/query/export"),
            post(export::query_csv),
        )
        .route(
            &format!("{ws}/pages/{{id}}/blocks/{{n}}/export"),
            get(export::block_csv),
        )
        .route(&format!("{ws}/pages/{{id}}/export"), get(export::page_xlsx))
        // The upload counts its bytes itself, against MAX_FILE_MB (docs/034).
        .route(
            &format!("{ws}/files"),
            post(files::upload).layer(DefaultBodyLimit::disable()),
        )
        .route(&format!("{ws}/files/{{id}}"), get(files::download))
        .route(
            &format!("{ws}/collections/{{id}}/values/{{field}}"),
            get(records::used_values),
        )
        .route(&format!("{ws}/today"), get(today::day))
        .route(&format!("{ws}/today/report"), put(today::report))
        .route(&format!("{ws}/today/plan"), get(today::plan))
        .route(&format!("{ws}/course/day"), get(today::course_day))
        .route(
            &format!("{ws}/course/calendar"),
            get(today::course_calendar),
        )
        .route(&format!("{ws}/course/review"), post(today::course_review))
        .route(
            &format!("{ws}/flashcards/{{id}}/answer"),
            post(today::flashcard_answer),
        )
        .route(&format!("{ws}/course/weak"), post(today::course_weak))
        .route(
            &format!("{ws}/stopwatch"),
            get(stopwatch::mine)
                .post(stopwatch::start)
                .patch(stopwatch::change)
                .delete(stopwatch::discard),
        )
        .route(&format!("{ws}/stopwatch/stop"), post(stopwatch::stop))
        .route(&format!("{ws}/stopwatch/pause"), post(stopwatch::pause))
        .route(&format!("{ws}/stopwatch/resume"), post(stopwatch::resume))
        .route(&format!("{ws}/stopwatch/restore"), post(stopwatch::restore))
        .route(&format!("{ws}/rules"), get(rules::list))
        .route(&format!("{ws}/sections/{{id}}/rules"), post(rules::enable))
        .route(
            &format!("{ws}/sections/{{id}}/own-rules"),
            post(own_logic::create_rule),
        )
        .route(
            &format!("{ws}/rules/{{id}}"),
            patch(rules::update).delete(own_logic::delete_rule),
        )
        .route(&format!("{ws}/rules/{{id}}/runs"), get(rules::runs))
        .route("/dev/clock", post(rules::shift_clock))
        .route("/catalog", get(catalog::list))
        .route("/catalog/{id}", get(catalog::detail))
        .route("/discovery", get(discovery::openapi))
        .fallback(|| async { ApiError::not_found("API method") })
}
