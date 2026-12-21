// GGUF quantization detection.
//
// Filenames are NOT standardized across publishers, so detection uses
// several strategies, in order of confidence:
//   1. Explicit quant token in the filename (Q4_K_M, IQ4_XS, F16…).
//   2. Shard-aware grouping (-00001-of-00003).
//   3. "unknown" when nothing matches — never guess.
//
// The quant list is a sorted table so longer/more specific names win
// (Q3_K_S before Q3_K, Q4_K_M before Q4_K…).

use crate::marketplace::types::QuantFile;
use std::collections::BTreeMap;

/// Known quantization tokens, longest first so specific variants win.
const KNOWN_QUANTS: &[&str] = &[
    // Exotic/custom quants first — their names contain substrings that
    // would otherwise match generic Q*/IQ* tokens.
    "TQ4_0", "TQ3_0", "TQ2_0", "TQ1_0", "PQ2_0", "PQ1_0",
    "Q8_K_XL", "Q6_K_XL", "Q5_K_XL", "Q4_K_XL", "Q3_K_XL", "Q2_K_XL",
    "NVFP4", "FP8",
    "IQ4_XS", "IQ4_NL", "IQ3_XXS", "IQ3_XS", "IQ3_S", "IQ3_M",
    "IQ2_M", "IQ2_XXS", "IQ2_XS", "IQ2_S", "IQ1_S", "IQ1_M",
    "Q2_K_S", "Q2_K", "Q3_K_S", "Q3_K_M", "Q3_K_L", "Q3_K",
    "Q4_0", "Q4_1", "Q4_K_S", "Q4_K_M", "Q4_K",
    "Q5_0", "Q5_1", "Q5_K_S", "Q5_K_M", "Q5_K",
    "Q6_K", "Q8_0", "MXFP4",
    "F16", "BF16", "F32",
];

#[derive(Debug, Clone, PartialEq)]
pub struct DetectedQuant {
    /// Canonical name (e.g. "Q4_K_M") or "unknown".
    pub name: String,
    /// True confidence: matched a known token.
    pub recognized: bool,
}

/// Strip the GGUF shard suffix `-00001-of-00003` (any position variant).
/// Everything else is preserved byte-for-byte: digits inside quant names
/// (Q4_K_M, UD-Q6_K_XL, gpt-oss-20b…) must NOT be eaten — the previous
/// implementation consumed every digit run, collapsing distinct quants
/// (Q3_K_M/Q4_K_M/Q5_K_M all keyed to "q_k_m") into one group.
pub fn shard_key(filename: &str) -> String {
    let bytes = filename.as_bytes();
    let n = bytes.len();
    let mut result = String::with_capacity(n);
    let mut i = 0;
    let mut last = 0; // everything before `last` is already emitted
    while i < n {
        if bytes[i].is_ascii_digit() {
            let ds = i;
            while i < n && bytes[i].is_ascii_digit() { i += 1; }
            let d1 = i - ds;
            // Shard marker: >=4 digits, then '-'/'_', then "of-" (any
            // case), then >=1 digit, then '.', '-', '_' or end of name.
            if d1 >= 4 && i < n && (bytes[i] == b'-' || bytes[i] == b'_') {
                let mut j = i + 1;
                if j + 2 < n
                    && bytes[j].eq_ignore_ascii_case(&b'o')
                    && bytes[j + 1].eq_ignore_ascii_case(&b'f')
                    && bytes[j + 2] == b'-'
                {
                    j += 3;
                    let ds2 = j;
                    while j < n && bytes[j].is_ascii_digit() { j += 1; }
                    if j > ds2 && (j >= n || bytes[j] == b'.' || bytes[j] == b'-' || bytes[j] == b'_') {
                        // Cut [start, j): the digits + separator + "of-" +
                        // total digits. When a '-'/'_' precedes the index
                        // digits it goes too, so "…-Q4_K_M-00001-of-00002"
                        // keys identically to "…-Q4_K_M-00002-of-00002".
                        let start = if ds > last && matches!(bytes[ds - 1], b'-' | b'_') {
                            ds - 1
                        } else {
                            ds
                        };
                        result.push_str(&filename[last..start]);
                        last = j;
                        i = j;
                        continue;
                    }
                }
            }
        }
        i += 1;
    }
    result.push_str(&filename[last..]);
    result
}

