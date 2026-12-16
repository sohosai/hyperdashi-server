use crate::db::DatabasePool;
use crate::error::{AppError, AppResult};
use crate::models::{CreateItemRequest, Item, ItemsQuery, ItemsListResponse, UpdateItemRequest};
use chrono::Utc;
use sqlx::{QueryBuilder, Row};
use super::list_query::pagination;
use uuid::Uuid;

pub struct ItemService {
    db: DatabasePool,
}

impl ItemService {
    pub fn new(db: DatabasePool) -> Self {
        Self { db }
    }

    pub async fn create_item(&self, req: CreateItemRequest) -> AppResult<Item> {
        match &self.db {
            DatabasePool::Postgres(pool) => {
                let connection_names = req
                    .connection_names
                    .map(|v| serde_json::to_string(&v).unwrap_or_default());
                let cable_color_pattern = req
                    .cable_color_pattern
                    .map(|v| serde_json::to_string(&v).unwrap_or_default());
                let storage_location = req.storage_location;
                let is_depreciation_target = req.is_depreciation_target.unwrap_or(false);

                let storage_type = req
                    .storage_type
                    .as_ref()
                    .unwrap_or(&"location".to_string())
                    .clone();

                let new_id = Uuid::new_v4();
                
                sqlx::query(
                    r#"
                    INSERT INTO items (
                        id, name, label_id, model_number, remarks, purchase_year,
                        purchase_amount, durability_years, is_depreciation_target, connection_names,
                        cable_color_pattern, storage_location, container_id, storage_type, qr_code_type, image_url, is_disposed
                    ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17)
                    "#,
                )
                .bind(new_id)
                .bind(&req.name)
                .bind(&req.label_id)
                .bind(&req.model_number)
                .bind(&req.remarks)
                .bind(req.purchase_year)
                .bind(req.purchase_amount)
                .bind(req.durability_years)
                .bind(is_depreciation_target)
                .bind(&connection_names)
                .bind(&cable_color_pattern)
                .bind(&storage_location)
                .bind(&req.container_id)
                .bind(&storage_type)
                .bind(&req.qr_code_type)
                .bind(&req.image_url)
                .bind(req.is_disposed.unwrap_or(false))
                .execute(pool)
                .await?;

                self.get_item(new_id).await
            }
            DatabasePool::Sqlite(pool) => {
                let connection_names = req
                    .connection_names
                    .map(|v| serde_json::to_string(&v).unwrap_or_default());
                let cable_color_pattern = req
                    .cable_color_pattern
                    .map(|v| serde_json::to_string(&v).unwrap_or_default());
                let storage_location = req.storage_location;
                let is_depreciation_target = req.is_depreciation_target.unwrap_or(false);

                let storage_type = req
                    .storage_type
                    .as_ref()
                    .unwrap_or(&"location".to_string())
                    .clone();

                let new_id = Uuid::new_v4();
                let new_id_str = new_id.to_string();

                sqlx::query(
                    r#"
                    INSERT INTO items (
                        id, name, label_id, model_number, remarks, purchase_year,
                        purchase_amount, durability_years, is_depreciation_target, connection_names,
                        cable_color_pattern, storage_location, container_id, storage_type, qr_code_type, image_url, is_disposed
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)
                    "#,
                )
                .bind(new_id_str)
                .bind(req.name)
                .bind(req.label_id)
                .bind(req.model_number)
                .bind(req.remarks)
                .bind(req.purchase_year)
                .bind(req.purchase_amount)
                .bind(req.durability_years)
                .bind(is_depreciation_target)
                .bind(connection_names)
                .bind(cable_color_pattern)
                .bind(storage_location)
                .bind(req.container_id)
                .bind(storage_type)
                .bind(req.qr_code_type)
                .bind(req.image_url)
                .bind(req.is_disposed.unwrap_or(false))
                .execute(pool)
                .await?;

                self.get_item(new_id).await
            }
        }
    }

