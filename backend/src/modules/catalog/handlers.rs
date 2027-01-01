use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use uuid::Uuid;

use crate::{
    error::{AppError, ErrorEnvelope},
    extract::{AppJson, AppPath, AppQuery},
    middleware::{
        attach_no_store, client_ip::OptionalConnectInfo, extract_request_meta,
        request_id::OptionalRequestId,
    },
    modules::{
        auth::extractors::AuthenticatedUser,
        catalog::{
            dto::{
                AdminProductDetailResponse, AdminProductsListQuery, AdminProductsListResponse,
                AdminVariantResponse, CategoriesListResponse, CategoryResponse,
                CreateCategoryPayload, CreateProductPayload, CreateVariantPayload,
                PublicProductLookupResponse, PublicProductsListQuery, PublicProductsListResponse,
                UpdateCategoryPayload, UpdateProductPayload, UpdateVariantPayload,
            },
            service,
        },
    },
    state::AppState,
};

#[utoipa::path(
    get,
    path = "/categories",
    tag = "catalog",
    responses(
        (status = 200, description = "Active storefront categories", body = CategoriesListResponse)
    )
)]
pub async fn list_public_categories(State(state): State<AppState>) -> Result<Response, AppError> {
    let body = service::list_public_categories(&state).await?;
    Ok((StatusCode::OK, Json(body)).into_response())
}

#[utoipa::path(
    get,
    path = "/products",
    tag = "catalog",
    params(PublicProductsListQuery),
    responses(
        (status = 200, description = "Paginated published products", body = PublicProductsListResponse),
        (status = 400, description = "Invalid query parameter or cursor", body = ErrorEnvelope)
    )
)]
pub async fn list_public_products(
    State(state): State<AppState>,
    AppQuery(query): AppQuery<PublicProductsListQuery>,
) -> Result<Response, AppError> {
    let body = service::list_public_products(&state, query).await?;
    Ok((StatusCode::OK, Json(body)).into_response())
}

#[utoipa::path(
    get,
    path = "/products/{slug}",
    tag = "catalog",
    params(
        ("slug" = String, Path, description = "Product URL slug")
    ),
    responses(
        (status = 200, description = "Published product detail or slug redirect target", body = PublicProductLookupResponse),
        (status = 404, description = "Product not found", body = ErrorEnvelope)
    )
)]
pub async fn get_public_product(
    State(state): State<AppState>,
    AppPath(slug): AppPath<String>,
) -> Result<Response, AppError> {
    let body = service::get_public_product_by_slug(&state, &slug).await?;
    Ok((StatusCode::OK, Json(body)).into_response())
}

