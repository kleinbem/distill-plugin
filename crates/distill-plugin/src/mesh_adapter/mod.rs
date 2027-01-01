//! Native Mesh-LLM v3 plugin (`model-trainer.v1`) wiring `local_inference_observation.v1`,
//! `plugin_status.v1`, config schema, and JSON-schema MCP/plugin operations.

mod ai_guide;
mod args;
#[cfg(test)]
mod contract_fixtures_test;
mod manifest;
mod ops_jobs;
mod ops_pipeline;
mod telemetry;

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use mesh_llm_plugin::{
    OperationRouter, PROTOCOL_VERSION, PluginError, PluginMetadata, PluginRuntime,
    PluginStartupPolicy, SimplePlugin, host_capabilities, plugin_server_info_full,
};
use tokio::sync::Mutex;

use crate::cli::PluginArgs;
use crate::supervisor::{PreemptPolicy, TrainerSupervisor};

pub use manifest::build_manifest;
pub use telemetry::ObservationHandle;

use ai_guide::SERVER_INSTRUCTIONS;
use args::NegotiatedCaps;
use ops_jobs::{
    register_compare_op, register_job_logs_op, register_job_ops, register_prepare_op,
    register_status_and_check_ops,
};
use ops_pipeline::{
    register_ai_and_discovery_ops, register_distill_op, register_export_and_eval_ops,
    register_profile_ops,
};
use telemetry::{spawn_observation_preemptor, spawn_status_publisher};

/// Crate version exposed in plugin server metadata.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Default plugin identifier registered with `mesh-llm`.
pub const DEFAULT_PLUGIN_NAME: &str = "mesh-distill";

/// Resolve the active plugin name from `MESH_LLM_PLUGIN_NAME`, treating empty or whitespace-only values as unset.
#[must_use]
pub fn resolved_plugin_name_from_env() -> String {
    std::env::var("MESH_LLM_PLUGIN_NAME")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| DEFAULT_PLUGIN_NAME.to_string())
}

