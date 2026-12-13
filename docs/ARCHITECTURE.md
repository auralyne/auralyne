# Auralyne Architecture Documentation

## Overview

Auralyne is a local AI chatbot application built with:
- **Frontend**: Vanilla JavaScript with Vite
- **Backend**: Rust with Tauri for desktop integration
- **Inference Engine**: llama.cpp for local model execution
- **Database**: SQLite for conversation and message storage
- **MCP**: Model Context Protocol for tool integration

---

## Local Inference Engine — llama.cpp

### Why llama.cpp is Present

llama.cpp is the core local inference engine for Auralyne. It enables:
- **Local model execution**: Run GGUF models entirely on the user's machine
- **Multimodal support**: Vision models for image understanding
- **Privacy**: All processing happens locally, no data leaves the device
- **Performance**: Optimized C++ implementation with CPU/GPU acceleration
- **Flexibility**: Support for various model architectures (Llama, Qwen, Mistral, etc.)

### Architecture Flow

```
Auralyne (Frontend)
    ↓ Tauri invoke
Rust Backend (simple_backend.rs)
    ↓ HTTP requests
llama-server (llama.cpp)
    ↓ Model loading
GGUF Models (local files)
```

### How Auralyne Launches llama.cpp

#### 1. Detection Phase (main.rs)

**Location**: `src-tauri/src/main.rs` lines 202-209

```rust
// Initialize paths
let llama_path = base_dir.join("..").join("llama.cpp").canonicalize()
    .unwrap_or_else(|_| base_dir.join("llama.cpp"));
let models_dir = base_dir.join("..").join("llama.cpp").join("models").join("models")
    .canonicalize().unwrap_or_else(|_| base_dir.join("models"));

// Check if local models exist
let has_local_models = check_local_models(&models_dir);
```

The application:
1. Resolves the llama.cpp directory path (relative to project root)
2. Resolves the models directory (`llama.cpp/models/models/`)
3. Checks for valid GGUF files by verifying magic bytes (`"GGUF"`)
4. Proceeds with llama.cpp initialization only if valid models are found

#### 2. Initialization Phase (main.rs)

**Location**: `src-tauri/src/main.rs` lines 258-339

```rust
// Initialize llama.cpp client
let llama = LlamaClient::new(
    "127.0.0.1".to_string(),
    8080,
    llama_path,
    model_path,
    config,
    params,
    quantization,
);

// Start llama-server synchronously before starting Tauri
let llama_clone = app_state.llama.clone();
rt.block_on(async {
    let llama = llama_clone.lock().await;
    if let Err(e) = llama.ensure_server_running().await {
        eprintln!("Failed to start llama-server: {}", e);
    }
});
```

The application:
1. Creates a `LlamaClient` instance with model configuration
2. Starts llama-server synchronously before Tauri initialization
3. Waits for the server to be ready before accepting requests

### How Models Are Loaded

#### Model Configuration

**Location**: `src-tauri/src/simple_backend.rs` lines 470-508

```rust
pub struct ModelConfig {
    pub name: String,
    pub repo_id: String,
    pub file_name: String,
    pub max_output_tokens: i32,
    pub context_size: i32,
    // ... inference parameters
}

pub enum ModelProfile {
    Fast,        // Qwen3-1.7B (Ministral 3 3B)
    Intelligent, // Qwen3-7B (Ministral 3 8B)
    Code,        // Qwen3-14B (Ministral 3 14B)
}
```

#### Quantization Selection

**Location**: `src-tauri/src/simple_backend.rs` lines 510-538

```rust
pub enum Quantization {
    Q3_K_M,  // 0-8 GB RAM
    Q4_K_M,  // 9-16 GB RAM
    Q5_K_M,  // 17-32 GB RAM
    Q6_K,    // 32+ GB RAM
    Q8_0,    // Highest quality
}

impl Quantization {
    pub fn from_ram_gb(ram_gb: u64) -> Self {
        match ram_gb {
            0..=8 => Quantization::Q3_K_M,
            9..=16 => Quantization::Q4_K_M,
            17..=32 => Quantization::Q5_K_M,
            _ => Quantization::Q6_K,
        }
    }
}
```

The system automatically selects quantization based on available RAM.

#### Model Download

**Location**: `src-tauri/src/simple_backend.rs` lines 554-622

```rust
pub async fn download_model(&self, config: &ModelConfig, quantization: &Quantization) -> Result<PathBuf> {
    let url = format!(
        "https://huggingface.co/{}/resolve/main/{}",
        config.repo_id, config.file_name
    );
    
    let client = Client::new();
    let response = client.get(&url).send().await?;
    
    let mut file = std::fs::File::create(&local_path)?;
    let content = response.bytes().await?;
    io::copy(&mut content.as_ref(), &mut file)?;
    
    Ok(local_path)
}
```

Models are downloaded from HuggingFace if not present locally.

