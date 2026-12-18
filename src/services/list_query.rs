use crate::models::{ItemsQuery, LoanFilters};
use chrono::{DateTime, Utc};
use sqlx::{Database, Encode, QueryBuilder, Type};
use uuid::Uuid;

// Table and column names are constants. Bind all user input, including LIKE patterns.
fn contains<'a, DB: Database>(
    query: &mut QueryBuilder<'a, DB>,
    columns: &[&str],
    value: &Option<String>,
) where
    String: Encode<'a, DB> + Type<DB>,
{
    let Some(text) = value.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return;
    };
    let text = text
        .replace('!', "!!")
        .replace('%', "!%")
        .replace('_', "!_");
    query.push(" AND (");
    for (index, column) in columns.iter().enumerate() {
        if index > 0 {
            query.push(" OR ");
        }
        query
            .push("LOWER(")
            .push(column)
            .push(") LIKE LOWER(")
            .push_bind(format!("%{text}%"))
            .push(") ESCAPE '!'");
    }
    query.push(")");
}

fn sort_direction(order: &Option<String>) -> &'static str {
    if order.as_deref() == Some("asc") {
        " ASC"
    } else {
        " DESC"
    }
}

pub fn pagination(page: Option<u32>, per_page: Option<u32>) -> (u32, u32) {
    (page.unwrap_or(1).max(1), per_page.unwrap_or(20).max(1))
}

fn paginate<'a, DB: Database>(
    query: &mut QueryBuilder<'a, DB>,
    page: Option<u32>,
    per_page: Option<u32>,
) where
    i64: Encode<'a, DB> + Type<DB>,
{
    let (page, per_page) = pagination(page, per_page);
    let offset = i64::from(page - 1).saturating_mul(i64::from(per_page));
    query
        .push(" LIMIT ")
        .push_bind(i64::from(per_page))
        .push(" OFFSET ")
        .push_bind(offset);
}

impl ItemsQuery {
    // Use the same predicates for the list, its count and CSV export.
    pub fn build<'a, DB: Database>(&self, sql: &mut QueryBuilder<'a, DB>, count: bool, paged: bool)
    where
        String: Encode<'a, DB> + Type<DB>,
        bool: Encode<'a, DB> + Type<DB>,
        i32: Encode<'a, DB> + Type<DB>,
        i64: Encode<'a, DB> + Type<DB>,
        f32: Encode<'a, DB> + Type<DB>,
    {
        if count {
            sql.push("SELECT COUNT(*)");
        } else {
            sql.push(
                "SELECT i.id, i.name, i.label_id, i.model_number, i.remarks, i.purchase_year,
                i.purchase_amount, i.durability_years, i.is_depreciation_target, i.connection_names,
                i.cable_color_pattern, COALESCE(c.location, i.storage_location) AS storage_location,
                i.container_id, i.storage_type, i.is_on_loan, i.qr_code_type, i.is_disposed,
                i.image_url, i.created_at, i.updated_at",
            );
        }
        sql.push(" FROM items i LEFT JOIN containers c ON i.storage_type = 'container' AND i.container_id = c.id WHERE TRUE");
        contains(
            sql,
            &["i.name", "i.label_id", "i.model_number", "i.remarks"],
            &self.search,
        );
        contains(sql, &["i.name"], &self.name);
        contains(sql, &["i.label_id"], &self.label_id);
        contains(sql, &["i.model_number"], &self.model_number);
        contains(sql, &["i.connection_names"], &self.connection_names);

        for (field, value) in [
            (
                "COALESCE(c.location, i.storage_location)",
                &self.storage_location,
            ),
            ("c.id", &self.container_id),
            ("i.storage_type", &self.storage_type),
            ("COALESCE(i.qr_code_type, 'none')", &self.qr_code_type),
        ] {
            if let Some(value) = value {
                sql.push(" AND ")
                    .push(field)
                    .push(" = ")
                    .push_bind(value.clone());
            }
        }
        for (field, value) in [
            ("i.is_on_loan", self.is_on_loan),
            ("i.is_disposed", self.is_disposed),
            ("i.is_depreciation_target", self.is_depreciation_target),
        ] {
            if let Some(value) = value {
                sql.push(" AND COALESCE(")
                    .push(field)
                    .push(", FALSE) = ")
                    .push_bind(value);
            }
        }
        if let Some(year) = self.purchase_year_from {
            sql.push(" AND i.purchase_year >= ").push_bind(year);
        }
        if let Some(year) = self.purchase_year_to {
            sql.push(" AND i.purchase_year <= ").push_bind(year);
        }
        if let Some(amount) = self.purchase_amount_from {
            sql.push(" AND i.purchase_amount >= ").push_bind(amount);
        }
        if let Some(amount) = self.purchase_amount_to {
            sql.push(" AND i.purchase_amount <= ").push_bind(amount);
        }

        if let Some(color) = &self.cable_color_pattern {
            if DB::NAME == "SQLite" {
                sql.push(" AND EXISTS (SELECT 1 FROM json_each(NULLIF(i.cable_color_pattern, '')) WHERE value = ")
                    .push_bind(color.clone()).push(")");
            } else {
                sql.push(" AND NULLIF(i.cable_color_pattern, '')::jsonb ? ")
                    .push_bind(color.clone());
            }
        }
        if count {
            return;
        }
        let column = match self.sort_by.as_deref() {
            Some("name") => "LOWER(i.name)",
            Some("label_id") => "LOWER(i.label_id)",
            Some("model_number") => "LOWER(i.model_number)",
            Some("container_id") => "LOWER(c.name)",
            Some("purchase_year") => "i.purchase_year",
            Some("purchase_amount") => "i.purchase_amount",
            Some("durability_years") => "i.durability_years",
            Some("updated_at") => "i.updated_at",
            _ => "i.created_at",
        };
        sql.push(" ORDER BY ")
            .push(column)
            .push(sort_direction(&self.sort_order))
            .push(" NULLS LAST, i.id");
        if paged {
            paginate(sql, self.page, self.per_page);
        }
    }
}

