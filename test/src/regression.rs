//! Translation and language detection quality regression runner.
//!
//! Evaluates test cases from `test/cases/regression.yml`, tracking source language
//! (`lang`), detected language (`detected`), input (`input`), and common target
//! language multi-lingual output mappings (`output`). Re-translates cases and updates
//! the corpus in place so differences can be inspected via `git diff`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Once;

use serde::{Deserialize, Serialize};

use mtranserver_lib::config::{self, Config};
use mtranserver_lib::{engine, models, service, utils};

static SERVICE_INIT: Once = Once::new();

/// Defined common target languages for regression translation.
pub const COMMON_LANGUAGES: &[&str] = &[
    "zh-Hans", "zh-Hant", "en", "ja", "ko", "de", "fr", "es", "ru",
];

/// A single translation regression test case.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestCase {
    pub lang: String,
    #[serde(default, alias = "detected_language", alias = "detected_lang")]
    pub detected: String,
    pub input: String,
    #[serde(default)]
    pub output: BTreeMap<String, String>,
}

/// Returns the default path to corpus: `test/cases/regression.yml`.
pub fn default_corpus_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("cases")
        .join("regression.yml")
}

/// Loads regression test cases from a YAML file.
pub fn load_cases(path: impl AsRef<Path>) -> Result<Vec<TestCase>, String> {
    let path = path.as_ref();
    let content = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read regression cases from {:?}: {}", path, e))?;
    serde_yaml::from_str(&content)
        .map_err(|e| format!("Failed to parse regression cases YAML {:?}: {}", path, e))
}

/// Saves regression test cases to a YAML file.
pub fn save_cases(path: impl AsRef<Path>, cases: &[TestCase]) -> Result<(), String> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create directory {:?}: {}", parent, e))?;
        }
    }
    let yaml = serde_yaml::to_string(cases)
        .map_err(|e| format!("Failed to serialize regression cases: {}", e))?;
    let tmp_path = match path.file_name() {
        Some(name) => path.with_file_name(format!("{}.tmp.{}", name.to_string_lossy(), std::process::id())),
        None => path.with_extension("yml.tmp"),
    };
    fs::write(&tmp_path, yaml.as_bytes())
        .map_err(|e| format!("Failed to write regression cases to {:?}: {}", tmp_path, e))?;
    fs::rename(&tmp_path, path)
        .map_err(|e| format!("Failed to replace regression cases at {:?}: {}", path, e))
}

/// Sets up global service configuration for testing.
pub fn setup_test_service() {
    SERVICE_INIT.call_once(|| {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let root_dir = if manifest_dir.ends_with("test") {
            manifest_dir.parent().unwrap().to_path_buf()
        } else {
            manifest_dir
        };

        let data_dir = root_dir.join("data");
        let model_dir = data_dir.join("models");
        let log_dir = data_dir.join("logs");

        let cfg = Config {
            log_level: "error".into(),
            config_dir: data_dir.clone(),
            model_dir,
            host: "127.0.0.1".into(),
            port: "8080".into(),
            enable_web_ui: false,
            enable_offline_mode: true,
            worker_idle_timeout: 3600,
            api_token: "".into(),
            log_dir,
            log_to_file: false,
            log_requests: false,
            max_sentence_length: 1024,
            max_request_body_size: 10 * 1024 * 1024,
            max_batch_size: 100,
            check_model_update: false,
            model_update_interval_secs: 0,
            cache_size: 2000,
            keep_models: vec![],
            keep_top_n: 0,
            max_loaded_models: 0,
            max_threads: 0,
            max_concurrency: 0,
            max_concurrency_per_ip: 0,
            trust_proxy: false,
            log_retention_days: 7,
            preprocess_symbols: false,
            parse_markup: true,
            profile: false,
            bench_qps_input_length: 128,
        };

        config::set_for_testing(cfg);
        service::init();
        utils::cache::init();
        engine::rules::init_rules_from_config();
    });
}

/// Initializes models and service environment.
pub async fn init_test_environment() -> Result<(), String> {
    setup_test_service();
    models::init_records().await.map_err(|e| e.to_string())
}

/// Detects source language for a regression test case.
pub async fn detect_case_language(input: &str) -> String {
    setup_test_service();
    service::detector::detect_language(input).await
}

/// Translates text using the real Marian translation service with automatic language detection,
/// returning both translated text and detected source language.
pub async fn translate_case_with_detected(
    target: &str,
    input: &str,
) -> Result<(String, String), String> {
    service::translate_with_pivot_detected("auto", target, input)
        .await
        .map_err(|e| format!("Translation failed: {:?}", e))
}

