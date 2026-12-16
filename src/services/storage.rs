use aws_sdk_s3::Client as S3Client;
use aws_sdk_s3::config::{RequestChecksumCalculation, ResponseChecksumValidation};
use aws_sdk_s3::types::ObjectCannedAcl;
use std::path::{Path, PathBuf};
use tokio::fs;
use uuid::Uuid;

use crate::config::{Config, StorageType};
use crate::error::{AppError, AppResult};

#[derive(Clone)]
pub enum StorageService {
    S3(S3Storage),
    Local(LocalStorage),
}

impl StorageService {
    pub fn get_max_file_size_bytes(&self) -> usize {
        match self {
            StorageService::S3(storage) => storage.max_file_size_bytes,
            StorageService::Local(storage) => storage.max_file_size_bytes,
        }
    }
}

impl StorageService {
    pub async fn new(config: &Config) -> AppResult<Self> {
        match &config.storage.storage_type {
            StorageType::S3 => Ok(StorageService::S3(S3Storage::new(config).await?)),
            StorageType::Local => Ok(StorageService::Local(LocalStorage::new(config)?)),
        }
    }

    pub async fn upload(
        &self,
        data: Vec<u8>,
        filename: &str,
        content_type: &str,
    ) -> AppResult<String> {
        match self {
            StorageService::S3(storage) => storage.upload(data, filename, content_type).await,
            StorageService::Local(storage) => storage.upload(data, filename, content_type).await,
        }
    }

    pub async fn upload_for_item(
        &self,
        data: Vec<u8>,
        filename: &str,
        content_type: &str,
        item_id: &Uuid,
    ) -> AppResult<String> {
        match self {
            StorageService::S3(storage) => storage.upload_for_item(data, filename, content_type, item_id).await,
            StorageService::Local(storage) => storage.upload_for_item(data, filename, content_type, item_id).await,
        }
    }

    pub async fn delete(&self, url: &str) -> AppResult<()> {
        match self {
            StorageService::S3(storage) => storage.delete(url).await,
            StorageService::Local(storage) => storage.delete(url).await,
        }
    }

    pub fn get_url(&self, key: &str) -> String {
        match self {
            StorageService::S3(storage) => storage.get_url(key),
            StorageService::Local(storage) => storage.get_url(key),
        }
    }
}

#[derive(Clone)]
pub struct S3Storage {
    client: S3Client,
    bucket_name: String,
    base_url: String,
    max_file_size_bytes: usize,
}

impl S3Storage {
    pub async fn new(config: &Config) -> AppResult<Self> {
        let s3_config = config.storage.s3.as_ref().ok_or_else(|| {
            AppError::ConfigError(config::ConfigError::Message(
                "S3 configuration not found".to_string(),
            ))
        })?;

        let mut aws_config_builder = aws_config::defaults(aws_config::BehaviorVersion::latest());

        // Check if custom endpoint is set (for MinIO)
        if let Ok(endpoint) = std::env::var("S3_ENDPOINT") {
            aws_config_builder = aws_config_builder.endpoint_url(endpoint.clone());
        }

        let aws_config = aws_config_builder.load().await;

        let mut s3_config_builder = aws_sdk_s3::config::Builder::from(&aws_config);

        // Enable force path style for MinIO compatibility
        if std::env::var("S3_ENDPOINT").is_ok() {
            s3_config_builder = s3_config_builder.force_path_style(true);
        }

        // Add checksum settings
        s3_config_builder = s3_config_builder
            .request_checksum_calculation(RequestChecksumCalculation::WhenRequired)
            .response_checksum_validation(ResponseChecksumValidation::WhenRequired);

        let aws_s3_config = s3_config_builder.build();
        let client = S3Client::from_conf(aws_s3_config);

        // S3_PUBLIC_ENDPOINT overrides the browser-facing host in generated
        // URLs (S3_ENDPOINT may be a Docker-internal hostname).
        let public_endpoint = std::env::var("S3_PUBLIC_ENDPOINT")
            .ok()
            .filter(|v| !v.trim().is_empty());
        let base_url = if let Some(public_endpoint) = public_endpoint {
            format!(
                "{}/{}",
                public_endpoint.trim_end_matches('/'),
                s3_config.bucket_name
            )
        } else if let Ok(endpoint) = std::env::var("S3_ENDPOINT") {
            format!("{}/{}", endpoint.trim_end_matches('/'), s3_config.bucket_name)
        } else {
            format!(
                "https://{}.s3.{}.amazonaws.com",
                s3_config.bucket_name, s3_config.region
            )
        };

        Ok(Self {
            client,
            bucket_name: s3_config.bucket_name.clone(),
            base_url,
            max_file_size_bytes: (config.storage.max_file_size_mb * 1024 * 1024) as usize,
        })
    }

    pub async fn upload(
        &self,
        data: Vec<u8>,
        filename: &str,
        content_type: &str,
    ) -> AppResult<String> {
        let key = format!("images/{}/{}", Uuid::new_v4(), filename);

        self.client
            .put_object()
            .bucket(&self.bucket_name)
            .key(&key)
            .body(data.into())
            .content_type(content_type)
            .acl(ObjectCannedAcl::PublicRead)
            .send()
            .await
            .map_err(|e| {
                tracing::error!("S3 upload error details: {:?}", e);
                AppError::StorageError(format!("Failed to upload to S3: {e}"))
            })?;

        Ok(self.get_url(&key))
    }

