// Compatibility engine module
use super::hardware::HardwareProfile;
use serde::{Deserialize, Serialize};
// use super::GpuInfo; // Unused import

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CompatibilityStatus {
    Compatible,
    CompatibleWithLimitations(String),
    NotRecommended(String),
    NotCompatible(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompatibilityResult {
    pub status: CompatibilityStatus,
    pub reason: String,
    pub recommended_ram_gb: f64,
    pub recommended_vram_gb: Option<f64>,
}

pub fn check_model_compatibility(
    model_size_bytes: u64,
    has_vision: bool,
    mmproj_size_bytes: u64,
    hardware: &HardwareProfile,
) -> CompatibilityResult {
    let total_size = model_size_bytes + if has_vision { mmproj_size_bytes } else { 0 };
    let total_size_gb = total_size as f64 / 1_000_000_000.0;

    let ram_gb = hardware.total_ram_bytes as f64 / 1_000_000_000.0;
    let available_ram_gb = hardware.available_ram_bytes as f64 / 1_000_000_000.0;

    // Check if any GPU has sufficient VRAM
    let has_sufficient_gpu = hardware.gpus.iter().any(|gpu| {
        let vram_gb = gpu.dedicated_memory_bytes as f64 / 1_000_000_000.0;
        vram_gb >= total_size_gb * 0.7 // Model needs about 70% of VRAM
    });

    // Calculate memory requirements with overhead
    let overhead = total_size_gb * 0.3; // 30% overhead for runtime
    let required_ram = total_size_gb + overhead;

    // Check RAM
    if available_ram_gb < required_ram {
        let deficit = required_ram - available_ram_gb;
        return CompatibilityResult {
            status: CompatibilityStatus::NotCompatible(format!(
                "RAM insuffisante. Nécessaire: {:.1} Go, Disponible: {:.1} Go",
                required_ram, available_ram_gb
            )),
            reason: format!("RAM insuffisante (déficit: {:.1} Go)", deficit),
            recommended_ram_gb: required_ram,
            recommended_vram_gb: None,
        };
    }

    // Check GPU requirements for larger models
    if total_size_gb > 5.0 && !has_sufficient_gpu {
        if ram_gb <= 32.0 {
            return CompatibilityResult {
                status: CompatibilityStatus::NotRecommended(
                    "Modèle volumineux sans GPU dédié. Performance lente.".to_string(),
                ),
                reason: "Modèle volumineux recommandé uniquement avec GPU dédié".to_string(),
                recommended_ram_gb: required_ram,
                recommended_vram_gb: Some(total_size_gb * 0.7),
            };
        } else {
            return CompatibilityResult {
                status: CompatibilityStatus::CompatibleWithLimitations(
                    "Modèle volumineux sans GPU dédié. Performance lente mais fonctionnelle."
                        .to_string(),
                ),
                reason: "Modèle fonctionnel mais lent sans GPU".to_string(),
                recommended_ram_gb: required_ram,
                recommended_vram_gb: Some(total_size_gb * 0.7),
            };
        }
    }

    // Model is compatible
    CompatibilityResult {
        status: CompatibilityStatus::Compatible,
        reason: "Matériel compatible".to_string(),
        recommended_ram_gb: required_ram,
        recommended_vram_gb: if has_sufficient_gpu {
            Some(total_size_gb * 0.7)
        } else {
            None
        },
    }
}
