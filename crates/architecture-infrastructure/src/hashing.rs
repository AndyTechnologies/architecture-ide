//! BLAKE3 content hashing.

use std::path::Path;

use crate::filesystem;

/// Compute BLAKE3 hash of content.
pub fn hash_content(content: &[u8]) -> [u8; 32] {
    use blake3::Hasher;
    let mut hasher = Hasher::new();
    hasher.update(content);
    *hasher.finalize().as_bytes()
}

/// Compute BLAKE3 hash of a file with bounded reading.
pub fn hash_file(path: &Path, max_size: usize) -> Result<[u8; 32], crate::error::AppError> {
    let content = filesystem::read_file_bounded(path, max_size)?;
    Ok(hash_content(&content))
}