    pub async fn upload_for_item(
        &self,
        data: Vec<u8>,
        filename: &str,
        content_type: &str,
        item_id: &Uuid,
    ) -> AppResult<String> {
        let key = format!("items/{}/images/{}", item_id, filename);

        self.client
            .put_object()
            .bucket(&self.bucket_name)
            .key(&key)
            .body(data.into())
            .content_type(content_type)
            .acl(ObjectCannedAcl::PublicRead)
            .send()
            .await
            .map_err(|e| {
                tracing::error!("S3 upload error details: {:?}", e);
                AppError::StorageError(format!("Failed to upload to S3: {e}"))
            })?;

        Ok(self.get_url(&key))
    }

    pub async fn delete(&self, url: &str) -> AppResult<()> {
        // Extract key regardless of whether the URL uses the internal
        // endpoint or the public endpoint host.
        let marker = format!("/{}/", self.bucket_name);
        let key = url
            .split_once(&marker)
            .map(|(_, key)| key)
            .ok_or_else(|| AppError::StorageError("Invalid S3 URL".to_string()))?;

        self.client
            .delete_object()
            .bucket(&self.bucket_name)
            .key(key)
            .send()
            .await
            .map_err(|e| AppError::StorageError(format!("Failed to delete from S3: {e}")))?;

        Ok(())
    }

    pub fn get_url(&self, key: &str) -> String {
        format!("{}/{}", self.base_url, key)
    }
}

#[derive(Clone)]
pub struct LocalStorage {
    base_path: PathBuf,
    base_url: String,
    max_file_size_bytes: usize,
}

impl LocalStorage {
    pub fn new(config: &Config) -> AppResult<Self> {
        let local_config = config.storage.local.as_ref().ok_or_else(|| {
            AppError::ConfigError(config::ConfigError::Message(
                "Local storage configuration not found".to_string(),
            ))
        })?;

        let base_path = PathBuf::from(&local_config.path);
        let base_url = format!(
            "http://{}:{}/uploads",
            config.server.host, config.server.port
        );

        // Ensure base directory exists
        if !base_path.exists() {
            std::fs::create_dir_all(&base_path).map_err(|e| {
                AppError::StorageError(format!(
                    "Failed to create base storage directory {}: {}",
                    base_path.display(),
                    e
                ))
            })?;
        }

        Ok(Self {
            base_path,
            base_url,
            max_file_size_bytes: (config.storage.max_file_size_mb * 1024 * 1024) as usize,
        })
    }

    async fn ensure_directory(&self, path: &Path) -> AppResult<()> {
        if !path.exists() {
            fs::create_dir_all(path).await.map_err(|e| {
                AppError::StorageError(format!(
                    "Failed to create directory {}: {}",
                    path.display(),
                    e
                ))
            })?;
        }
        Ok(())
    }

    pub async fn upload(
        &self,
        data: Vec<u8>,
        filename: &str,
        _content_type: &str,
    ) -> AppResult<String> {
        let dir_name = Uuid::new_v4().to_string();
        let dir_path = self.base_path.join(&dir_name);

        self.ensure_directory(&dir_path).await?;

        let file_path = dir_path.join(filename);
        fs::write(&file_path, data).await.map_err(|e| {
            AppError::StorageError(format!(
                "Failed to write file {}: {}",
                file_path.display(),
                e
            ))
        })?;

        let relative_path = format!("{dir_name}/{filename}");
        Ok(self.get_url(&relative_path))
    }

    pub async fn upload_for_item(
        &self,
        data: Vec<u8>,
        filename: &str,
        _content_type: &str,
        item_id: &Uuid,
    ) -> AppResult<String> {
        let dir_path = self.base_path.join("items").join(item_id.to_string()).join("images");

        self.ensure_directory(&dir_path).await?;

        let file_path = dir_path.join(filename);
        fs::write(&file_path, data).await.map_err(|e| {
            AppError::StorageError(format!(
                "Failed to write file {}: {}",
                file_path.display(),
                e
            ))
        })?;

        let relative_path = format!("items/{}/images/{}", item_id, filename);
        Ok(self.get_url(&relative_path))
    }

    pub async fn delete(&self, url: &str) -> AppResult<()> {
        // Extract relative path from URL
        let relative_path = url
            .strip_prefix(&format!("{}/", self.base_url))
            .ok_or_else(|| AppError::StorageError("Invalid local storage URL".to_string()))?;

        let file_path = self.base_path.join(relative_path);

        if file_path.exists() {
            fs::remove_file(&file_path).await?;

            // Try to remove empty parent directory
            if let Some(parent) = file_path.parent() {
                let _ = fs::remove_dir(parent).await;
            }
        }

        Ok(())
    }

    pub fn get_url(&self, key: &str) -> String {
        format!("{}/{}", self.base_url, key)
    }
}
