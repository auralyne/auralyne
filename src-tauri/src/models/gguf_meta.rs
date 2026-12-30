// Minimal GGUF metadata reader.
//
// Reads only the header + metadata KV section (first ~2 MB of a file is
// enough for `general.architecture`, which llama.cpp needs to decide
// whether it can load the model at all). No tensor data is touched.
//
// GGUF layout (v2/v3):
//   magic "GGUF" | u32 version | u64 tensor_count | u64 kv_count
//   then kv_count × { u64 key_len, key bytes, u32 value_type, value }
// Value types: 0=u8 1=i8 2=u16 3=i16 4=u32 5=i32 6=f32 7=bool
//              8=string 9=array 10=u64 11=i64 12=f64

use std::io::Read;

const GGUF_MAGIC: &[u8; 4] = b"GGUF";
const MAX_HEADER_BYTES: u64 = 4 * 1024 * 1024; // generous cap for metadata

fn rd_u32(b: &[u8], o: &mut usize) -> Option<u32> {
    let v = b.get(*o..*o + 4)?;
    *o += 4;
    Some(u32::from_le_bytes(v.try_into().ok()?))
}
fn rd_u64(b: &[u8], o: &mut usize) -> Option<u64> {
    let v = b.get(*o..*o + 8)?;
    *o += 8;
    Some(u64::from_le_bytes(v.try_into().ok()?))
}
fn rd_str<'a>(b: &'a [u8], o: &mut usize) -> Option<&'a str> {
    let len = rd_u64(b, o)? as usize;
    let s = b.get(*o..*o + len)?;
    *o += len;
    std::str::from_utf8(s).ok()
}

/// Skip one GGUF value of `vtype` at offset `o`.
fn skip_value(b: &[u8], o: &mut usize, vtype: u32) -> Option<()> {
    match vtype {
        0 | 1 | 7 => { *o += 1; }
        2 | 3 => { *o += 2; }
        4 | 5 | 6 => { *o += 4; }
        10 | 11 | 12 => { *o += 8; }
        8 => { let _ = rd_str(b, o)?; }
        9 => {
            let et = rd_u32(b, o)?;
            let n = rd_u64(b, o)? as usize;
            // arrays of strings are the only variable-size case
            if et == 8 {
                for _ in 0..n { let _ = rd_str(b, o)?; }
            } else {
                let sz = match et { 0|1|7 => 1, 2|3 => 2, 4|5|6 => 4, 10|11|12 => 8, _ => return None };
                *o = o.checked_add(n.checked_mul(sz)?)?;
            }
        }
        _ => return None,
    }
    Some(())
}

/// Parse `general.architecture` from a GGUF byte buffer.
/// Returns None when the buffer is too small or not a GGUF file.
pub fn arch_from_bytes(buf: &[u8]) -> Option<String> {
    if buf.len() < 24 || &buf[0..4] != GGUF_MAGIC { return None; }
    let mut o = 4usize;
    let _version = rd_u32(buf, &mut o)?;
    let _tensors = rd_u64(buf, &mut o)?;
    let kv_count = rd_u64(buf, &mut o)?;
    for _ in 0..kv_count.min(10_000) {
        let key = rd_str(buf, &mut o)?;
        let vtype = rd_u32(buf, &mut o)?;
        if key == "general.architecture" && vtype == 8 {
            return rd_str(buf, &mut o).map(|s| s.to_string());
        }
        skip_value(buf, &mut o, vtype)?;
    }
    None
}

/// Read `general.architecture` from a local GGUF file (first 4 MB).
pub fn read_architecture(path: &std::path::Path) -> Option<String> {
    let f = std::fs::File::open(path).ok()?;
    let mut buf = Vec::new();
    f.take(MAX_HEADER_BYTES).read_to_end(&mut buf).ok()?;
    arch_from_bytes(&buf)
}