/// Translates text using the real Marian translation service with automatic language detection.
pub async fn translate_case(target: &str, input: &str) -> Result<String, String> {
    let (output, _) = translate_case_with_detected(target, input).await?;
    Ok(output)
}

/// Deterministic mock translation for lightweight CI and unit testing without local models.
pub fn mock_translate_case(target: &str, input: &str) -> String {
    format!("[{}:{}]", target, input.trim())
}

/// Configuration options for updating regression test cases.
#[derive(Debug, Clone)]
pub struct UpdateOptions {
    /// Run with deterministic mock translation rather than real Marian models.
    pub use_mock: bool,
    /// Filter test cases by source language (e.g. "fr", "en", "zh-Hans").
    pub lang: Option<String>,
    /// Maximum number of matching test cases to process.
    pub limit: Option<usize>,
    /// Number of matching test cases to skip before processing.
    pub offset: Option<usize>,
    /// Interval of processed cases after which to save progress to disk.
    /// Default is 20.
    pub save_interval: usize,
}

impl Default for UpdateOptions {
    fn default() -> Self {
        Self {
            use_mock: false,
            lang: None,
            limit: None,
            offset: None,
            save_interval: 20,
        }
    }
}

/// Re-translates matching cases in `path` according to `options` and updates
/// `detected` and `output` fields in place, saving progress periodically.
///
/// Returns the number of test cases processed.
pub async fn update_cases_file_with_options(
    path: impl AsRef<Path>,
    options: UpdateOptions,
) -> Result<usize, String> {
    let path = path.as_ref();
    let mut cases = load_cases(path)?;
    let total_cases = cases.len();

    let matching_indices: Vec<usize> = cases
        .iter()
        .enumerate()
        .filter(|(_, c)| {
            options
                .lang
                .as_deref()
                .is_none_or(|l| c.lang.eq_ignore_ascii_case(l.trim()))
        })
        .map(|(i, _)| i)
        .collect();

    let offset = options.offset.unwrap_or(0);
    let target_indices: Vec<usize> = if offset >= matching_indices.len() {
        Vec::new()
    } else {
        let after_offset = &matching_indices[offset..];
        match options.limit {
            Some(lim) => after_offset.iter().copied().take(lim).collect(),
            None => after_offset.to_vec(),
        }
    };

    let to_process = target_indices.len();
    if to_process == 0 {
        println!(
            "No test cases matched the specified criteria (total in corpus: {}).",
            total_cases
        );
        return Ok(0);
    }

    let save_interval = options.save_interval.max(1);
    let mut updated_count = 0;

    for (step, &case_idx) in target_indices.iter().enumerate() {
        let input_preview: String = {
            let flat: String = cases[case_idx]
                .input
                .chars()
                .filter(|c| *c != '\n' && *c != '\r')
                .collect();
            if flat.chars().count() > 35 {
                format!("{}...", flat.chars().take(35).collect::<String>())
            } else {
                flat
            }
        };

        println!(
            "[{}/{}] Translating case #{} [{}]: \"{}\"",
            step + 1,
            to_process,
            case_idx + 1,
            cases[case_idx].lang,
            input_preview
        );

        let detected = detect_case_language(&cases[case_idx].input).await;
        cases[case_idx].detected = detected;

        let mut outputs = BTreeMap::new();
        let input = cases[case_idx].input.clone();
        let src_lang = cases[case_idx].lang.clone();
        let detected_lang = cases[case_idx].detected.clone();

        for &target in COMMON_LANGUAGES {
            if target == src_lang || target == detected_lang {
                continue;
            }
            let translated = if options.use_mock {
                mock_translate_case(target, &input)
            } else {
                match translate_case(target, &input).await {
                    Ok(t) => t,
                    Err(e) => {
                        let _ = save_cases(path, &cases);
                        return Err(e);
                    }
                }
            };
            outputs.insert(target.to_string(), translated);
        }
        cases[case_idx].output = outputs;
        updated_count += 1;

        if (step + 1) % save_interval == 0 {
            save_cases(path, &cases)?;
            println!(
                "  --> Saved checkpoint ({}/{} processed) to {:?}",
                step + 1,
                to_process,
                path
            );
        }
    }

    save_cases(path, &cases)?;
    Ok(updated_count)
}

/// Re-translates all cases in `path` and updates `detected` and `output` fields in place.
pub async fn update_cases_file(path: impl AsRef<Path>, use_mock: bool) -> Result<usize, String> {
    update_cases_file_with_options(
        path,
        UpdateOptions {
            use_mock,
            ..Default::default()
        },
    )
    .await
}
