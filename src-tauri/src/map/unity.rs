use crate::{client_paths, projects::project::Project};
use base64::Engine;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::process::Command;

static BUSY: AtomicBool = AtomicBool::new(false);

struct Job;

impl Job {
    fn start() -> Result<Self, String> {
        BUSY.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| Self)
            .map_err(|_| "A Unity workbench job is already running.".into())
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::Release);
    }
}

fn unity_project() -> Result<PathBuf, String> {
    let path = std::env::var_os("PKO_UNITY_PROJECT").map(PathBuf::from).unwrap_or_else(|| {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../client-unity/pko-client")
    });
    if path.join("ProjectSettings/ProjectVersion.txt").is_file() {
        Ok(path)
    } else {
        Err("Set PKO_UNITY_PROJECT to the pko-client Unity project and restart PKO Tools.".into())
    }
}

fn check_name(map: &str) -> Result<(), String> {
    if !map.is_empty() && map.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-') {
        Ok(())
    } else {
        Err("Select a valid PKO map.".into())
    }
}

async fn run(mut command: Command, seconds: u64, program: &str) -> Result<Value, String> {
    #[cfg(windows)]
    command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    // PowerShell owns its test player and must reach its cleanup block even if the UI times out.
    let output = tokio::time::timeout(Duration::from_secs(seconds), command.output())
        .await.map_err(|_| format!("{program} stopped responding. Check its current job before retrying."))?
        .map_err(|e| format!("Could not start {program}: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        if let Ok(error) = serde_json::from_slice::<Value>(&output.stdout) {
            if let Some(message) = error.pointer("/errors/0/message").and_then(Value::as_str) {
                return Err(format!("{program}: {message}"));
            }
        }
        return Err(format!("{program}: {}", if stderr.trim().is_empty() { stdout.trim() } else { stderr.trim() }));
    }
    serde_json::from_slice(&output.stdout).map_err(|e| format!("{program} returned an unreadable result: {e}"))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EditorDescriptor {
    port: u16,
    project_path: PathBuf,
    eval_token: String,
}

impl EditorDescriptor {
    fn for_project(project: &Path) -> Result<Self, String> {
        let contents = std::fs::read(project.join("Library/Pipeline/.unity-pipeline-port"))
            .map_err(|_| format!("Open {} in Unity once to enable map imports.", project.display()))?;
        let editor: Self = serde_json::from_slice(&contents)
            .map_err(|_| "Unity is starting. Retry when the editor is ready.")?;
        if editor.port == 0 || editor.eval_token.is_empty() || editor.project_path.canonicalize().ok() != project.canonicalize().ok() {
            return Err("The Unity editor connection does not match the selected project.".into());
        }
        Ok(editor)
    }

    async fn execute(&self, http: &reqwest::Client, name: &str, params: Value, seconds: u64) -> Result<Value, String> {
        let response = http.post(format!("http://127.0.0.1:{}/api/exec", self.port))
            .bearer_auth(&self.eval_token).timeout(Duration::from_secs(seconds))
            .json(&json!({"command": name, "parameters": params, "timeout": seconds * 1000}))
            .send().await.map_err(|e| {
                if e.is_timeout() && name == "editor status" {
                    "Unity is busy or waiting for a dialog. No import was submitted.".to_string()
                } else if e.is_timeout() {
                    "Unity did not acknowledge the import in time. It may still be running. Check the editor before retrying.".into()
                } else { format!("Cannot reach the Unity editor: {e}") }
            })?;
        let http_status = response.status();
        let reply: Value = response.json().await.map_err(|e| format!("Unreadable Unity response: {e}"))?;
        if !http_status.is_success() || reply["success"] != true {
            let reason = reply["errorDetails"].as_str().or_else(|| reply["error"].as_str()).or_else(|| reply.pointer("/error/message").and_then(Value::as_str))
                .or_else(|| reply.pointer("/logs/0/message").and_then(Value::as_str)).unwrap_or("See the Unity Console.");
            return Err(format!("{name} failed. {reason}"));
        }
        Ok(reply["result"].clone())
    }
}

#[tauri::command]
pub async fn import_map_into_unity(project_id: String, map_name: String) -> Result<Value, String> {
    check_name(&map_name)?;
    let _job = Job::start()?;
    let id = uuid::Uuid::parse_str(&project_id).map_err(|_| "Invalid PKO Tools project.")?;
    let project = Project::get_project(id).map_err(|e| e.to_string())?;
    let source = client_paths::asset_file(&project.project_directory, "map", format!("{map_name}.map"));
    for path in [&source, &source.with_extension("obj")] {
        if !path.is_file() {
            return Err(format!("Missing map input: {}", path.display()));
        }
    }
    let target = unity_project()?;
    let editor = EditorDescriptor::for_project(&target)?;
    let http = reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(2)).build().map_err(|e| e.to_string())?;
    let state = editor.execute(&http, "editor status", json!({}), 3).await?;
    if state["status"] != "ready" || state["playMode"] != "stopped" {
        return Err("Unity is busy. Finish Play mode, compilation, or the open dialog and retry.".into());
    }
    editor.execute(&http, "pko.map import", json!({"source": source}), 150).await
}

#[tauri::command]
pub async fn playtest_unity_map(map_name: String, player: String, terrain_hash: String,
    buildings_hash: String, effects_hash: String) -> Result<Value, String> {
    check_name(&map_name)?;
    let _job = Job::start()?;
    let project = unity_project()?;
    let script = project.join("../tools/gameplay/check-map-player.ps1");
    let mut command = Command::new("pwsh");
    command.args(["-NoProfile", "-NonInteractive", "-File"]).arg(script)
        .args(["-MapName", &map_name, "-Player", &player, "-TerrainHash", &terrain_hash,
            "-BuildingsHash", &buildings_hash, "-EffectsHash", &effects_hash]);
    let mut result = run(command, 220, "Player check").await?;
    let frame = result["frame"].as_str().ok_or("The player returned no camera frame.")?;
    let bytes = std::fs::read(frame).map_err(|e| format!("Could not read the captured frame: {e}"))?;
    result["image"] = Value::String(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)));
    Ok(result)
}