/// Read a string-array KV (`general.tags` and friends) from a GGUF
/// header buffer. Returns None when absent or not a string array.
fn str_array_from_bytes(buf: &[u8], wanted: &str) -> Option<Vec<String>> {
    if buf.len() < 24 || &buf[0..4] != GGUF_MAGIC { return None; }
    let mut o = 4usize;
    let _version = rd_u32(buf, &mut o)?;
    let _tensors = rd_u64(buf, &mut o)?;
    let kv_count = rd_u64(buf, &mut o)?;
    for _ in 0..kv_count.min(20_000) {
        let key = rd_str(buf, &mut o)?;
        let vtype = rd_u32(buf, &mut o)?;
        if key == wanted && vtype == 9 {
            let et = rd_u32(buf, &mut o)?;
            let n = rd_u64(buf, &mut o)? as usize;
            if et != 8 || n > 1_000 { return None; }
            let mut out = Vec::with_capacity(n);
            for _ in 0..n {
                out.push(rd_str(buf, &mut o)?.to_string());
            }
            return Some(out);
        }
        skip_value(buf, &mut o, vtype)?;
    }
    None
}

/// Read `general.tags` from a local GGUF file (first 4 MB).
/// Multimodal models declare it ("omni", "vision", "audio"…) — the
/// architecture string alone cannot distinguish e.g. `lfm3` text from
/// `lfm3` omni.
pub fn read_tags(path: &std::path::Path) -> Vec<String> {
    let Ok(f) = std::fs::File::open(path) else { return Vec::new() };
    let mut buf = Vec::new();
    if f.take(MAX_HEADER_BYTES).read_to_end(&mut buf).is_err() {
        return Vec::new();
    }
    str_array_from_bytes(&buf, "general.tags").unwrap_or_default()
}

// ---------- rich metadata (for the "Add Model" import flow) ----------

/// Scalar GGUF metadata values we care about.
#[derive(Debug)]
enum GgufVal {
    Str(String),
    U32(u32),
    U64(u64),
    Bool(bool),
    /// Bool/int8 arrays — `attention.sliding_window_pattern` is stored
    /// as one flag per layer (true = sliding-window attention).
    BoolVec(Vec<bool>),
}

/// Read one GGUF value; unsupported array types are skipped.
fn read_val(b: &[u8], o: &mut usize, vtype: u32) -> Option<GgufVal> {
    match vtype {
        8 => rd_str(b, o).map(|s| GgufVal::Str(s.to_string())),
        4 => rd_u32(b, o).map(GgufVal::U32),
        10 => rd_u64(b, o).map(GgufVal::U64),
        7 => b.get(*o).map(|v| { *o += 1; GgufVal::Bool(*v != 0) }),
        9 => {
            let et = rd_u32(b, o)?;
            let n = rd_u64(b, o)? as usize;
            // Bool arrays are stored as int8 elements (et == 7).
            if et == 7 && n <= 16_384 {
                let raw = b.get(*o..*o + n)?;
                *o += n;
                Some(GgufVal::BoolVec(raw.iter().map(|v| *v != 0).collect()))
            } else {
                // Skip n elements of type et (header already consumed).
                if et == 8 {
                    for _ in 0..n.min(1_000_000) {
                        let _ = rd_str(b, o)?;
                    }
                } else {
                    let sz = match et { 0|1|7 => 1, 2|3 => 2, 4|5|6 => 4, 10|11|12 => 8, _ => return None };
                    *o = o.checked_add(n.checked_mul(sz)?)?;
                }
                None
            }
        }
        _ => { skip_value(b, o, vtype)?; None }
    }
}

/// Metadata extracted from a GGUF header — enough for the import popup.
#[derive(Debug, Clone, Default)]
pub struct GgufInfo {
    pub architecture: Option<String>,
    pub name: Option<String>,
    pub file_type: Option<u32>,
    pub context_length: Option<u64>,
}