    pub async fn get_item(&self, id: Uuid) -> AppResult<Item> {
        match &self.db {
            DatabasePool::Postgres(pool) => {
                let row = sqlx::query(
                    r#"
                    SELECT
                        id, name, label_id, model_number, remarks, purchase_year,
                        purchase_amount, durability_years, is_depreciation_target,
                        connection_names, cable_color_pattern, storage_location,
                        container_id, storage_type, is_on_loan, qr_code_type, is_disposed, image_url,
                        created_at, updated_at
                    FROM items
                    WHERE id = $1
                    "#,
                )
                .bind(id)
                .fetch_optional(pool)
                .await?
                .ok_or_else(|| AppError::NotFound(format!("Item with id {} not found", id)))?;

                Ok(self.row_to_item_postgres(row))
            }
            DatabasePool::Sqlite(pool) => {
                let row = sqlx::query(
                    r#"
                    SELECT
                        id, name, label_id, model_number, remarks, purchase_year,
                        purchase_amount, durability_years, is_depreciation_target,
                        connection_names, cable_color_pattern, storage_location,
                        container_id, storage_type, is_on_loan, qr_code_type, is_disposed, image_url,
                        created_at, updated_at
                    FROM items
                    WHERE id = ?1
                    "#,
                )
                .bind(id.to_string())
                .fetch_optional(pool)
                .await?
                .ok_or_else(|| AppError::NotFound(format!("Item with id {} not found", id)))?;

                Ok(self.row_to_item(row))
            }
        }
    }

    pub async fn get_item_by_label(&self, label_id: &str) -> AppResult<Item> {
        match &self.db {
            DatabasePool::Postgres(pool) => {
                let row = sqlx::query(
                    r#"
                    SELECT
                        id, name, label_id, model_number, remarks, purchase_year,
                        purchase_amount, durability_years, is_depreciation_target,
                        connection_names, cable_color_pattern, storage_location,
                        container_id, storage_type, is_on_loan, qr_code_type, is_disposed, image_url,
                        created_at, updated_at
                    FROM items
                    WHERE label_id = $1
                    "#,
                )
                .bind(label_id)
                .fetch_optional(pool)
                .await?
                .ok_or_else(|| AppError::NotFound(format!("Item with label_id {} not found", label_id)))?;

                Ok(self.row_to_item_postgres(row))
            }
            DatabasePool::Sqlite(pool) => {
                let row = sqlx::query(
                    r#"
                    SELECT
                        id, name, label_id, model_number, remarks, purchase_year,
                        purchase_amount, durability_years, is_depreciation_target,
                        connection_names, cable_color_pattern, storage_location,
                        container_id, storage_type, is_on_loan, qr_code_type, is_disposed, image_url,
                        created_at, updated_at
                    FROM items
                    WHERE label_id = ?1
                    "#,
                )
                .bind(label_id)
                .fetch_optional(pool)
                .await?
                .ok_or_else(|| AppError::NotFound(format!("Item with label_id {} not found", label_id)))?;

                Ok(self.row_to_item(row))
            }
        }
    }

    pub async fn list_items(&self, params: &ItemsQuery) -> AppResult<ItemsListResponse> {
        let (page, per_page) = pagination(params.page, params.per_page);
        let total = match &self.db {
            DatabasePool::Postgres(pool) => {
                let mut count = QueryBuilder::default();
                params.build(&mut count, true, false);
                count.build_query_scalar().fetch_one(pool).await?
            }
            DatabasePool::Sqlite(pool) => {
                let mut count = QueryBuilder::default();
                params.build(&mut count, true, false);
                count.build_query_scalar().fetch_one(pool).await?
            }
        };
        let items = self.query_items(params, true).await?;
        Ok(ItemsListResponse {
            items,
            total,
            page,
            per_page,
        })
    }

    pub async fn query_items(&self, params: &ItemsQuery, paged: bool) -> AppResult<Vec<Item>> {
        match &self.db {
            DatabasePool::Postgres(pool) => {
                let mut sql = QueryBuilder::default();
                params.build(&mut sql, false, paged);
                let rows = sql.build().fetch_all(pool).await?;
                Ok(rows
                    .into_iter()
                    .map(|row| self.row_to_item_postgres(row))
                    .collect())
            }
            DatabasePool::Sqlite(pool) => {
                let mut sql = QueryBuilder::default();
                params.build(&mut sql, false, paged);
                let rows = sql.build().fetch_all(pool).await?;
                Ok(rows.into_iter().map(|row| self.row_to_item(row)).collect())
            }
        }
    }