### How Backend Communicates with llama.cpp

#### LlamaClient Structure

**Location**: `src-tauri/src/simple_backend.rs` lines 841-856

```rust
pub struct LlamaClient {
    client: Client,                    // HTTP client for requests
    base_url: String,                  // http://127.0.0.1:8080
    llama_path: PathBuf,               // Path to llama.cpp directory
    model_path: PathBuf,               // Path to GGUF model file
    server_process: Arc<TokioMutex<Option<Child>>>, // Server process handle
    config: ModelConfig,               // Model configuration
    params: InferenceParams,           // Inference parameters
    quantization: Quantization,        // Quantization level
    cpu_threads: usize,               // Number of CPU threads
}
```

#### Server Startup

**Location**: `src-tauri/src/simple_backend.rs` lines 909-950

```rust
pub async fn start_server(&self) -> Result<()> {
    let server_path = self.llama_path.join("llama-server.exe");
    
    let child = Command::new(&server_path)
        .arg("--model").arg(&self.model_path)
        .arg("--host").arg("127.0.0.1")
        .arg("--port").arg("8080")
        .arg("--ctx-size").arg("2048")
        .arg("--n-gpu-layers").arg("0")  // CPU-only
        .arg("--threads").arg(&self.cpu_threads.to_string())
        .arg("--threads-batch").arg(&self.cpu_threads.to_string())
        .arg("--batch-size").arg("2048")
        .arg("--ubatch-size").arg("512")
        .arg("--mmap")
        .arg("--flash-attn").arg("off")
        .arg("--cache-type-k").arg("f16")
        .arg("--poll").arg("50")
        .spawn()?;
    
    *self.server_process.lock().await = Some(child);
    tokio::time::sleep(tokio::time::Duration::from_secs(3)).await;
    Ok(())
}
```

**Server Parameters**:
- `--model`: Path to GGUF model file
- `--host/port`: 127.0.0.1:8080 (localhost)
- `--ctx-size`: 2048 tokens (context window)
- `--n-gpu-layers`: 0 (CPU-only mode)
- `--threads`: Auto-detected CPU threads
- `--batch-size`: 2048 (logical batch size)
- `--ubatch-size`: 512 (physical batch size)
- `--mmap`: Memory-mapped model loading
- `--flash-attn`: off (CPU-only, no benefit)
- `--cache-type-k`: f16 (KV cache format)
- `--poll`: 50ms (polling interval for faster response)

#### Health Check

**Location**: `src-tauri/src/simple_backend.rs` lines 1121-1131

```rust
pub async fn health_check(&self) -> Result<bool> {
    let response = self.client
        .get(&format!("{}/health", self.base_url))
        .send()
        .await;
    
    match response {
        Ok(resp) => Ok(resp.status().is_success()),
        Err(_) => Ok(false),
    }
}
```

### How Streaming Works

#### Streaming Generation

**Location**: `src-tauri/src/simple_backend.rs` lines 972-1039

```rust
pub async fn generate_stream(&self, prompt: &str, mut callback: impl Fn(String)) -> Result<String> {
    let response = self.client
        .post(&format!("{}/completion", self.base_url))
        .json(&serde_json::json!({
            "prompt": prompt,
            "n_predict": self.config.max_output_tokens,
            "temperature": self.params.temperature,
            "top_p": self.params.top_p,
            "top_k": self.params.top_k,
            "min_p": self.params.min_p,
            "presence_penalty": self.params.presence_penalty,
            "repeat_penalty": self.params.repeat_penalty,
            "stream": true
        }))
        .send()
        .await?;
    
    let mut reader = response.bytes_stream();
    
    while let Some(chunk_result) = reader.next().await {
        let chunk = chunk_result?;
        let chunk_str = String::from_utf8_lossy(&chunk);
        
        // Parse SSE format (data: {...})
        for line in chunk_str.lines() {
            if line.starts_with("data: ") {
                let json_str = line.trim_start_matches("data: ");
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(json_str) {
                    if let Some(content) = json["content"].as_str() {
                        if !content.is_empty() {
                            callback(content.to_string());
                            full_content.push_str(content);
                        }
                    }
                }
            }
        }
    }
    
    Ok(full_content)
}
```

**Streaming Flow**:
1. Backend sends HTTP POST request to llama-server `/completion` endpoint
2. Request includes `stream: true` parameter
3. Server responds with Server-Sent Events (SSE) format
4. Each SSE chunk contains partial content in `data: {"content": "..."}`
5. Callback function is invoked for each chunk
6. Chunks are accumulated into full response

### Vision/Multimodal Model Management

**Current Status**: Infrastructure exists but vision models are not yet fully integrated.

**Planned Support**:
- Image input via attachments
- Vision model loading (e.g., LLaVA, Qwen-VL)
- Image preprocessing and embedding
- Multimodal prompt construction