/// Parse the GGUF KV section into a flat key→scalar map.
fn metadata_map(buf: &[u8]) -> Option<std::collections::HashMap<String, GgufVal>> {
    if buf.len() < 24 || &buf[0..4] != GGUF_MAGIC { return None; }
    let mut o = 4usize;
    let _version = rd_u32(buf, &mut o)?;
    let _tensors = rd_u64(buf, &mut o)?;
    let kv_count = rd_u64(buf, &mut o)?;
    let mut map = std::collections::HashMap::new();
    for _ in 0..kv_count.min(20_000) {
        let key = match rd_str(buf, &mut o) { Some(k) => k.to_string(), None => break };
        let vtype = match rd_u32(buf, &mut o) { Some(t) => t, None => break };
        if let Some(v) = read_val(buf, &mut o, vtype) {
            map.insert(key, v);
        }
    }
    Some(map)
}

/// Read rich metadata from a local GGUF file (first 4 MB).
/// Returns None when the file is not a readable GGUF.
pub fn read_info(path: &std::path::Path) -> Option<GgufInfo> {
    let f = std::fs::File::open(path).ok()?;
    let mut buf = Vec::new();
    f.take(MAX_HEADER_BYTES).read_to_end(&mut buf).ok()?;
    let map = metadata_map(&buf)?;
    let get_str = |k: &str| map.get(k).and_then(|v| match v { GgufVal::Str(s) => Some(s.clone()), _ => None });
    let arch = get_str("general.architecture");
    let context_length = arch.as_ref().and_then(|a| {
        map.get(&format!("{}.context_length", a)).and_then(|v| match v {
            GgufVal::U64(n) => Some(*n), GgufVal::U32(n) => Some(*n as u64), _ => None,
        })
    });
    Some(GgufInfo {
        architecture: arch,
        name: get_str("general.name"),
        file_type: map.get("general.file_type").and_then(|v| match v {
            GgufVal::U32(n) => Some(*n), _ => None,
        }),
        context_length,
    })
}

/// Architectural dimensions needed for memory estimation (KV cache sizing).
#[derive(Debug, Clone, Default)]
pub struct GgufDims {
    pub block_count: Option<u64>,
    pub embedding_length: Option<u64>,
    pub head_count: Option<u64>,
    pub head_count_kv: Option<u64>,
    /// Hybrid models (qwen3next, qwen35, ...): one full-attention layer
    /// every N blocks; the rest are recurrent with a fixed-size state.
    pub full_attention_interval: Option<u64>,
    /// Recurrent state dims (`<arch>.ssm.inner_size` / `.ssm.state_size`).
    pub ssm_inner_size: Option<u64>,
    pub ssm_state_size: Option<u64>,
    /// MoE geometry (`<arch>.expert_count` / `.expert_used_count` /
    /// `.expert_feed_forward_length`); all None on dense models.
    pub expert_count: Option<u64>,
    pub expert_feed_forward_length: Option<u64>,
    /// Dense FFN hidden size (`<arch>.feed_forward_length`), when declared.
    pub feed_forward_length: Option<u64>,
    /// Sliding-window attention (`<arch>.attention.sliding_window`):
    /// SWA layers keep at most this many tokens of KV per sequence.
    pub sliding_window: Option<u64>,
    /// Per-layer SWA flags (`<arch>.attention.sliding_window_pattern`,
    /// bool/int8 array, true = sliding-window layer).
    pub sliding_window_pattern: Option<Vec<bool>>,
    /// Explicit per-head K/V dims (`<arch>.attention.key_length` /
    /// `.value_length`); they can differ from embedding_length/head_count.
    pub key_length: Option<u64>,
    pub value_length: Option<u64>,
}

