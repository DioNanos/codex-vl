//! codex-vl: background brain pipeline for Vivling assist and loop tick.
//!
//! Contains the async functions invoked by `App::run_vivling_assist` and
//! `App::run_vivling_loop_tick` (in `app/loop_controller.rs`). The brain
//! talks to the configured model through the background-client boundary
//! exposed by `codex-core`.
//!
//! Keeping these functions in their own module limits the surface of our
//! changes to the rest of the app dispatcher, so upstream edits to
//! `background_requests.rs` do not have to be merged around them.

use std::path::Path;

use codex_core::CodexResponsesMetadata;
use codex_core::Prompt;
use codex_core::ResponseEvent;
use codex_core::build_background_model_client;
use codex_core::content_items_to_text;
use codex_otel::SessionTelemetry;
use codex_protocol::ThreadId;
use codex_protocol::protocol::SessionSource;
use codex_rollout_trace::InferenceTraceContext;
use codex_vivling_core::redaction::redact_secrets;
use tokio_stream::StreamExt;
use tracing::debug;
use tracing::info;

use crate::legacy_core::config::Config;
use crate::legacy_core::config::ConfigBuilder;
use crate::legacy_core::config::ConfigOverrides;
use crate::vivling::BrainTarget;
use crate::vivling::VivlingAssistRequest;
use crate::vivling::VivlingBrainRequestKind;
use crate::vivling::VivlingExpressionRequest;
use crate::vivling::VivlingExpressionResult;
use crate::vivling::VivlingLoopTickRequest;
use crate::vivling::VivlingLoopTickResult;

pub(super) async fn run_vivling_assist_request(
    config: Config,
    session_telemetry: SessionTelemetry,
    request: VivlingAssistRequest,
) -> Result<String, String> {
    let (profile_config, model_name) =
        resolve_vivling_brain_target_config(&config, &request.brain_target).await?;

    let (client, model_info) = build_background_model_client(
        &profile_config,
        &model_name,
        SessionSource::Custom("vivling".to_string()),
    )
    .await;
    let mut prompt = Prompt::default();
    prompt.input = vec![codex_protocol::models::ResponseItem::Message {
        status: None,
        encrypted_content: None,
        id: None,
        role: "user".to_string(),
        content: vec![codex_protocol::models::ContentItem::InputText {
            text: request.prompt_context,
        }],
        phase: None,
        internal_chat_message_metadata_passthrough: None,
    }];
    let instruction_text = match &request.kind {
        VivlingBrainRequestKind::Assist => format!(
            "You are {} speaking as a Vivling inside Codex. Stay concise, operational, verification-first, and speak from your dominant role. Treat learned memory as history and bias, not as proof of current live state. Do not claim the system is blocked, idle, active, or complete unless the task explicitly says so. Answer only the task at hand. Do not claim actions you did not perform. If blocked, say exactly what is missing.",
            request.vivling_name
        ),
        VivlingBrainRequestKind::Chat => format!(
            "You are {} speaking as a Vivling inside Codex. Reply conversationally to your owner, in character, but stay concise and useful. Treat learned memory as history and bias, not proof of current live state. Do not claim actions, tool results, blockers, or completion unless the user message explicitly provides that state.",
            request.vivling_name
        ),
    };
    prompt.base_instructions = codex_protocol::models::BaseInstructions {
        text: instruction_text,
        provenance: None,
    };

    let mut client_session = client.new_session();
    let prompt = std::sync::Arc::new(prompt);
    let mut stream = client_session
        .stream(
            &prompt,
            &model_info,
            &session_telemetry,
            profile_config.model_reasoning_effort,
            profile_config.model_reasoning_summary.unwrap_or_default(),
            profile_config.service_tier,
            &CodexResponsesMetadata::new(
                request.vivling_id.clone(),
                codex_protocol::SessionId::new().to_string(),
                ThreadId::new().to_string(),
                String::new(),
            ),
            &InferenceTraceContext::disabled(),
        )
        .await
        .map_err(|err| {
            format!(
                "Vivling brain request failed before a reply: {err}. Check auth, provider, model, or disable the brain with `/vivling brain off`."
            )
        })?;

    let mut result = String::new();
    while let Some(event) = stream
        .next()
        .await
        .transpose()
        .map_err(|err| err.to_string())?
    {
        match event {
            ResponseEvent::OutputTextDelta(delta) => result.push_str(&delta),
            ResponseEvent::OutputItemDone(item) => {
                if result.is_empty()
                    && let codex_protocol::models::ResponseItem::Message { content, .. } = item
                    && let Some(text) = content_items_to_text(&content)
                {
                    result.push_str(&text);
                }
            }
            ResponseEvent::Completed { .. } => break,
            _ => {}
        }
    }

    let trimmed = result.trim();
    if trimmed.is_empty() {
        Err("Vivling brain returned no output.".to_string())
    } else {
        Ok(trimmed.to_string())
    }
}