/// Extract shard index info: (is_shard, index, total)
pub fn shard_info(filename: &str) -> Option<(usize, usize)> {
    let lower = filename.to_lowercase();
    // find "-of-" then digits
    let pos = lower.find("-of-")?;
    let after = &lower[pos + 4..];
    let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() { return None; }
    let total: usize = digits.parse().ok()?;
    // find the index digits before the separator
    let before = &lower[..pos];
    let idx_digits: String = before.chars().rev().take_while(|c| c.is_ascii_digit()).collect::<String>().chars().rev().collect();
    let index: usize = idx_digits.parse().ok()?;
    if total > 1 && index >= 1 && index <= total { Some((index, total)) } else { None }
}

/// Detect quantization from a filename. Returns "unknown" when nothing matches.
pub fn detect_quant(filename: &str) -> DetectedQuant {
    let stem = filename
        .strip_suffix(".gguf")
        .or_else(|| strip_suffix_ci(filename, ".gguf"))
        .unwrap_or(filename);
    let upper = stem.to_uppercase();
    // Word-ish boundary: token must be preceded by non-alphanumeric or start,
    // and followed by non-alphanumeric or end. We check char before/after.
    for q in KNOWN_QUANTS {
        let mut search_from = 0;
        while let Some(p) = upper[search_from..].find(q) {
            let abs = search_from + p;
            let before_ok = abs == 0 || !upper.as_bytes()[abs - 1].is_ascii_alphanumeric();
            let end = abs + q.len();
            let after_ok = end >= upper.len() || !upper.as_bytes()[end].is_ascii_alphanumeric();
            if before_ok && after_ok {
                return DetectedQuant { name: q.to_string(), recognized: true };
            }
            search_from = abs + 1;
            if search_from >= upper.len() { break; }
        }
    }
    DetectedQuant { name: "unknown".to_string(), recognized: false }
}

fn strip_suffix_ci<'a>(s: &'a str, suffix: &str) -> Option<&'a str> {
    if s.len() >= suffix.len() && s[s.len() - suffix.len()..].eq_ignore_ascii_case(suffix) {
        Some(&s[..s.len() - suffix.len()])
    } else {
        None
    }
}

pub fn is_gguf(filename: &str) -> bool {
    filename.len() >= 5 && filename[filename.len() - 5..].eq_ignore_ascii_case(".gguf")
}

pub fn is_mmproj(filename: &str) -> bool {
    filename.to_lowercase().contains("mmproj")
}

/// Speculative-decoding draft heads only (dflash/dspark/draft/dfly/
/// eagle-N). Unlike `is_auxiliary_gguf` this excludes vision-tower
/// encoders — drafts are downloaded as companions and passed to
/// llama-server via -md/--model-draft.
pub fn is_draft_gguf(filename: &str) -> bool {
    let stem = filename
        .rsplit('/')
        .next()
        .unwrap_or(filename)
        .to_lowercase();
    stem.starts_with("dflash-") || stem.starts_with("dspark-") || stem.starts_with("draft-")
        || stem.contains("-dspark-") || stem.contains("-dflash-") || stem.contains("-draft-")
        || stem.contains("dfly")
        || stem.match_indices("eagle").any(|(i, _)| {
            stem[i + 5..].chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false)
        })
}

/// Quality rank for picking ONE draft companion out of a repo's
/// variants: Q8_0 drafts give the best acceptance rate, then Q4_K_M,
/// then mid quants, FP last (huge for a draft). Size breaks ties.
pub fn draft_file_rank(filename: &str) -> u8 {
    let n = filename.to_lowercase();
    if n.contains("q8_0") { 0 }
    else if n.contains("q4_k_m") { 1 }
    else if n.contains("q4_k") { 2 }
    else if n.contains("q4_0") || n.contains("q4_1") || n.contains("int4")
        || n.contains("nvfp4") || n.contains("q5") || n.contains("q6") { 3 }
    else if n.contains("bf16") || n.contains("f16") || n.contains("f32") { 5 }
    else { 4 }
}

