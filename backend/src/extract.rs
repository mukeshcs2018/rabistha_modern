use axum::{
    Json,
    extract::{
        FromRequest, FromRequestParts, Path, Query, Request,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    http::{StatusCode, request::Parts},
};
use serde::de::DeserializeOwned;

use crate::error::AppError;

/// JSON extractor that converts all Axum rejections into the standard `AppError` JSON envelope.
pub struct AppJson<T>(pub T);

impl<S, T> FromRequest<S> for AppJson<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        match Json::<T>::from_request(req, state).await {
            Ok(Json(value)) => Ok(Self(value)),
            Err(rejection) => Err(map_json_rejection(&rejection)),
        }
    }
}

fn map_json_rejection(rejection: &JsonRejection) -> AppError {
    if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
        return AppError::PayloadTooLarge;
    }

    match rejection {
        JsonRejection::JsonDataError(_) => {
            AppError::bad_request("Request JSON does not match expected schema.")
        }
        JsonRejection::JsonSyntaxError(_) => AppError::bad_request("Malformed JSON request body."),
        JsonRejection::MissingJsonContentType(_) => {
            AppError::bad_request("Content-Type must be application/json.")
        }
        JsonRejection::BytesRejection(_) | _ => AppError::bad_request("Invalid JSON request body."),
    }
}

/// Query extractor that hides raw query parameters and emits the standard `AppError` JSON envelope.
pub struct AppQuery<T>(pub T);

impl<S, T> FromRequestParts<S> for AppQuery<T>
where
    T: DeserializeOwned + Send,
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        match Query::<T>::from_request_parts(parts, state).await {
            Ok(Query(value)) => Ok(Self(value)),
            Err(QueryRejection::FailedToDeserializeQueryString(_)) | Err(_) => {
                Err(AppError::bad_request("Invalid query parameters."))
            }
        }
    }
}

/// Path extractor that emits the standard `AppError` JSON envelope on invalid path segments.
pub struct AppPath<T>(pub T);

impl<S, T> FromRequestParts<S> for AppPath<T>
where
    T: DeserializeOwned + Send,
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        match Path::<T>::from_request_parts(parts, state).await {
            Ok(Path(value)) => Ok(Self(value)),
            Err(PathRejection::FailedToDeserializePathParams(_))
            | Err(PathRejection::MissingPathParams(_))
            | Err(_) => Err(AppError::bad_request("Invalid path parameters.")),
        }
    }
}
