//! Filesystem operations for workspace discovery.

use std::path::Path;

/// Read file content with size limit - bounded read to prevent loading huge files.
pub fn read_file_bounded(path: &Path, max_size: usize) -> Result<Vec<u8>, crate::error::AppError> {
    use std::fs::File;
    use std::io::{BufReader, Read};

    let file = File::open(path)?;
    let metadata = file.metadata()?;

    if metadata.len() > max_size as u64 {
        return Err(crate::error::AppError::Internal {
            message: format!("file too large: {} > {}", metadata.len(), max_size),
        });
    }

    let mut buffer = Vec::with_capacity(max_size.min(metadata.len() as usize));
    let mut reader = BufReader::new(file.take(max_size as u64));
    reader.read_to_end(&mut buffer)?;

    if buffer.len() > max_size {
        return Err(crate::error::AppError::Internal {
            message: format!("read exceeded max size: {} > {}", buffer.len(), max_size),
        });
    }

    Ok(buffer)
}

/// Get file metadata.
pub fn file_metadata(path: &Path) -> Result<std::fs::Metadata, crate::error::AppError> {
    Ok(std::fs::metadata(path)?)
}