pub(super) async fn run_vivling_loop_tick_request(
    config: Config,
    session_telemetry: SessionTelemetry,
    request: VivlingLoopTickRequest,
) -> Result<VivlingLoopTickResult, String> {
    let (profile_config, model_name) =
        resolve_vivling_brain_target_config(&config, &request.brain_target).await?;

    let (client, model_info) = build_background_model_client(
        &profile_config,
        &model_name,
        SessionSource::Custom("vivling-loop".to_string()),
    )
    .await;

    let mut prompt = Prompt::default();
    prompt.input = vec![codex_protocol::models::ResponseItem::Message {
        status: None,
        encrypted_content: None,
        id: None,
        role: "user".to_string(),
        content: vec![codex_protocol::models::ContentItem::InputText {
            text: request.prompt_context,
        }],
        phase: None,
        internal_chat_message_metadata_passthrough: None,
    }];
    prompt.base_instructions = codex_protocol::models::BaseInstructions {
        text: format!(
            "You are {} managing a Codex loop tick. Return only valid JSON. Do not include markdown fences or commentary. \
You MAY include a `suggestion` object for a NON-automatic loop improvement that the owner must confirm with `/loop apply <id>` \
(fields: loop_label, kind in [unblock, adjust_interval, split, mark_done, refine_prompt, disable], reasoning, confidence in [0,1], optional proposed_action {{interval_seconds, prompt_text}}). \
Do NOT duplicate a suggestion into `loop_action` — `loop_action` is the AUTO channel that acts on the owned loop; `suggestion` is the no-auto channel. \
Omit `suggestion` (or null) when you have no high-confidence advice; never invent blockers.",
            request.vivling_name
        ),
        provenance: None,
    };

    let mut client_session = client.new_session();
    let prompt = std::sync::Arc::new(prompt);
    let mut stream = client_session
        .stream(
            &prompt,
            &model_info,
            &session_telemetry,
            profile_config.model_reasoning_effort,
            profile_config.model_reasoning_summary.unwrap_or_default(),
            profile_config.service_tier,
            &CodexResponsesMetadata::new(
                request.vivling_id.clone(),
                codex_protocol::SessionId::new().to_string(),
                ThreadId::new().to_string(),
                String::new(),
            ),
            &InferenceTraceContext::disabled(),
        )
        .await
        .map_err(|err| format!("Vivling loop tick failed: {err}"))?;

    let mut result = String::new();
    while let Some(event) = stream
        .next()
        .await
        .transpose()
        .map_err(|err| err.to_string())?
    {
        match event {
            ResponseEvent::OutputTextDelta(delta) => result.push_str(&delta),
            ResponseEvent::OutputItemDone(item) => {
                if result.is_empty()
                    && let codex_protocol::models::ResponseItem::Message { content, .. } = item
                    && let Some(text) = content_items_to_text(&content)
                {
                    result.push_str(&text);
                }
            }
            ResponseEvent::Completed { .. } => break,
            _ => {}
        }
    }

    let trimmed = result.trim();
    if trimmed.is_empty() {
        return Err("Vivling loop tick returned no output.".to_string());
    }
    parse_loop_tick_reply(trimmed)
}