/// Build the `SimplePlugin` instance for `mesh-distill`.
#[must_use]
pub fn build_plugin(
    args: &PluginArgs,
    supervisor: TrainerSupervisor,
    obs_handle: &ObservationHandle,
) -> SimplePlugin {
    let plugin_name = resolved_plugin_name_from_env();
    let manifest = build_manifest(&plugin_name);
    let capabilities = manifest.capabilities.clone();
    let metadata = PluginMetadata::new(
        plugin_name.clone(),
        VERSION,
        plugin_server_info_full(
            plugin_name.clone(),
            VERSION,
            "Mesh-LLM MoA Distillation & Idle-GPU Trainer Plugin",
            "Ingests MoA captures, verifies outputs deterministically, runs bounded QLoRA/DPO in an isolated preemptible worker (0 MB idle VRAM), and gates model promotion on anti-regression Go/No-Go metrics.",
            Some(SERVER_INSTRUCTIONS),
        ),
    )
    .with_startup_policy(PluginStartupPolicy::Any)
    .with_capabilities(capabilities)
    .with_manifest(manifest);

    let caps = Arc::new(Mutex::new(NegotiatedCaps::default()));
    let mut router = OperationRouter::new();
    register_status_and_check_ops(
        &mut router,
        &plugin_name,
        &supervisor,
        &caps,
        args.mesh_llm.clone(),
    );
    register_prepare_op(&mut router);
    register_compare_op(&mut router);
    register_job_ops(&mut router, supervisor.clone());
    register_job_logs_op(&mut router, supervisor.clone());
    register_export_and_eval_ops(&mut router);
    register_distill_op(&mut router, supervisor.clone());
    register_profile_ops(&mut router, supervisor.clone());
    register_ai_and_discovery_ops(&mut router, supervisor.clone(), args.mesh_llm.clone());

    let init_caps = caps;
    let init_settings_sup = supervisor.clone();
    let cli_auto_resume_idle_secs = args.resolved_auto_resume_idle_secs();
    let on_init_sup = supervisor;
    let on_init_obs = obs_handle.clone();

    SimplePlugin::new(metadata)
        .with_operation_router(router)
        .on_initialize(move |request, _| {
            let init_caps = init_caps.clone();
            let init_settings_sup = init_settings_sup.clone();
            Box::pin(async move {
                if request.host_protocol_version != PROTOCOL_VERSION {
                    return Err(PluginError::startup_disabled(format!(
                        "incompatible Mesh plugin protocol: host={}, plugin={PROTOCOL_VERSION}",
                        request.host_protocol_version
                    )));
                }
                let has = |c: &str| request.host_capabilities.iter().any(|hc| hc == c);
                let supports_obs = has(host_capabilities::LOCAL_INFERENCE_OBSERVATION);
                if supports_obs {
                    init_settings_sup.require_live_observation().await;
                }
                if cli_auto_resume_idle_secs > 0 {
                    init_settings_sup
                        .set_default_auto_resume_cooldown(Some(Duration::from_secs(
                            cli_auto_resume_idle_secs,
                        )))
                        .await;
                }
                init_settings_sup
                    .apply_settings_json(&request.settings_json)
                    .await
                    .map_err(PluginError::startup_disabled)?;
                let mut guard = init_caps.lock().await;
                guard.inference_observation = supports_obs;
                guard.plugin_status = has(host_capabilities::PLUGIN_STATUS);
                Ok(())
            })
        })
        .on_initialized(move |context| {
            let sup = on_init_sup.clone();
            let obs = on_init_obs.clone();
            let owned = context.owned();
            Box::pin(async move {
                let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
                let mut handles = Vec::new();
                if owned.host_supports(host_capabilities::PLUGIN_STATUS) {
                    handles.push(spawn_status_publisher(
                        owned.clone(),
                        sup.clone(),
                        stop_rx.clone(),
                    ));
                }
                if owned.host_supports(host_capabilities::LOCAL_INFERENCE_OBSERVATION) {
                    handles.push(spawn_observation_preemptor(owned, sup, stop_rx));
                } else {
                    sup.set_observation_state("host_unsupported").await;
                }
                if !handles.is_empty() {
                    obs.install(stop_tx, handles).await;
                }
                Ok(())
            })
        })
}

/// Run `mesh-distill` in native Mesh-LLM v3 plugin mode until EOF or termination signal.
///
/// # Errors
///
/// Returns an error if opening the `JobStore` or running the plugin runtime fails.
pub async fn run_mesh_plugin(args: PluginArgs) -> Result<()> {
    let policy = if args.no_preempt {
        PreemptPolicy::AllowConcurrent
    } else {
        PreemptPolicy::PreemptOnInference
    };
    let supervisor = TrainerSupervisor::new_deferred(
        args.resolved_jobs_dir(),
        args.worker_python.clone(),
        args.worker_script.clone(),
        policy,
    );
    supervisor.set_mesh_llm_bin(args.mesh_llm.clone());
    if args.max_temp_celsius.is_some() {
        supervisor.set_max_temp_celsius(args.max_temp_celsius).await;
    }
    if args.min_free_disk_gib.is_some() {
        supervisor
            .set_min_free_disk_gib(args.min_free_disk_gib)
            .await;
    }
    if args.max_power_mw.is_some() {
        supervisor.set_max_power_mw(args.max_power_mw).await;
    }
    if args.max_wall_secs.is_some() {
        supervisor.set_max_wall_secs(args.max_wall_secs).await;
    }
    let obs_handle = ObservationHandle::default();
    let plugin = build_plugin(&args, supervisor.clone(), &obs_handle);

    let res = tokio::select! {
        r = PluginRuntime::run(plugin) => r,
        sig = tokio::signal::ctrl_c() => sig.context("listen for Ctrl-C during plugin runtime"),
    };

    obs_handle.shutdown().await;
    supervisor.shutdown().await;
    res
}
