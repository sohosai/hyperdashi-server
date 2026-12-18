use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use validator::Validate;

use crate::error::AppResult;
use crate::models::{CreateLoanRequest, Loan, LoanFilters, LoansListResponse, ReturnLoanRequest};

pub async fn list_loans(
    State((_storage_service, _cable_color_service, _item_service, loan_service, _container_service, _connector_service, _tag_service)): State<crate::AppState>,
    Query(params): Query<LoanFilters>,
) -> AppResult<Json<LoansListResponse>> {
    let response = loan_service.list_loans(&params).await?;
    Ok(Json(response))
}

pub async fn get_loan(
    State((_storage_service, _cable_color_service, _item_service, loan_service, _container_service, _connector_service, _tag_service)): State<crate::AppState>,
    Path(id): Path<i64>,
) -> AppResult<Json<Loan>> {
    let loan = loan_service.get_loan(id).await?;
    Ok(Json(loan))
}

pub async fn create_loan(
    State((_storage_service, _cable_color_service, _item_service, loan_service, _container_service, _connector_service, _tag_service)): State<crate::AppState>,
    Json(req): Json<CreateLoanRequest>,
) -> AppResult<(StatusCode, Json<Loan>)> {
    req.validate()
        .map_err(|e| crate::error::AppError::ValidationError(e.to_string()))?;

    let loan = loan_service.create_loan(req).await?;
    Ok((StatusCode::CREATED, Json(loan)))
}

pub async fn return_loan(
    State((_storage_service, _cable_color_service, _item_service, loan_service, _container_service, _connector_service, _tag_service)): State<crate::AppState>,
    Path(id): Path<i64>,
    Json(req): Json<ReturnLoanRequest>,
) -> AppResult<Json<Loan>> {
    req.validate()
        .map_err(|e| crate::error::AppError::ValidationError(e.to_string()))?;

    let loan = loan_service.return_loan(id, req).await?;
    Ok(Json(loan))
}

pub async fn get_active_loan_for_item(
   State((_storage_service, _cable_color_service, _item_service, loan_service, _container_service, _connector_service, _tag_service)): State<crate::AppState>,
   Path(item_id): Path<String>,
) -> AppResult<Json<Option<Loan>>> {
   let loan = loan_service.get_active_loan_for_item(&item_id).await?;
   Ok(Json(loan))
}
