//! The encrypted files (documents, images): their bytes, on the disk or in an S3-compatible store, behind `Blobs`.
//! Their size, author and hour are in the base (`db::Store::reserve_file`), which holds the quota.
//!
//! A file is read piece by piece ([`Blobs::open`]), as fast as its reader takes it: the server never holds more of it
//! than a few pieces, however slow the reader.

pub mod disk;
pub mod s3;

use async_trait::async_trait;
use axum::body::Bytes;
use futures_util::stream::BoxStream;
use futures_util::TryStreamExt as _;

use crate::config::FilesConfig;
use crate::util::Id;

#[derive(Debug, thiserror::Error)]
#[error("the file store: {0}")]
pub struct BlobError(pub String);

/// The largest piece read of a file at once.
pub const PIECE: usize = 64 << 10;

/// What one file being read holds, at most: its pieces on their way, and what the system keeps of them for the client
/// (`transport::listen::SEND_BUFFER`) and for the server (an S3 store's answer).
pub const WINDOW: usize = 1 << 20;

/// A file opened: its length, when the store says it, and its pieces.
pub struct Blob {
    pub length: Option<u64>,
    pub pieces: BoxStream<'static, Result<Bytes, BlobError>>,
}

#[async_trait]
pub trait Blobs: Send + Sync {
    async fn put(&self, team: &Id, file: &Id, bytes: Bytes) -> Result<(), BlobError>;
    /// Opens a file to read it piece by piece; None when it is not there.
    async fn open(&self, team: &Id, file: &Id) -> Result<Option<Blob>, BlobError>;
    /// A file whole, in memory: for the backup, which takes one at a time.
    async fn get(&self, team: &Id, file: &Id) -> Result<Option<Bytes>, BlobError> {
        let Some(mut blob) = self.open(team, file).await? else {
            return Ok(None);
        };
        let mut whole = Vec::new();
        while let Some(piece) = blob.pieces.try_next().await? {
            whole.extend_from_slice(&piece);
        }
        Ok(Some(whole.into()))
    }
    async fn delete(&self, team: &Id, file: &Id) -> Result<(), BlobError>;
}

/// The key of a file: its team's folder, then its id, both in hex.
pub fn key(team: &Id, file: &Id) -> String {
    format!("{}/{}", hex::encode(team), hex::encode(file))
}

pub fn open(config: &FilesConfig) -> Result<Box<dyn Blobs>, BlobError> {
    Ok(match config {
        FilesConfig::Disk(root) => Box::new(disk::Disk::new(root.clone())?),
        FilesConfig::S3(s3) => Box::new(s3::S3::new(s3.clone())?),
    })
}
