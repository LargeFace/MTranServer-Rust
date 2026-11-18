use std::path::PathBuf;
use std::process;

use clap::Parser;
use mtranserver_test::regression::{
    default_corpus_path, init_test_environment, update_cases_file_with_options, UpdateOptions,
};

/// Re-translates regression test cases and updates `test/cases/regression.yml` in place,
/// tracking both translation quality and source language detection quality.
#[derive(Parser, Debug)]
#[command(
    name = "regression",
    about = "Re-translates test cases and tracks translation and language detection quality; inspect diffs with `git diff`"
)]
struct Args {
    /// Custom path to regression cases YAML file (defaults to test/cases/regression.yml)
    #[arg(short, long)]
    corpus: Option<PathBuf>,

    /// Run with mock translation engine for fast testing without local Marian models
    #[arg(long)]
    mock: bool,

    /// Filter test cases by source language (e.g. "fr", "en", "zh-Hans")
    #[arg(long)]
    lang: Option<String>,

    /// Maximum number of test cases to process
    #[arg(long)]
    limit: Option<usize>,

    /// Number of matching test cases to skip before processing
    #[arg(long)]
    offset: Option<usize>,

    /// Interval of processed cases after which to save progress to disk (default: 20)
    #[arg(long, default_value_t = 20)]
    save_interval: usize,
}
#[tokio::main]
async fn main() {
    let args = Args::parse();
    let corpus_path = args.corpus.unwrap_or_else(default_corpus_path);

    println!("================================================================");
    println!(" MTranServer Translation & Language Detection Regression Runner ");
    println!("================================================================");
    println!("Corpus File:   {:?}", corpus_path);
    println!("Mock Mode:     {}", args.mock);
    if let Some(lang) = &args.lang {
        println!("Language:      {}", lang);
    }
    if let Some(limit) = args.limit {
        println!("Limit:         {}", limit);
    }
    if let Some(offset) = args.offset {
        println!("Offset:        {}", offset);
    }
    println!("Save Interval: {}", args.save_interval);
    println!("----------------------------------------------------------------");
    if !args.mock {
        println!("Initializing translation models and runtime...");
        if let Err(e) = init_test_environment().await {
            eprintln!("Failed to initialize test environment: {}", e);
            eprintln!(
                "Note: Ensure local Marian models exist in data/models/, or use --mock for fast CI tests."
            );
            process::exit(1);
        }
    }

    println!("Evaluating and updating {:?}...", corpus_path);
    let options = UpdateOptions {
        use_mock: args.mock,
        lang: args.lang,
        limit: args.limit,
        offset: args.offset,
        save_interval: args.save_interval,
    };
    match update_cases_file_with_options(&corpus_path, options).await {
        Ok(count) => {
            println!(
                "\n[OK] Successfully updated {} test case(s) in {:?}",
                count, corpus_path
            );
            println!(
                "Inspect translation and language detection quality differences with:\n  git diff {:?}",
                corpus_path
            );
        }
        Err(e) => {
            eprintln!("Error updating regression cases: {}", e);
            process::exit(1);
        }
    }
}