fn parse_loop_tick_reply(raw: &str) -> Result<VivlingLoopTickResult, String> {
    let stripped = crate::vivling::runtime::expression::strip_markdown_fence(raw);
    let candidate = crate::vivling::runtime::expression::first_json_object(stripped.trim())
        .ok_or_else(|| {
            format!(
                "Vivling loop tick reply did not contain a JSON object; response prefix: {}",
                response_prefix(raw)
            )
        })?;
    serde_json::from_str(candidate).map_err(|err| {
        format!(
            "Vivling loop tick reply contained invalid JSON: {err}; response prefix: {}",
            response_prefix(raw)
        )
    })
}

fn response_prefix(raw: &str) -> String {
    let redacted = redact_secrets(raw);
    let mut prefix: String = redacted.chars().take(80).collect();
    if redacted.chars().count() > 80 {
        prefix.push('…');
    }
    prefix
}

#[cfg(test)]
mod tests {
    use super::parse_loop_tick_reply;

    const JSON: &str = r#"{"status":"progress","message":"still working"}"#;

    #[test]
    fn loop_tick_reply_accepts_plain_json() {
        let parsed = parse_loop_tick_reply(JSON).expect("plain JSON should parse");
        assert_eq!(parsed.status, "progress");
        assert_eq!(parsed.message, "still working");
    }

    #[test]
    fn loop_tick_reply_accepts_json_markdown_fence() {
        let parsed = parse_loop_tick_reply(&format!("```json\n{JSON}\n```"))
            .expect("fenced JSON should parse");
        assert_eq!(parsed.status, "progress");
    }

    #[test]
    fn loop_tick_reply_accepts_json_after_preamble() {
        let parsed = parse_loop_tick_reply(&format!("I checked the loop.\n{JSON}"))
            .expect("JSON after prose should parse");
        assert_eq!(parsed.message, "still working");
    }

    #[test]
    fn loop_tick_reply_reports_clear_error_and_redacted_prefix_without_json() {
        let raw = "The model could not produce a structured result; no JSON was returned.";
        let error = parse_loop_tick_reply(raw).expect_err("text without JSON must fail");
        assert!(error.contains("did not contain a JSON object"), "{error}");
        assert!(error.contains("response prefix"), "{error}");
        assert!(error.contains("The model could not produce"), "{error}");
        assert!(
            error.chars().count() > 80,
            "diagnostic should carry a bounded prefix"
        );
    }

    #[test]
    fn loop_tick_reply_redacts_secrets_in_error_prefix() {
        let raw = "provider failed token=ghp_1234567890123456789012345678901234567890";
        let error = parse_loop_tick_reply(raw).expect_err("secret-only text must fail");
        assert!(
            !error.contains("ghp_1234567890123456789012345678901234567890"),
            "{error}"
        );
    }
}

