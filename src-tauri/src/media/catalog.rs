//! Verified catalog of generation engines and models.
//!
//! Everything here is explicit metadata — sizes were read from the
//! Hugging Face / GitHub APIs at pin time, requirements are conservative
//! floors, and capabilities are only declared when the model/engine
//! actually supports them. Nothing is downloaded until first use.

use super::types::*;

/// sd.cpp release pinned for the engine binaries. Assets were listed
/// from the GitHub release API; the tag embeds the commit sha so URLs
/// are immutable.
pub const SDC_PP_RELEASE_TAG: &str = "master-1352-400a530";
pub const SDC_PP_RELEASE_BASE: &str =
    "https://github.com/leejet/stable-diffusion.cpp/releases/download";

fn gh_asset(name: &str) -> String {
    format!("{}/{}/{}", SDC_PP_RELEASE_BASE, SDC_PP_RELEASE_TAG, name)
}

/// Build the sd.cpp engine spec for the current platform, or None when
/// no official binary exists (e.g. Windows ARM64).
pub fn sdcpp_engine() -> Option<EngineSpec> {
    let os = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };
    let arch = if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x64"
    };

    let mut assets = Vec::new();
    match (os, arch) {
        ("windows", "x64") => {
            for (backend, name, extra) in [
                ("vulkan", "sd-master-400a530-bin-win-vulkan-x64.zip", vec![]),
                (
                    "cuda",
                    "sd-master-400a530-bin-win-cuda12-x64.zip",
                    vec!["cudart-sd-bin-win-cu12-x64.zip".to_string()],
                ),
                ("rocm", "sd-master-400a530-bin-win-rocm-10.1.0-x64.zip", vec![]),
                ("cpu", "sd-master-400a530-bin-win-cpu-x64.zip", vec![]),
            ] {
                assets.push(EngineAsset {
                    id: format!("win-x64-{}", backend),
                    os: os.into(),
                    arch: arch.into(),
                    backend: backend.into(),
                    url: gh_asset(name),
                    binary_in_zip: "sd-server.exe".into(),
                    extra_members: extra,
                    // Exact sizes are filled at download time via HEAD when
                    // unknown; 0 means "verify completeness only".
                    size_bytes: 0,
                });
            }
        }
        ("linux", "x64") => {
            for (backend, name) in [
                ("vulkan", "sd-master-400a530-bin-Linux-Ubuntu-24.04-x86_64-vulkan.zip"),
                ("cuda", "sd-master-400a530-bin-Linux-Ubuntu-24.04-x86_64-cuda12.zip"),
                ("rocm", "sd-master-400a530-bin-Linux-Ubuntu-24.04-x86_64-rocm-10.1.0.zip"),
                ("cpu", "sd-master-400a530-bin-Linux-Ubuntu-24.04-x86_64.zip"),
            ] {
                assets.push(EngineAsset {
                    id: format!("linux-x64-{}", backend),
                    os: os.into(),
                    arch: arch.into(),
                    backend: backend.into(),
                    url: gh_asset(name),
                    binary_in_zip: "sd-server".into(),
                    extra_members: vec![],
                    size_bytes: 0,
                });
            }
        }
        ("macos", "arm64") => {
            assets.push(EngineAsset {
                id: "macos-arm64-metal".into(),
                os: os.into(),
                arch: arch.into(),
                backend: "metal".into(),
                url: gh_asset("sd-master-400a530-bin-Darwin-macOS-26.7.3-arm64.zip"),
                binary_in_zip: "sd-server".into(),
                extra_members: vec![],
                size_bytes: 0,
            });
        }
        _ => return None,
    }

    Some(EngineSpec {
        id: "sdcpp".into(),
        name: "Stable Diffusion.cpp".into(),
        kind: MediaKind::Image, // also serves video models — kind is the engine family
        release_tag: SDC_PP_RELEASE_TAG.into(),
        release_base: SDC_PP_RELEASE_BASE.into(),
        assets,
        job_api: true,
    })
}

fn hf(repo: &str, path: &str) -> String {
    format!("https://huggingface.co/{}/resolve/main/{}", repo, path)
}