/// Auxiliary GGUF files that are NOT standalone model quants:
/// speculative-decoding draft heads (dflash/dspark/draft/mtp/eagle/dfly),
/// vision-tower encoders shipped next to the LLM, etc. They must not
/// appear as separate quantization choices.
pub fn is_auxiliary_gguf(filename: &str) -> bool {
    let stem = filename
        .rsplit('/')
        .next()
        .unwrap_or(filename)
        .to_lowercase();
    stem.starts_with("dflash-") || stem.starts_with("dspark-") || stem.starts_with("draft-")
        || stem.starts_with("mtp-")
        // Same tokens mid-name: -MTP-, _dspark_, -dflash- etc. ("mtp"
        // mid-name is NOT filtered — some main models carry -MTP- in
        // their filename; the size-ratio filter catches those drafts)
        || stem.contains("-dspark-") || stem.contains("-dflash-") || stem.contains("-draft-")
        // EAGLE draft heads are named eagle1/eagle2/eagle3-… — require a
        // digit after "eagle" so a model actually named "Eagle" survives.
        || stem.contains("dfly")
        || stem.match_indices("eagle").any(|(i, _)| {
            stem[i + 5..].chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false)
        })
        // Vision-tower encoders (mmproj variants not caught earlier)
        || stem.contains("-vision-") || stem.starts_with("vision-")
}

/// A raw repo file as returned by the HF API (filename + size).
#[derive(Debug, Clone)]
pub struct RawRepoFile {
    pub filename: String,
    pub size_bytes: u64,
}

/// Group raw GGUF files into quantization groups.
/// Shards of the same model+quant are merged into one group.
/// mmproj and draft-head files are returned separately.
/// Returns (quants, mmproj, drafts, others).
pub fn group_gguf_files(files: &[RawRepoFile], repo_id: &str, revision: &str) -> (Vec<crate::marketplace::types::QuantInfo>, Vec<QuantFile>, Vec<QuantFile>, Vec<RawRepoFile>) {
    use crate::marketplace::types::QuantInfo;
    let mut groups: BTreeMap<String, (String, Vec<QuantFile>)> = BTreeMap::new();
    let mut mmproj: Vec<QuantFile> = Vec::new();
    let mut drafts: Vec<QuantFile> = Vec::new();
    let mut others: Vec<RawRepoFile> = Vec::new();

    for f in files {
        if !is_gguf(&f.filename) {
            others.push(f.clone());
            continue;
        }
        if is_draft_gguf(&f.filename) {
            drafts.push(QuantFile {
                filename: f.filename.clone(),
                url: hf_resolve_url(repo_id, revision, &f.filename),
                size_bytes: f.size_bytes,
                revision: revision.to_string(),
                sha256: None,
                is_shard: false,
                is_mmproj: false,
                is_draft: true,
                is_engram: false,
            });
            continue;
        }
        if is_auxiliary_gguf(&f.filename) {
            others.push(f.clone());
            continue;
        }
        let qf = QuantFile {
            filename: f.filename.clone(),
            url: hf_resolve_url(repo_id, revision, &f.filename),
            size_bytes: f.size_bytes,
            revision: revision.to_string(),
            sha256: None,
            is_shard: shard_info(&f.filename).is_some(),
            is_mmproj: is_mmproj(&f.filename),
            is_draft: false,
            is_engram: false,
        };
        if qf.is_mmproj {
            mmproj.push(qf);
            continue;
        }
        let det = detect_quant(&f.filename);
        let key = shard_key(&f.filename).to_lowercase();
        let entry = groups.entry(key).or_insert_with(|| (det.name.clone(), Vec::new()));
        // If a shard group mixes quant names (shouldn't happen), keep first.
        entry.1.push(qf);
    }

    let mut quants: Vec<QuantInfo> = groups
        .into_iter()
        .map(|(_, (name, mut files))| {
            files.sort_by(|a, b| a.filename.cmp(&b.filename));
            let total = files.iter().map(|f| f.size_bytes).sum();
            QuantInfo { name, total_bytes: total, files, recommended: false, sha256: None, companion_bytes: 0, compatibility: None }
        })
        .collect();
    // Sort: recognized quants first (by quality rank desc), unknown last.
    quants.sort_by(|a, b| quant_rank(&b.name).cmp(&quant_rank(&a.name)));
    (quants, mmproj, drafts, others)
}