/// Read architectural dimensions from a local GGUF file (first 4 MB).
/// Best-effort: missing keys stay None.
pub fn read_dims(path: &std::path::Path) -> Option<GgufDims> {
    // canonicalize() yields \\?\ verbatim paths that std::fs rejects here.
    let path = &crate::paths::fs_friendly(path);
    let f = std::fs::File::open(path).ok()?;
    let mut buf = Vec::new();
    f.take(MAX_HEADER_BYTES).read_to_end(&mut buf).ok()?;
    let map = metadata_map(&buf)?;
    let arch = map.get("general.architecture").and_then(|v| match v {
        GgufVal::Str(s) => Some(s.clone()),
        _ => None,
    })?;
    let get_u64 = |suffix: &str| -> Option<u64> {
        let key = format!("{}.{}", arch, suffix);
        map.get(&key).and_then(|v| match v {
            GgufVal::U64(n) => Some(*n),
            GgufVal::U32(n) => Some(*n as u64),
            _ => None,
        })
    };
    Some(GgufDims {
        block_count: get_u64("block_count"),
        embedding_length: get_u64("embedding_length"),
        head_count: get_u64("attention.head_count"),
        head_count_kv: get_u64("attention.head_count_kv"),
        full_attention_interval: get_u64("full_attention_interval"),
        ssm_inner_size: get_u64("ssm.inner_size"),
        ssm_state_size: get_u64("ssm.state_size"),
        expert_count: get_u64("expert_count"),
        expert_feed_forward_length: get_u64("expert_feed_forward_length"),
        feed_forward_length: get_u64("feed_forward_length"),
        sliding_window: get_u64("attention.sliding_window"),
        sliding_window_pattern: map
            .get(&format!("{}.attention.sliding_window_pattern", arch))
            .and_then(|v| match v {
                GgufVal::BoolVec(b) => Some(b.clone()),
                _ => None,
            }),
        key_length: get_u64("attention.key_length"),
        value_length: get_u64("attention.value_length"),
    })
}

/// MTP/NextN head depth (`<arch>.nextn_predict_layers`). >0 means the
/// GGUF ships an embedded draft head usable via `--spec-type draft-mtp`.
pub fn read_nextn_predict_layers(path: &std::path::Path) -> Option<u64> {
    let f = std::fs::File::open(crate::paths::fs_friendly(path)).ok()?;
    let mut buf = Vec::new();
    f.take(MAX_HEADER_BYTES).read_to_end(&mut buf).ok()?;
    let map = metadata_map(&buf)?;
    map.iter().find(|(k, _)| k.ends_with("nextn_predict_layers")).and_then(|(_, v)| match v {
        GgufVal::U64(n) => Some(*n),
        GgufVal::U32(n) => Some(*n as u64),
        _ => None,
    })
}

/// Read `tokenizer.chat_template` from a local GGUF file.
///
/// Streaming parser: the template KV can sit ~10+ MB into the file
/// (tokenizer metadata is large), far beyond the 4 MB header window the
/// buffered readers use, so this walks the KV section sequentially and
/// stops at the key instead of loading a fixed-size prefix.
pub fn read_chat_template(path: &std::path::Path) -> Option<String> {
    use std::io::{BufReader, Read};

    fn rd_u32_r(r: &mut impl Read) -> Option<u32> {
        let mut b = [0u8; 4];
        r.read_exact(&mut b).ok()?;
        Some(u32::from_le_bytes(b))
    }
    fn rd_u64_r(r: &mut impl Read) -> Option<u64> {
        let mut b = [0u8; 8];
        r.read_exact(&mut b).ok()?;
        Some(u64::from_le_bytes(b))
    }
    fn rd_str_r(r: &mut impl Read) -> Option<String> {
        let len = rd_u64_r(r)? as usize;
        if len > 256 * 1024 * 1024 {
            return None; // corrupt length guard
        }
        let mut s = vec![0u8; len];
        r.read_exact(&mut s).ok()?;
        String::from_utf8(s).ok()
    }
    fn skip_bytes(r: &mut impl Read, n: u64) -> Option<()> {
        let mut remaining = n;
        let mut buf = [0u8; 64 * 1024];
        while remaining > 0 {
            let want = remaining.min(buf.len() as u64) as usize;
            r.read_exact(&mut buf[..want]).ok()?;
            remaining -= want as u64;
        }
        Some(())
    }
    fn skip_value_r(r: &mut impl Read, vtype: u32) -> Option<()> {
        match vtype {
            0 | 1 | 7 => skip_bytes(r, 1),
            2 | 3 => skip_bytes(r, 2),
            4 | 5 | 6 => skip_bytes(r, 4),
            10 | 11 | 12 => skip_bytes(r, 8),
            8 => {
                rd_str_r(r)?;
                Some(())
            }
            9 => {
                let et = rd_u32_r(r)?;
                let n = rd_u64_r(r)?;
                if et == 8 {
                    for _ in 0..n.min(2_000_000) {
                        rd_str_r(r)?;
                    }
                    Some(())
                } else {
                    let sz = match et {
                        0 | 1 | 7 => 1u64,
                        2 | 3 => 2,
                        4 | 5 | 6 => 4,
                        10 | 11 | 12 => 8,
                        _ => return None,
                    };
                    skip_bytes(r, n.saturating_mul(sz))
                }
            }
            _ => None,
        }
    }

    let f = std::fs::File::open(crate::paths::fs_friendly(path)).ok()?;
    let mut r = BufReader::with_capacity(1 << 20, f);
    let mut magic = [0u8; 4];
    r.read_exact(&mut magic).ok()?;
    if &magic != GGUF_MAGIC {
        return None;
    }
    skip_bytes(&mut r, 4)?; // version
    skip_bytes(&mut r, 8)?; // tensor_count
    let kv_count = rd_u64_r(&mut r)?;
    for _ in 0..kv_count.min(50_000) {
        let key = rd_str_r(&mut r)?;
        let vtype = rd_u32_r(&mut r)?;
        if key == "tokenizer.chat_template" && vtype == 8 {
            return rd_str_r(&mut r);
        }
        skip_value_r(&mut r, vtype)?;
    }
    None
}