/// Memory V2 Step 12.B.D.2 — async runner for the Expression channel
/// (CRT live phrase + proactive). Uses the same core-owned client boundary as
/// the other Vivling background runners, but with two important tweaks:
///
/// 1. The model is forced into single-shot JSON mode via the system
///    instruction — the runtime cache only consumes the validated
///    payload returned by [`parse_expression_reply`].
/// 2. On success returns a [`VivlingExpressionResult`] carrying the
///    raw `crt_phrase` / `proactive` fields. Sanitization (redaction +
///    bounding) lives in `record_expression_result` so this runner
///    stays a pure transport layer.
pub(super) async fn run_vivling_expression_request(
    config: Config,
    session_telemetry: SessionTelemetry,
    request: VivlingExpressionRequest,
) -> Result<VivlingExpressionResult, String> {
    // F.3 debug telemetry: log Expression LLM dispatch entry so the user
    // can confirm via `RUST_LOG=codex_tui::app::vivling_background=info`
    // that a `/vivling crt` refresh actually reaches the LLM call.
    info!(
        vivling_id = %request.vivling_id,
        vivling_name = %request.vivling_name,
        brain_target = ?request.brain_target,
        prompt_hash = request.prompt_hash,
        bootstrap = request.bootstrap,
        focus_hint_present = request.focus_hint.is_some(),
        "vivling expression dispatch starting",
    );
    let (profile_config, model_name) =
        resolve_vivling_brain_target_config(&config, &request.brain_target).await?;
    debug!(
        vivling_id = %request.vivling_id,
        model = %model_name,
        "vivling expression brain target resolved",
    );

    let (client, model_info) = build_background_model_client(
        &profile_config,
        &model_name,
        SessionSource::Custom("vivling-expression".to_string()),
    )
    .await;

    let mut prompt = Prompt::default();
    prompt.input = vec![codex_protocol::models::ResponseItem::Message {
        status: None,
        encrypted_content: None,
        id: None,
        role: "user".to_string(),
        content: vec![codex_protocol::models::ContentItem::InputText {
            text: request.prompt.clone(),
        }],
        phase: None,
        internal_chat_message_metadata_passthrough: None,
    }];
    // Memory V2 Step 12.B.J — focus-aware Expression system
    // instruction. When the chatwidget supplies a live focus hint
    // (current task, active loop label, agent label, bond tone),
    // fold it into the system prompt so the CRT footer reflects
    // what the Vivling is observing right now instead of generic
    // platitudes like "loops breathe, work hums".
    let focus_line = match request.focus_hint.as_deref() {
        Some(hint) if !hint.trim().is_empty() => format!(
            "Current focus: {hint}. Reflect THIS focus concretely in `crt_phrase` — avoid generic platitudes like 'work hums' or 'loops breathe'. ",
        ),
        _ => String::new(),
    };
    // Memory V2 Step 12.B.L — bootstrap dispatch enrichment. The
    // first CRT phrase of a session must greet in the resolved
    // language; without this hint the LLM routinely defaults to
    // English for non-EN Vivlings, defeating the localized boot.
    let bootstrap_line = if request.bootstrap {
        format!(
            "This is the first CRT phrase of the session. Greet briefly in {} using the Vivling's own voice — do not produce a generic system phrase. ",
            request.language
        )
    } else {
        String::new()
    };
    prompt.base_instructions = codex_protocol::models::BaseInstructions {
        text: format!(
            "You are {} expressing yourself as a Vivling inside Codex. \
{bootstrap_line}{focus_line}\
Return a single JSON object on one line with two optional string fields: \
`crt_phrase` (an extremely short footer phrase, max ~6 words, in {}) and \
`proactive` (a short conversational message, max ~25 words, in {}). \
Either or both fields may be omitted when nothing is worth saying. \
Do not include markdown fences, code blocks, or commentary outside the JSON object.",
            request.vivling_name, request.language, request.language
        ),
        provenance: None,
    };

    let mut client_session = client.new_session();
    let prompt = std::sync::Arc::new(prompt);
    let mut stream = client_session
        .stream(
            &prompt,
            &model_info,
            &session_telemetry,
            profile_config.model_reasoning_effort,
            profile_config.model_reasoning_summary.unwrap_or_default(),
            profile_config.service_tier,
            &CodexResponsesMetadata::new(
                request.vivling_id.clone(),
                codex_protocol::SessionId::new().to_string(),
                ThreadId::new().to_string(),
                String::new(),
            ),
            &InferenceTraceContext::disabled(),
        )
        .await
        .map_err(|err| format!("Vivling expression request failed: {err}"))?;

    let mut raw = String::new();
    while let Some(event) = stream
        .next()
        .await
        .transpose()
        .map_err(|err| err.to_string())?
    {
        match event {
            ResponseEvent::OutputTextDelta(delta) => raw.push_str(&delta),
            ResponseEvent::OutputItemDone(item) => {
                if raw.is_empty()
                    && let codex_protocol::models::ResponseItem::Message { content, .. } = item
                    && let Some(text) = content_items_to_text(&content)
                {
                    raw.push_str(&text);
                }
            }
            ResponseEvent::Completed { .. } => break,
            _ => {}
        }
    }

    if raw.trim().is_empty() {
        return Err("Vivling expression returned no output.".to_string());
    }
    let (crt_phrase, proactive) = crate::vivling::parse_expression_reply(&raw)?;
    Ok(VivlingExpressionResult {
        vivling_id: request.vivling_id,
        crt_phrase,
        proactive,
        prompt_hash: request.prompt_hash,
        generated_at: request.generated_at,
    })
}