**Implementation Notes**:
- llama.cpp supports vision models through specific model architectures
- Vision models require additional parameters for image processing
- Frontend attachment system is ready for image handling
- Backend attachment system supports image metadata

### Executable Locations

**llama-server.exe**: `llama.cpp/llama-server.exe`
- Main inference server executable
- Compiled from llama.cpp source
- Windows-specific binary

**Model Files**: `llama.cpp/models/models/`
- GGUF model files stored here
- Naming convention: `{model_name}-{quantization}.gguf`
- Example: `qwen3-1.7b-instruct-q4_k_m.gguf`

**Build Scripts**: `llama.cpp/`
- CMake build configuration
- Source code for compilation
- Can be rebuilt for custom optimizations

### Parameters Used

#### Inference Parameters

**Location**: `src-tauri/src/simple_backend.rs` lines 490-507

```rust
pub struct InferenceParams {
    pub temperature: f32,      // 0.7 (default)
    pub top_p: f32,           // 0.95
    pub top_k: i32,           // 20
    pub min_p: f32,           // 0.0
    pub presence_penalty: f32, // 0.0
    pub repeat_penalty: f32,   // 1.0
    pub enable_thinking: bool, // true
}
```

#### Model-Specific Parameters

**Fast Model (Qwen3-1.7B)**:
- Context: 2048 tokens
- Max output: 2000 tokens
- Quantization: Q4_K_M (16GB RAM default)

**Intelligent Model (Qwen3-7B)**:
- Context: 4096 tokens
- Max output: 4000 tokens
- Quantization: Q4_K_M (16GB RAM default)

**Code Model (Qwen3-14B)**:
- Context: 8192 tokens
- Max output: 8000 tokens
- Quantization: Q5_K_M (32GB RAM default)

### How to Add/Update llama.cpp

#### Adding a New Model

1. **Add model configuration** in `simple_backend.rs`:
```rust
ModelConfig {
    name: "New Model".to_string(),
    repo_id: "org/model-name".to_string(),
    file_name: "model-q4_k_m.gguf".to_string(),
    max_output_tokens: 2000,
    context_size: 2048,
    // ... parameters
}
```

2. **Add profile enum** if needed:
```rust
pub enum ModelProfile {
    Fast,
    Intelligent,
    Code,
    NewProfile,  // Add here
}
```

3. **Update quantization logic** if model has different requirements:
```rust
impl ModelConfig {
    pub fn get_config(profile: &ModelProfile) -> Self {
        match profile {
            ModelProfile::NewProfile => { /* config */ }
            // ...
        }
    }
}
```

#### Updating llama.cpp

1. **Backup current version**:
```bash
cp -r llama.cpp llama.cpp.backup
```

2. **Download new version**:
```bash
git clone https://github.com/ggerganov/llama.cpp.git llama.cpp.new
```

3. **Build new version**:
```bash
cd llama.cpp.new
cmake -B build
cmake --build build -j
```

4. **Replace executables**:
```bash
cp build/bin/llama-server.exe ../llama.cpp/
```

5. **Test compatibility**:
- Verify model loading
- Test streaming generation
- Check health endpoint

### What Depends Directly on llama.cpp

#### Direct Dependencies

1. **main.rs** (lines 202-339)
   - Path resolution
   - Model detection
   - LlamaClient initialization
   - Server startup

2. **simple_backend.rs** (lines 841-1132)
   - LlamaClient implementation
   - Server process management
   - HTTP communication
   - Streaming generation

3. **AppState** (lines 1136-1199)
   - LlamaClient instance storage
   - Model configuration management
   - Provider routing

#### Indirect Dependencies

1. **Model Downloader** (lines 554-622)
   - Downloads GGUF models for llama.cpp
   - Quantization selection based on RAM

2. **System Detection** (lines 540-552)
   - RAM detection for quantization
   - CPU thread detection for server parameters

3. **Database** (lines 624-839)
   - Stores conversation context for prompts
   - Not directly llama.cpp but provides input data

### Fallback Behavior

If llama.cpp is not available or no local models are found, the application reports an error and cannot generate responses — there are no external providers.

---

## Future Improvements

### llama.cpp Integration

- [ ] Add GPU layer support for NVIDIA/AMD GPUs
- [ ] Implement vision model support
- [ ] Add model switching without server restart
- [ ] Implement model caching and preloading
- [ ] Add performance monitoring and metrics
- [ ] Support for custom llama.cpp builds

### Architecture

- [ ] Separate inference service layer
- [ ] Implement model versioning
- [ ] Add model validation and verification
- [ ] Support for distributed inference

---

## References

- [llama.cpp GitHub](https://github.com/ggerganov/llama.cpp)
- [GGUF Format](https://github.com/ggerganov/ggml/blob/master/docs/gguf.md)
- [Model Hub](https://huggingface.co/models?format=gguf)