    pub async fn update_item(&self, id: Uuid, mut req: UpdateItemRequest) -> AppResult<Item> {
        if req.storage_type.as_deref() == Some("location") {
            req.container_id = Some(None);
        }

        // Only include submitted columns. This lets a single update set a field
        // to NULL without overwriting unrelated fields changed by another user.
        let connections = req
            .connection_names
            .map(|v| serde_json::json!(v).to_string());
        let colors = req
            .cable_color_pattern
            .map(|v| serde_json::json!(v).to_string());
        macro_rules! update {
            ($pool:expr, $id:expr) => {{
                let mut sql = QueryBuilder::new("UPDATE items SET updated_at = ");
                sql.push_bind(Utc::now());
                if let Some(v) = req.name {
                    sql.push(", name = ").push_bind(v);
                }
                if let Some(v) = req.label_id {
                    sql.push(", label_id = ").push_bind(v);
                }
                if let Some(v) = req.model_number {
                    sql.push(", model_number = ").push_bind(v);
                }
                if let Some(v) = req.remarks {
                    sql.push(", remarks = ").push_bind(v);
                }
                if let Some(v) = req.purchase_year {
                    sql.push(", purchase_year = ").push_bind(v);
                }
                if let Some(v) = req.purchase_amount {
                    sql.push(", purchase_amount = ").push_bind(v);
                }
                if let Some(v) = req.durability_years {
                    sql.push(", durability_years = ").push_bind(v);
                }
                if let Some(v) = req.is_depreciation_target {
                    sql.push(", is_depreciation_target = ").push_bind(v);
                }
                if let Some(v) = connections {
                    sql.push(", connection_names = ").push_bind(v);
                }
                if let Some(v) = colors {
                    sql.push(", cable_color_pattern = ").push_bind(v);
                }
                if let Some(v) = req.storage_location {
                    sql.push(", storage_location = ").push_bind(v);
                }
                if let Some(v) = req.container_id {
                    sql.push(", container_id = ").push_bind(v);
                }
                if let Some(v) = req.storage_type {
                    sql.push(", storage_type = ").push_bind(v);
                }
                if let Some(v) = req.qr_code_type {
                    sql.push(", qr_code_type = ").push_bind(v);
                }
                if let Some(v) = req.is_disposed {
                    sql.push(", is_disposed = ").push_bind(v);
                }
                if let Some(v) = req.image_url {
                    sql.push(", image_url = ").push_bind(v);
                }
                sql.push(" WHERE id = ").push_bind($id);
                sql.build().execute($pool).await?;
            }};
        }
        match &self.db {
            DatabasePool::Postgres(pool) => update!(pool, id),
            DatabasePool::Sqlite(pool) => update!(pool, id.to_string()),
        }
        self.get_item(id).await
    }

    pub async fn bulk_move_to_container(&self, ids: &[Uuid], container_id: &str) -> AppResult<()> {
        if ids.is_empty() {
            return Err(AppError::BadRequest("備品を選択してください".into()));
        }
        const MOVE: &str = "UPDATE items SET storage_type = 'container', container_id = $1,
            storage_location = (SELECT location FROM containers WHERE id = $1),
            updated_at = $2 WHERE id = $3
            AND EXISTS (SELECT 1 FROM containers WHERE id = $1 AND NOT is_disposed)";
        let now = Utc::now();
        macro_rules! move_items {
            ($pool:expr, $ids:expr) => {{
                let mut tx = $pool.begin().await?;
                for id in $ids {
                    let result = sqlx::query(MOVE).bind(container_id).bind(now).bind(id)
                        .execute(&mut *tx).await?;
                    if result.rows_affected() != 1 {
                        return Err(AppError::BadRequest("備品または移動先のコンテナが見つかりません".into()));
                    }
                }
                tx.commit().await?;
            }};
        }
        match &self.db {
            DatabasePool::Postgres(pool) => move_items!(pool, ids),
            DatabasePool::Sqlite(pool) => move_items!(pool, ids.iter().map(Uuid::to_string)),
        }
        Ok(())
    }