impl LoanFilters {
    pub fn build<'a, DB: Database>(&self, sql: &mut QueryBuilder<'a, DB>, count: bool)
    where
        String: Encode<'a, DB> + Type<DB>,
        Uuid: Encode<'a, DB> + Type<DB>,
        DateTime<Utc>: Encode<'a, DB> + Type<DB>,
        i64: Encode<'a, DB> + Type<DB>,
    {
        if count {
            sql.push("SELECT COUNT(*)");
        } else {
            sql.push("SELECT l.*, i.name AS item_name, i.label_id AS item_label_id");
        }
        sql.push(" FROM loans l JOIN items i ON l.item_id = i.id WHERE TRUE");
        contains(
            sql,
            &["i.name", "i.label_id", "l.student_name", "l.student_number"],
            &self.search,
        );
        if let Some(id) = self.item_id {
            sql.push(" AND l.item_id = ");
            if DB::NAME == "SQLite" {
                sql.push_bind(id.to_string());
            } else {
                sql.push_bind(id);
            }
        }
        if let Some(number) = &self.student_number {
            sql.push(" AND l.student_number = ")
                .push_bind(number.clone());
        }
        if let Some(active) = self.active_only {
            sql.push(if active {
                " AND l.return_date IS NULL"
            } else {
                " AND l.return_date IS NOT NULL"
            });
        }
        for (op, date) in [(" >= ", self.loaned_from), (" < ", self.loaned_before)] {
            if let Some(date) = date {
                if DB::NAME == "SQLite" {
                    sql.push(" AND julianday(l.loan_date)")
                        .push(op)
                        .push("julianday(")
                        .push_bind(date)
                        .push(")");
                } else {
                    sql.push(" AND l.loan_date").push(op).push_bind(date);
                }
            }
        }
        if count {
            return;
        }
        let column = match self.sort_by.as_deref() {
            Some("item_name") => "LOWER(i.name)",
            Some("student_name") => "LOWER(l.student_name)",
            Some("organization") => "LOWER(l.organization)",
            Some("return_date") => "l.return_date",
            Some("loan_date") if DB::NAME == "SQLite" => "julianday(l.loan_date)",
            Some("loan_date") => "l.loan_date",
            _ => "l.created_at",
        };
        sql.push(" ORDER BY ")
            .push(column)
            .push(sort_direction(&self.sort_order))
            .push(" NULLS LAST, l.id DESC");
        paginate(sql, self.page, self.per_page);
    }
}