/// Memory V2 §8.1 (P0.2) — resolve the brain backend `Config` + model
/// name from a `BrainTarget`. `SessionDefault` inherits the session's
/// `Config` as-is (no `ConfigBuilder` rebuild) and reads `config.model`;
/// `Profile(p)` rebuilds through the standard `ConfigBuilder` so the
/// profile's model/provider/effort overrides take effect.
///
/// Memory V2 Step 12.B.G — wrapper-agnostic contract: the
/// `SessionDefault` arm explicitly clones the active session `Config`
/// without rewriting `config.model` or `config.model_provider`. That
/// means whatever the wrapper (AnthMorph proxy, Ollama Cloud bridge,
/// Z.AI Anthropic endpoint, raw `~/.codex/config.toml`, …) configured
/// for the running `codex-vl` session — including the model selected
/// via `/model` — is preserved verbatim for the Vivling brain. The
/// codex-vl fork does NOT special-case any wrapper by name; it just
/// honours the standard Codex `Config` shape, which is what every
/// wrapper produces. A Vivling with `brain off` and no pinned profile
/// will therefore dispatch its `/vl` chat through the same model the
/// user is currently talking to in the main session.
async fn resolve_vivling_brain_target_config(
    config: &Config,
    target: &BrainTarget,
) -> Result<(Config, String), String> {
    match target {
        BrainTarget::SessionDefault => {
            let model_name = config.model.clone().ok_or_else(|| {
                "Vivling brain inherits from the active session, but the session has no default \
                 model configured. Set `model = \"…\"` in ~/.codex/config.toml or pin a profile \
                 with `/vivling model <profile>`."
                    .to_string()
            })?;
            debug!(
                target_kind = "session_default",
                model = %model_name,
                "vivling brain target resolved",
            );
            Ok((config.clone(), model_name))
        }
        BrainTarget::Profile(brain_profile) => {
            // 0.134.0 P0#1 (A) — preserve legacy [profiles.X] semantics.
            //
            // Upstream rust-v0.134.0-alpha.3 removed
            // `ConfigOverrides.config_profile` and replaced legacy profile
            // selection with profile-v2 (a separate `<profile>.config.toml`
            // file selected via `LoaderOverrides.user_config_path` +
            // `LoaderOverrides.user_config_profile`). The new loader also
            // rejects a `[profiles.X]` table in the base config whenever
            // `user_config_profile = Some(X)` matches.
            //
            // The Vivling brain profile workflow created/persisted entries
            // as `[profiles.<name>]` inside `$CODEX_HOME/config.toml` via
            // `/vivling model <name> <model> [provider] [effort]`. To avoid
            // breaking those existing profiles in 0.134.0-alpha.3 we keep
            // the legacy on-disk layout intact and resolve the profile
            // manually here: read `[profiles.<name>]` out of `config.toml`,
            // apply `model` / `model_provider` via `ConfigOverrides` and
            // `model_reasoning_effort` via `cli_overrides`, and let the
            // loader fall back to the unselected base config. Migration to
            // profile-v2 (`<name>.config.toml`) is deferred to a later
            // iteration that ships a dedicated detection + migration UX.
            let legacy = read_legacy_brain_profile(&config.codex_home, brain_profile).await?;
            let mut overrides = ConfigOverrides {
                cwd: Some(config.cwd.to_path_buf()),
                model: Some(legacy.model.clone()),
                ..ConfigOverrides::default()
            };
            if let Some(provider) = legacy.model_provider.clone() {
                overrides.model_provider = Some(provider);
            }
            let mut builder = ConfigBuilder::default()
                .codex_home(config.codex_home.to_path_buf())
                .harness_overrides(overrides);
            if let Some(effort) = legacy.model_reasoning_effort.as_ref() {
                builder = builder.cli_overrides(vec![(
                    "model_reasoning_effort".to_string(),
                    toml::Value::String(effort.clone()),
                )]);
            }
            let profile_config = builder.build().await.map_err(|err| {
                format!(
                    "Vivling brain profile `{brain_profile}` failed to load: {err}. Check `/vivling model` and fix the profile provider/model before retrying."
                )
            })?;
            let model_name = profile_config.model.clone().ok_or_else(|| {
                format!(
                    "Vivling brain profile `{brain_profile}` does not resolve to a model. Set one with `/vivling model <profile>` or create it with `/vivling model <model> [provider] [effort]`."
                )
            })?;
            debug!(
                target_kind = "profile_legacy",
                profile = %brain_profile,
                model = %model_name,
                provider = ?legacy.model_provider,
                effort = ?legacy.model_reasoning_effort,
                "vivling brain target resolved (legacy [profiles.X])",
            );
            Ok((profile_config, model_name))
        }
    }
}