    pub async fn update_item_image(&self, id: &str, image_url: &str) -> AppResult<Item> {
        let item_id = match Uuid::parse_str(id) {
            Ok(uuid) => uuid,
            Err(_) => {
                return Err(AppError::BadRequest(format!(
                    "Invalid item ID format: {}",
                    id
                )))
            }
        };

        match &self.db {
            DatabasePool::Postgres(pool) => {
                let now = Utc::now();
                let result = sqlx::query(
                    "UPDATE items SET image_url = $1, updated_at = $2 WHERE id = $3",
                )
                .bind(image_url)
                .bind(now)
                .bind(item_id)
                .execute(pool)
                .await?;

                if result.rows_affected() == 0 {
                    return Err(AppError::NotFound(format!("Item with id {} not found", id)));
                }

                self.get_item(item_id).await
            }
            DatabasePool::Sqlite(pool) => {
                let now = Utc::now();
                let result = sqlx::query(
                    "UPDATE items SET image_url = ?1, updated_at = ?2 WHERE id = ?3",
                )
                .bind(image_url)
                .bind(now)
                .bind(item_id.to_string())
                .execute(pool)
                .await?;

                if result.rows_affected() == 0 {
                    return Err(AppError::NotFound(format!("Item with id {} not found", id)));
                }

                self.get_item(item_id).await
            }
        }
    }

    pub async fn delete_item(&self, id: Uuid) -> AppResult<()> {
        match &self.db {
            DatabasePool::Postgres(pool) => {
                // まず物品が存在し、貸出中でないかチェック
                let item = self.get_item(id).await?;

                if item.is_on_loan.unwrap_or(false) {
                    return Err(AppError::BadRequest(
                        "Cannot delete item that is currently on loan".to_string(),
                    ));
                }

                // アクティブな貸出がないかチェック
                let active_loans = sqlx::query(
                    "SELECT COUNT(*) as count FROM loans WHERE item_id = $1 AND return_date IS NULL"
                )
                .bind(id)
                .fetch_one(pool)
                .await?;

                let count: i64 = active_loans.get("count");
                if count > 0 {
                    return Err(AppError::BadRequest(
                        "Cannot delete item with active loans".to_string(),
                    ));
                }

                let result = sqlx::query("DELETE FROM items WHERE id = $1")
                    .bind(id)
                    .execute(pool)
                    .await?;

                if result.rows_affected() == 0 {
                    return Err(AppError::NotFound(format!("Item with id {} not found", id)));
                }
                Ok(())
            }
            DatabasePool::Sqlite(pool) => {
                // まず物品が存在し、貸出中でないかチェック
                let item = self.get_item(id).await?;

                if item.is_on_loan.unwrap_or(false) {
                    return Err(AppError::BadRequest(
                        "Cannot delete item that is currently on loan".to_string(),
                    ));
                }

                // アクティブな貸出がないかチェック
                let id_str = id.to_string();
                let active_loans = sqlx::query(
                    "SELECT COUNT(*) as count FROM loans WHERE item_id = ?1 AND return_date IS NULL"
                )
                .bind(id_str)
                .fetch_one(pool)
                .await?;

                if active_loans.get::<i64, _>("count") > 0 {
                    return Err(AppError::BadRequest(
                        "Cannot delete item with active loans".to_string(),
                    ));
                }

                let result = sqlx::query("DELETE FROM items WHERE id = ?1")
                    .bind(id.to_string())
                    .execute(pool)
                    .await?;

                if result.rows_affected() == 0 {
                    return Err(AppError::NotFound(format!("Item with id {} not found", id)));
                }
                Ok(())
            }
        }
    }

    pub async fn dispose_item(&self, id: Uuid) -> AppResult<Item> {
        match &self.db {
            DatabasePool::Postgres(pool) => {
                let now = Utc::now();
                let result = sqlx::query(
                    "UPDATE items SET is_disposed = true, updated_at = $2 WHERE id = $1",
                )
                .bind(id)
                .bind(now)
                .execute(pool)
                .await?;

                if result.rows_affected() == 0 {
                    return Err(AppError::NotFound(format!("Item with id {} not found", id)));
                }

                self.get_item(id).await
            }
            DatabasePool::Sqlite(pool) => {
                let now = Utc::now();
                let result =
                    sqlx::query("UPDATE items SET is_disposed = 1, updated_at = ?2 WHERE id = ?1")
                        .bind(id.to_string())
                        .bind(now)
                        .execute(pool)
                        .await?;

                if result.rows_affected() == 0 {
                    return Err(AppError::NotFound(format!("Item with id {} not found", id)));
                }

                self.get_item(id).await
            }
        }
    }

