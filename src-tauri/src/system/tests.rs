// Hardware detection tests
#[cfg(test)]
mod tests {
    use super::super::compatibility::check_model_compatibility;
    use super::super::hardware::{detect_hardware, HardwareProfile};

    #[test]
    fn test_hardware_detection() {
        let hardware = detect_hardware();

        // Verify basic hardware info is captured
        assert!(!hardware.cpu_name.is_empty());
        assert!(hardware.cpu_threads > 0);
        assert!(hardware.total_ram_bytes > 0);
        assert!(!hardware.os.is_empty());
        assert!(!hardware.arch.is_empty());
    }

    #[test]
    fn test_compatibility_engine() {
        let hardware = HardwareProfile {
            os: "windows".to_string(),
            arch: "x86_64".to_string(),
            cpu_name: "Test CPU".to_string(),
            cpu_threads: 8,
            total_ram_bytes: 16_000_000_000, // 16 GB
            available_ram_bytes: 12_000_000_000,
            gpus: vec![],
        };

        // Test small model compatibility
        let result = check_model_compatibility(
            2_000_000_000, // 2 GB model
            false,
            0,
            &hardware,
        );

        assert!(matches!(
            result.status,
            super::super::compatibility::CompatibilityStatus::Compatible
        ));
    }

    #[test]
    fn test_insufficient_ram() {
        let hardware = HardwareProfile {
            os: "windows".to_string(),
            arch: "x86_64".to_string(),
            cpu_name: "Test CPU".to_string(),
            cpu_threads: 4,
            total_ram_bytes: 4_000_000_000, // 4 GB
            available_ram_bytes: 2_000_000_000,
            gpus: vec![],
        };

        // Test large model with insufficient RAM
        let result = check_model_compatibility(
            8_000_000_000, // 8 GB model
            false,
            0,
            &hardware,
        );

        assert!(matches!(
            result.status,
            super::super::compatibility::CompatibilityStatus::NotCompatible(_)
        ));
    }
}
