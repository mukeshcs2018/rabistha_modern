use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{modules::wishlist::handlers, state::AppState};

pub fn wishlist_router() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(handlers::list_wishlist))
        .routes(routes!(
            handlers::put_wishlist_item,
            handlers::delete_wishlist_item
        ))
}