    pub async fn undispose_item(&self, id: Uuid) -> AppResult<Item> {
        match &self.db {
            DatabasePool::Postgres(pool) => {
                let now = Utc::now();
                let result = sqlx::query(
                    "UPDATE items SET is_disposed = false, updated_at = $2 WHERE id = $1",
                )
                .bind(id)
                .bind(now)
                .execute(pool)
                .await?;

                if result.rows_affected() == 0 {
                    return Err(AppError::NotFound(format!("Item with id {} not found", id)));
                }

                self.get_item(id).await
            }
            DatabasePool::Sqlite(pool) => {
                let now = Utc::now();
                let result =
                    sqlx::query("UPDATE items SET is_disposed = 0, updated_at = ?2 WHERE id = ?1")
                        .bind(id.to_string())
                        .bind(now)
                        .execute(pool)
                        .await?;

                if result.rows_affected() == 0 {
                    return Err(AppError::NotFound(format!("Item with id {} not found", id)));
                }

                self.get_item(id).await
            }
        }
    }

    pub async fn get_connection_names_suggestions(&self) -> AppResult<Vec<String>> {
        match &self.db {
            DatabasePool::Postgres(pool) => {
                let rows = sqlx::query("SELECT DISTINCT connection_names FROM items WHERE connection_names IS NOT NULL AND connection_names != ''")
                    .fetch_all(pool)
                    .await?;

                let mut suggestions = Vec::new();
                for row in rows {
                    if let Some(connection_names_str) =
                        row.get::<Option<String>, _>("connection_names")
                    {
                        if let Ok(names) =
                            serde_json::from_str::<Vec<String>>(&connection_names_str)
                        {
                            suggestions.extend(names);
                        }
                    }
                }

                // 重複を除去してソート
                suggestions.sort();
                suggestions.dedup();
                Ok(suggestions)
            }
            DatabasePool::Sqlite(pool) => {
                let rows = sqlx::query("SELECT DISTINCT connection_names FROM items WHERE connection_names IS NOT NULL AND connection_names != ''")
                    .fetch_all(pool)
                    .await?;

                let mut suggestions = Vec::new();
                for row in rows {
                    if let Some(json_str) = row.get::<Option<String>, _>("connection_names") {
                        if let Ok(names) = serde_json::from_str::<Vec<String>>(&json_str) {
                            suggestions.extend(names);
                        }
                    }
                }

                // 重複を除去してソート
                suggestions.sort();
                suggestions.dedup();
                Ok(suggestions)
            }
        }
    }

    pub async fn get_item_names_suggestions(&self) -> AppResult<Vec<String>> {
        match &self.db {
            DatabasePool::Postgres(pool) => {
                let rows = sqlx::query(
                    "SELECT DISTINCT name FROM items WHERE TRIM(name) != '' ORDER BY name ASC",
                )
                .fetch_all(pool)
                .await?;

                Ok(rows.into_iter().map(|row| row.get("name")).collect())
            }
            DatabasePool::Sqlite(pool) => {
                let rows = sqlx::query(
                    "SELECT DISTINCT name FROM items WHERE TRIM(name) != '' ORDER BY name ASC",
                )
                .fetch_all(pool)
                .await?;

                Ok(rows.into_iter().map(|row| row.get("name")).collect())
            }
        }
    }

    pub async fn get_storage_locations_suggestions(&self) -> AppResult<Vec<String>> {
        match &self.db {
            DatabasePool::Postgres(pool) => {
                let rows = sqlx::query("SELECT DISTINCT storage_location FROM items WHERE storage_location IS NOT NULL AND storage_location != ''")
                    .fetch_all(pool)
                    .await?;

                let mut suggestions = Vec::new();
                for row in rows {
                    if let Some(location_str) = row.get::<Option<String>, _>("storage_location") {
                        suggestions.push(location_str);
                    }
                }

                // 重複を除去してソート
                suggestions.sort();
                suggestions.dedup();
                Ok(suggestions)
            }
            DatabasePool::Sqlite(pool) => {
                let rows = sqlx::query("SELECT DISTINCT storage_location FROM items WHERE storage_location IS NOT NULL AND storage_location != ''")
                    .fetch_all(pool)
                    .await?;

                let mut suggestions = Vec::new();
                for row in rows {
                    if let Some(location_str) = row.get::<Option<String>, _>("storage_location") {
                        suggestions.push(location_str);
                    }
                }

                // 重複を除去してソート
                suggestions.sort();
                suggestions.dedup();
                Ok(suggestions)
            }
        }
    }