/// Which encoders an mmproj (multimodal projector) GGUF carries.
/// mtmd writes `clip.has_vision_encoder` / `clip.has_audio_encoder`
/// ONLY when true — a missing key means the encoder is absent, but a
/// truncated header read could hide it, so `complete` reports whether
/// the whole KV section fit in the buffer.
#[derive(Debug, Clone, Copy, Default)]
pub struct ClipEncoders {
    pub vision: bool,
    pub audio: bool,
    pub complete: bool,
}

/// Read `clip.has_vision_encoder` / `clip.has_audio_encoder` from a
/// local GGUF (typically an mmproj file). Works on any GGUF: the keys
/// simply won't exist on text-only models.
pub fn read_clip_encoders(path: &std::path::Path) -> Option<ClipEncoders> {
    let f = std::fs::File::open(crate::paths::fs_friendly(path)).ok()?;
    let mut buf = Vec::new();
    f.take(MAX_HEADER_BYTES).read_to_end(&mut buf).ok()?;
    // A full buffer may mean the KV section was cut off — encoder keys
    // could be hiding past the cap. Projector headers are tiny, so this
    // is only a guard for pathological files.
    let complete = (buf.len() as u64) < MAX_HEADER_BYTES;
    let map = metadata_map(&buf)?;
    let has = |k: &str| matches!(map.get(k), Some(GgufVal::Bool(true)));
    Some(ClipEncoders {
        vision: has("clip.has_vision_encoder"),
        audio: has("clip.has_audio_encoder"),
        complete,
    })
}

/// GGUF `general.file_type` → human quant label (llama_ftype enum).
/// Filename detection stays authoritative; this is a fallback.
pub fn file_type_quant_name(ft: u32) -> &'static str {
    match ft {
        0 => "F32", 1 => "F16", 7 => "Q8_0", 8 => "Q5_0", 9 => "Q5_1",
        10 => "Q2_K", 11 => "Q3_K_S", 12 => "Q3_K_M", 13 => "Q3_K_L",
        14 => "Q4_K_S", 15 => "Q4_K_M", 16 => "Q5_K_S", 17 => "Q5_K_M",
        18 => "Q6_K", 19 => "IQ2_XXS", 20 => "IQ2_XS", 21 => "Q2_K_S",
        22 => "IQ3_XS", 23 => "IQ3_XXS", 24 => "IQ1_S", 25 => "IQ4_NL",
        26 => "IQ3_S", 27 => "IQ3_M", 28 => "IQ2_S", 29 => "IQ2_M",
        30 => "IQ4_XS", 31 => "IQ1_M", 32 => "BF16",
        36 => "TQ1_0", 37 => "TQ2_0", 38 => "MXFP4_MOE", 39 => "NVFP4",
        40 => "Q1_0", 41 => "Q2_0",
        _ => "unknown",
    }
}