/// All catalog models. `files[].rel_path` doubles as the sd-server
/// model-dir relative path AND the file id used in `model.models`
/// selections (first-root ids are the relative paths).
pub fn catalog_models() -> Vec<CatalogModel> {
    let img_ckpt = |txt2img: bool, edit: bool, reference: bool, max_refs: u32| {
        MediaCapabilities {
            text_to_image: txt2img,
            image_edit: edit,
            image_reference: reference,
            max_reference_images: max_refs,
            inpaint: false,
            text_to_video: false,
            image_to_video: false,
            min_video_frames: 0,
            max_video_frames: 0,
        }
    };

    vec![
        CatalogModel {
            id: "sd15".into(),
            name: "Stable Diffusion 1.5".into(),
            engine_id: "sdcpp".into(),
            kind: MediaKind::Image,
            recipe: Some("sd1-checkpoint".into()),
            launch_args: vec![],
            files: vec![MediaFile {
                rel_path: "checkpoints/v1-5-pruned-emaonly.safetensors".into(),
                url: hf(
                    "stable-diffusion-v1-5/stable-diffusion-v1-5",
                    "v1-5-pruned-emaonly.safetensors",
                ),
                size_bytes: 4_265_146_304,
                sha256: Some("6ce0161689b3853acaa03779ec93eafe75a02f4ced659bee03f50797806fa2fa".into()),
            }],
            total_bytes: 4_265_146_304,
            capabilities: img_ckpt(true, true, true, 1),
            est_vram_mb: 5_000,
            est_ram_mb: 7_000,
            min_vram_mb: 0, // CPU offload works, just slower
            min_ram_mb: 6_000,
            quality: QualityTier(1),
            speed: 4,
            license: "CreativeML Open RAIL-M".into(),
            description: "Fast, lightweight text-to-image and image editing. Works on modest hardware.".into(),
            defaults: ModelDefaults {
                width: 512,
                height: 512,
                steps: 20,
                cfg_scale: 7.0,
                video_frames: 0,
                fps: 0,
                size_multiple: 64,
                flow_shift: 0.0,
                frame_step: 0,
                frame_offset: 0,
            },
            max_width: 1024,
            max_height: 1024,
            max_pixels: 1_048_576,
        },
        CatalogModel {
            id: "sdxl-base".into(),
            name: "Stable Diffusion XL Base 1.0".into(),
            engine_id: "sdcpp".into(),
            kind: MediaKind::Image,
            recipe: Some("sdxl-checkpoint".into()),
            launch_args: vec![],
            files: vec![
                MediaFile {
                    rel_path: "checkpoints/sd_xl_base_1.0_0.9vae.safetensors".into(),
                    url: hf(
                        "stabilityai/stable-diffusion-xl-base-1.0",
                        "sd_xl_base_1.0_0.9vae.safetensors",
                    ),
                    size_bytes: 6_938_078_334,
                    sha256: Some("e6bb9ea85bbf7bf6478a7c6d18b71246f22e95d41bcdd80ed40aa212c33cfeff".into()),
                },
                MediaFile {
                    // fp16 VAE fix — the recipe's optional `vae` slot.
                    rel_path: "vae/sdxl_vae.safetensors".into(),
                    url: hf(
                        "madebyollin/sdxl-vae-fp16-fix",
                        "sdxl_vae.safetensors",
                    ),
                    size_bytes: 334_641_162,
                    sha256: Some("235745af8d86bf4a4c1b5b4f529868b37019a10f7c0b2e79ad0abca3a22bc6e1".into()),
                },
            ],
            total_bytes: 7_272_719_496,
            capabilities: img_ckpt(true, true, true, 1),
            est_vram_mb: 10_500,
            est_ram_mb: 12_000,
            min_vram_mb: 0,
            min_ram_mb: 10_000,
            quality: QualityTier(2),
            speed: 2,
            license: "CreativeML Open RAIL++-M".into(),
            description: "Higher quality images at 1024px. Best on GPUs with 12 GB+ VRAM.".into(),
            defaults: ModelDefaults {
                width: 1024,
                height: 1024,
                steps: 30,
                cfg_scale: 5.0,
                video_frames: 0,
                fps: 0,
                size_multiple: 64,
                flow_shift: 0.0,
                frame_step: 0,
                frame_offset: 0,
            },
            max_width: 1536,
            max_height: 1536,
            max_pixels: 1_500_000,
        },
        CatalogModel {
            id: "wan21-t2v-1.3b".into(),
            name: "Wan 2.1 T2V 1.3B".into(),
            engine_id: "sdcpp".into(),
            kind: MediaKind::Video,
            recipe: Some("wan21-t2v".into()),
            launch_args: vec![],
            files: vec![
                MediaFile {
                    rel_path: "diffusion_models/wan2.1_t2v_1.3B_fp16.safetensors".into(),
                    url: hf(
                        "Comfy-Org/Wan-2.1",
                        "split_files/diffusion_models/wan2.1_t2v_1.3B_fp16.safetensors",
                    ),
                    size_bytes: 2_838_303_560,
                    sha256: Some("be531024cd9018cb5b48c40cfbb6a6191645b1c792eb8bf4f8c1c6e10f924dc5".into()),
                },
                MediaFile {
                    rel_path: "text_encoders/umt5_xxl_fp8_e4m3fn_scaled.safetensors".into(),
                    url: hf(
                        "Comfy-Org/Wan-2.1",
                        "split_files/text_encoders/umt5_xxl_fp8_e4m3fn_scaled.safetensors",
                    ),
                    size_bytes: 6_735_906_897,
                    sha256: Some("c3355d30191f1f066b26d93fba017ae9809dce6c627dda5f6a66eaa651204f68".into()),
                },
                MediaFile {
                    rel_path: "vae/wan_2.1_vae.safetensors".into(),
                    url: hf(
                        "Comfy-Org/Wan-2.1",
                        "split_files/vae/wan_2.1_vae.safetensors",
                    ),
                    size_bytes: 253_815_318,
                    sha256: Some("2fc39d31359a4b0a64f55876d8ff7fa8d780956ae2cb13463b0223e15148976b".into()),
                },
            ],
            total_bytes: 9_828_025_775,
            capabilities: MediaCapabilities {
                text_to_image: false,
                image_edit: false,
                image_reference: false,
                max_reference_images: 0,
                inpaint: false,
                text_to_video: true,
                // Wan2.1 T2V is text-only; I2V needs the 14B i2v checkpoint.
                image_to_video: false,
                min_video_frames: 17,
                max_video_frames: 121,
            },
            est_vram_mb: 14_000,
            est_ram_mb: 12_000,
            min_vram_mb: 0,
            // Weights stream from disk / live mostly in VRAM — the live
            // preflight still gates on free RAM after the chat-model yield.
            min_ram_mb: 10_000,
            quality: QualityTier(1),
            speed: 1,
            license: "Apache-2.0".into(),
            description: "Local text-to-video at native 720p. ~10 GB download; lightest video model in the catalog.".into(),
            // Recipe defaults (wan21-t2v): 1280x720, cfg 5, euler, 20 steps,
            // flow_shift 5, size_multiple 16.
            defaults: ModelDefaults {
                width: 1280,
                height: 720,
                steps: 20,
                cfg_scale: 5.0,
                video_frames: 33,
                fps: 16,
                size_multiple: 16,
                flow_shift: 5.0,
                frame_step: 4,
                frame_offset: 1,
            },
            max_width: 1280,
            max_height: 1280,
            max_pixels: 921_600,
        },
        CatalogModel {
            id: "z-image-turbo".into(),
            name: "Z-Image Turbo".into(),
            engine_id: "sdcpp".into(),
            kind: MediaKind::Image,
            recipe: Some("z-image-turbo".into()),
            launch_args: vec![],
            files: vec![
                MediaFile {
                    // Q8_0 GGUF from the sd.cpp author's repo — the docs'
                    // recommended low-VRAM path (safetensors bf16 is ~2x).
                    rel_path: "diffusion_models/z_image_turbo-Q8_0.gguf".into(),
                    url: hf(
                        "leejet/Z-Image-Turbo-GGUF",
                        "z_image_turbo-Q8_0.gguf",
                    ),
                    size_bytes: 6_577_440_704,
                    sha256: Some("df1c5baa86d1398c979495a6072dbcee79444fdb884a2445582ba0769c44e9a1".into()),
                },
                MediaFile {
                    // Qwen3-4B text encoder — byte-identical file shared
                    // with flux2-klein-4b (same rel_path → downloaded once).
                    rel_path: "text_encoders/qwen_3_4b.safetensors".into(),
                    url: hf(
                        "Comfy-Org/Z-Image-Turbo",
                        "split_files/text_encoders/qwen_3_4b.safetensors",
                    ),
                    size_bytes: 8_044_982_048,
                    sha256: Some("6c671498573ac2f7a5501502ccce8d2b08ea6ca2f661c458e708f36b36edfc5a".into()),
                },
                MediaFile {
                    rel_path: "vae/ae.safetensors".into(),
                    url: hf(
                        "Comfy-Org/Z-Image-Turbo",
                        "split_files/vae/ae.safetensors",
                    ),
                    size_bytes: 335_304_388,
                    sha256: Some("afc8e28272cd15db3919bacdb6918ce9c1ed22e96cb12c4d5ed0fba823529e38".into()),
                },
            ],
            total_bytes: 14_957_727_140,
            capabilities: img_ckpt(true, false, false, 0),
            est_vram_mb: 12_000,
            est_ram_mb: 16_000,
            min_vram_mb: 0,
            min_ram_mb: 10_000,
            quality: QualityTier(2),
            speed: 4,
            license: "Apache-2.0".into(),
            description: "9-step turbo image model with strong photorealism. ~15 GB download; official demo runs up to 2048px.".into(),
            defaults: ModelDefaults {
                width: 1024,
                height: 1024,
                steps: 9,
                cfg_scale: 1.0,
                video_frames: 0,
                fps: 0,
                size_multiple: 16,
                flow_shift: 0.0,
                frame_step: 0,
                frame_offset: 0,
            },
            max_width: 2048,
            max_height: 2048,
            max_pixels: 4_194_304,
        },
        CatalogModel {
            id: "flux2-klein-4b".into(),
            name: "FLUX.2 Klein 4B".into(),
            engine_id: "sdcpp".into(),
            kind: MediaKind::Image,
            recipe: Some("flux2-klein-4b".into()),
            launch_args: vec![],
            files: vec![
                MediaFile {
                    // Q8_0 GGUF (sd.cpp author's repo); BFL cites ~13 GB VRAM.
                    rel_path: "diffusion_models/flux-2-klein-4b-Q8_0.gguf".into(),
                    url: hf(
                        "leejet/FLUX.2-klein-4B-GGUF",
                        "flux-2-klein-4b-Q8_0.gguf",
                    ),
                    size_bytes: 4_300_629_440,
                    sha256: Some("0bba6951258ec8f92d51114a8fa13e66828297bfff58a738f52729b3ef66fa28".into()),
                },
                MediaFile {
                    // Same Qwen3-4B encoder as z-image-turbo — shared file.
                    rel_path: "text_encoders/qwen_3_4b.safetensors".into(),
                    url: hf(
                        "Comfy-Org/Flux-2-Klein-4B",
                        "split_files/text_encoders/qwen_3_4b.safetensors",
                    ),
                    size_bytes: 8_044_982_048,
                    sha256: Some("6c671498573ac2f7a5501502ccce8d2b08ea6ca2f661c458e708f36b36edfc5a".into()),
                },
                MediaFile {
                    rel_path: "vae/flux2-vae.safetensors".into(),
                    url: hf(
                        "Comfy-Org/Flux-2-Klein-4B",
                        "split_files/vae/flux2-vae.safetensors",
                    ),
                    size_bytes: 336_211_292,
                    sha256: Some("868fe7b343cc8f3a19dbcfcafbc3d5f888802be3f89bd81b65b3621a066ce8f3".into()),
                },
            ],
            total_bytes: 12_681_822_780,
            // No img2img on this recipe — references go through `ref_images`.
            capabilities: img_ckpt(true, false, true, 4),
            est_vram_mb: 12_000,
            est_ram_mb: 14_000,
            min_vram_mb: 0,
            min_ram_mb: 8_000,
            quality: QualityTier(2),
            speed: 5,
            license: "Apache-2.0".into(),
            description: "4B distilled model: 4-step generation with multi-reference editing (~13 GB VRAM per BFL). Shares its text encoder with Z-Image Turbo.".into(),
            defaults: ModelDefaults {
                width: 1024,
                height: 1024,
                steps: 4,
                cfg_scale: 1.0,
                video_frames: 0,
                fps: 0,
                size_multiple: 16,
                flow_shift: 0.0,
                frame_step: 0,
                frame_offset: 0,
            },
            max_width: 2048,
            max_height: 2048,
            max_pixels: 3_145_728,
        },
        CatalogModel {
            id: "wan22-ti2v-5b".into(),
            name: "Wan 2.2 TI2V 5B".into(),
            engine_id: "sdcpp".into(),
            kind: MediaKind::Video,
            recipe: Some("wan22-ti2v-5b".into()),
            launch_args: vec![],
            files: vec![
                MediaFile {
                    // Official fp16 weights from the Comfy-Org Wan-2.2
                    // repack — NOT the FastWan distill (that variant needs
                    // a 3-step LCM preset this recipe does not declare).
                    rel_path: "diffusion_models/wan2_2_ti2v_5b_fp16.safetensors".into(),
                    url: hf(
                        "Comfy-Org/Wan-2.2",
                        "split_files/diffusion_models/wan2.2_ti2v_5B_fp16.safetensors",
                    ),
                    size_bytes: 9_999_658_848,
                    sha256: Some("456f901338bd9eadbded3828b819109a9b68e8a525ca5cf8d0049a69fcfeca1e".into()),
                },
                MediaFile {
                    // Byte-identical to Wan 2.1's encoder (same sha256) —
                    // shared file, already on disk for Wan2.1 users.
                    rel_path: "text_encoders/umt5_xxl_fp8_e4m3fn_scaled.safetensors".into(),
                    url: hf(
                        "Comfy-Org/Wan-2.2",
                        "split_files/text_encoders/umt5_xxl_fp8_e4m3fn_scaled.safetensors",
                    ),
                    size_bytes: 6_735_906_897,
                    sha256: Some("c3355d30191f1f066b26d93fba017ae9809dce6c627dda5f6a66eaa651204f68".into()),
                },
                MediaFile {
                    rel_path: "vae/wan2_2_vae.safetensors".into(),
                    url: hf(
                        "Comfy-Org/Wan-2.2",
                        "split_files/vae/wan2.2_vae.safetensors",
                    ),
                    size_bytes: 1_409_400_960,
                    sha256: Some("e40321bd36b9709991dae2530eb4ac303dd168276980d3e9bc4b6e2b75fed156".into()),
                },
            ],
            total_bytes: 18_144_966_705,
            capabilities: MediaCapabilities {
                text_to_image: false,
                image_edit: false,
                image_reference: false,
                max_reference_images: 0,
                inpaint: false,
                text_to_video: true,
                // TI2V conditions on a start frame (official i2v example).
                image_to_video: true,
                min_video_frames: 9,
                max_video_frames: 121,
            },
            est_vram_mb: 14_000,
            est_ram_mb: 14_000,
            min_vram_mb: 0,
            min_ram_mb: 12_000,
            quality: QualityTier(2),
            speed: 1,
            license: "Apache-2.0".into(),
            description: "Wan 2.2 TI2V 5B — text AND image-to-video at native 720p (1280×704). ~18 GB; shares UMT5-XXL with Wan 2.1.".into(),
            // Recipe defaults (wan22-ti2v-5b): 1280x704, cfg 5, euler,
            // 20 steps, flow_shift 5, size_multiple 32.
            defaults: ModelDefaults {
                width: 1280,
                height: 704,
                steps: 20,
                cfg_scale: 5.0,
                video_frames: 33,
                fps: 16,
                size_multiple: 32,
                flow_shift: 5.0,
                frame_step: 4,
                frame_offset: 1,
            },
            max_width: 1280,
            max_height: 1280,
            max_pixels: 901_120,
        },
        CatalogModel {
            id: "qwen-image".into(),
            name: "Qwen-Image".into(),
            engine_id: "sdcpp".into(),
            kind: MediaKind::Image,
            recipe: Some("qwen-image".into()),
            launch_args: vec![],
            files: vec![
                MediaFile {
                    // Q4_K_M GGUF — Alibaba's flagship open image model.
                    rel_path: "diffusion_models/Qwen_Image-Q4_K_M.gguf".into(),
                    url: hf(
                        "QuantStack/Qwen-Image-GGUF",
                        "Qwen_Image-Q4_K_M.gguf",
                    ),
                    size_bytes: 13_065_746_976,
                    sha256: Some("645473886d7dbb0103f84c563c798f7b0867293d919752d4d6be6a432b0bc988".into()),
                },
                MediaFile {
                    // Qwen2.5-VL-7B GGUF encoder — shared with
                    // qwen-image-edit-2511 (same rel_path → one download).
                    rel_path: "text_encoders/Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".into(),
                    url: hf(
                        "mradermacher/Qwen2.5-VL-7B-Instruct-GGUF",
                        "Qwen2.5-VL-7B-Instruct.Q4_K_M.gguf",
                    ),
                    size_bytes: 4_683_072_512,
                    sha256: Some("0f00a930ba3108b6861ddadf74d8ebbd82e257c63eba728e62c3e8970f5eed94".into()),
                },
                MediaFile {
                    // Qwen-Image VAE — shared with qwen-image-edit-2511.
                    rel_path: "vae/qwen_image_vae.safetensors".into(),
                    url: hf(
                        "Comfy-Org/Qwen-Image",
                        "split_files/vae/qwen_image_vae.safetensors",
                    ),
                    size_bytes: 253_806_246,
                    sha256: Some("a70580f0213e67967ee9c95f05bb400e8fb08307e017a924bf3441223e023d1f".into()),
                },
            ],
            total_bytes: 18_002_625_734,
            capabilities: img_ckpt(true, false, false, 0),
            est_vram_mb: 20_000,
            est_ram_mb: 22_000,
            min_vram_mb: 0,
            min_ram_mb: 16_000,
            quality: QualityTier(3),
            speed: 1,
            license: "Apache-2.0".into(),
            description: "Alibaba Qwen-Image — top-tier open text-to-image with strong text rendering. ~18 GB; shares encoder+VAE with Qwen-Image-Edit.".into(),
            // Recipe defaults (qwen-image): 1024x1024, euler, 20 steps,
            // cfg 4, flow_shift 3.
            defaults: ModelDefaults {
                width: 1024,
                height: 1024,
                steps: 20,
                cfg_scale: 4.0,
                video_frames: 0,
                fps: 0,
                size_multiple: 16,
                flow_shift: 3.0,
                frame_step: 0,
                frame_offset: 0,
            },
            max_width: 2048,
            max_height: 2048,
            max_pixels: 4_194_304,
        },
        CatalogModel {
            id: "qwen-image-edit-2511".into(),
            name: "Qwen-Image-Edit 2511".into(),
            engine_id: "sdcpp".into(),
            kind: MediaKind::Image,
            recipe: Some("qwen-image-edit-2511".into()),
            launch_args: vec![],
            files: vec![
                MediaFile {
                    // unsloth GGUF — the most-downloaded Qwen-Image-Edit quant.
                    rel_path: "diffusion_models/qwen-image-edit-2511-Q4_K_M.gguf".into(),
                    url: hf(
                        "unsloth/Qwen-Image-Edit-2511-GGUF",
                        "qwen-image-edit-2511-Q4_K_M.gguf",
                    ),
                    size_bytes: 12_842_830_432,
                    sha256: Some("07951f61941a81e236cbd4a9b6f250d49626b3ba518f260135bf2e01a87cf1c8".into()),
                },
                MediaFile {
                    // Same encoder as qwen-image — shared file.
                    rel_path: "text_encoders/Qwen2.5-VL-7B-Instruct-Q4_K_M.gguf".into(),
                    url: hf(
                        "mradermacher/Qwen2.5-VL-7B-Instruct-GGUF",
                        "Qwen2.5-VL-7B-Instruct.Q4_K_M.gguf",
                    ),
                    size_bytes: 4_683_072_512,
                    sha256: Some("0f00a930ba3108b6861ddadf74d8ebbd82e257c63eba728e62c3e8970f5eed94".into()),
                },
                MediaFile {
                    // Vision projector — required by the recipe for GGUF
                    // text encoders (lets the encoder "see" ref images).
                    rel_path: "text_encoders/Qwen2.5-VL-7B-Instruct.mmproj-Q8_0.gguf".into(),
                    url: hf(
                        "mradermacher/Qwen2.5-VL-7B-Instruct-GGUF",
                        "Qwen2.5-VL-7B-Instruct.mmproj-Q8_0.gguf",
                    ),
                    size_bytes: 853_119_712,
                    sha256: Some("2185ca0adf339f96845318c7b666f5d242f86bbace5657a89cb834785d0cea57".into()),
                },
                MediaFile {
                    rel_path: "vae/qwen_image_vae.safetensors".into(),
                    url: hf(
                        "Comfy-Org/Qwen-Image",
                        "split_files/vae/qwen_image_vae.safetensors",
                    ),
                    size_bytes: 253_806_246,
                    sha256: Some("a70580f0213e67967ee9c95f05bb400e8fb08307e017a924bf3441223e023d1f".into()),
                },
            ],
            total_bytes: 18_632_828_902,
            // Edit/reference model: refs go through `ref_images`, not
            // img2img strength — image_edit stays false so img_body picks
            // the ref_images path; supports() still admits ImageEdit via
            // the image_reference fallback.
            capabilities: MediaCapabilities {
                text_to_image: true,
                image_edit: false,
                image_reference: true,
                max_reference_images: 3,
                inpaint: false,
                text_to_video: false,
                image_to_video: false,
                min_video_frames: 0,
                max_video_frames: 0,
            },
            est_vram_mb: 20_000,
            est_ram_mb: 22_000,
            min_vram_mb: 0,
            min_ram_mb: 16_000,
            quality: QualityTier(3),
            speed: 1,
            license: "Apache-2.0".into(),
            description: "Qwen-Image-Edit 2511 — instruction-based image editing with up to 3 reference images. ~19 GB; shares encoder+VAE with Qwen-Image.".into(),
            defaults: ModelDefaults {
                width: 1024,
                height: 1024,
                steps: 20,
                cfg_scale: 4.0,
                video_frames: 0,
                fps: 0,
                size_multiple: 16,
                flow_shift: 3.0,
                frame_step: 0,
                frame_offset: 0,
            },
            max_width: 2048,
            max_height: 2048,
            max_pixels: 4_194_304,
        },
        CatalogModel {
            id: "wan21-t2v-14b".into(),
            name: "Wan 2.1 T2V 14B".into(),
            engine_id: "sdcpp".into(),
            kind: MediaKind::Video,
            recipe: Some("wan21-t2v".into()),
            launch_args: vec![],
            files: vec![
                MediaFile {
                    // city96 Q4_K_M GGUF — ~10 GB vs 29 GB bf16.
                    rel_path: "diffusion_models/wan2.1-t2v-14b-Q4_K_M.gguf".into(),
                    url: hf(
                        "city96/Wan2.1-T2V-14B-gguf",
                        "wan2.1-t2v-14b-Q4_K_M.gguf",
                    ),
                    size_bytes: 10_124_581_504,
                    sha256: Some("c9a64d612831debbac77af93744d4b5196b840bf65e9f9f5b958d03fc3baddf2".into()),
                },
                MediaFile {
                    // Byte-identical UMT5-XXL shared with Wan 2.1 1.3B /
                    // Wan 2.2 TI2V — already on disk for those users.
                    rel_path: "text_encoders/umt5_xxl_fp8_e4m3fn_scaled.safetensors".into(),
                    url: hf(
                        "Comfy-Org/Wan-2.1",
                        "split_files/text_encoders/umt5_xxl_fp8_e4m3fn_scaled.safetensors",
                    ),
                    size_bytes: 6_735_906_897,
                    sha256: Some("c3355d30191f1f066b26d93fba017ae9809dce6c627dda5f6a66eaa651204f68".into()),
                },
                MediaFile {
                    rel_path: "vae/wan_2.1_vae.safetensors".into(),
                    url: hf(
                        "Comfy-Org/Wan-2.1",
                        "split_files/vae/wan_2.1_vae.safetensors",
                    ),
                    size_bytes: 253_815_318,
                    sha256: Some("2fc39d31359a4b0a64f55876d8ff7fa8d780956ae2cb13463b0223e15148976b".into()),
                },
            ],
            total_bytes: 17_114_303_719,
            capabilities: MediaCapabilities {
                text_to_image: false,
                image_edit: false,
                image_reference: false,
                max_reference_images: 0,
                inpaint: false,
                text_to_video: true,
                image_to_video: false,
                min_video_frames: 17,
                max_video_frames: 121,
            },
            est_vram_mb: 22_000,
            est_ram_mb: 20_000,
            min_vram_mb: 0,
            min_ram_mb: 16_000,
            quality: QualityTier(2),
            speed: 1,
            license: "Apache-2.0".into(),
            description: "Wan 2.1 T2V 14B Q4_K_M — much better motion/consistency than the 1.3B, same encoders (shared downloads). ~17 GB total.".into(),
            defaults: ModelDefaults {
                width: 1280,
                height: 720,
                steps: 20,
                cfg_scale: 5.0,
                video_frames: 33,
                fps: 16,
                size_multiple: 16,
                flow_shift: 5.0,
                frame_step: 4,
                frame_offset: 1,
            },
            max_width: 1280,
            max_height: 1280,
            max_pixels: 921_600,
        },
        CatalogModel {
            id: "wan21-i2v-14b-480p".into(),
            name: "Wan 2.1 I2V 14B 480p".into(),
            engine_id: "sdcpp".into(),
            kind: MediaKind::Video,
            recipe: Some("wan21-i2v".into()),
            launch_args: vec![],
            files: vec![
                MediaFile {
                    rel_path: "diffusion_models/wan2.1-i2v-14b-480p-Q4_K_M.gguf".into(),
                    url: hf(
                        "city96/Wan2.1-I2V-14B-480P-gguf",
                        "wan2.1-i2v-14b-480p-Q4_K_M.gguf",
                    ),
                    size_bytes: 11_341_184_384,
                    sha256: Some("d91f7139acadb42ea05cdf97b311e5099f714f11fbe4d90916500e2f53cbba82".into()),
                },
                MediaFile {
                    rel_path: "text_encoders/umt5_xxl_fp8_e4m3fn_scaled.safetensors".into(),
                    url: hf(
                        "Comfy-Org/Wan-2.1",
                        "split_files/text_encoders/umt5_xxl_fp8_e4m3fn_scaled.safetensors",
                    ),
                    size_bytes: 6_735_906_897,
                    sha256: Some("c3355d30191f1f066b26d93fba017ae9809dce6c627dda5f6a66eaa651204f68".into()),
                },
                MediaFile {
                    // CLIP-Vision-H — required by the Wan 2.1 I2V recipe
                    // to condition on the start frame.
                    rel_path: "clip_vision/clip_vision_h.safetensors".into(),
                    url: hf(
                        "Comfy-Org/Wan-2.1",
                        "split_files/clip_vision/clip_vision_h.safetensors",
                    ),
                    size_bytes: 1_264_219_396,
                    sha256: Some("64a7ef761bfccbadbaa3da77366aac4185a6c58fa5de5f589b42a65bcc21f161".into()),
                },
                MediaFile {
                    rel_path: "vae/wan_2.1_vae.safetensors".into(),
                    url: hf(
                        "Comfy-Org/Wan-2.1",
                        "split_files/vae/wan_2.1_vae.safetensors",
                    ),
                    size_bytes: 253_815_318,
                    sha256: Some("2fc39d31359a4b0a64f55876d8ff7fa8d780956ae2cb13463b0223e15148976b".into()),
                },
            ],
            total_bytes: 19_595_125_995,
            capabilities: MediaCapabilities {
                text_to_image: false,
                image_edit: false,
                image_reference: false,
                max_reference_images: 0,
                inpaint: false,
                // I2V checkpoint needs a start frame — no pure T2V.
                text_to_video: false,
                image_to_video: true,
                min_video_frames: 17,
                max_video_frames: 121,
            },
            est_vram_mb: 24_000,
            est_ram_mb: 22_000,
            min_vram_mb: 0,
            min_ram_mb: 16_000,
            quality: QualityTier(2),
            speed: 1,
            license: "Apache-2.0".into(),
            description: "Wan 2.1 I2V 14B 480p — animates a start image into video. First dedicated image-to-video model in the catalog. ~20 GB.".into(),
            // Recipe defaults (wan21-i2v): 832x480, cfg 5, euler, 20 steps,
            // flow_shift 3, size_multiple 16.
            defaults: ModelDefaults {
                width: 832,
                height: 480,
                steps: 20,
                cfg_scale: 5.0,
                video_frames: 33,
                fps: 16,
                size_multiple: 16,
                flow_shift: 3.0,
                frame_step: 4,
                frame_offset: 1,
            },
            max_width: 1280,
            max_height: 1280,
            max_pixels: 921_600,
        },
        CatalogModel {
            id: "minimax-h3-fl2va".into(),
            name: "MiniMax-H3 FL2VA".into(),
            engine_id: "sdcpp".into(),
            kind: MediaKind::Video,
            recipe: Some("minimax-h3-fl2va".into()),
            launch_args: vec![],
            files: vec![
                MediaFile {
                    // Pruned Q4_K_M DiT — leejet's official GGUF repo.
                    rel_path: "diffusion_models/minimax_h3_fl2va_pruned-Q4_K_M.gguf".into(),
                    url: hf(
                        "leejet/MiniMax-H3-GGUF",
                        "minimax_h3_fl2va_pruned-Q4_K_M.gguf",
                    ),
                    size_bytes: 11_420_663_904,
                    sha256: Some("dd948e08ad0ba3c71bd42f368e283dd82e790f5122a63b276e22a3e0283d0c10".into()),
                },
                MediaFile {
                    // P-H3 text encoder (Qwen3-VL-4B + bundled connector) —
                    // the compact alternative to the 32B encoder.
                    rel_path: "text_encoders/p-h3-image_text_encoder_int8_convrot.safetensors".into(),
                    url: hf(
                        "PrunaAI/P-H3-Image-Comfy",
                        "text_encoders/p-h3-image_text_encoder_int8_convrot.safetensors",
                    ),
                    size_bytes: 5_120_870_504,
                    sha256: Some("fb42c9ff0597e61729475d0b48b69b591ffe06d0b442a79dde22b14fadbe1c0f".into()),
                },
                MediaFile {
                    // Video VAE only — audio VAE is optional in the recipe
                    // and omitted here (silent video output).
                    rel_path: "vae/minimax_h3_video_vae_int8_convrot.safetensors".into(),
                    url: hf(
                        "Comfy-Org/MiniMax-H3",
                        "vae/minimax_h3_video_vae_int8_convrot.safetensors",
                    ),
                    size_bytes: 2_811_065_184,
                    sha256: Some("52a2c8c73583c86e4f41cdcce3a6ad0ea562987bc0bf3d60a0cef5f5c8e60c0e".into()),
                },
            ],
            total_bytes: 19_352_599_592,
            capabilities: MediaCapabilities {
                text_to_image: false,
                image_edit: false,
                image_reference: false,
                max_reference_images: 0,
                inpaint: false,
                text_to_video: true,
                // FL2VA conditions on a first frame (init_image feature).
                image_to_video: true,
                min_video_frames: 22,
                max_video_frames: 241,
            },
            est_vram_mb: 26_000,
            est_ram_mb: 26_000,
            min_vram_mb: 0,
            min_ram_mb: 20_000,
            quality: QualityTier(3),
            speed: 1,
            license: "Apache-2.0".into(),
            description: "MiniMax-H3 — flagship open video+audio model. This build generates silent video (audio VAE not bundled). T2V and first-frame I2V at 24fps. ~19 GB.".into(),
            // Recipe defaults (minimax-h3-fl2va): 1344x768, euler, cfg 1,
            // 56 frames @ 24fps, size_multiple 32, frame_step 17 offset 5.
            defaults: ModelDefaults {
                width: 1344,
                height: 768,
                steps: 30,
                cfg_scale: 1.0,
                video_frames: 56,
                fps: 24,
                size_multiple: 32,
                flow_shift: 0.0,
                frame_step: 17,
                frame_offset: 5,
            },
            max_width: 1920,
            max_height: 1088,
            max_pixels: 2_073_600,
        },
    ]
}

/// Find a catalog model by id.
pub fn find_model(id: &str) -> Option<CatalogModel> {
    catalog_models().into_iter().find(|m| m.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_models_have_unique_ids() {
        let models = catalog_models();
        let mut ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), models.len());
    }

    #[test]
    fn catalog_sizes_match_file_sums() {
        for m in catalog_models() {
            let sum: u64 = m.files.iter().map(|f| f.size_bytes).sum();
            assert_eq!(sum, m.total_bytes, "model {} size mismatch", m.id);
        }
    }

    #[test]
    fn image_models_declare_image_caps_only() {
        for m in catalog_models().into_iter().filter(|m| m.kind == MediaKind::Image) {
            assert!(m.capabilities.text_to_image, "{}", m.id);
            assert!(!m.capabilities.text_to_video, "{}", m.id);
        }
    }
}