/// Higher = better quality tier. Used only for display ordering.
pub fn quant_rank(name: &str) -> u8 {
    // K-XL variants sit slightly above their K counterpart.
    if let Some(base) = name.strip_suffix("_K_XL") {
        return quant_rank(base).saturating_add(2);
    }
    // Ternary quants (TQ/PQ) map onto the IQ quality tiers.
    if name.starts_with("TQ") || name.starts_with("PQ") {
        let d = name[2..].chars().next().and_then(|c| c.to_digit(10)).unwrap_or(2);
        return match d { 1 => 15, 2 => 20, 3 => 30, 4 => 45, _ => 20 };
    }
    // Exotic single-digit quants like "Q1_0" (prism-ml binary weights).
    let exotic = name.len() == 4
        && name.starts_with('Q')
        && name.as_bytes()[1].is_ascii_digit()
        && name.as_bytes()[2] == b'_'
        && name.as_bytes()[3].is_ascii_digit();
    match name {
        "BF16" | "F32" | "F16" => 90,
        "FP8" => 75,
        "Q8_0" => 80,
        "Q6_K" => 70,
        "MXFP4" => 65,
        "NVFP4" => 55,
        "Q5_K_M" | "Q5_K_S" | "Q5_K" | "Q5_1" | "Q5_0" => 60,
        "Q4_K_M" | "Q4_K_S" | "Q4_K" | "Q4_1" | "Q4_0" => 50,
        "Q3_K_L" | "Q3_K_M" | "Q3_K_S" | "Q3_K" => 35,
        "Q2_K" | "Q2_K_S" => 20,
        n if n.starts_with("IQ4") => 45,
        n if n.starts_with("IQ3") => 35,
        n if n.starts_with("IQ2") => 20,
        n if n.starts_with("IQ1") => 10,
        n if n.starts_with("IQ") => 30,
        _ if exotic => match name.as_bytes()[1] {
            b'1' => 10, b'2' => 20, b'3' => 35, b'4' => 50,
            b'5' => 60, b'6' => 70, b'8' => 80, _ => 10,
        },
        _ => 0,
    }
}

