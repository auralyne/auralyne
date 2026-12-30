use super::*;

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ModelConfig {
    pub profile: ModelProfile,
    pub name: String,
    pub repo_id: String,
    pub file_name: String,
    pub context_length: usize,
    pub max_output_tokens: usize,
}

impl ModelConfig {
    pub fn get_config(profile: &ModelProfile) -> Self {
        match profile {
            ModelProfile::Fast => ModelConfig {
                profile: ModelProfile::Fast,
                name: "Qwen3-1.7B".to_string(),
                repo_id: "Qwen/Qwen3-1.7B-Instruct-GGUF".to_string(),
                file_name: "Qwen_Qwen3-1.7B-Q4_K_M.gguf".to_string(),
                context_length: DEFAULT_CONTEXT_SIZE as usize,
                max_output_tokens: 4096,
            },
            ModelProfile::Intelligent => ModelConfig {
                profile: ModelProfile::Intelligent,
                name: "Qwen3-4B".to_string(),
                repo_id: "Qwen/Qwen3-4B-Instruct-GGUF".to_string(),
                file_name: "Qwen_Qwen3-4B-Q4_K_M.gguf".to_string(),
                context_length: DEFAULT_CONTEXT_SIZE as usize,
                max_output_tokens: 4096,
            },
            ModelProfile::Code => ModelConfig {
                profile: ModelProfile::Code,
                name: "Qwen2.5-Coder-7B".to_string(),
                repo_id: "Qwen/Qwen2.5-Coder-7B-Instruct-GGUF".to_string(),
                file_name: "Qwen2.5-Coder-7B-Instruct-Q4_K_M.gguf".to_string(),
                context_length: DEFAULT_CONTEXT_SIZE as usize,
                max_output_tokens: 24576,
            },
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct InferenceParams {
    pub temperature: f32,
    pub top_p: f32,
    pub top_k: i32,
    pub min_p: f32,
    pub presence_penalty: f32,
    pub repeat_penalty: f32,
    pub repeat_last_n: i32,
    pub seed: i32,
    pub stop_sequences: Option<String>,
    pub enable_thinking: bool,
    pub max_tokens: i32,
    /// Reasoning effort sent as chat_template_kwargs.reasoning_effort to
    /// models whose template understands it (Qwen4: low/high/xhigh,
    /// gpt-oss: low/medium/high). Empty/unknown falls back per template.
    #[serde(default = "default_reasoning_effort")]
    pub reasoning_effort: String,
    /// Advanced llama.cpp samplers. Sent per-request; defaults match
    /// llama.cpp so untouched settings change nothing.
    #[serde(default)]
    pub advanced: AdvancedSampling,
}

/// Advanced sampling knobs forwarded to llama-server verbatim. Field
/// defaults are llama.cpp's own defaults — a fresh InferenceParams must
/// produce the same request body as before these knobs existed.
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AdvancedSampling {
    pub frequency_penalty: f32,
    pub typical_p: f32,
    pub top_n_sigma: f32,
    pub xtc_probability: f32,
    pub xtc_threshold: f32,
    pub dynatemp_range: f32,
    pub dynatemp_exponent: f32,
    pub mirostat: i32,
    pub mirostat_tau: f32,
    pub mirostat_eta: f32,
    pub dry_multiplier: f32,
    pub dry_base: f32,
    pub dry_allowed_length: i32,
    pub dry_penalty_last_n: i32,
    /// Comma/newline/JSON-array separated strings that break DRY
    /// repetition tracking (llama.cpp dry_sequence_breakers).
    #[serde(default)]
    pub dry_sequence_breakers: Option<String>,
    pub ignore_eos: bool,
}

impl Default for AdvancedSampling {
    fn default() -> Self {
        Self {
            frequency_penalty: 0.0,
            typical_p: 1.0,
            top_n_sigma: 1.0,
            xtc_probability: 0.0,
            xtc_threshold: 0.1,
            dynatemp_range: 0.0,
            dynatemp_exponent: 1.0,
            mirostat: 0,
            mirostat_tau: 5.0,
            mirostat_eta: 0.1,
            dry_multiplier: 0.8,
            dry_base: 1.75,
            dry_allowed_length: 2,
            dry_penalty_last_n: 4096,
            dry_sequence_breakers: None,
            ignore_eos: false,
        }
    }
}

pub(crate) fn default_reasoning_effort() -> String {
    // Empty = "standard": the kwarg is omitted and the chat template
    // applies its own default effort (Qwen4 -> high, gpt-oss -> medium).
    String::new()
}

impl Default for InferenceParams {
    fn default() -> Self {
        Self {
            temperature: 0.8, // Increased per requirements
            top_p: 0.95,      // Increased per requirements
            top_k: 40,        // Increased per requirements
            min_p: 0.05,
            presence_penalty: 0.0,
            repeat_penalty: 1.0, // Per requirements
            repeat_last_n: 64,
            max_tokens: -1, // -1 = generate until natural stop
            seed: -1,
            stop_sequences: None,
            enable_thinking: false,
            reasoning_effort: default_reasoning_effort(),
            advanced: AdvancedSampling::default(),
        }
    }
}

impl InferenceParams {
    /// Apply a named global inference profile's sampling parameters.
    /// Returns true if a profile was applied ("custom"/unknown = no-op).
    /// Priority rule: per-model settings > global profile > built-in defaults.
    pub fn apply_inference_profile(&mut self, profile: &str) -> bool {
        let (temperature, top_p, top_k, min_p, repeat_penalty, presence_penalty) = match profile {
            "warm" => (0.9, 0.95, 40, 0.05, 1.0, 0.0),
            "serious" => (0.5, 0.9, 20, 0.05, 1.05, 0.0),
            "code" => (0.2, 0.9, 20, 0.0, 1.05, 0.0),
            "creative" => (1.0, 0.95, 60, 0.05, 1.0, 0.0),
            _ => return false, // "custom" or unknown: keep defaults
        };
        self.temperature = temperature;
        self.top_p = top_p;
        self.top_k = top_k;
        self.min_p = min_p;
        self.repeat_penalty = repeat_penalty;
        self.presence_penalty = presence_penalty;
        true
    }

    pub fn apply_model_settings(&mut self, settings: &ModelSettings) {
        self.temperature = settings.temperature;
        self.top_p = settings.top_p;
        self.top_k = settings.top_k;
        self.min_p = settings.min_p;
        self.presence_penalty = settings.presence_penalty;
        self.repeat_penalty = settings.repeat_penalty;
        self.repeat_last_n = settings.repeat_last_n;
        self.max_tokens = settings.max_tokens;
        self.seed = settings.seed;
        self.stop_sequences = settings.stop_sequences.clone();
        self.advanced = AdvancedSampling {
            frequency_penalty: settings.frequency_penalty,
            typical_p: settings.typical_p,
            top_n_sigma: settings.top_n_sigma,
            xtc_probability: settings.xtc_probability,
            xtc_threshold: settings.xtc_threshold,
            dynatemp_range: settings.dynatemp_range,
            dynatemp_exponent: settings.dynatemp_exponent,
            mirostat: settings.mirostat,
            mirostat_tau: settings.mirostat_tau,
            mirostat_eta: settings.mirostat_eta,
            dry_multiplier: settings.dry_multiplier,
            dry_base: settings.dry_base,
            dry_allowed_length: settings.dry_allowed_length,
            dry_penalty_last_n: settings.dry_penalty_last_n,
            dry_sequence_breakers: settings.dry_sequence_breakers.clone(),
            ignore_eos: settings.ignore_eos,
        };
    }
}

// --- Performance Configuration ---
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct PerformanceConfig {
    /// Context size (tokens) - synced from the resolved model/global default
    pub ctx_size: usize,
    /// GPU layers: -1 for auto, or specific number
    pub n_gpu_layers: i32,
    /// Batch size for prompt processing
    pub batch_size: usize,
    /// Micro-batch size
    pub ubatch_size: usize,
    /// CPU threads for processing
    pub threads: usize,
    /// CPU threads for batch processing
    pub threads_batch: usize,
    /// Flash Attention: "auto", "on", or "off"
    pub flash_attn: String,
    /// Cache type for K: "f16", "f32", "q8_0", "q4_0", etc.
    pub cache_type_k: String,
    /// Cache type for V
    pub cache_type_v: String,
    /// Poll interval in ms
    pub poll: u32,
    /// Enable prompt cache (prefix cache) for reusing common prefixes
    pub enable_prompt_cache: bool,
    /// Prompt cache size in MB (0 for auto)
    pub prompt_cache_size_mb: usize,
    /// Number of slots for concurrent processing (1 for single-user, 4 for multi-user)
    pub n_slots: usize,
    /// Mode: "auto", "performance", or "custom"
    pub mode: PerformanceMode,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq)]
pub enum PerformanceMode {
    Auto,
    Performance,
    Custom,
}

// --- Hardware Detection ---
impl Default for PerformanceConfig {
    fn default() -> Self {
        let ctx_size = DEFAULT_CONTEXT_SIZE as usize;
        println!(
            "[PERF] PerformanceConfig::default() - ctx_size = {}",
            ctx_size
        );
        Self {
            ctx_size,
            n_gpu_layers: -1, // Auto detect and use all possible layers
            batch_size: 2048,
            ubatch_size: 512,
            threads: detect_cpu_threads(),
            threads_batch: detect_cpu_threads(),
            flash_attn: "auto".to_string(),
            cache_type_k: "q8_0".to_string(),
            cache_type_v: "q8_0".to_string(),
            poll: 50,
            enable_prompt_cache: true, // Enable by default for performance
            prompt_cache_size_mb: 0,   // Auto size
            n_slots: 1,                // Single-user mode: 1 slot saves VRAM
            mode: PerformanceMode::Auto,
        }
    }
}

impl PerformanceConfig {
    /// Get conservative configuration for auto mode
    pub fn auto_mode() -> Self {
        let cpu_threads = detect_cpu_threads();
        Self {
            ctx_size: DEFAULT_CONTEXT_SIZE as usize,
            n_gpu_layers: -1, // Auto detect
            batch_size: 2048,
            ubatch_size: 512,
            threads: cpu_threads,
            threads_batch: cpu_threads,
            flash_attn: "auto".to_string(),
            cache_type_k: "q8_0".to_string(),
            cache_type_v: "q8_0".to_string(),
            poll: 50,
            enable_prompt_cache: true, // Enable by default
            prompt_cache_size_mb: 0,   // Auto size
            n_slots: 1,                // Single-user mode
            mode: PerformanceMode::Auto,
        }
    }
}

impl PerformanceConfig {
    pub fn apply_model_settings(&mut self, settings: &ModelSettings) {
        if settings.context_size > 0 {
            self.ctx_size = settings.context_size as usize;
        }
        self.n_gpu_layers = settings.gpu_layers;
        if settings.batch_size > 0 {
            self.batch_size = settings.batch_size as usize;
        }
        if settings.micro_batch_size > 0 {
            self.ubatch_size = settings.micro_batch_size as usize;
        }
        self.flash_attn = if settings.flash_attention {
            "on".to_string()
        } else {
            "auto".to_string()
        };
        if settings.threads > 0 {
            self.threads = settings.threads as usize;
        } else {
            self.threads = detect_cpu_threads();
        }
        if settings.threads_batch > 0 {
            self.threads_batch = settings.threads_batch as usize;
        } else {
            self.threads_batch = detect_cpu_threads();
        }
        // KV cache types: keep only values llama.cpp accepts, else fallback.
        const VALID_CACHE_TYPES: &[&str] = &[
            "f32", "f16", "bf16", "q8_0", "q4_0", "q4_1", "q5_0", "q5_1", "iq4_nl",
        ];
        if VALID_CACHE_TYPES.contains(&settings.cache_type_k.as_str()) {
            self.cache_type_k = settings.cache_type_k.clone();
        }
        if VALID_CACHE_TYPES.contains(&settings.cache_type_v.as_str()) {
            self.cache_type_v = settings.cache_type_v.clone();
        }
        // llama.cpp refuses to start with a quantized KV cache and flash
        // attention disabled — force FA on in that case.
        let kv_quantized = |t: &str| t.starts_with('q') || t.starts_with("iq");
        if kv_quantized(&self.cache_type_k) || kv_quantized(&self.cache_type_v) {
            self.flash_attn = "on".to_string();
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub enum Quantization {
    Q3KM,
    Q4KM,
    Q5KM,
    Q6K,
    Q8_0,
    Unknown(String), // For unrecognized quantizations
}

impl Quantization {
    pub fn from_ram_gb(ram_gb: u64) -> Self {
        match ram_gb {
            0..=8 => Quantization::Q3KM,
            9..=16 => Quantization::Q4KM,
            17..=32 => Quantization::Q5KM,
            _ => Quantization::Q6K,
        }
    }

    pub fn from_filename(filename: &str) -> Self {
        let filename_lower = filename.to_lowercase();

        // Check for quantization patterns in filename - ordered from most specific to least specific
        if filename_lower.contains("q4_k_s") {
            Quantization::Unknown("Q4_K_S".to_string())
        } else if filename_lower.contains("q4_k_m") {
            Quantization::Q4KM
        } else if filename_lower.contains("q4_0") {
            Quantization::Unknown("Q4_0".to_string())
        } else if filename_lower.contains("q4_k") {
            Quantization::Unknown("Q4_K_Unknown".to_string())
        } else if filename_lower.contains("q3_k_s") {
            Quantization::Unknown("Q3_K_S".to_string())
        } else if filename_lower.contains("q3_k_m") {
            Quantization::Q3KM
        } else if filename_lower.contains("q3_k") {
            Quantization::Unknown("Q3_K_Unknown".to_string())
        } else if filename_lower.contains("q5_k_s") {
            Quantization::Unknown("Q5_K_S".to_string())
        } else if filename_lower.contains("q5_k_m") {
            Quantization::Q5KM
        } else if filename_lower.contains("q5_k") {
            Quantization::Unknown("Q5_K_Unknown".to_string())
        } else if filename_lower.contains("q6_k") {
            Quantization::Q6K
        } else if filename_lower.contains("q8_0") {
            Quantization::Q8_0
        } else if filename_lower.contains("f16") {
            Quantization::Unknown("F16".to_string())
        } else if filename_lower.contains("bf16") {
            Quantization::Unknown("BF16".to_string())
        } else if filename_lower.contains("mxfp4") {
            Quantization::Unknown("MXFP4".to_string())
        } else if filename_lower.contains("iq4_xs") {
            Quantization::Unknown("IQ4_XS".to_string())
        } else if filename_lower.contains("iq3_xxs") {
            Quantization::Unknown("IQ3_XXS".to_string())
        } else if filename_lower.contains("iq4_nl") {
            Quantization::Unknown("IQ4_NL".to_string())
        } else if filename_lower.contains("a4b") {
            Quantization::Unknown("A4B".to_string())
        } else {
            Quantization::Unknown("Unknown".to_string())
        }
    }

    pub fn display_name(&self) -> String {
        match self {
            Quantization::Q3KM => "Q3_K_M".to_string(),
            Quantization::Q4KM => "Q4_K_M".to_string(),
            Quantization::Q5KM => "Q5_K_M".to_string(),
            Quantization::Q6K => "Q6_K".to_string(),
            Quantization::Q8_0 => "Q8_0".to_string(),
            Quantization::Unknown(s) => s.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    pub(crate) fn test_denied_commands_blocked() {
        assert!(check_shell_command_allowed("git push origin main").is_err());
        assert!(check_shell_command_allowed("git status").is_err());
        assert!(check_shell_command_allowed("echo ok && git commit -m x").is_err());
        assert!(check_shell_command_allowed("npm test; del file.txt").is_err());
        assert!(check_shell_command_allowed("shutdown /s /t 0").is_err());
        assert!(check_shell_command_allowed("reg add HKLM\\Software").is_err());
        assert!(check_shell_command_allowed(r"C:\Tools\git.exe status").is_err());
    }

    #[test]
    pub(crate) fn test_allowed_commands_pass() {
        assert!(check_shell_command_allowed("cargo build").is_ok());
        assert!(check_shell_command_allowed("npm run dev").is_ok());
        assert!(check_shell_command_allowed("python script.py").is_ok());
        assert!(check_shell_command_allowed("dir /b").is_ok());
        // 'git' inside a word or arg must not false-positive
        assert!(check_shell_command_allowed("echo digitize").is_ok());
        assert!(check_shell_command_allowed("npm run git-sync").is_ok());
    }

    #[test]
    pub(crate) fn test_quantization_from_filename_q4_k_s() {
        let q = Quantization::from_filename("model-Q4_K_S.gguf");
        assert!(matches!(q, Quantization::Unknown(s) if s == "Q4_K_S"));
    }

    #[test]
    pub(crate) fn test_quantization_from_filename_q4_k_m() {
        let q = Quantization::from_filename("model-Q4_K_M.gguf");
        assert!(matches!(q, Quantization::Q4KM));
    }

    #[test]
    pub(crate) fn test_quantization_from_filename_q4_0() {
        let q = Quantization::from_filename("model-Q4_0.gguf");
        assert!(matches!(q, Quantization::Unknown(s) if s == "Q4_0"));
    }

    #[test]
    pub(crate) fn test_quantization_from_filename_q5_k_m() {
        let q = Quantization::from_filename("model-Q5_K_M.gguf");
        assert!(matches!(q, Quantization::Q5KM));
    }

    #[test]
    pub(crate) fn test_quantization_from_filename_q8_0() {
        let q = Quantization::from_filename("model-Q8_0.gguf");
        assert!(matches!(q, Quantization::Q8_0));
    }

    #[test]
    pub(crate) fn test_quantization_from_filename_a4b() {
        let q = Quantization::from_filename("gemma4 26B A4B.gguf");
        assert!(matches!(q, Quantization::Unknown(s) if s == "A4B"));
    }

    #[test]
    pub(crate) fn test_quantization_from_filename_mxfp4() {
        let q = Quantization::from_filename("gpt-oss-20b.MXFP4.gguf");
        assert!(matches!(q, Quantization::Unknown(s) if s == "MXFP4"));
    }

    #[test]
    pub(crate) fn test_quantization_from_filename_unknown() {
        let q = Quantization::from_filename("model.gguf");
        assert!(matches!(q, Quantization::Unknown(s) if s == "Unknown"));
    }

    #[test]
    pub(crate) fn test_quantization_display_name() {
        assert_eq!(Quantization::Q4KM.display_name(), "Q4_K_M");
        assert_eq!(
            Quantization::Unknown("Q4_K_S".to_string()).display_name(),
            "Q4_K_S"
        );
    }
}

// --- Capability Detection ---