    pub async fn generate_label_ids(&self, quantity: u32) -> AppResult<Vec<String>> {
        match &self.db {
            DatabasePool::Postgres(pool) => {
                // Get current counter value and increment it atomically
                let mut tx = pool.begin().await?;

                // Get current counter value
                let counter_row =
                    sqlx::query("SELECT current_value FROM label_counter WHERE id = 1")
                        .fetch_one(&mut *tx)
                        .await?;
                let current_value: i64 = counter_row.get("current_value");

                // Check we have enough available IDs (max ZZZZ = 1,679,615)
                if current_value + quantity as i64 > 1679615 {
                    return Err(AppError::BadRequest(
                        "Not enough label IDs available".to_string(),
                    ));
                }

                // Generate new label IDs in base-36 format
                let mut label_ids = Vec::new();
                for i in 1..=quantity {
                    let new_number = current_value + i as i64;
                    // Convert to base-36 and pad to 4 characters
                    let label_id = format!(
                        "{:0>4}",
                        radix_fmt::radix_36(new_number as u32)
                            .to_string()
                            .to_uppercase()
                    );
                    label_ids.push(label_id);
                }

                // Update counter
                let new_counter_value = current_value + quantity as i64;
                sqlx::query("UPDATE label_counter SET current_value = $1 WHERE id = 1")
                    .bind(new_counter_value)
                    .execute(&mut *tx)
                    .await?;

                tx.commit().await?;

                Ok(label_ids)
            }
            DatabasePool::Sqlite(pool) => {
                // Get current counter value and increment it atomically
                let mut tx = pool.begin().await?;

                // Get current counter value
                let counter_row =
                    sqlx::query("SELECT current_value FROM label_counter WHERE id = 1")
                        .fetch_one(&mut *tx)
                        .await?;
                let current_value: i64 = counter_row.get("current_value");

                // Check we have enough available IDs (max ZZZZ = 1,679,615)
                if current_value + quantity as i64 > 1679615 {
                    return Err(AppError::BadRequest(
                        "Not enough label IDs available".to_string(),
                    ));
                }

                // Generate new label IDs in base-36 format
                let mut label_ids = Vec::new();
                for i in 1..=quantity {
                    let new_number = current_value + i as i64;
                    // Convert to base-36 and pad to 4 characters
                    let label_id = format!(
                        "{:0>4}",
                        radix_fmt::radix_36(new_number as u32)
                            .to_string()
                            .to_uppercase()
                    );
                    label_ids.push(label_id);
                }

                // Update counter
                let new_counter_value = current_value + quantity as i64;
                sqlx::query("UPDATE label_counter SET current_value = ? WHERE id = 1")
                    .bind(new_counter_value)
                    .execute(&mut *tx)
                    .await?;

                tx.commit().await?;

                Ok(label_ids)
            }
        }
    }

