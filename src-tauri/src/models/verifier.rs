// Model verifier module
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;

pub struct ModelVerifier;

impl ModelVerifier {
    pub fn verify_gguf_magic(file_path: &PathBuf) -> Result<(), String> {
        let mut file = File::open(file_path).map_err(|e| format!("Failed to open file: {}", e))?;

        let mut buffer = [0u8; 4];
        file.read_exact(&mut buffer)
            .map_err(|e| format!("Failed to read file: {}", e))?;

        // GGUF magic bytes: "GGUF"
        if &buffer != b"GGUF" {
            return Err("Invalid GGUF magic bytes".to_string());
        }

        Ok(())
    }

    pub fn calculate_sha256(file_path: &PathBuf) -> Result<String, String> {
        let mut file = File::open(file_path).map_err(|e| format!("Failed to open file: {}", e))?;

        let mut hasher = Sha256::new();
        let mut buffer = [0u8; 8192];

        loop {
            let bytes_read = file
                .read(&mut buffer)
                .map_err(|e| format!("Failed to read file: {}", e))?;

            if bytes_read == 0 {
                break;
            }

            hasher.update(&buffer[..bytes_read]);
        }

        Ok(format!("{:x}", hasher.finalize()))
    }

    pub fn verify_checksum(file_path: &PathBuf, expected_hash: &str) -> Result<(), String> {
        let actual_hash = Self::calculate_sha256(file_path)?;

        if actual_hash != expected_hash {
            return Err(format!("Checksum mismatch"));
        }

        Ok(())
    }
}