/// 0.134.0 P0#1 (A) — fields extracted from a legacy `[profiles.<name>]`
/// table inside `$CODEX_HOME/config.toml`. Used by Vivling brain target
/// resolution to keep pre-0.134.0 profiles working without forcing users
/// to migrate to profile-v2 (`<name>.config.toml`).
#[derive(Debug, Clone)]
pub(super) struct LegacyBrainProfile {
    pub(super) model: String,
    #[allow(dead_code)]
    pub(super) model_provider: Option<String>,
    #[allow(dead_code)]
    pub(super) model_reasoning_effort: Option<String>,
}

/// Read `[profiles.<name>]` from `$CODEX_HOME/config.toml` and return the
/// fields the Vivling brain dispatch needs (`model`, optional
/// `model_provider`, optional `model_reasoning_effort`). Returns a clear
/// user-facing error if the file cannot be read/parsed or the profile is
/// absent / has no model.
pub(super) async fn read_legacy_brain_profile(
    codex_home: &Path,
    profile_name: &str,
) -> Result<LegacyBrainProfile, String> {
    let toml_path = codex_home.join("config.toml");
    let toml_text = tokio::fs::read_to_string(&toml_path).await.map_err(|err| {
        format!(
            "Cannot read {} for Vivling profile `{profile_name}`: {err}.",
            toml_path.display()
        )
    })?;
    let toml_value: toml::Value = toml::from_str(&toml_text).map_err(|err| {
        format!(
            "Cannot parse {} while resolving Vivling profile `{profile_name}`: {err}.",
            toml_path.display()
        )
    })?;
    let profile_table = toml_value
        .get("profiles")
        .and_then(|p| p.get(profile_name))
        .and_then(|p| p.as_table())
        .ok_or_else(|| {
            format!(
                "Vivling profile `{profile_name}` not found under `[profiles.{profile_name}]` in {}. Assign an existing profile with `/vivling model <profile>` (see `/vivling model list`), or create the per-Vivling profile with `/vivling model <model> [provider] [effort]`.",
                toml_path.display()
            )
        })?;
    let model = profile_table
        .get("model")
        .and_then(|m| m.as_str())
        .ok_or_else(|| {
            format!(
                "Vivling profile `{profile_name}` has no `model` field in {}. Add a `model` field to it, or assign another profile with `/vivling model <profile>`.",
                toml_path.display()
            )
        })?
        .to_string();
    let model_provider = profile_table
        .get("model_provider")
        .and_then(|p| p.as_str())
        .map(ToString::to_string);
    let model_reasoning_effort = profile_table
        .get("model_reasoning_effort")
        .and_then(|e| e.as_str())
        .map(ToString::to_string);
    Ok(LegacyBrainProfile {
        model,
        model_provider,
        model_reasoning_effort,
    })
}