pub fn hf_resolve_url(repo_id: &str, revision: &str, filename: &str) -> String {
    let enc = filename
        .split('/')
        .map(|seg| urlencoding::encode(seg).into_owned())
        .collect::<Vec<_>>()
        .join("/");
    crate::marketplace::huggingface::resolve_hf_url(
        &format!("https://huggingface.co/{}/resolve/{}/{}?download=true", repo_id, revision, enc),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_common_quants() {
        assert_eq!(detect_quant("model-Q4_K_M.gguf").name, "Q4_K_M");
        assert_eq!(detect_quant("model.Q6_K.gguf").name, "Q6_K");
        assert_eq!(detect_quant("Foo.IQ4_XS.gguf").name, "IQ4_XS");
        assert_eq!(detect_quant("model-f16.gguf").name, "F16");
        assert_eq!(detect_quant("weird.gguf").name, "unknown");
        assert!(!detect_quant("weird.gguf").recognized);
    }

    #[test]
    fn prefers_specific_variant() {
        // Q4_K_M must win over Q4_K / Q4_0
        assert_eq!(detect_quant("m-Q4_K_M-00001-of-00002.gguf").name, "Q4_K_M");
        assert_eq!(detect_quant("m-Q3_K_S.gguf").name, "Q3_K_S");
    }

    #[test]
    fn shard_key_preserves_quant_digits() {
        // Digits inside quant/model names must survive — only real
        // "-NNNNN-of-NNNNN" shard markers are stripped.
        assert_eq!(shard_key("gpt-oss-20b-Q4_K_M.gguf"), "gpt-oss-20b-Q4_K_M.gguf");
        assert_eq!(shard_key("gpt-oss-20b-UD-Q6_K_XL.gguf"), "gpt-oss-20b-UD-Q6_K_XL.gguf");
        assert_eq!(
            shard_key("m-Q4_K_M-00001-of-00002.gguf"),
            shard_key("m-Q4_K_M-00002-of-00002.gguf")
        );
        assert_eq!(shard_key("m-Q4_K_M-00001-of-00002.gguf"), "m-Q4_K_M.gguf");
    }

    #[test]
    fn distinct_quants_stay_separate() {
        let files = vec![
            RawRepoFile { filename: "gpt-oss-20b-Q3_K_M.gguf".into(), size_bytes: 100 },
            RawRepoFile { filename: "gpt-oss-20b-Q4_K_M.gguf".into(), size_bytes: 110 },
            RawRepoFile { filename: "gpt-oss-20b-Q5_K_M.gguf".into(), size_bytes: 120 },
            RawRepoFile { filename: "gpt-oss-20b-Q4_0.gguf".into(), size_bytes: 105 },
            RawRepoFile { filename: "gpt-oss-20b-Q8_0.gguf".into(), size_bytes: 130 },
            RawRepoFile { filename: "gpt-oss-20b-UD-Q4_K_XL.gguf".into(), size_bytes: 115 },
            RawRepoFile { filename: "gpt-oss-20b-UD-Q6_K_XL.gguf".into(), size_bytes: 125 },
        ];
        let (quants, _, _, _) = group_gguf_files(&files, "a/b", "main");
        assert_eq!(quants.len(), 7, "each GGUF file is its own quant: {:?}",
            quants.iter().map(|q| &q.name).collect::<Vec<_>>());
    }

    #[test]
    fn groups_shards() {
        let files = vec![
            RawRepoFile { filename: "m-Q4_K_M-00001-of-00002.gguf".into(), size_bytes: 100 },
            RawRepoFile { filename: "m-Q4_K_M-00002-of-00002.gguf".into(), size_bytes: 50 },
            RawRepoFile { filename: "m-Q5_K_M.gguf".into(), size_bytes: 200 },
        ];
        let (quants, mmproj, drafts, others) = group_gguf_files(&files, "a/b", "main");
        assert_eq!(quants.len(), 2);
        assert!(mmproj.is_empty());
        assert!(drafts.is_empty());
        assert!(others.is_empty());
        let q4 = quants.iter().find(|q| q.name == "Q4_K_M").unwrap();
        assert_eq!(q4.files.len(), 2);
        assert_eq!(q4.total_bytes, 150);
        assert!(q4.files.iter().all(|f| f.is_shard));
    }

    #[test]
    fn excludes_draft_models() {
        let files = vec![
            RawRepoFile { filename: "Qwen3-8B-BF16.gguf".into(), size_bytes: 100 },
            RawRepoFile { filename: "dflash-Qwen3-8B-BF16.gguf".into(), size_bytes: 20 },
            RawRepoFile { filename: "dspark-Qwen3-8B-Q8_0.gguf".into(), size_bytes: 10 },
            RawRepoFile { filename: "Qwen3-8B-Q8_0.gguf".into(), size_bytes: 50 },
        ];
        let (quants, _, drafts, others) = group_gguf_files(&files, "a/b", "main");
        assert_eq!(quants.len(), 2);
        let names: Vec<&str> = quants.iter().flat_map(|q| q.files.iter().map(|f| f.filename.as_str())).collect();
        assert!(names.contains(&"Qwen3-8B-BF16.gguf"));
        assert!(names.contains(&"Qwen3-8B-Q8_0.gguf"));
        assert_eq!(drafts.len(), 2);
        assert!(drafts.iter().all(|f| f.is_draft));
        assert!(others.is_empty());
    }

    #[test]
    fn separates_mmproj() {
        let files = vec![
            RawRepoFile { filename: "model.gguf".into(), size_bytes: 10 },
            RawRepoFile { filename: "mmproj-F16.gguf".into(), size_bytes: 5 },
        ];
        let (quants, mmproj, _, _) = group_gguf_files(&files, "a/b", "main");
        assert_eq!(quants.len(), 1);
        assert_eq!(mmproj.len(), 1);
        assert_eq!(mmproj[0].filename, "mmproj-F16.gguf");
    }
}
