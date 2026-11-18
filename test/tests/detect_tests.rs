use mtranserver_lib::engine::rules::detect::{detect_dominant, detect_text_language};
use mtranserver_test::loader::load_json;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct DetectCase {
    #[serde(default)]
    lang: Option<String>,
    input: String,
    expected: String,
}

fn run_detect_cases(path: &str) {
    let cases: Vec<DetectCase> = load_json(path);
    for (idx, case) in cases.iter().enumerate() {
        let detected = detect_text_language(&case.input);
        assert_eq!(
            detected, case.expected,
            "[{}] failed at case #{} ({:?}) for input {:?}: expected {}, got {}",
            path, idx, case.lang, case.input, case.expected, detected
        );
    }
}

#[test]
fn test_detect_tier0_fast_bypass() {
    run_detect_cases("detect/fast_bypass.json");
}

#[test]
fn test_detect_tier1_and_tier2_unique_scripts() {
    run_detect_cases("detect/unique_scripts.json");
}

#[test]
fn test_detect_tier3_cjk_and_kanji() {
    run_detect_cases("detect/cjk_and_kanji.json");
}

#[test]
fn test_detect_tier4_cyrillic_and_indic() {
    run_detect_cases("detect/cyrillic_and_indic.json");
}

#[test]
fn test_detect_tier4_latin_orthography() {
    run_detect_cases("detect/latin_orthography.json");
}

#[test]
fn test_detect_tier3_core_greetings() {
    run_detect_cases("detect/greetings.json");
}

#[test]
fn test_detect_global_57_languages() {
    run_detect_cases("detect/global_57_languages.json");
}

#[test]
fn test_detect_dominant_mapping() {
    let cases: Vec<DetectCase> = load_json("detect/dominant.json");
    for (idx, case) in cases.iter().enumerate() {
        let dominant = detect_dominant(&case.input);
        assert_eq!(
            dominant, case.expected,
            "[detect/dominant.json] failed at case #{}: expected {}, got {}",
            idx, case.expected, dominant
        );
    }
}

#[test]
fn test_tier0_does_not_falsely_bypass_natural_language() {
    // Spanish: "cargo" must not be bypassed by Tier 0
    let s1 = "Este es un cargo muy importante en la empresa pública española.";
    assert_eq!(detect_text_language(s1), "es");

    // Turkish: "git" must not be bypassed by Tier 0
    let s2 = "Buradan hemen git ve bir daha asla buraya geri dönme.";
    assert_eq!(detect_text_language(s2), "tr");

    // Norwegian: "tar" must not be bypassed by Tier 0
    let s3 = "Hver morgen tar jeg bussen til skolen for å møte vennene mine i Oslo.";
    assert_eq!(detect_text_language(s3), "nb");
    // Spanish: "sudo" must not be bypassed by Tier 0
    let s4 = "Siempre sudo mucho cuando salgo a correr por la tarde en el parque.";
    assert_eq!(detect_text_language(s4), "es");

    // Danish: "let", "var" must not be bypassed by Tier 0
    let s5 = "Dette er en let opgave som alle børn i skolen kan løse uden problemer.";
    assert_eq!(detect_text_language(s5), "da");

    let s6 = "Hvor var du henne i går aftes da vi spiste aftensmad sammen?";
    assert_eq!(detect_text_language(s6), "da");

    // French: "import" must not be bypassed by Tier 0
    let s7 = "Notre entreprise est spécialisée dans l'import de vins et fromages français.";
    assert_eq!(detect_text_language(s7), "fr");

    // True CLI / Code / Greeting patterns must still be recognized by Tier 0
    assert_eq!(detect_text_language("cargo build --release"), "en");
    assert_eq!(detect_text_language("git checkout -b feature/auth"), "en");
    assert_eq!(detect_text_language("tar -czvf archive.tar.gz file.txt"), "en");
    assert_eq!(detect_text_language("sudo apt update && sudo apt upgrade"), "en");
    assert_eq!(detect_text_language("let count: usize = 42;"), "en");
    assert_eq!(detect_text_language("var active = true;"), "en");
    assert_eq!(detect_text_language("import React from 'react';"), "en");
    assert_eq!(detect_text_language("SELECT * FROM users WHERE id = 42;"), "en");
    assert_eq!(detect_text_language("Hello world!"), "en");
}
#[test]
fn test_detection_quality_improvements() {
    // 1. Chinese sentences with '铁' should not be detected as Japanese
    let zh1 = "市轨道交通指挥中心宣布三条新建地下骨干地铁线今日正式开通试运营。";
    assert_eq!(detect_text_language(zh1), "zh-Hans");
    let zh2 = "买下那辆进口跑车简直需要砸锅卖铁和倾家荡产。";
    assert_eq!(detect_text_language(zh2), "zh-Hans");

    // 2. English technical sentences should not be misclassified as French
    let en1 = "The database connection pool automatically recovers from transient network drops.";
    assert_eq!(detect_text_language(en1), "en");
    let en2 = "Static type checking prevents numerous common runtime errors during compilation.";
    assert_eq!(detect_text_language(en2), "en");

    // 3. Sentences with HTML tags / code blocks should correctly detect the natural language
    let ru1 = "Установите HTTP-заголовок <span class=\"header\">Content-Type: application/json</span>.";
    assert_eq!(detect_text_language(ru1), "ru");
    let zh3 = "<p>定义服务接口路由处理函数：<code>async fn translate_handler(Json(req): Json<Request>) -> Result<...></code></p>";
    assert_eq!(detect_text_language(zh3), "zh-Hans");
    let de1 = "Der Rückgabetyp <code>Result<T, E></code> signalisiert Erfolg oder Fehler.";
    assert_eq!(detect_text_language(de1), "de");
    let s81 = "Run `systemctl status nginx` to inspect web server health.";
    assert_eq!(detect_text_language(s81), "en");
    let de2 = "Regierungsvertreter mahnten die *dringende Notwendigkeit* digitaler Reformen an.";
    assert_eq!(detect_text_language(de2), "de");
}
