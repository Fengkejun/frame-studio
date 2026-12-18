pub mod assets;
mod commands;
pub mod db;
pub mod workflow;

use tauri::{http, Manager};

pub fn run() {
    tauri::Builder::default()
        .setup(workflow::init)
        .register_uri_scheme_protocol("media", |ctx, request| {
            let path = request.uri().path().trim_start_matches('/');
            let asset_id = path.split('/').next().unwrap_or_default();
            let range = request
                .headers()
                .get(http::header::RANGE)
                .and_then(|v| v.to_str().ok());
            let state = ctx.app_handle().state::<workflow::WorkflowState>();
            match state.assets.read_media_chunk(&state.store, asset_id, range) {
                Ok(chunk) => {
                    let mut builder = http::Response::builder()
                        .status(chunk.status)
                        .header(http::header::CONTENT_TYPE, chunk.mime_type)
                        .header(http::header::ACCEPT_RANGES, "bytes")
                        .header(
                            http::header::CACHE_CONTROL,
                            "private, max-age=31536000, immutable",
                        );
                    if let Some(content_range) = chunk.content_range {
                        builder = builder.header(http::header::CONTENT_RANGE, content_range);
                    }
                    builder
                        .body(chunk.body)
                        .unwrap_or_else(|_| http::Response::new(Vec::new()))
                }
                Err(_) => http::Response::builder()
                    .status(404)
                    .body(Vec::new())
                    .unwrap_or_else(|_| http::Response::new(Vec::new())),
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_app_info,
            workflow::list_workflows,
            workflow::save_workflow,
            workflow::list_providers,
            workflow::save_provider,
            workflow::save_providers,
            workflow::list_provider_models,
            workflow::remove_provider,
            workflow::test_provider,
            workflow::get_comfyui_config,
            workflow::scan_device,
            workflow::save_comfyui_config,
            workflow::test_comfyui_connection,
            workflow::queue_comfyui_job,
            workflow::get_comfyui_job,
            workflow::list_comfyui_jobs,
            workflow::list_runs,
            workflow::get_run,
            workflow::start_run,
            workflow::cancel_run,
            workflow::validate_artifact,
            assets::list_assets,
            assets::save_asset_bytes,
            assets::update_asset_meta,
            assets::delete_asset
        ])
        .run(tauri::generate_context!())
        .expect("failed to run Frame Studio");
}