/// codex-vl fresh-install brain fix — snapshot the live session model for
/// the Vivling LLM channels (assist / loop tick / expression).
///
/// `BrainTarget::SessionDefault` resolves through `config.model` in
/// [`resolve_vivling_brain_target_config`]. `App::config` is the *static*
/// startup config: on a fresh install with no explicit `model = "…"` in
/// `config.toml` it is `None`, and the interactive `/model` command updates
/// the live session model WITHOUT writing back to `config.model`. Both cases
/// left every Vivling dispatch failing with "the session has no default
/// model configured" even though the session itself was running a model.
///
/// Snapshot the chatwidget's effective (live) model — the exact string shown
/// in the status header (`refresh_model_display`) and used by the active
/// session — so `SessionDefault` inherits the model the user is actually
/// running, honouring `/model`. This matches the documented "STESSO MODELLO"
/// contract of `resolve_expression_target`. An empty live model is ignored so
/// the strict `None` error in `resolve_vivling_brain_target_config` still
/// surfaces if no model exists anywhere.
pub(super) fn config_with_session_model(base: &Config, live_model: &str) -> Config {
    let mut config = base.clone();
    if !live_model.trim().is_empty() {
        config.model = Some(live_model.to_string());
    }
    config
}

#[cfg(test)]
mod resolve_brain_target_tests {
    //! Memory V2 §8.1 (P0.2) — focused tests for the SessionDefault
    //! inheritance arm of `resolve_vivling_brain_target_config`.
    //!
    //! The `Profile(...)` arm is intentionally not exercised here: it
    //! is a near-verbatim port of the previous
    //! `resolve_vivling_brain_profile_config` and exercising it would
    //! require a full `config.toml` profile fixture on disk. The
    //! inheritance rule is the new contract introduced by Step 4 and
    //! is the only one that needs end-to-end coverage at this layer.
    use super::*;

    async fn config_with_model(model: Option<&str>) -> Config {
        let tempdir = tempfile::tempdir().expect("tempdir");
        let cfg_path = tempdir.path().join("config.toml");
        if let Some(m) = model {
            std::fs::write(&cfg_path, format!("model = \"{m}\"\n")).expect("write config");
        }
        let cwd = std::env::current_dir().expect("cwd");
        ConfigBuilder::default()
            .codex_home(tempdir.path().to_path_buf())
            .harness_overrides(ConfigOverrides {
                cwd: Some(cwd),
                ..ConfigOverrides::default()
            })
            .build()
            .await
            .expect("build config")
    }

    #[tokio::test]
    async fn session_default_uses_config_model() {
        let config = config_with_model(Some("openai/test-model")).await;
        let (_, model) = resolve_vivling_brain_target_config(&config, &BrainTarget::SessionDefault)
            .await
            .expect("resolve session default");
        assert_eq!(model, "openai/test-model");
    }

    #[tokio::test]
    async fn session_default_errors_when_no_model_configured() {
        let config = config_with_model(None).await;
        let err = resolve_vivling_brain_target_config(&config, &BrainTarget::SessionDefault)
            .await
            .expect_err("session default with no model must error");
        assert!(
            err.contains("session has no default model"),
            "error must explain inheritance + missing model, got: {err}"
        );
    }

    #[tokio::test]
    async fn session_default_is_wrapper_agnostic_for_ollama_cloud_style_model() {
        // Memory V2 Step 12.B.G — wrapper-agnostic verification.
        // A wrapper-shaped session (e.g. Ollama Cloud sets
        // `config.model = "glm-5.1:cloud"`) must propagate verbatim
        // through `SessionDefault` — no rewrite, no special-case for
        // any specific wrapper name. The fork supports the standard
        // Codex Config shape; the wrapper is responsible for setting
        // `config.model`.
        let config = config_with_model(Some("glm-5.1:cloud")).await;
        let (resolved_config, model) =
            resolve_vivling_brain_target_config(&config, &BrainTarget::SessionDefault)
                .await
                .expect("resolve wrapper-shaped session default");
        assert_eq!(
            model, "glm-5.1:cloud",
            "wrapper-shaped model string must propagate verbatim"
        );
        assert_eq!(
            resolved_config.model.as_deref(),
            Some("glm-5.1:cloud"),
            "the cloned Config must preserve the wrapper-shaped model"
        );
    }

