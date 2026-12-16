use super::list_query::pagination;
use crate::db::DatabasePool;
use crate::error::{AppError, AppResult};
use crate::models::{
    CreateLoanRequest, Loan, LoanFilters, LoanWithItem, LoansListResponse, ReturnLoanRequest,
};
use chrono::Utc;
use sqlx::{QueryBuilder, Row};
use uuid::Uuid;

pub struct LoanService {
    db: DatabasePool,
}

impl LoanService {
    pub fn new(db: DatabasePool) -> Self {
        Self { db }
    }

    pub async fn create_loan(&self, req: CreateLoanRequest) -> AppResult<Loan> {
        let now = Utc::now();
        let date = req.loan_date.map(|date| date.timestamp()).unwrap_or(now);

        // Claim and record the loan in one transaction, even on concurrent submits.
        macro_rules! create {
            ($pool:expr, $item_id:expr) => {{
                let mut tx = $pool.begin().await?;
                let changed = sqlx::query(
                    "UPDATE items SET is_on_loan = TRUE, updated_at = $2 WHERE id = $1
                    AND NOT COALESCE(is_on_loan, FALSE) AND NOT COALESCE(is_disposed, FALSE)"
                ).bind($item_id).bind(now).execute(&mut *tx).await?;
                if changed.rows_affected() == 0 {
                    let exists = sqlx::query("SELECT id FROM items WHERE id = $1")
                        .bind($item_id).fetch_optional(&mut *tx).await?;
                    return Err(if exists.is_some() {
                        AppError::BadRequest("この備品は貸出中または廃棄済みです".into())
                    } else {
                        AppError::NotFound("備品が見つかりません".into())
                    });
                }
                let id: i64 = sqlx::query_scalar(
                    "INSERT INTO loans (item_id, student_number, student_name, organization, remarks, loan_date)
                     VALUES ($1, $2, $3, $4, $5, $6) RETURNING id"
                ).bind($item_id).bind(req.student_number).bind(req.student_name)
                    .bind(req.organization).bind(req.remarks).bind(date)
                    .fetch_one(&mut *tx).await?;
                tx.commit().await?;
                id
            }};
        }
        let loan_id = match &self.db {
            DatabasePool::Postgres(pool) => create!(pool, req.item_id),
            DatabasePool::Sqlite(pool) => create!(pool, req.item_id.to_string()),
        };
        self.get_loan(loan_id).await
    }

