//! Prepare the provider before imports or the first local server open.
use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
};

use anyhow::{bail, Context, Result};
use serde::Deserialize;

use crate::{
    adapter, configuration,
    model::{Plan, ToolName},
};

#[derive(Default, Deserialize)]
#[serde(default)]
struct Settings {
    embedding: Embedding,
    search: Search,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Embedding {
    auto_embed: Option<bool>,
    model_path: Option<PathBuf>,
    tokenizer_path: Option<PathBuf>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Search {
    mode: Option<String>,
    keyword: Option<bool>,
    hybrid: Option<bool>,
}

// Match Quipu's strict startup loader. A project file replaces the whole
// user config, even when it contains no Quipu section.
fn settings() -> Result<Settings> {
    #[derive(Default, Deserialize)]
    #[serde(default)]
    struct File {
        quipu: Settings,
    }
    let local = Path::new(".bobbin/config.toml");
    let path = if local.try_exists()? {
        local.to_owned()
    } else {
        configuration::default_path()?
    };
    let body = fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))?;
    toml::from_str::<File>(&body).map(|f| f.quipu).map_err(|_| {
        anyhow::anyhow!(
            "invalid Quipu search or embedding settings in {}",
            path.display()
        )
    })
}

#[derive(Deserialize)]
struct Readiness {
    semantic_provider_ready: bool,
    keyword_ready: bool,
    configured_mode: String,
}

pub(crate) fn prepare(plan: &Plan, skip_install: bool) -> Result<()> {
    let Some(stack) = &plan.stack_config else {
        return Ok(());
    };
    if !plan.tools.contains(&ToolName::Quipu) || plan.external_quipu || plan.requires_remote_quipu()
    {
        return Ok(());
    }
    let Settings { embedding, search } = settings()?;
    let mode = search.mode.as_deref().unwrap_or("auto");
    if embedding.auto_embed == Some(false) || mode == "keyword" {
        println!("quipu search: keeping explicit auto_embed=false or keyword mode");
        return Ok(());
    }
    let custom = match (embedding.model_path, embedding.tokenizer_path) {
        (Some(model), Some(tokenizer)) => {
            for path in [model, tokenizer] {
                if !path.is_file() {
                    bail!("missing Quipu embedding file: {}", path.display());
                }
            }
            true
        }
        (None, None) => false,
        _ => bail!("set both model_path and tokenizer_path in [quipu.embedding]"),
    };
    if !custom {
        if plan.embedding_model.is_some() {
            eprintln!("quipu search: artifacts only; set both model_path and tokenizer_path in [quipu.embedding] to activate your custom model");
            return Ok(());
        }
        if !stack.quipu.install_default_model || skip_install {
            eprintln!("quipu search: default model setup skipped; for semantic search enable stack_config.quipu.install_default_model and rerun without --skip-install");
            return Ok(());
        }
    }
    let client = adapter::selected_quipu_client()?;
    // Native install verifies the versioned cache on repeat runs. It can
    // also backfill an existing DB, so always pass a private, absent path.
    let scratch = tempfile::tempdir()?;
    let db = scratch.path().join("search.db");
    let run = |cmd: &str, sub: &str| {
        adapter::checked(
            &client,
            [
                OsStr::new(cmd),
                OsStr::new(sub),
                OsStr::new("--db"),
                db.as_os_str(),
            ],
            None,
        )
    };
    if !custom {
        run("model", "install").context("quipu model install failed; check the full Quipu build, network and writable model cache")?;
    }
    let output = run("doctor", "search")
        .context("quipu doctor search failed; check the ONNX runtime, model and tokenizer")?;
    let status: Readiness = serde_json::from_slice(&output.stdout).context(
        "expected search readiness JSON from quipu doctor search; use a current full build",
    )?;
    if !status.semantic_provider_ready {
        bail!("Quipu semantic provider unavailable; check the full build, ONNX runtime, model and tokenizer");
    }
    if status.configured_mode != mode {
        bail!(
            "Quipu loaded search mode {}, expected {mode}",
            status.configured_mode
        );
    }
    if matches!(mode, "auto" | "hybrid")
        && search.keyword != Some(false)
        && search.hybrid != Some(false)
    {
        if !status.keyword_ready {
            bail!("Quipu keyword index unavailable on a fresh store; hybrid search requires SQLite FTS5");
        }
        println!("quipu search: semantic provider and keyword index ready for hybrid search on new stores");
    } else {
        println!("quipu search: semantic provider ready; preserving search overrides");
    }
    Ok(())
}