    pub async fn get_all_labels(&self) -> AppResult<Vec<crate::handlers::labels::LabelInfo>> {
        match &self.db {
            DatabasePool::Postgres(pool) => {
                // Get all possible 4-digit base-36 labels from 0000 to ZZZZ
                let mut all_labels = Vec::new();

                // Get used labels from database
                let used_labels_rows =
                    sqlx::query("SELECT label_id, name FROM items WHERE LENGTH(label_id) = 4")
                        .fetch_all(pool)
                        .await?;

                let mut used_labels_map = std::collections::HashMap::new();
                for row in used_labels_rows {
                    let label_id: String = row.get("label_id");
                    let name: String = row.get("name");
                    used_labels_map.insert(label_id, name);
                }

                // Generate all possible labels and check if they're used (0 to ZZZZ in base-36)
                for i in 0..=1679615u32 {
                    // 36^4 - 1
                    let label_id =
                        format!("{:0>4}", radix_fmt::radix_36(i).to_string().to_uppercase());
                    let label_info = crate::handlers::labels::LabelInfo {
                        id: label_id.clone(),
                        used: used_labels_map.contains_key(&label_id),
                        item_name: used_labels_map.get(&label_id).cloned(),
                    };
                    all_labels.push(label_info);
                }

                Ok(all_labels)
            }
            DatabasePool::Sqlite(pool) => {
                // Get all possible 4-digit base-36 labels from 0000 to ZZZZ
                let mut all_labels = Vec::new();

                // Get used labels from database
                let used_labels_rows =
                    sqlx::query("SELECT label_id, name FROM items WHERE LENGTH(label_id) = 4")
                        .fetch_all(pool)
                        .await?;

                let mut used_labels_map = std::collections::HashMap::new();
                for row in used_labels_rows {
                    let label_id: String = row.get("label_id");
                    let name: String = row.get("name");
                    used_labels_map.insert(label_id, name);
                }

                // Generate all possible labels and check if they're used (0 to ZZZZ in base-36)
                for i in 0..=1679615u32 {
                    // 36^4 - 1
                    let label_id =
                        format!("{:0>4}", radix_fmt::radix_36(i).to_string().to_uppercase());
                    let label_info = crate::handlers::labels::LabelInfo {
                        id: label_id.clone(),
                        used: used_labels_map.contains_key(&label_id),
                        item_name: used_labels_map.get(&label_id).cloned(),
                    };
                    all_labels.push(label_info);
                }

                Ok(all_labels)
            }
        }
    }

    pub async fn bulk_delete_items(&self, ids: &[String]) -> AppResult<()> {
        let item_ids: Vec<Uuid> = ids
            .iter()
            .map(|id| Uuid::parse_str(id).map_err(|_| AppError::BadRequest("Invalid UUID format".to_string())))
            .collect::<Result<Vec<_>, _>>()?;

        // Check if any items are on loan
        let on_loan_check = self.check_items_on_loan(&item_ids).await?;
        if on_loan_check {
            return Err(AppError::BadRequest(
                "One or more items are currently on loan and cannot be deleted.".to_string(),
            ));
        }

        match &self.db {
            DatabasePool::Postgres(pool) => {
                let query = "DELETE FROM items WHERE id = ANY($1)";
                sqlx::query(query)
                    .bind(&item_ids)
                    .execute(pool)
                    .await
                    .map_err(|e| AppError::InternalServerError(e.to_string()))?;
            }
            DatabasePool::Sqlite(pool) => {
                let mut tx = pool.begin().await.map_err(|e| {
                    AppError::InternalServerError(e.to_string())
                })?;
                for id in &item_ids {
                    sqlx::query("DELETE FROM items WHERE id = ?")
                        .bind(id.to_string())
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| AppError::InternalServerError(e.to_string()))?;
                }
                tx.commit()
                    .await
                    .map_err(|e| AppError::InternalServerError(e.to_string()))?;
            }
        }