#[utoipa::path(
    get,
    path = "/admin/categories",
    tag = "catalog-admin",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    responses(
        (status = 200, description = "All categories", body = CategoriesListResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Missing catalog:read permission", body = ErrorEnvelope)
    )
)]
pub async fn list_admin_categories(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
) -> Result<Response, AppError> {
    auth.require_permission("catalog:read")?;
    let body = service::list_admin_categories(&state).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/admin/categories",
    tag = "catalog-admin",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    request_body = CreateCategoryPayload,
    responses(
        (status = 201, description = "Category created", body = CategoryResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Origin check or permission failed", body = ErrorEnvelope),
        (status = 409, description = "Duplicate slug or name", body = ErrorEnvelope),
        (status = 422, description = "Validation error", body = ErrorEnvelope)
    )
)]
pub async fn create_category(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    auth: AuthenticatedUser,
    AppJson(payload): AppJson<CreateCategoryPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("catalog:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::create_category(&state, auth.user.id, payload, meta).await?;
    let mut response = (StatusCode::CREATED, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    patch,
    path = "/admin/categories/{id}",
    tag = "catalog-admin",
    params(
        ("id" = Uuid, Path, description = "Category ID")
    ),
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    request_body = UpdateCategoryPayload,
    responses(
        (status = 200, description = "Category updated", body = CategoryResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Origin check or permission failed", body = ErrorEnvelope),
        (status = 404, description = "Category not found", body = ErrorEnvelope),
        (status = 409, description = "Duplicate slug or name", body = ErrorEnvelope),
        (status = 422, description = "Validation error", body = ErrorEnvelope)
    )
)]
pub async fn update_category(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    auth: AuthenticatedUser,
    AppPath(category_id): AppPath<Uuid>,
    AppJson(payload): AppJson<UpdateCategoryPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("catalog:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::update_category(&state, auth.user.id, category_id, payload, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    get,
    path = "/admin/products",
    tag = "catalog-admin",
    params(AdminProductsListQuery),
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    responses(
        (status = 200, description = "Paginated admin products", body = AdminProductsListResponse),
        (status = 400, description = "Invalid query parameter", body = ErrorEnvelope),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Missing catalog:read permission", body = ErrorEnvelope)
    )
)]
pub async fn list_admin_products(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    AppQuery(query): AppQuery<AdminProductsListQuery>,
) -> Result<Response, AppError> {
    auth.require_permission("catalog:read")?;
    let body = service::list_admin_products(&state, query).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/admin/products",
    tag = "catalog-admin",
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    request_body = CreateProductPayload,
    responses(
        (status = 201, description = "Draft product created", body = AdminProductDetailResponse),
        (status = 400, description = "Invalid category reference", body = ErrorEnvelope),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Origin check or permission failed", body = ErrorEnvelope),
        (status = 409, description = "Duplicate slug", body = ErrorEnvelope),
        (status = 422, description = "Validation error", body = ErrorEnvelope)
    )
)]
pub async fn create_product(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    auth: AuthenticatedUser,
    AppJson(payload): AppJson<CreateProductPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("catalog:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::create_product(&state, auth.user.id, payload, meta).await?;
    let mut response = (StatusCode::CREATED, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    get,
    path = "/admin/products/{id}",
    tag = "catalog-admin",
    params(
        ("id" = Uuid, Path, description = "Product ID")
    ),
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    responses(
        (status = 200, description = "Admin product detail", body = AdminProductDetailResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Missing catalog:read permission", body = ErrorEnvelope),
        (status = 404, description = "Product not found", body = ErrorEnvelope)
    )
)]
pub async fn get_admin_product(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    AppPath(product_id): AppPath<Uuid>,
) -> Result<Response, AppError> {
    auth.require_permission("catalog:read")?;
    let body = service::get_admin_product(&state, product_id).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    patch,
    path = "/admin/products/{id}",
    tag = "catalog-admin",
    params(
        ("id" = Uuid, Path, description = "Product ID")
    ),
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    request_body = UpdateProductPayload,
    responses(
        (status = 200, description = "Updated product", body = AdminProductDetailResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Origin check or permission failed", body = ErrorEnvelope),
        (status = 404, description = "Product not found", body = ErrorEnvelope),
        (status = 409, description = "Duplicate slug", body = ErrorEnvelope),
        (status = 422, description = "Compliance gate or validation error", body = ErrorEnvelope)
    )
)]
pub async fn update_product(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    auth: AuthenticatedUser,
    AppPath(product_id): AppPath<Uuid>,
    AppJson(payload): AppJson<UpdateProductPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("catalog:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::update_product(&state, auth.user.id, product_id, payload, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    post,
    path = "/admin/products/{id}/variants",
    tag = "catalog-admin",
    params(
        ("id" = Uuid, Path, description = "Product ID")
    ),
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    request_body = CreateVariantPayload,
    responses(
        (status = 201, description = "Variant created", body = AdminVariantResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Origin check or permission failed", body = ErrorEnvelope),
        (status = 404, description = "Product not found", body = ErrorEnvelope),
        (status = 409, description = "Duplicate SKU or color+size", body = ErrorEnvelope),
        (status = 422, description = "Price/GST band or validation error", body = ErrorEnvelope)
    )
)]
pub async fn create_variant(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    auth: AuthenticatedUser,
    AppPath(product_id): AppPath<Uuid>,
    AppJson(payload): AppJson<CreateVariantPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("catalog:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::create_variant(&state, auth.user.id, product_id, payload, meta).await?;
    let mut response = (StatusCode::CREATED, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}

#[utoipa::path(
    patch,
    path = "/admin/variants/{variant_id}",
    tag = "catalog-admin",
    params(
        ("variant_id" = Uuid, Path, description = "Variant ID")
    ),
    security(
        ("cookieAuth" = []),
        ("bearerAuth" = [])
    ),
    request_body = UpdateVariantPayload,
    responses(
        (status = 200, description = "Variant updated", body = AdminVariantResponse),
        (status = 401, description = "Authentication required", body = ErrorEnvelope),
        (status = 403, description = "Origin check or permission failed", body = ErrorEnvelope),
        (status = 404, description = "Variant not found", body = ErrorEnvelope),
        (status = 409, description = "Duplicate SKU or color+size", body = ErrorEnvelope),
        (status = 422, description = "Price/GST band or validation error", body = ErrorEnvelope)
    )
)]
pub async fn update_variant(
    State(state): State<AppState>,
    connect_info: OptionalConnectInfo,
    request_id: OptionalRequestId,
    headers: HeaderMap,
    auth: AuthenticatedUser,
    AppPath(variant_id): AppPath<Uuid>,
    AppJson(payload): AppJson<UpdateVariantPayload>,
) -> Result<Response, AppError> {
    auth.require_permission("catalog:write")?;
    let meta = extract_request_meta(
        &headers,
        connect_info,
        request_id,
        state.config.trust_proxy_ip,
    );
    let body = service::update_variant(&state, auth.user.id, variant_id, payload, meta).await?;
    let mut response = (StatusCode::OK, Json(body)).into_response();
    attach_no_store(&mut response);
    Ok(response)
}