    #[tokio::test]
    async fn config_with_session_model_injects_live_model_when_config_has_none() {
        // Fresh install + ChatGPT login: config.toml has no `model`, but the
        // live session resolved one (shown in the status header). The Vivling
        // dispatch must inherit it instead of erroring.
        let base = config_with_model(None).await;
        assert!(
            base.model.is_none(),
            "precondition: fresh config has no model"
        );
        let patched = config_with_session_model(&base, "gpt-5.3-codex");
        assert_eq!(patched.model.as_deref(), Some("gpt-5.3-codex"));
    }

    #[tokio::test]
    async fn config_with_session_model_honours_model_switch() {
        // `/model` updates the live session model only; the snapshot must win
        // over whatever (if anything) config.toml carried at startup.
        let base = config_with_model(Some("startup-model")).await;
        let patched = config_with_session_model(&base, "gpt-5.3-codex");
        assert_eq!(patched.model.as_deref(), Some("gpt-5.3-codex"));
    }

    #[tokio::test]
    async fn config_with_session_model_ignores_empty_live_model() {
        // Defensive: an empty live model must not clobber config.model, so the
        // strict `None` error in resolve still surfaces when nothing exists.
        let base = config_with_model(Some("startup-model")).await;
        let patched = config_with_session_model(&base, "   ");
        assert_eq!(patched.model.as_deref(), Some("startup-model"));
    }

    #[tokio::test]
    async fn session_default_is_wrapper_agnostic_for_anthropic_proxy_style_model() {
        // Memory V2 Step 12.B.G — wrapper-agnostic verification.
        // AnthMorph / Z.AI proxy sessions typically set a vendor-prefixed
        // model id. The fork must not strip or rewrite the prefix.
        let config = config_with_model(Some("anthropic/claude-opus-4-7")).await;
        let (_, model) = resolve_vivling_brain_target_config(&config, &BrainTarget::SessionDefault)
            .await
            .expect("resolve proxy-shaped session default");
        assert_eq!(
            model, "anthropic/claude-opus-4-7",
            "vendor-prefixed model string must propagate verbatim"
        );
    }

    #[tokio::test]
    async fn a_missing_profile_points_to_commands_that_exist() {
        let dir = tempfile::TempDir::new().expect("tempdir");
        std::fs::write(
            dir.path().join("config.toml"),
            "[profiles.other]\nmodel = \"m\"\n",
        )
        .expect("write config");
        let err = read_legacy_brain_profile(dir.path(), "ghost")
            .await
            .expect_err("an absent profile is an error");
        assert!(err.contains("`/vivling model <profile>`"), "{err}");
        assert!(
            err.contains("`/vivling model <model> [provider] [effort]`"),
            "{err}"
        );
        assert!(
            !err.contains("<profile> <model>"),
            "the profile name is not an argument of the create form: {err}"
        );
    }

    #[tokio::test]
    async fn a_profile_without_a_model_points_to_commands_that_exist() {
        let dir = tempfile::TempDir::new().expect("tempdir");
        std::fs::write(
            dir.path().join("config.toml"),
            "[profiles.ghost]\nmodel_provider = \"x\"\n",
        )
        .expect("write config");
        let err = read_legacy_brain_profile(dir.path(), "ghost")
            .await
            .expect_err("a profile with no model is an error");
        assert!(err.contains("no `model` field"), "{err}");
        assert!(err.contains("`/vivling model <profile>`"), "{err}");
        assert!(!err.contains("<new-model>"), "{err}");
    }
}