        Ok(())
    }

    pub async fn bulk_update_disposed_status(
        &self,
        ids: &[String],
        is_disposed: bool,
    ) -> AppResult<()> {
        let item_ids: Vec<Uuid> = ids
            .iter()
            .map(|id| Uuid::parse_str(id).map_err(|_| AppError::BadRequest("Invalid UUID format".to_string())))
            .collect::<Result<Vec<_>, _>>()?;

        match &self.db {
            DatabasePool::Postgres(pool) => {
                let query = "UPDATE items SET is_disposed = $1, updated_at = NOW() WHERE id = ANY($2)";
                sqlx::query(query)
                    .bind(is_disposed)
                    .bind(&item_ids)
                    .execute(pool)
                    .await
                    .map_err(|e| AppError::InternalServerError(e.to_string()))?;
            }
            DatabasePool::Sqlite(pool) => {
                let mut tx = pool.begin().await.map_err(|e| {
                    AppError::InternalServerError(e.to_string())
                })?;
                for id in &item_ids {
                    sqlx::query("UPDATE items SET is_disposed = ?, updated_at = ? WHERE id = ?")
                        .bind(is_disposed)
                        .bind(Utc::now())
                        .bind(id.to_string())
                        .execute(&mut *tx)
                        .await
                        .map_err(|e| AppError::InternalServerError(e.to_string()))?;
                }
                tx.commit()
                    .await
                    .map_err(|e| AppError::InternalServerError(e.to_string()))?;
            }
        }

        Ok(())
    }

    async fn check_items_on_loan(&self, ids: &[Uuid]) -> AppResult<bool> {
        match &self.db {
            DatabasePool::Postgres(pool) => {
                let query = "SELECT EXISTS(SELECT 1 FROM items WHERE id = ANY($1) AND is_on_loan = TRUE) as has_loan";
                let result = sqlx::query(query)
                    .bind(ids)
                    .fetch_one(pool)
                    .await
                    .map_err(|e| AppError::InternalServerError(e.to_string()))?;
                Ok(result.get("has_loan"))
            }
            DatabasePool::Sqlite(pool) => {
                // SQLite doesn't support array binding, so we check one by one.
                for id in ids {
                    let result = sqlx::query("SELECT is_on_loan FROM items WHERE id = ?")
                        .bind(id.to_string())
                        .fetch_optional(pool)
                        .await
                        .map_err(|e| AppError::InternalServerError(e.to_string()))?;

                    if let Some(row) = result {
                        if row.get::<bool, _>("is_on_loan") {
                            return Ok(true);
                        }
                    }
                }
                Ok(false)
            }
        }
    }

    fn row_to_item(&self, row: sqlx::sqlite::SqliteRow) -> Item {
        let connection_names: Option<Vec<String>> = row
            .get::<Option<String>, _>("connection_names")
            .and_then(|s| serde_json::from_str(&s).ok());
        let cable_color_pattern: Option<Vec<String>> = row
            .get::<Option<String>, _>("cable_color_pattern")
            .and_then(|s| serde_json::from_str(&s).ok());
        let storage_location: Option<String> = row.get::<Option<String>, _>("storage_location");

        Item {
            id: row.get::<String, _>("id").parse::<Uuid>().unwrap_or_default(),
            name: row.get("name"),
            label_id: row.get("label_id"),
            model_number: row.get("model_number"),
            remarks: row.get("remarks"),
            purchase_year: row.get("purchase_year"),
            purchase_amount: row.get("purchase_amount"),
            durability_years: row.get("durability_years"),
            is_depreciation_target: row.get("is_depreciation_target"),
            connection_names,
            cable_color_pattern,
            storage_location,
            container_id: row.get("container_id"),
            storage_type: row
                .get::<Option<String>, _>("storage_type")
                .unwrap_or_else(|| "location".to_string()),
            is_on_loan: row.get("is_on_loan"),
            qr_code_type: row.get("qr_code_type"),
            is_disposed: row.get("is_disposed"),
            image_url: row.get("image_url"),
            created_at: row.get("created_at"),
            updated_at: row.get("updated_at"),
        }
    }

    fn row_to_item_postgres(&self, row: sqlx::postgres::PgRow) -> Item {
        let connection_names: Option<Vec<String>> = row
            .get::<Option<String>, _>("connection_names")
            .and_then(|s| serde_json::from_str(&s).ok());
        let cable_color_pattern: Option<Vec<String>> = row
            .get::<Option<String>, _>("cable_color_pattern")
            .and_then(|s| serde_json::from_str(&s).ok());
        let storage_location: Option<String> = row.get::<Option<String>, _>("storage_location");

        Item {
            id: row.get("id"),
            name: row.get("name"),
            label_id: row.get("label_id"),
            model_number: row.get("model_number"),
            remarks: row.get("remarks"),
            purchase_year: row.get("purchase_year"),
            purchase_amount: row.get("purchase_amount"),
            durability_years: row.get("durability_years"),
            is_depreciation_target: row.get("is_depreciation_target"),
            connection_names,
            cable_color_pattern,
            storage_location,
            container_id: row.get("container_id"),
            storage_type: row
                .get::<Option<String>, _>("storage_type")
                .unwrap_or_else(|| "location".to_string()),
            is_on_loan: row.get("is_on_loan"),
            qr_code_type: row.get("qr_code_type"),
            is_disposed: row.get("is_disposed"),
            image_url: row.get("image_url"),
            created_at: row.get("created_at"),
            updated_at: row.get("updated_at"),
        }
    }
}