/// Architectures llama.cpp is known to support (mainline + common
/// community forks). Used only to WARN — the runtime remains the judge.
pub fn llama_cpp_supported(arch: &str) -> bool {
    const SUPPORTED: &[&str] = &[
        "llama", "qwen2", "qwen3", "qwen35", "qwen3moe", "qwen3vl", "qwen3next", "qwen2moe",
        "qwen4", "qwen4exp",
        "qwen2vl", "qwen2audio", "qwen", "gemma", "gemma2", "gemma3", "gemma3n",
        "phi2", "phi3", "phi4", "mistral", "mixtral", "mistral3", "minicpm",
        "internlm2", "deepseek2", "deepseek", "deepseek3", "deepseek4", "olmo",
        "olmo2", "olmoe", "smollm", "smollm2", "smollm3", "starcoder", "starcoder2",
        "falcon", "falcon3", "stablelm", "command-r", "aya", "glm4", "chatglm",
        "baichuan", "baichuan2", "internlm", "yi", "dbrx", "jais", "orion",
        "mpt", "gpt2", "gptneox", "gptj", "refact", "arctic", "plamo", "plamo2",
        "bloom", "grok", "granite", "granitemoe", "lfm2", "mamba", "rwkv",
        "xverse", "megrez", "exaone", "nomic", "viking", "zamba", "phi",
    ];
    let a = arch.to_lowercase();
    SUPPORTED.iter().any(|s| a == *s || a.starts_with(&format!("{}-", s)) || a.starts_with(&format!("{}_", s)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_non_gguf() {
        assert_eq!(arch_from_bytes(b"not a gguf file at all............"), None);
    }

    #[test]
    fn supported_list() {
        assert!(llama_cpp_supported("llama"));
        assert!(llama_cpp_supported("qwen3"));
        assert!(llama_cpp_supported("gemma3"));
        assert!(!llama_cpp_supported("inkling2_loop"));
    }

    #[test]
    fn chat_template_beyond_header_window() {
        // Regression: tokenizer.chat_template can sit ~10 MB into the KV
        // section; the reader must stream past the 4 MB header cap.
        let mut buf = Vec::new();
        buf.extend_from_slice(GGUF_MAGIC);
        buf.extend_from_slice(&3u32.to_le_bytes()); // version
        buf.extend_from_slice(&0u64.to_le_bytes()); // tensor_count
        buf.extend_from_slice(&2u64.to_le_bytes()); // kv_count
        // KV 1: 5 MB padding string (pushes template past MAX_HEADER_BYTES)
        buf.extend_from_slice(&4u64.to_le_bytes());
        buf.extend_from_slice(b"pad\0");
        buf.extend_from_slice(&8u32.to_le_bytes()); // vtype string
        let pad_len = 5 * 1024 * 1024u64;
        buf.extend_from_slice(&pad_len.to_le_bytes());
        buf.resize(buf.len() + pad_len as usize, b'x');
        // KV 2: the template
        let key = b"tokenizer.chat_template";
        buf.extend_from_slice(&(key.len() as u64).to_le_bytes());
        buf.extend_from_slice(key);
        buf.extend_from_slice(&8u32.to_le_bytes());
        let tpl = b"{% if enable_thinking %}reasoning_effort{% endif %}";
        buf.extend_from_slice(&(tpl.len() as u64).to_le_bytes());
        buf.extend_from_slice(tpl);

        let dir = std::env::temp_dir().join(format!("gguf_tpl_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test.gguf");
        std::fs::write(&path, &buf).unwrap();
        let got = read_chat_template(&path);
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(
            got.as_deref(),
            Some("{% if enable_thinking %}reasoning_effort{% endif %}")
        );
    }
}