    pub async fn get_loan(&self, id: i64) -> AppResult<Loan> {
        match &self.db {
            DatabasePool::Postgres(pool) => {
                let row = sqlx::query(
                    r#"
                    SELECT
                        id, item_id, student_number, student_name, organization,
                        loan_date, return_date, remarks, created_at, updated_at
                    FROM loans
                    WHERE id = $1
                    "#,
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
                .ok_or_else(|| AppError::NotFound(format!("Loan with id {} not found", id)))?;

                Ok(self.row_to_loan_postgres(row))
            }
            DatabasePool::Sqlite(pool) => {
                let row = sqlx::query(
                    r#"
                    SELECT
                        id, item_id, student_number, student_name, organization,
                        loan_date, return_date, remarks, created_at, updated_at
                    FROM loans
                    WHERE id = ?1
                    "#,
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
                .ok_or_else(|| AppError::NotFound(format!("Loan with id {} not found", id)))?;

                Ok(self.row_to_loan(row))
            }
        }
    }

   pub async fn get_active_loan_for_item(&self, item_id: &str) -> AppResult<Option<Loan>> {
       let item_uuid = match Uuid::parse_str(item_id) {
           Ok(uuid) => uuid,
           Err(_) => return Err(AppError::BadRequest("Invalid item ID format".to_string())),
       };

       match &self.db {
           DatabasePool::Postgres(pool) => {
               let row = sqlx::query(
                   r#"
                   SELECT
                       id, item_id, student_number, student_name, organization,
                       loan_date, return_date, remarks, created_at, updated_at
                   FROM loans
                   WHERE item_id = $1 AND return_date IS NULL
                   ORDER BY loan_date DESC
                   LIMIT 1
                   "#,
               )
               .bind(item_uuid)
               .fetch_optional(pool)
               .await?;

               Ok(row.map(|r| self.row_to_loan_postgres(r)))
           }
           DatabasePool::Sqlite(pool) => {
               let row = sqlx::query(
                   r#"
                   SELECT
                       id, item_id, student_number, student_name, organization,
                       loan_date, return_date, remarks, created_at, updated_at
                   FROM loans
                   WHERE item_id = ?1 AND return_date IS NULL
                   ORDER BY loan_date DESC
                   LIMIT 1
                   "#,
               )
               .bind(item_id)
               .fetch_optional(pool)
               .await?;

               Ok(row.map(|r| self.row_to_loan(r)))
           }
       }
   }

    pub async fn list_loans(&self, params: &LoanFilters) -> AppResult<LoansListResponse> {
        let (page, per_page) = pagination(params.page, params.per_page);
        let (loans, total) = match &self.db {
            DatabasePool::Postgres(pool) => {
                let mut sql = QueryBuilder::default();
                let mut count = QueryBuilder::default();
                params.build(&mut sql, false);
                params.build(&mut count, true);
                let rows = sql.build().fetch_all(pool).await?;
                let total = count.build_query_scalar().fetch_one(pool).await?;
                (
                    rows.into_iter()
                        .map(|row| self.row_to_loan_with_item_postgres(row))
                        .collect(),
                    total,
                )
            }
            DatabasePool::Sqlite(pool) => {
                let mut sql = QueryBuilder::default();
                let mut count = QueryBuilder::default();
                params.build(&mut sql, false);
                params.build(&mut count, true);
                let rows = sql.build().fetch_all(pool).await?;
                let total = count.build_query_scalar().fetch_one(pool).await?;
                (
                    rows.into_iter()
                        .map(|row| self.row_to_loan_with_item(row))
                        .collect(),
                    total,
                )
            }
        };
        Ok(LoansListResponse {
            loans,
            total,
            page,
            per_page,
        })
    }

    pub async fn return_loan(&self, id: i64, req: ReturnLoanRequest) -> AppResult<Loan> {
        let now = Utc::now();
        let returned = req.return_date.unwrap_or(now);
        macro_rules! return_item {
            ($pool:expr, $id_type:ty) => {{
                let mut tx = $pool.begin().await?;
                let item_id: Option<$id_type> = sqlx::query_scalar(
                    "UPDATE loans SET return_date = $1, remarks = COALESCE($2, remarks), updated_at = $3
                     WHERE id = $4 AND return_date IS NULL RETURNING item_id"
                ).bind(returned).bind(req.remarks).bind(now).bind(id)
                    .fetch_optional(&mut *tx).await?;
                let Some(item_id) = item_id else {
                    let exists = sqlx::query("SELECT id FROM loans WHERE id = $1")
                        .bind(id).fetch_optional(&mut *tx).await?;
                    return Err(if exists.is_some() {
                        AppError::BadRequest("すでに返却済みです".into())
                    } else {
                        AppError::NotFound("貸出記録が見つかりません".into())
                    });
                };
                sqlx::query("UPDATE items SET is_on_loan = EXISTS (
                    SELECT 1 FROM loans WHERE item_id = $2 AND return_date IS NULL
                ), updated_at = $1 WHERE id = $2")
                    .bind(now).bind(item_id).execute(&mut *tx).await?;
                tx.commit().await?;
            }};
        }
        match &self.db {
            DatabasePool::Postgres(pool) => return_item!(pool, Uuid),
            DatabasePool::Sqlite(pool) => return_item!(pool, String),
        }
        self.get_loan(id).await
    }

    fn row_to_loan(&self, row: sqlx::sqlite::SqliteRow) -> Loan {
        Loan {
            id: row.get("id"),
            item_id: row.get::<String, _>("item_id").parse::<Uuid>().unwrap_or_default(),
            student_number: row.get("student_number"),
            student_name: row.get("student_name"),
            organization: row.get("organization"),
            loan_date: row.get("loan_date"),
            return_date: row.get("return_date"),
            remarks: row.get("remarks"),
            created_at: row.get("created_at"),
            updated_at: row.get("updated_at"),
        }
    }

    fn row_to_loan_with_item(&self, row: sqlx::sqlite::SqliteRow) -> LoanWithItem {
        LoanWithItem {
            id: row.get("id"),
            item_id: row.get::<String, _>("item_id").parse::<Uuid>().unwrap_or_default(),
            item_name: row.get("item_name"),
            item_label_id: row.get("item_label_id"),
            student_number: row.get("student_number"),
            student_name: row.get("student_name"),
            organization: row.get("organization"),
            loan_date: row.get("loan_date"),
            return_date: row.get("return_date"),
            remarks: row.get("remarks"),
            created_at: row.get("created_at"),
            updated_at: row.get("updated_at"),
        }
    }

    fn row_to_loan_postgres(&self, row: sqlx::postgres::PgRow) -> Loan {
        Loan {
            id: row.get("id"),
            item_id: row.get("item_id"),
            student_number: row.get("student_number"),
            student_name: row.get("student_name"),
            organization: row.get("organization"),
            loan_date: row.get("loan_date"),
            return_date: row.get("return_date"),
            remarks: row.get("remarks"),
            created_at: row.get("created_at"),
            updated_at: row.get("updated_at"),
        }
    }

    fn row_to_loan_with_item_postgres(&self, row: sqlx::postgres::PgRow) -> LoanWithItem {
        LoanWithItem {
            id: row.get("id"),
            item_id: row.get("item_id"),
            item_name: row.get("item_name"),
            item_label_id: row.get("item_label_id"),
            student_number: row.get("student_number"),
            student_name: row.get("student_name"),
            organization: row.get("organization"),
            loan_date: row.get("loan_date"),
            return_date: row.get("return_date"),
            remarks: row.get("remarks"),
            created_at: row.get("created_at"),
            updated_at: row.get("updated_at"),
        }
    }
}
