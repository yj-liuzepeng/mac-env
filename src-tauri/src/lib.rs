use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashSet},
    env, fs,
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    Manager, WindowEvent,
};

const MANAGED_START: &str = "# >>> mac-env managed >>>";
const MANAGED_END: &str = "# <<< mac-env managed <<<";
const LAUNCH_AGENT_LABEL: &str = "com.liuzepeng.macenv";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ToolSnapshot {
    name: &'static str,
    available: bool,
    current: Option<String>,
    runtime_version: Option<String>,
    version: Option<String>,
    installed: Vec<String>,
    error: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct EnvVarSnapshot {
    key: String,
    value: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PathEntrySnapshot {
    value: String,
    exists: bool,
    duplicate: bool,
    source_label: String,
    source_detail: String,
    scope: String,
    editable: bool,
    safe_to_persist: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ConfigFileSnapshot {
    path: String,
    exists: bool,
    managed_block_present: bool,
    size_bytes: Option<u64>,
    modified_unix_seconds: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct EnvironmentSnapshot {
    generated_at_unix_seconds: u64,
    node: ToolSnapshot,
    python: ToolSnapshot,
    java: ToolSnapshot,
    env_vars: Vec<EnvVarSnapshot>,
    path_entries: Vec<PathEntrySnapshot>,
    config_files: Vec<ConfigFileSnapshot>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct EditableEnvVar {
    key: String,
    value: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManagedEnvironmentRequest {
    target_path: String,
    path_entries: Vec<String>,
    env_vars: Vec<EditableEnvVar>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ManagedEnvironmentPreview {
    target_path: String,
    managed_block: String,
    diff: Vec<String>,
    warnings: Vec<String>,
    changed: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ManagedEnvironmentApplyResult {
    target_path: String,
    backup_path: Option<String>,
    changed: bool,
    diff: Vec<String>,
    warnings: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ConfigBackupSnapshot {
    path: String,
    modified_unix_seconds: Option<u64>,
    size_bytes: Option<u64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct RestoreBackupResult {
    target_path: String,
    backup_path: String,
    pre_restore_backup_path: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ShellConfigState {
    target_path: String,
    exists: bool,
    managed_block_present: bool,
    load_source: String,
    path_entries: Vec<String>,
    env_vars: Vec<EditableEnvVar>,
    warnings: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ShellFileDocument {
    path: String,
    exists: bool,
    content: String,
    managed_block_present: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ShellFileWriteRequest {
    content: String,
    expected_content: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ShellFileWriteResult {
    path: String,
    backup_path: Option<String>,
    changed: bool,
    managed_block_present: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct OperationLogEntry {
    id: String,
    timestamp_unix_seconds: u64,
    action: String,
    target: String,
    command: String,
    success: bool,
    stdout: String,
    stderr: String,
    summary: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AutoLaunchState {
    enabled: bool,
    launch_agent_path: String,
    executable_path: String,
    target_path: Option<String>,
    valid: bool,
    warnings: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct UvPythonListEntry {
    version: String,
}

#[derive(Debug)]
struct ShellResult {
    success: bool,
    stdout: String,
    stderr: String,
}

struct PathSourceContext {
    system_sources: BTreeMap<String, String>,
    config_contents: Vec<(PathBuf, String)>,
    home: Option<PathBuf>,
}

#[tauri::command]
fn collect_environment_snapshot() -> EnvironmentSnapshot {
    let shell_env = load_shell_env();
    let path_entries = parse_path_entries(shell_env.get("PATH").map(String::as_str).unwrap_or(""));
    EnvironmentSnapshot {
        generated_at_unix_seconds: now_unix_seconds(),
        node: collect_node_snapshot(),
        python: collect_python_snapshot(),
        java: collect_java_snapshot(),
        env_vars: pick_env_vars(&shell_env),
        path_entries: path_entry_snapshots(&path_entries),
        config_files: collect_config_files(),
    }
}

#[tauri::command]
fn preview_managed_environment_update(
    request: ManagedEnvironmentRequest,
) -> Result<ManagedEnvironmentPreview, String> {
    let target_path = validate_shell_config_target(&request.target_path)?;
    Ok(build_managed_environment_preview(&target_path, &request))
}

#[tauri::command]
fn apply_managed_environment_update(
    request: ManagedEnvironmentRequest,
) -> Result<ManagedEnvironmentApplyResult, String> {
    let target_path = validate_shell_config_target(&request.target_path)?;
    apply_managed_environment_update_to_path(&target_path, &request)
}

#[tauri::command]
fn list_config_backups(target_path: String) -> Result<Vec<ConfigBackupSnapshot>, String> {
    let target_path = validate_shell_config_target(&target_path)?;
    Ok(list_config_backups_for_path(&target_path))
}

#[tauri::command]
fn restore_config_backup(
    target_path: String,
    backup_path: String,
) -> Result<RestoreBackupResult, String> {
    let target_path = validate_shell_config_target(&target_path)?;
    let backup_path = validate_backup_target(&target_path, &backup_path)?;
    restore_config_backup_for_path(&target_path, &backup_path)
}

#[tauri::command]
fn read_shell_config_state(target_path: String) -> Result<ShellConfigState, String> {
    let target_path = validate_shell_config_target(&target_path)?;
    Ok(read_shell_config_state_for_path(&target_path))
}

#[tauri::command]
fn read_zshrc_document() -> Result<ShellFileDocument, String> {
    let path = zshrc_path()?;
    read_shell_file_document_for_path(&path)
}

#[tauri::command]
fn save_zshrc_document(request: ShellFileWriteRequest) -> Result<ShellFileWriteResult, String> {
    let path = zshrc_path()?;
    save_shell_file_document_to_path(&path, &request)
}

#[tauri::command]
fn set_node_default_version(version: String) -> Result<OperationLogEntry, String> {
    let version = validate_node_version_arg(&version)?;
    let command = format!("nvm alias default {}", shell_quote(&version));
    Ok(execute_verified_operation(
        "node.default",
        &version,
        &format!("nvm alias default {version}"),
        &command,
        || verify_node_default_version(&version),
    ))
}

#[tauri::command]
fn set_java_default_version(version: String) -> Result<OperationLogEntry, String> {
    let version = validate_sdkman_version_arg(&version)?;
    let command = format!("sdk default java {}", shell_quote(&version));
    Ok(execute_verified_operation(
        "java.default",
        &version,
        &format!("sdk default java {version}"),
        &command,
        || verify_java_default_version(&version),
    ))
}

#[tauri::command]
fn set_python_global_version(version: String) -> Result<OperationLogEntry, String> {
    let version = validate_python_version_arg(&version)?;
    let command = format!(
        "uv python install --default --force {} && uv python pin --global {}",
        shell_quote(&version),
        shell_quote(&version)
    );
    Ok(execute_verified_operation(
        "python.global",
        &version,
        &format!(
            "uv python install --default --force {version} && uv python pin --global {version}"
        ),
        &command,
        || verify_python_terminal_version(&version),
    ))
}

#[tauri::command]
fn get_auto_launch_state() -> Result<AutoLaunchState, String> {
    let launch_agent_path = launch_agent_path().ok_or_else(|| "无法读取 HOME 目录".to_string())?;
    let executable_path = current_executable_path()?;
    Ok(read_auto_launch_state_for_paths(
        &launch_agent_path,
        &executable_path,
    ))
}

#[tauri::command]
fn set_auto_launch_enabled(enabled: bool) -> Result<AutoLaunchState, String> {
    let launch_agent_path = launch_agent_path().ok_or_else(|| "无法读取 HOME 目录".to_string())?;
    let executable_path = current_executable_path()?;
    set_auto_launch_enabled_for_paths(enabled, &launch_agent_path, &executable_path)?;
    Ok(read_auto_launch_state_for_paths(
        &launch_agent_path,
        &executable_path,
    ))
}

#[tauri::command]
fn list_operation_log() -> Vec<OperationLogEntry> {
    operation_log_path()
        .map(|path| read_operation_log_from_path(&path, 50))
        .unwrap_or_default()
}

fn collect_node_snapshot() -> ToolSnapshot {
    let current = run_new_terminal_zsh("nvm current");
    let installed = run_tool_command("nvm ls --no-colors");
    let runtime_version = first_meaningful_line(&run_new_terminal_zsh("node -v").stdout);

    ToolSnapshot {
        name: "Node.js / nvm",
        available: current.success,
        current: first_meaningful_line(&current.stdout),
        runtime_version,
        version: None,
        installed: parse_nvm_versions(&installed.stdout),
        error: command_error(&current),
    }
}

fn validate_node_version_arg(version: &str) -> Result<String, String> {
    let value = version.trim();
    if value.is_empty() {
        return Err("Node 版本不能为空".to_string());
    }
    if value.len() > 80 {
        return Err("Node 版本过长".to_string());
    }
    if !value
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_' | '/' | '*'))
    {
        return Err("Node 版本包含非法字符".to_string());
    }
    Ok(value.to_string())
}

fn validate_sdkman_version_arg(version: &str) -> Result<String, String> {
    let value = version.trim();
    if value.is_empty() {
        return Err("SDKMAN 版本不能为空".to_string());
    }
    if value.len() > 120 {
        return Err("SDKMAN 版本过长".to_string());
    }
    if !value
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_' | '+'))
    {
        return Err("SDKMAN 版本包含非法字符".to_string());
    }
    Ok(value.to_string())
}

fn validate_python_version_arg(version: &str) -> Result<String, String> {
    let value = version.trim();
    if value.is_empty() {
        return Err("Python 版本不能为空".to_string());
    }
    if value.len() > 120 {
        return Err("Python 版本过长".to_string());
    }
    if !value
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_' | '+'))
    {
        return Err("Python 版本包含非法字符".to_string());
    }
    Ok(value.to_string())
}

fn execute_verified_operation<F>(
    action: &str,
    target: &str,
    command_label: &str,
    script: &str,
    verify: F,
) -> OperationLogEntry
where
    F: FnOnce() -> Result<String, String>,
{
    let result = run_tool_command(script);
    let verification = if result.success {
        verify()
    } else {
        Err(command_error(&result).unwrap_or_else(|| "命令执行失败".to_string()))
    };
    let success = result.success && verification.is_ok();
    let verification_message = match verification {
        Ok(actual) => format!("已验证当前设置：{actual}"),
        Err(error) if result.success => format!("切换命令已返回，但验证未通过：{error}"),
        Err(_) => String::new(),
    };
    let stderr = if verification_message.is_empty() || success {
        truncate_log_text(&result.stderr)
    } else if result.stderr.is_empty() {
        verification_message.clone()
    } else {
        truncate_log_text(&format!("{}\n{}", result.stderr, verification_message))
    };
    let stdout = if success {
        let command_output = truncate_log_text(&result.stdout);
        if command_output.is_empty() {
            verification_message
        } else {
            format!("{command_output}\n{verification_message}")
        }
    } else {
        truncate_log_text(&result.stdout)
    };
    let entry = OperationLogEntry {
        id: format!("op-{}", now_unix_millis()),
        timestamp_unix_seconds: now_unix_seconds(),
        action: action.to_string(),
        target: target.to_string(),
        command: command_label.to_string(),
        success,
        stdout,
        stderr,
        summary: operation_summary(action, target, success),
    };
    if let Some(path) = operation_log_path() {
        let _ = append_operation_log_to_path(&path, &entry);
    }
    entry
}

fn verify_node_default_version(expected: &str) -> Result<String, String> {
    let result = run_new_terminal_zsh("nvm current && node -v");
    if !result.success {
        return Err(
            command_error(&result).unwrap_or_else(|| "无法读取新终端 Node 版本".to_string())
        );
    }
    let versions = parse_plain_lines(&result.stdout, 2);
    if versions.iter().any(|version| version == expected) {
        let runtime = versions.last().map(String::as_str).unwrap_or(expected);
        Ok(format!("{expected}（新终端 node {runtime}）"))
    } else {
        Err(format!(
            "已设置 nvm 默认值，但新终端 Node 为 {}，目标值为 {expected}",
            versions.last().map(String::as_str).unwrap_or("未知")
        ))
    }
}

fn verify_java_default_version(expected: &str) -> Result<String, String> {
    let current =
        read_sdkman_current_java().ok_or_else(|| "无法读取 SDKMAN 当前 JDK 链接".to_string())?;
    if current == expected {
        Ok(current)
    } else {
        Err(format!(
            "SDKMAN 当前默认值为 {current}，目标值为 {expected}"
        ))
    }
}

fn verify_python_terminal_version(expected: &str) -> Result<String, String> {
    let result = run_tool_command("uv python pin --global");
    if !result.success {
        return Err(command_error(&result).unwrap_or_else(|| "无法读取 uv 全局 pin".to_string()));
    }
    let current =
        first_meaningful_line(&result.stdout).ok_or_else(|| "uv 全局 pin 为空".to_string())?;
    if current == expected {
        let migrated = migrate_legacy_uv_python_paths()?;
        let runtime = run_new_terminal_zsh("python --version");
        let reported = normalize_command_version_line(if runtime.stdout.is_empty() {
            &runtime.stderr
        } else {
            &runtime.stdout
        })
        .ok_or_else(|| "无法读取新终端中的 python 版本".to_string())?;
        if !reported.starts_with(expected) {
            return Err(format!(
                "uv 全局 pin 已为 {current}，但新终端 python 为 {reported}"
            ));
        }
        let migration_note = if migrated.is_empty() {
            String::new()
        } else {
            format!("；已清理固定 uv PATH：{}", migrated.join("、"))
        };
        Ok(format!(
            "{current}（新终端 python {reported}{migration_note}）"
        ))
    } else {
        Err(format!("uv 全局 pin 为 {current}，目标值为 {expected}"))
    }
}

fn operation_summary(action: &str, target: &str, success: bool) -> String {
    let status = if success { "成功" } else { "失败" };
    match action {
        "node.default" => format!("{status}设置默认 Node：{target}"),
        "java.default" => format!("{status}设置默认 JDK：{target}"),
        "python.global" => format!("{status}设置终端默认 Python：{target}"),
        _ => format!("{status}执行操作：{target}"),
    }
}

fn truncate_log_text(value: &str) -> String {
    const LIMIT: usize = 4000;
    let mut output: String = value.chars().take(LIMIT).collect();
    if value.chars().count() > LIMIT {
        output.push_str("\n... truncated ...");
    }
    output
}

fn operation_log_path() -> Option<PathBuf> {
    home_dir().map(|home| home.join(".mac-env").join("operation-log.jsonl"))
}

fn launch_agent_path() -> Option<PathBuf> {
    home_dir().map(|home| {
        home.join("Library")
            .join("LaunchAgents")
            .join(format!("{LAUNCH_AGENT_LABEL}.plist"))
    })
}

fn current_executable_path() -> Result<PathBuf, String> {
    env::current_exe().map_err(|error| format!("无法读取当前应用路径：{}", error))
}

fn set_auto_launch_enabled_for_paths(
    enabled: bool,
    launch_agent_path: &Path,
    executable_path: &Path,
) -> Result<(), String> {
    if enabled {
        if let Some(parent) = launch_agent_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("创建 LaunchAgents 目录失败：{}", error))?;
        }
        fs::write(launch_agent_path, build_launch_agent_plist(executable_path))
            .map_err(|error| format!("写入开机自启配置失败：{}", error))?;
    } else if launch_agent_path.exists() {
        fs::remove_file(launch_agent_path)
            .map_err(|error| format!("删除开机自启配置失败：{}", error))?;
    }
    Ok(())
}

fn read_auto_launch_state_for_paths(
    launch_agent_path: &Path,
    executable_path: &Path,
) -> AutoLaunchState {
    let content = fs::read_to_string(launch_agent_path).ok();
    let target_path = content
        .as_deref()
        .and_then(parse_launch_agent_program_argument);
    let executable_text = executable_path.display().to_string();
    let enabled = content.is_some();
    let valid = !enabled || target_path.as_deref() == Some(executable_text.as_str());
    let mut warnings = Vec::new();
    if enabled && !valid {
        warnings.push("开机自启已启用，但指向的不是当前应用路径。重新开启可更新路径。".to_string());
    }

    AutoLaunchState {
        enabled,
        launch_agent_path: launch_agent_path.display().to_string(),
        executable_path: executable_text,
        target_path,
        valid,
        warnings,
    }
}

fn build_launch_agent_plist(executable_path: &Path) -> String {
    let executable = escape_plist_xml(&executable_path.display().to_string());
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{LAUNCH_AGENT_LABEL}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{executable}</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <false/>
</dict>
</plist>
"#
    )
}

fn parse_launch_agent_program_argument(content: &str) -> Option<String> {
    let program_section = content.split("<key>ProgramArguments</key>").nth(1)?;
    let after_string = program_section.split("<string>").nth(1)?;
    let value = after_string.split("</string>").next()?;
    Some(unescape_plist_xml(value.trim()))
}

fn escape_plist_xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn unescape_plist_xml(value: &str) -> String {
    value
        .replace("&apos;", "'")
        .replace("&quot;", "\"")
        .replace("&gt;", ">")
        .replace("&lt;", "<")
        .replace("&amp;", "&")
}

fn append_operation_log_to_path(path: &Path, entry: &OperationLogEntry) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| format!("创建日志目录失败：{}", error))?;
    }
    let mut line =
        serde_json::to_string(entry).map_err(|error| format!("序列化日志失败：{}", error))?;
    line.push('\n');
    let mut options = fs::OpenOptions::new();
    options.create(true).append(true);
    options
        .open(path)
        .and_then(|mut file| file.write_all(line.as_bytes()))
        .map_err(|error| format!("写入操作日志失败：{}", error))
}

fn read_operation_log_from_path(path: &Path, limit: usize) -> Vec<OperationLogEntry> {
    let Ok(content) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut entries: Vec<OperationLogEntry> = content
        .lines()
        .filter_map(|line| serde_json::from_str::<OperationLogEntry>(line).ok())
        .collect();
    entries.sort_by(|left, right| {
        right
            .timestamp_unix_seconds
            .cmp(&left.timestamp_unix_seconds)
    });
    entries.truncate(limit);
    entries
}

fn collect_python_snapshot() -> ToolSnapshot {
    let version = run_tool_command("uv --version");
    let current = run_tool_command("uv python pin --global");
    let installed =
        run_tool_command("uv python list --only-installed --managed-python --output-format json");
    let runtime = run_new_terminal_zsh("python --version");
    let runtime_version = normalize_command_version_line(if runtime.stdout.is_empty() {
        &runtime.stderr
    } else {
        &runtime.stdout
    });
    let current_version = first_meaningful_line(&current.stdout);
    let installed_versions = parse_uv_python_versions(&installed.stdout);

    ToolSnapshot {
        name: "Python / uv",
        available: version.success,
        current: current_version,
        runtime_version,
        version: first_meaningful_line(&version.stdout),
        installed: installed_versions,
        error: command_error(&version),
    }
}

fn collect_java_snapshot() -> ToolSnapshot {
    let runtime = run_new_terminal_zsh("java -version");
    let runtime_version = normalize_command_version_line(if runtime.stdout.is_empty() {
        &runtime.stderr
    } else {
        &runtime.stdout
    });
    let mut current_version = read_sdkman_current_java();
    let mut installed_versions = list_sdkman_java_versions();
    let mut error = None;

    if current_version.is_none() {
        let current = run_tool_command("sdk current java");
        current_version = parse_sdk_current(&current.stdout);
        error = command_error(&current);
    }

    if installed_versions.is_empty() {
        let installed = run_tool_command("sdk list java");
        installed_versions = parse_sdk_java_lines(&installed.stdout);
    }

    if let Some(version) = &current_version {
        if !installed_versions.contains(version) {
            installed_versions.insert(0, version.clone());
        }
    }
    let available = current_version.is_some() || !installed_versions.is_empty();

    ToolSnapshot {
        name: "Java / SDKMAN",
        available,
        current: current_version,
        runtime_version,
        version: None,
        installed: installed_versions,
        error,
    }
}

fn normalize_command_version_line(output: &str) -> Option<String> {
    first_meaningful_line(output).map(|line| {
        line.trim()
            .strip_prefix("Python ")
            .unwrap_or(line.trim())
            .strip_prefix("openjdk ")
            .unwrap_or(line.trim().strip_prefix("Python ").unwrap_or(line.trim()))
            .to_string()
    })
}

fn read_sdkman_current_java() -> Option<String> {
    let current_path = sdkman_dir()?
        .join("candidates")
        .join("java")
        .join("current");
    let target = fs::read_link(&current_path).ok()?;
    target
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .map(String::from)
}

fn list_sdkman_java_versions() -> Vec<String> {
    let Some(java_dir) = sdkman_dir().map(|dir| dir.join("candidates").join("java")) else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(java_dir) else {
        return Vec::new();
    };
    let mut versions: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let file_type = entry.file_type().ok()?;
            if !file_type.is_dir() {
                return None;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if name == "current" || !is_version_token(&name) {
                None
            } else {
                Some(name)
            }
        })
        .collect();
    versions.sort();
    versions.dedup();
    versions
}

fn sdkman_dir() -> Option<PathBuf> {
    env::var_os("SDKMAN_DIR")
        .map(PathBuf::from)
        .or_else(|| home_dir().map(|home| home.join(".sdkman")))
        .filter(|path| path.exists())
}

fn run_tool_command(command: &str) -> ShellResult {
    let bootstrap = r#"
if [ -s "$HOME/.nvm/nvm.sh" ]; then . "$HOME/.nvm/nvm.sh"; fi
if [ -s "$HOME/.sdkman/bin/sdkman-init.sh" ]; then . "$HOME/.sdkman/bin/sdkman-init.sh"; fi
"#;
    run_zsh(&format!("{bootstrap}\n{command}"))
}

fn run_zsh(script: &str) -> ShellResult {
    run_zsh_mode("-lc", script, None)
}

fn run_new_terminal_zsh(script: &str) -> ShellResult {
    let startup_path = terminal_startup_path(
        &env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin:/usr/sbin:/sbin".to_string()),
    );
    run_zsh_mode("-lic", script, Some(&startup_path))
}

fn terminal_startup_path(inherited_path: &str) -> String {
    let entries: Vec<String> = parse_path_entries(inherited_path)
        .into_iter()
        .filter(|entry| !is_inherited_dynamic_path(entry))
        .collect();
    if entries.is_empty() {
        "/usr/bin:/bin:/usr/sbin:/sbin".to_string()
    } else {
        entries.join(":")
    }
}

fn is_inherited_dynamic_path(entry: &str) -> bool {
    entry.contains("/.nvm/versions/node/")
        || entry.contains("/.local/share/uv/python/")
        || entry.contains("/.sdkman/candidates/")
        || entry.contains("/.codex/tmp/")
        || entry.starts_with("/Applications/Codex.app/")
}

fn run_zsh_mode(mode: &str, script: &str, startup_path: Option<&str>) -> ShellResult {
    let mut command = Command::new("/bin/zsh");
    command
        .arg(mode)
        .arg(script)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(path) = startup_path {
        command.env("PATH", path);
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            return ShellResult {
                success: false,
                stdout: String::new(),
                stderr: error.to_string(),
            };
        }
    };
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let stdout_reader = thread::spawn(move || read_process_pipe(stdout));
    let stderr_reader = thread::spawn(move || read_process_pipe(stderr));

    let deadline = SystemTime::now() + Duration::from_secs(20);
    let (success, timed_out, wait_error) = loop {
        match child.try_wait() {
            Ok(Some(status)) => break (status.success(), false, None),
            Ok(None) if SystemTime::now() >= deadline => {
                let _ = child.kill();
                let wait_error = child.wait().err().map(|error| error.to_string());
                break (false, true, wait_error);
            }
            Ok(None) => thread::sleep(Duration::from_millis(50)),
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                break (false, false, Some(error.to_string()));
            }
        }
    };
    let stdout = stdout_reader.join().unwrap_or_default();
    let mut stderr = stderr_reader.join().unwrap_or_default();
    if timed_out {
        stderr = format!("命令执行超过 20 秒，已中止。\n{stderr}")
            .trim()
            .to_string();
    } else if let Some(error) = wait_error {
        stderr = format!("{error}\n{stderr}").trim().to_string();
    }
    ShellResult {
        success,
        stdout,
        stderr,
    }
}

fn migrate_legacy_uv_python_paths() -> Result<Vec<String>, String> {
    let Some(home) = home_dir() else {
        return Err("无法读取 HOME 目录".to_string());
    };
    let mut updated = Vec::new();

    for path in shell_config_paths(&home) {
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        let (next_content, removed) = migrate_legacy_uv_python_path_content(&content);
        if removed == 0 || next_content == content {
            continue;
        }
        let backup = backup_path_for(&path);
        fs::copy(&path, &backup)
            .map_err(|error| format!("创建 Python PATH 迁移备份失败：{}", error))?;
        write_config_atomically(&path, &next_content)?;
        updated.push(path.display().to_string());
    }

    Ok(updated)
}

fn migrate_legacy_uv_python_path_content(content: &str) -> (String, usize) {
    let mut removed = 0;
    let mut retained: Vec<String> = content
        .lines()
        .map(|line| {
            if let Some(rewritten) = migrate_legacy_uv_python_path_line(line) {
                removed += 1;
                rewritten
            } else {
                line.to_string()
            }
        })
        .collect();
    let priority_line = r#"export PATH="$HOME/.local/bin:$PATH""#;
    if removed > 0 && !retained.iter().any(|line| line.trim() == priority_line) {
        if let Some(index) = retained
            .iter()
            .position(|line| line.contains(r#""$HOME/.local/bin/env""#))
        {
            retained.insert(index + 1, priority_line.to_string());
        } else {
            retained.insert(0, priority_line.to_string());
        }
    }
    let mut result = retained.join("\n");
    if content.ends_with('\n') {
        result.push('\n');
    }
    (result, removed)
}

fn migrate_legacy_uv_python_path_line(line: &str) -> Option<String> {
    let indent_length = line.len() - line.trim_start().len();
    let trimmed = line.trim();
    let raw_value = trimmed.strip_prefix("export PATH=")?;
    if !raw_value.contains(".local/share/uv/python/") || !raw_value.contains("PATH") {
        return None;
    }

    let (quote, value) = match (raw_value.chars().next(), raw_value.chars().last()) {
        (Some('"'), Some('"')) => (Some('"'), &raw_value[1..raw_value.len() - 1]),
        (Some('\''), Some('\'')) => (Some('\''), &raw_value[1..raw_value.len() - 1]),
        _ if !raw_value.contains(char::is_whitespace) => (None, raw_value),
        _ => return None,
    };
    let retained: Vec<&str> = value
        .split(':')
        .filter(|entry| !entry.contains(".local/share/uv/python/"))
        .collect();
    if retained.len() == value.split(':').count() {
        return None;
    }

    let value = retained.join(":");
    let rewritten = if let Some(quote) = quote {
        format!("export PATH={quote}{value}{quote}")
    } else {
        format!("export PATH={value}")
    };
    Some(format!("{}{}", &line[..indent_length], rewritten))
}

fn read_process_pipe<R: Read>(pipe: Option<R>) -> String {
    let Some(mut pipe) = pipe else {
        return String::new();
    };
    let mut output = Vec::new();
    let _ = pipe.read_to_end(&mut output);
    String::from_utf8_lossy(&output).trim().to_string()
}

fn command_error(result: &ShellResult) -> Option<String> {
    if result.success {
        None
    } else if !result.stderr.is_empty() {
        Some(result.stderr.clone())
    } else if !result.stdout.is_empty() {
        Some(result.stdout.clone())
    } else {
        Some("command failed without output".to_string())
    }
}

fn load_shell_env() -> BTreeMap<String, String> {
    let output = run_new_terminal_zsh("env");
    output
        .stdout
        .lines()
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.to_string(), value.to_string()))
        .collect()
}

fn pick_env_vars(env_map: &BTreeMap<String, String>) -> Vec<EnvVarSnapshot> {
    let interesting = [
        "SHELL",
        "PATH",
        "JAVA_HOME",
        "NVM_DIR",
        "SDKMAN_DIR",
        "SDKMAN_CANDIDATES_DIR",
        "UV_CACHE_DIR",
        "VIRTUAL_ENV",
        "PYENV_ROOT",
        "HOMEBREW_PREFIX",
    ];

    interesting
        .iter()
        .filter_map(|key| {
            env_map.get(*key).map(|value| EnvVarSnapshot {
                key: (*key).to_string(),
                value: value.clone(),
            })
        })
        .collect()
}

fn parse_path_entries(path: &str) -> Vec<String> {
    path.split(':')
        .filter(|entry| !entry.trim().is_empty())
        .map(|entry| entry.to_string())
        .collect()
}

fn path_entry_snapshots(entries: &[String]) -> Vec<PathEntrySnapshot> {
    let mut seen = HashSet::new();
    let context = PathSourceContext::load();
    entries
        .iter()
        .map(|entry| {
            let duplicate = !seen.insert(entry.clone());
            let source = classify_path_entry(entry, &context);
            PathEntrySnapshot {
                value: entry.clone(),
                exists: Path::new(entry).exists(),
                duplicate,
                source_label: source.source_label,
                source_detail: source.source_detail,
                scope: source.scope,
                editable: source.editable,
                safe_to_persist: source.safe_to_persist,
            }
        })
        .collect()
}

impl PathSourceContext {
    fn load() -> Self {
        let home = home_dir();
        Self {
            system_sources: load_system_path_sources(),
            config_contents: load_config_contents(home.as_deref()),
            home,
        }
    }
}

struct PathEntrySource {
    source_label: String,
    source_detail: String,
    scope: String,
    editable: bool,
    safe_to_persist: bool,
}

fn classify_path_entry(entry: &str, context: &PathSourceContext) -> PathEntrySource {
    if entry.contains("/node_modules/.bin") {
        return path_entry_source(
            "npm 临时路径",
            "npm/yarn/pnpm 运行脚本时注入，目录可能随项目变化，不建议写入 shell 配置。",
            "runtime",
            false,
            false,
        );
    }
    if entry.contains("/.codex/tmp/") || entry.starts_with("/Applications/Codex.app/") {
        return path_entry_source(
            "Codex 运行路径",
            "Codex 会话临时注入，只对当前运行环境有意义。",
            "runtime",
            false,
            false,
        );
    }
    if entry.starts_with("/var/run/com.apple.security.cryptexd/") {
        return path_entry_source(
            "macOS Cryptex",
            "来自 macOS /etc/paths.d 的系统临时路径，有时目录不存在，通常不需要处理。",
            "system",
            false,
            false,
        );
    }
    if entry.contains("/.nvm/versions/node/") {
        return path_entry_source(
            "nvm 动态路径",
            "由 nvm 初始化脚本按当前 Node 版本生成，不建议写死到配置文件。",
            "manager",
            false,
            false,
        );
    }
    if entry.contains("/.sdkman/candidates/") {
        return path_entry_source(
            "SDKMAN 动态路径",
            "由 SDKMAN 初始化脚本按当前候选版本生成，不建议写死到配置文件。",
            "manager",
            false,
            false,
        );
    }
    if entry.ends_with("/.local/bin") {
        return path_entry_source(
            "uv 用户工具路径",
            "通常由 uv 的 shell env 脚本维护，保留在当前环境里即可。",
            "manager",
            false,
            false,
        );
    }
    if entry.contains("/.local/share/uv/python/") {
        return path_entry_source(
            "uv Python 动态路径",
            "由 uv 当前解析到的 Python 版本生成，不建议写死到配置文件。",
            "manager",
            false,
            false,
        );
    }
    if let Some(source) = context.system_sources.get(entry) {
        return path_entry_source(
            "系统路径",
            &format!("来自 {source}，应由 macOS 或系统级 paths.d 管理。"),
            "system",
            false,
            false,
        );
    }
    if let Some(config_path) = config_source_for_entry(entry, context) {
        return path_entry_source(
            "用户配置",
            &format!(
                "在 {} 中发现，可作为 mac-env 受控 PATH 前缀管理。",
                config_path.display()
            ),
            "user",
            true,
            true,
        );
    }
    if entry.starts_with("/opt/") {
        return path_entry_source(
            "第三方工具路径",
            "看起来来自第三方工具或包管理器；若目录不存在，可以考虑清理对应配置来源。",
            "unknown",
            true,
            true,
        );
    }

    path_entry_source(
        "未知来源",
        "未能定位来源；写入前请确认它不是临时运行时路径。",
        "unknown",
        true,
        true,
    )
}

fn path_entry_source(
    source_label: &str,
    source_detail: &str,
    scope: &str,
    editable: bool,
    safe_to_persist: bool,
) -> PathEntrySource {
    PathEntrySource {
        source_label: source_label.to_string(),
        source_detail: source_detail.to_string(),
        scope: scope.to_string(),
        editable,
        safe_to_persist,
    }
}

fn load_system_path_sources() -> BTreeMap<String, String> {
    let mut sources = BTreeMap::new();
    load_path_source_file(Path::new("/etc/paths"), &mut sources);
    if let Ok(entries) = fs::read_dir("/etc/paths.d") {
        for entry in entries.filter_map(Result::ok) {
            load_path_source_file(&entry.path(), &mut sources);
        }
    }
    sources
}

fn load_path_source_file(path: &Path, sources: &mut BTreeMap<String, String>) {
    let Ok(content) = fs::read_to_string(path) else {
        return;
    };
    for line in content.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        sources.insert(line.to_string(), path.display().to_string());
    }
}

fn load_config_contents(home: Option<&Path>) -> Vec<(PathBuf, String)> {
    let Some(home) = home else {
        return Vec::new();
    };
    shell_config_paths(home)
        .into_iter()
        .filter_map(|path| {
            fs::read_to_string(&path)
                .ok()
                .map(|content| (path, content))
        })
        .collect()
}

fn config_source_for_entry(entry: &str, context: &PathSourceContext) -> Option<PathBuf> {
    let variants = entry_variants_for_config_lookup(entry, context.home.as_deref());
    context
        .config_contents
        .iter()
        .find(|(_, content)| variants.iter().any(|variant| content.contains(variant)))
        .map(|(path, _)| path.clone())
}

fn entry_variants_for_config_lookup(entry: &str, home: Option<&Path>) -> Vec<String> {
    let mut variants = vec![entry.to_string()];
    let Some(home) = home.and_then(Path::to_str) else {
        return variants;
    };
    if let Some(rest) = entry.strip_prefix(home) {
        variants.push(format!("$HOME{rest}"));
        variants.push(format!("~{rest}"));
    }
    variants
}

fn parse_plain_lines(output: &str, limit: usize) -> Vec<String> {
    output
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .take(limit)
        .map(String::from)
        .collect()
}

fn first_meaningful_line(output: &str) -> Option<String> {
    parse_plain_lines(output, 1).into_iter().next()
}

fn parse_nvm_versions(output: &str) -> Vec<String> {
    output
        .lines()
        .map(strip_ansi)
        .map(|line| {
            line.replace("->", "")
                .replace('*', "")
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_string()
        })
        .filter(|line| line.starts_with('v') || line == "system")
        .collect()
}

fn parse_uv_python_versions(output: &str) -> Vec<String> {
    if let Ok(entries) = serde_json::from_str::<Vec<UvPythonListEntry>>(output) {
        return dedupe_versions(entries.into_iter().map(|entry| entry.version), 80);
    }

    dedupe_versions(
        output.lines().filter_map(|line| {
            let clean = strip_ansi(line);
            clean
                .split_whitespace()
                .next()
                .and_then(uv_python_version_from_key)
        }),
        80,
    )
}

fn uv_python_version_from_key(value: &str) -> Option<String> {
    let token = value.strip_prefix("cpython-").unwrap_or(value);
    let version = token.split('-').next().unwrap_or("");
    if is_version_token(version) {
        Some(version.to_string())
    } else {
        None
    }
}

fn dedupe_versions<I>(versions: I, limit: usize) -> Vec<String>
where
    I: IntoIterator<Item = String>,
{
    let mut seen = HashSet::new();
    let mut output = Vec::new();
    for version in versions {
        if seen.insert(version.clone()) {
            output.push(version);
        }
        if output.len() >= limit {
            break;
        }
    }
    output
}

fn is_version_token(token: &str) -> bool {
    !token.is_empty()
        && token.chars().any(|ch| ch.is_ascii_digit())
        && token
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_' | '+'))
}

fn parse_sdk_current(output: &str) -> Option<String> {
    output.lines().find_map(|line| {
        let clean = strip_ansi(line);
        let lower = clean.to_lowercase();
        if let Some(index) = lower.find("version ") {
            return sdkman_version_token(&clean[index + "version ".len()..]);
        }
        sdkman_version_token(&clean)
    })
}

fn parse_sdk_java_lines(output: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut versions = Vec::new();

    for line in output.lines().map(strip_ansi) {
        let trimmed = line.trim();
        let lower = trimmed.to_lowercase();
        let is_installed =
            trimmed.starts_with('>') || lower.contains("installed") || lower.contains("local only");
        if !is_installed {
            continue;
        }
        if let Some(version) = sdkman_version_from_line(trimmed) {
            if seen.insert(version.clone()) {
                versions.push(version);
            }
        }
        if versions.len() >= 80 {
            break;
        }
    }

    versions
}

fn sdkman_version_from_line(line: &str) -> Option<String> {
    line.split('|')
        .rev()
        .find_map(sdkman_version_token)
        .or_else(|| sdkman_version_token(line))
}

fn sdkman_version_token(value: &str) -> Option<String> {
    value
        .split_whitespace()
        .rev()
        .map(|token| {
            token.trim_matches(|ch: char| {
                matches!(
                    ch,
                    '*' | '>' | '<' | ',' | ';' | ':' | '(' | ')' | '[' | ']'
                )
            })
        })
        .find(|token| is_sdkman_version_token(token))
        .map(String::from)
}

fn is_sdkman_version_token(token: &str) -> bool {
    is_version_token(token)
}

fn strip_ansi(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\u{1b}' && chars.peek() == Some(&'[') {
            chars.next();
            for next in chars.by_ref() {
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            output.push(ch);
        }
    }
    output
}

fn validate_shell_config_target(target_path: &str) -> Result<PathBuf, String> {
    let Some(home) = home_dir() else {
        return Err("无法读取 HOME 目录".to_string());
    };
    let requested = expand_home_path(target_path, &home);
    let allowed = shell_config_paths(&home);

    if allowed.iter().any(|path| path == &requested) {
        Ok(requested)
    } else {
        Err("只能写入当前用户 home 下的 ~/.zshrc".to_string())
    }
}

fn expand_home_path(input: &str, home: &Path) -> PathBuf {
    if input == "~" {
        home.to_path_buf()
    } else if let Some(rest) = input.strip_prefix("~/") {
        home.join(rest)
    } else {
        PathBuf::from(input)
    }
}

fn shell_config_paths(home: &Path) -> Vec<PathBuf> {
    vec![home.join(".zshrc")]
}

fn zshrc_path() -> Result<PathBuf, String> {
    home_dir()
        .map(|home| home.join(".zshrc"))
        .ok_or_else(|| "无法读取 HOME 目录".to_string())
}

fn read_shell_config_state_for_path(target_path: &Path) -> ShellConfigState {
    let content = fs::read_to_string(target_path).unwrap_or_default();
    let exists = target_path.exists();
    let mut warnings = Vec::new();

    if let Some(block) = extract_managed_block(&content) {
        let (path_entries, env_vars) = parse_managed_block(block, &mut warnings);
        ShellConfigState {
            target_path: target_path.display().to_string(),
            exists,
            managed_block_present: true,
            load_source: "managed".to_string(),
            path_entries,
            env_vars,
            warnings,
        }
    } else {
        if exists {
            warnings.push(
                "该文件尚未启用 mac-env 受控区块。可以直接编辑原文，或在受控配置编辑中新增安全管理区块。"
                    .to_string(),
            );
        } else {
            warnings.push("该文件不存在。写入时会创建文件并添加 mac-env 受控区块。".to_string());
        }
        ShellConfigState {
            target_path: target_path.display().to_string(),
            exists,
            managed_block_present: false,
            load_source: if exists { "unmanaged" } else { "new" }.to_string(),
            path_entries: Vec::new(),
            env_vars: Vec::new(),
            warnings,
        }
    }
}

fn read_shell_file_document_for_path(target_path: &Path) -> Result<ShellFileDocument, String> {
    let content = match fs::read_to_string(target_path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(format!("读取配置文件失败：{}", error)),
    };

    Ok(ShellFileDocument {
        path: target_path.display().to_string(),
        exists: target_path.exists(),
        managed_block_present: extract_managed_block(&content).is_some(),
        content,
    })
}

fn save_shell_file_document_to_path(
    target_path: &Path,
    request: &ShellFileWriteRequest,
) -> Result<ShellFileWriteResult, String> {
    const MAX_CONFIG_BYTES: usize = 2 * 1024 * 1024;
    if request.content.len() > MAX_CONFIG_BYTES {
        return Err("配置文件过大，最多支持 2 MB".to_string());
    }
    if request.content.contains('\0') {
        return Err("配置文件不能包含空字符".to_string());
    }

    let current_content = match fs::read_to_string(target_path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(format!("读取配置文件失败：{}", error)),
    };
    if current_content != request.expected_content {
        return Err("文件已在应用外部发生变化，请重新载入后再保存，避免覆盖新内容。".to_string());
    }
    if current_content == request.content {
        return Ok(ShellFileWriteResult {
            path: target_path.display().to_string(),
            backup_path: None,
            changed: false,
            managed_block_present: extract_managed_block(&request.content).is_some(),
        });
    }

    let backup_path = if target_path.exists() {
        let backup = backup_path_for(target_path);
        fs::copy(target_path, &backup).map_err(|error| format!("创建备份失败：{}", error))?;
        Some(backup.display().to_string())
    } else {
        None
    };
    write_config_atomically(target_path, &request.content)?;

    Ok(ShellFileWriteResult {
        path: target_path.display().to_string(),
        backup_path,
        changed: true,
        managed_block_present: extract_managed_block(&request.content).is_some(),
    })
}

fn extract_managed_block(content: &str) -> Option<&str> {
    let start = content.find(MANAGED_START)?;
    let end_relative = content[start..].find(MANAGED_END)?;
    let end = start + end_relative + MANAGED_END.len();
    Some(&content[start..end])
}

fn parse_managed_block(
    block: &str,
    warnings: &mut Vec<String>,
) -> (Vec<String>, Vec<EditableEnvVar>) {
    let mut path_entries = Vec::new();
    let mut env_vars = Vec::new();

    for line in block.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, raw_value)) = parse_export_assignment(line) else {
            warnings.push(format!("无法解析受控区块中的配置行：{}", line));
            continue;
        };
        if key == "PATH" {
            path_entries = parse_managed_path_value(&raw_value);
        } else {
            env_vars.push(EditableEnvVar {
                key,
                value: unquote_shell_value(&raw_value),
            });
        }
    }

    (path_entries, env_vars)
}

fn parse_export_assignment(line: &str) -> Option<(String, String)> {
    let rest = line.strip_prefix("export ")?;
    let (key, value) = rest.split_once('=')?;
    let key = key.trim();
    if !is_valid_env_key(key) {
        return None;
    }
    Some((key.to_string(), value.trim().to_string()))
}

fn parse_managed_path_value(raw_value: &str) -> Vec<String> {
    let path_prefix = strip_path_suffix(raw_value);
    let unquoted = unquote_shell_value(path_prefix);
    parse_path_entries(&unquoted)
}

fn strip_path_suffix(value: &str) -> &str {
    let trimmed = value.trim();
    for suffix in [":\"$PATH\"", ":$PATH", ":'$PATH'"] {
        if let Some(prefix) = trimmed.strip_suffix(suffix) {
            return prefix;
        }
    }
    trimmed
}

fn unquote_shell_value(value: &str) -> String {
    let mut output = String::new();
    let mut chars = value.trim().chars().peekable();

    while let Some(ch) = chars.next() {
        match ch {
            '\'' => {
                for next in chars.by_ref() {
                    if next == '\'' {
                        break;
                    }
                    output.push(next);
                }
            }
            '"' => {
                for next in chars.by_ref() {
                    if next == '"' {
                        break;
                    }
                    output.push(next);
                }
            }
            '\\' => {
                if let Some(next) = chars.next() {
                    output.push(next);
                }
            }
            _ => output.push(ch),
        }
    }

    output
}

fn build_managed_environment_preview(
    target_path: &Path,
    request: &ManagedEnvironmentRequest,
) -> ManagedEnvironmentPreview {
    let mut warnings = Vec::new();
    let managed_block = build_managed_block(request, &mut warnings);
    let current_content = fs::read_to_string(target_path).unwrap_or_default();
    let next_content = install_managed_block(&current_content, &managed_block);
    let diff = simple_diff(&current_content, &next_content);

    ManagedEnvironmentPreview {
        target_path: target_path.display().to_string(),
        managed_block,
        diff,
        warnings,
        changed: current_content != next_content,
    }
}

fn apply_managed_environment_update_to_path(
    target_path: &Path,
    request: &ManagedEnvironmentRequest,
) -> Result<ManagedEnvironmentApplyResult, String> {
    let preview = build_managed_environment_preview(target_path, request);
    if !preview.changed {
        return Ok(ManagedEnvironmentApplyResult {
            target_path: preview.target_path,
            backup_path: None,
            changed: false,
            diff: preview.diff,
            warnings: preview.warnings,
        });
    }

    let current_content = fs::read_to_string(target_path).unwrap_or_default();
    let next_content = install_managed_block(&current_content, &preview.managed_block);
    let backup_path = if target_path.exists() {
        let backup = backup_path_for(target_path);
        fs::copy(target_path, &backup).map_err(|error| format!("创建备份失败：{}", error))?;
        Some(backup.display().to_string())
    } else {
        None
    };

    write_config_atomically(target_path, &next_content)?;

    Ok(ManagedEnvironmentApplyResult {
        target_path: preview.target_path,
        backup_path,
        changed: true,
        diff: preview.diff,
        warnings: preview.warnings,
    })
}

fn build_managed_block(request: &ManagedEnvironmentRequest, warnings: &mut Vec<String>) -> String {
    let path_entries = sanitize_path_entries(&request.path_entries, warnings);
    let env_vars = sanitize_env_vars(&request.env_vars, warnings);

    let mut lines = vec![
        MANAGED_START.to_string(),
        "# Managed by mac-env. Use the app to update this block.".to_string(),
    ];

    if !path_entries.is_empty() {
        lines.push(format!(
            "export PATH={}:\"$PATH\"",
            shell_quote(&path_entries.join(":"))
        ));
    }

    for env_var in env_vars {
        lines.push(format!(
            "export {}={}",
            env_var.key,
            shell_quote(&env_var.value)
        ));
    }

    lines.push(MANAGED_END.to_string());
    lines.join("\n")
}

fn sanitize_path_entries(entries: &[String], warnings: &mut Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut sanitized = Vec::new();
    let system_sources = load_system_path_sources();

    for raw in entries {
        let entry = raw.trim();
        if entry.is_empty() {
            continue;
        }
        if entry.contains('\0') || entry.contains('\n') || entry.contains('\r') {
            warnings.push(format!("已跳过包含非法字符的 PATH 条目：{}", entry));
            continue;
        }
        if !seen.insert(entry.to_string()) {
            warnings.push(format!("已跳过重复 PATH 条目：{}", entry));
            continue;
        }
        if let Some(reason) = path_persist_skip_reason(entry, &system_sources) {
            warnings.push(format!(
                "已跳过不应持久化的 PATH 条目：{}（{}）",
                entry, reason
            ));
            continue;
        }
        if !Path::new(entry).exists() {
            warnings.push(format!("PATH 条目不存在：{}", entry));
        }
        sanitized.push(entry.to_string());
    }

    sanitized
}

fn path_persist_skip_reason(
    entry: &str,
    system_sources: &BTreeMap<String, String>,
) -> Option<String> {
    if entry.contains("/node_modules/.bin") {
        return Some("npm 临时路径".to_string());
    }
    if entry.contains("/.codex/tmp/") || entry.starts_with("/Applications/Codex.app/") {
        return Some("Codex 运行路径".to_string());
    }
    if entry.starts_with("/var/run/com.apple.security.cryptexd/") {
        return Some("macOS Cryptex 系统路径".to_string());
    }
    if entry.contains("/.nvm/versions/node/") {
        return Some("nvm 动态路径".to_string());
    }
    if entry.contains("/.sdkman/candidates/") {
        return Some("SDKMAN 动态路径".to_string());
    }
    if entry.ends_with("/.local/bin") {
        return Some("uv shell env 动态路径".to_string());
    }
    if entry.contains("/.local/share/uv/python/") {
        return Some("uv Python 版本动态路径".to_string());
    }
    system_sources
        .get(entry)
        .map(|source| format!("系统 paths.d 来源：{source}"))
}

fn sanitize_env_vars(
    env_vars: &[EditableEnvVar],
    warnings: &mut Vec<String>,
) -> Vec<EditableEnvVar> {
    let mut seen = HashSet::new();
    let mut sanitized = Vec::new();

    for env_var in env_vars {
        let key = env_var.key.trim();
        if key.is_empty() {
            continue;
        }
        if key == "PATH" {
            warnings.push("PATH 由 PATH 编辑器管理，已跳过变量列表里的 PATH".to_string());
            continue;
        }
        if !is_valid_env_key(key) {
            warnings.push(format!("已跳过非法变量名：{}", key));
            continue;
        }
        if !seen.insert(key.to_string()) {
            warnings.push(format!("已跳过重复变量：{}", key));
            continue;
        }
        if env_var.value.contains('\0')
            || env_var.value.contains('\n')
            || env_var.value.contains('\r')
        {
            warnings.push(format!("已跳过包含非法字符的变量：{}", key));
            continue;
        }

        sanitized.push(EditableEnvVar {
            key: key.to_string(),
            value: env_var.value.clone(),
        });
    }

    sanitized
}

fn is_valid_env_key(key: &str) -> bool {
    let mut chars = key.chars();
    match chars.next() {
        Some(first) if first == '_' || first.is_ascii_alphabetic() => {}
        _ => return false,
    }
    chars.all(|ch| ch == '_' || ch.is_ascii_alphanumeric())
}

fn shell_quote(value: &str) -> String {
    if value.is_empty() {
        "''".to_string()
    } else {
        format!("'{}'", value.replace('\'', "'\\''"))
    }
}

fn install_managed_block(current_content: &str, managed_block: &str) -> String {
    if let Some(start) = current_content.find(MANAGED_START) {
        if let Some(end_relative) = current_content[start..].find(MANAGED_END) {
            let end = start + end_relative + MANAGED_END.len();
            let before = current_content[..start].trim_end_matches('\n');
            let after = current_content[end..].trim_start_matches('\n');
            return join_config_sections(before, managed_block, after);
        }
    }

    let before = current_content.trim_end_matches('\n');
    join_config_sections(before, managed_block, "")
}

fn join_config_sections(before: &str, managed_block: &str, after: &str) -> String {
    let mut next = String::new();
    if !before.is_empty() {
        next.push_str(before);
        next.push_str("\n\n");
    }
    next.push_str(managed_block);
    next.push('\n');
    if !after.is_empty() {
        next.push('\n');
        next.push_str(after);
        if !after.ends_with('\n') {
            next.push('\n');
        }
    }
    next
}

fn simple_diff(before: &str, after: &str) -> Vec<String> {
    if before == after {
        return Vec::new();
    }

    let before_lines: Vec<&str> = before.lines().collect();
    let after_lines: Vec<&str> = after.lines().collect();
    let mut prefix_len = 0;
    while prefix_len < before_lines.len()
        && prefix_len < after_lines.len()
        && before_lines[prefix_len] == after_lines[prefix_len]
    {
        prefix_len += 1;
    }
    let mut suffix_len = 0;
    while suffix_len < before_lines.len() - prefix_len
        && suffix_len < after_lines.len() - prefix_len
        && before_lines[before_lines.len() - 1 - suffix_len]
            == after_lines[after_lines.len() - 1 - suffix_len]
    {
        suffix_len += 1;
    }
    let mut diff = Vec::new();
    for line in &before_lines[prefix_len..before_lines.len() - suffix_len] {
        diff.push(format!("-{}", line));
    }
    for line in &after_lines[prefix_len..after_lines.len() - suffix_len] {
        diff.push(format!("+{}", line));
        if diff.len() >= 300 {
            diff.push("... diff truncated ...".to_string());
            break;
        }
    }

    diff
}

fn write_config_atomically(target_path: &Path, content: &str) -> Result<(), String> {
    let write_target = if fs::symlink_metadata(target_path)
        .map(|metadata| metadata.file_type().is_symlink())
        .unwrap_or(false)
    {
        fs::canonicalize(target_path).map_err(|error| format!("解析配置文件链接失败：{}", error))?
    } else {
        target_path.to_path_buf()
    };
    let parent = write_target
        .parent()
        .ok_or_else(|| "目标配置目录无效".to_string())?;
    fs::create_dir_all(parent).map_err(|error| format!("创建配置目录失败：{}", error))?;

    let file_name = write_target
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("shell-config");
    let temporary_path = parent.join(format!(".{file_name}.mac-env.tmp-{}", now_unix_millis()));
    let result = (|| {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true).mode(0o600);
        let mut temporary = options
            .open(&temporary_path)
            .map_err(|error| format!("创建临时配置文件失败：{}", error))?;
        temporary
            .write_all(content.as_bytes())
            .map_err(|error| format!("写入临时配置文件失败：{}", error))?;
        temporary
            .sync_all()
            .map_err(|error| format!("同步临时配置文件失败：{}", error))?;

        if let Ok(metadata) = fs::metadata(&write_target) {
            fs::set_permissions(&temporary_path, metadata.permissions())
                .map_err(|error| format!("保留配置文件权限失败：{}", error))?;
        }
        fs::rename(&temporary_path, &write_target)
            .map_err(|error| format!("替换配置文件失败：{}", error))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary_path);
    }
    result
}

fn backup_path_for(target_path: &Path) -> PathBuf {
    let timestamp = now_unix_millis();
    let file_name = target_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("shell-config");
    let mut candidate =
        target_path.with_file_name(format!("{file_name}.mac-env.backup-{timestamp}"));
    let mut suffix = 1;
    while candidate.exists() {
        candidate =
            target_path.with_file_name(format!("{file_name}.mac-env.backup-{timestamp}-{suffix}"));
        suffix += 1;
    }
    candidate
}

fn list_config_backups_for_path(target_path: &Path) -> Vec<ConfigBackupSnapshot> {
    let Some(parent) = target_path.parent() else {
        return Vec::new();
    };
    let prefix = backup_file_prefix(target_path);
    let mut backups: Vec<ConfigBackupSnapshot> = fs::read_dir(parent)
        .ok()
        .into_iter()
        .flat_map(|entries| entries.filter_map(Result::ok))
        .filter_map(|entry| {
            let path = entry.path();
            let file_name = path.file_name()?.to_str()?;
            if !file_name.starts_with(&prefix) {
                return None;
            }
            let metadata = fs::metadata(&path).ok();
            Some(ConfigBackupSnapshot {
                path: path.display().to_string(),
                modified_unix_seconds: metadata
                    .as_ref()
                    .and_then(|data| data.modified().ok())
                    .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                    .map(|duration| duration.as_secs()),
                size_bytes: metadata.map(|data| data.len()),
            })
        })
        .collect();

    backups.sort_by(|left, right| right.modified_unix_seconds.cmp(&left.modified_unix_seconds));
    backups
}

fn validate_backup_target(target_path: &Path, backup_path: &str) -> Result<PathBuf, String> {
    let requested = PathBuf::from(backup_path);
    let Some(target_parent) = target_path.parent() else {
        return Err("目标配置文件路径无效".to_string());
    };
    if requested.parent() != Some(target_parent) {
        return Err("备份文件必须与目标配置文件位于同一目录".to_string());
    }
    let Some(file_name) = requested.file_name().and_then(|name| name.to_str()) else {
        return Err("备份文件名无效".to_string());
    };
    if !file_name.starts_with(&backup_file_prefix(target_path)) {
        return Err("备份文件不是 mac-env 为该配置生成的备份".to_string());
    }
    if !requested.exists() {
        return Err("备份文件不存在".to_string());
    }
    Ok(requested)
}

fn restore_config_backup_for_path(
    target_path: &Path,
    backup_path: &Path,
) -> Result<RestoreBackupResult, String> {
    let pre_restore_backup_path = if target_path.exists() {
        let backup = backup_path_for(target_path);
        fs::copy(target_path, &backup).map_err(|error| format!("创建恢复前备份失败：{}", error))?;
        Some(backup.display().to_string())
    } else {
        None
    };
    let backup_content =
        fs::read_to_string(backup_path).map_err(|error| format!("读取备份失败：{}", error))?;
    write_config_atomically(target_path, &backup_content)
        .map_err(|error| format!("恢复备份失败：{}", error))?;

    Ok(RestoreBackupResult {
        target_path: target_path.display().to_string(),
        backup_path: backup_path.display().to_string(),
        pre_restore_backup_path,
    })
}

fn backup_file_prefix(target_path: &Path) -> String {
    let file_name = target_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("shell-config");
    format!("{file_name}.mac-env.backup-")
}

fn collect_config_files() -> Vec<ConfigFileSnapshot> {
    let Some(home) = home_dir() else {
        return Vec::new();
    };

    vec![config_file_snapshot(&home.join(".zshrc"))]
}

fn config_file_snapshot(path: &Path) -> ConfigFileSnapshot {
    let metadata = fs::metadata(path).ok();
    let content = fs::read_to_string(path).unwrap_or_default();
    ConfigFileSnapshot {
        path: path.display().to_string(),
        exists: metadata.is_some(),
        managed_block_present: has_managed_block(&content),
        size_bytes: metadata.as_ref().map(|data| data.len()),
        modified_unix_seconds: metadata
            .and_then(|data| data.modified().ok())
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_secs()),
    }
}

fn has_managed_block(content: &str) -> bool {
    content.contains(MANAGED_START) && content.contains(MANAGED_END)
}

fn home_dir() -> Option<PathBuf> {
    env::var_os("HOME").map(PathBuf::from)
}

fn now_unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}

fn now_unix_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or_default()
}

fn setup_desktop_app(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let show = MenuItem::with_id(app, "show-main-window", "显示主窗口", true, None::<&str>)?;
    let hide = MenuItem::with_id(app, "hide-main-window", "隐藏到后台", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit-app", "退出 mac-env", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let tray_menu = Menu::with_items(app, &[&show, &hide, &separator, &quit])?;

    let mut tray = TrayIconBuilder::with_id("mac-env")
        .tooltip("mac-env")
        .title("env")
        .menu(&tray_menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show-main-window" => show_main_window(app),
            "hide-main-window" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.hide();
                }
            }
            "quit-app" => app.exit(0),
            _ => {}
        });

    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

fn show_main_window<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(
            tauri_plugin_log::Builder::default()
                .level(log::LevelFilter::Info)
                .build(),
        )
        .setup(setup_desktop_app)
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            collect_environment_snapshot,
            preview_managed_environment_update,
            apply_managed_environment_update,
            list_config_backups,
            restore_config_backup,
            read_shell_config_state,
            read_zshrc_document,
            save_zshrc_document,
            set_node_default_version,
            set_java_default_version,
            set_python_global_version,
            get_auto_launch_state,
            set_auto_launch_enabled,
            list_operation_log
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_path_entries_without_empty_values() {
        assert_eq!(
            parse_path_entries("/usr/bin::/opt/homebrew/bin:"),
            vec!["/usr/bin", "/opt/homebrew/bin"]
        );
    }

    #[test]
    fn detects_managed_config_block() {
        let content =
            format!("export PATH=/usr/bin\n{MANAGED_START}\nexport FOO=bar\n{MANAGED_END}");
        assert!(has_managed_block(&content));
        assert!(!has_managed_block("export PATH=/usr/bin"));
    }

    #[test]
    fn parses_nvm_versions_from_common_output() {
        let output =
            "       v18.20.4\n->     v20.15.0\n         system\ndefault -> 20 (-> v20.15.0)";
        assert_eq!(
            parse_nvm_versions(output),
            vec!["v18.20.4", "v20.15.0", "system"]
        );
    }

    #[test]
    fn parses_uv_python_versions_from_json_and_text() {
        let json = r#"[
          {"key":"cpython-3.12.13-macos-aarch64-none","version":"3.12.13"},
          {"key":"cpython-3.11.15-macos-aarch64-none","version":"3.11.15"},
          {"key":"cpython-3.11.15-macos-aarch64-none","version":"3.11.15"}
        ]"#;
        assert_eq!(parse_uv_python_versions(json), vec!["3.12.13", "3.11.15"]);

        let text = "cpython-3.12.13-macos-aarch64-none /tmp/python\ncpython-3.10.20-macos-aarch64-none /tmp/python";
        assert_eq!(parse_uv_python_versions(text), vec!["3.12.13", "3.10.20"]);
    }

    #[test]
    fn parses_sdk_current_version() {
        let output = "Using java version 21.0.4-tem in this shell.";
        assert_eq!(parse_sdk_current(output), Some("21.0.4-tem".to_string()));
        assert_eq!(
            parse_sdk_current("Current default java version 17.0.12-tem"),
            Some("17.0.12-tem".to_string())
        );
    }

    #[test]
    fn parses_sdk_java_versions_from_installed_table() {
        let output = r#"
================================================================================
     |     | 17.0.12      | tem     | installed  | 17.0.12-tem
     | >>> | 21.0.4       | tem     | installed  | 21.0.4-tem
     |     | 22.0.2       | oracle  | local only | 22.0.2-oracle
     |     | 23.0.1       | tem     |            | 23.0.1-tem
================================================================================
"#;

        assert_eq!(
            parse_sdk_java_lines(output),
            vec!["17.0.12-tem", "21.0.4-tem", "22.0.2-oracle"]
        );
    }

    #[test]
    fn collects_environment_snapshot_without_panicking() {
        let snapshot = collect_environment_snapshot();
        assert!(snapshot.generated_at_unix_seconds > 0);
        assert_eq!(snapshot.config_files.len(), 1);
    }

    #[test]
    fn quotes_shell_values_safely() {
        assert_eq!(shell_quote(""), "''");
        assert_eq!(shell_quote("hello world"), "'hello world'");
        assert_eq!(shell_quote("it's"), "'it'\\''s'");
    }

    #[test]
    fn drains_large_command_output_without_waiting_for_pipe_capacity() {
        let result = run_zsh("yes x | head -c 200000");
        assert!(result.success);
        assert!(result.stdout.len() > 100_000);
    }

    #[test]
    fn removes_parent_runtime_paths_before_loading_a_new_terminal() {
        let inherited = concat!(
            "/Users/me/.nvm/versions/node/v18.0.0/bin:",
            "/Users/me/.local/share/uv/python/cpython-3.10-macos-aarch64-none/bin:",
            "/Users/me/.sdkman/candidates/java/current/bin:",
            "/Users/me/.local/bin:/opt/homebrew/bin:",
            "/Applications/Codex.app/Contents/Resources"
        );

        assert_eq!(
            terminal_startup_path(inherited),
            "/Users/me/.local/bin:/opt/homebrew/bin"
        );
        assert_eq!(
            terminal_startup_path("/Users/me/.nvm/versions/node/v18.0.0/bin"),
            "/usr/bin:/bin:/usr/sbin:/sbin"
        );
    }

    #[test]
    fn installs_managed_block_without_touching_surrounding_content() {
        let current = "export FOO=bar\n\n# >>> mac-env managed >>>\nold\n# <<< mac-env managed <<<\n\nalias ll='ls -la'\n";
        let next = install_managed_block(current, "new block");
        assert!(next.contains("export FOO=bar"));
        assert!(next.contains("new block"));
        assert!(next.contains("alias ll='ls -la'"));
        assert!(!next.contains("\nold\n"));
    }

    #[test]
    fn diff_does_not_report_unchanged_trailing_content_after_insertion() {
        let before = "export BEFORE=1\nalias ll='ls -la'\n";
        let after = "export BEFORE=1\nmanaged block\nalias ll='ls -la'\n";
        let diff = simple_diff(before, after);

        assert_eq!(diff, vec!["+managed block"]);
    }

    #[test]
    fn reads_managed_config_state_from_target_file() {
        let path = temp_config_path("managed-state");
        let request = ManagedEnvironmentRequest {
            target_path: path.display().to_string(),
            path_entries: vec!["/custom/bin".to_string()],
            env_vars: vec![EditableEnvVar {
                key: "JAVA_HOME".to_string(),
                value: "/Library/Java/Home".to_string(),
            }],
        };
        let managed_block = build_managed_block(&request, &mut Vec::new());
        fs::write(&path, format!("export BEFORE=1\n\n{managed_block}\n")).unwrap();

        let state = read_shell_config_state_for_path(&path);
        assert!(state.managed_block_present);
        assert_eq!(state.load_source, "managed");
        assert_eq!(state.path_entries, vec!["/custom/bin"]);
        assert_eq!(state.env_vars[0].key, "JAVA_HOME");
        assert_eq!(state.env_vars[0].value, "/Library/Java/Home");
    }

    #[test]
    fn reports_unmanaged_config_state_without_parsing_user_exports() {
        let path = temp_config_path("unmanaged-state");
        fs::write(
            &path,
            "export SECRET_TOKEN=abc\nexport PATH=/tmp/bin:$PATH\n",
        )
        .unwrap();

        let state = read_shell_config_state_for_path(&path);
        assert!(!state.managed_block_present);
        assert_eq!(state.load_source, "unmanaged");
        assert!(state.path_entries.is_empty());
        assert!(state.env_vars.is_empty());
        assert!(state
            .warnings
            .iter()
            .any(|warning| warning.contains("尚未启用 mac-env 受控区块")));
    }

    #[test]
    fn validates_node_version_argument() {
        assert_eq!(validate_node_version_arg("v20.15.0").unwrap(), "v20.15.0");
        assert_eq!(validate_node_version_arg("lts/*").unwrap(), "lts/*");
        assert!(validate_node_version_arg("20; rm -rf /").is_err());
        assert!(validate_node_version_arg("").is_err());
    }

    #[test]
    fn validates_sdkman_version_argument() {
        assert_eq!(
            validate_sdkman_version_arg("21.0.4-tem").unwrap(),
            "21.0.4-tem"
        );
        assert_eq!(
            validate_sdkman_version_arg("17.0.12_amzn+local").unwrap(),
            "17.0.12_amzn+local"
        );
        assert!(validate_sdkman_version_arg("21.0.4-tem; rm -rf /").is_err());
        assert!(validate_sdkman_version_arg("").is_err());
    }

    #[test]
    fn validates_python_version_argument() {
        assert_eq!(validate_python_version_arg("3.12.13").unwrap(), "3.12.13");
        assert_eq!(
            validate_python_version_arg("cpython-3.12.13-macos-aarch64-none").unwrap(),
            "cpython-3.12.13-macos-aarch64-none"
        );
        assert!(validate_python_version_arg("3.12; rm -rf /").is_err());
        assert!(validate_python_version_arg("").is_err());
    }

    #[test]
    fn builds_and_reads_launch_agent_state() {
        let path = temp_config_path("launch-agent").with_file_name("com.liuzepeng.macenv.plist");
        let executable = PathBuf::from("/Applications/mac-env.app/Contents/MacOS/mac-env");

        set_auto_launch_enabled_for_paths(true, &path, &executable).unwrap();
        let content = fs::read_to_string(&path).unwrap();
        assert!(content.contains(LAUNCH_AGENT_LABEL));
        assert!(content.contains("<key>RunAtLoad</key>"));

        let state = read_auto_launch_state_for_paths(&path, &executable);
        assert!(state.enabled);
        assert!(state.valid);
        assert_eq!(
            state.target_path,
            Some("/Applications/mac-env.app/Contents/MacOS/mac-env".to_string())
        );

        let moved_executable = PathBuf::from("/tmp/mac-env");
        let moved_state = read_auto_launch_state_for_paths(&path, &moved_executable);
        assert!(moved_state.enabled);
        assert!(!moved_state.valid);
        assert!(!moved_state.warnings.is_empty());

        set_auto_launch_enabled_for_paths(false, &path, &executable).unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn escapes_launch_agent_plist_values() {
        let executable = PathBuf::from("/Applications/A&B <test>.app/Contents/MacOS/mac-env");
        let plist = build_launch_agent_plist(&executable);
        assert!(plist.contains("A&amp;B &lt;test&gt;.app"));
        assert_eq!(
            parse_launch_agent_program_argument(&plist),
            Some("/Applications/A&B <test>.app/Contents/MacOS/mac-env".to_string())
        );
    }

    #[test]
    fn appends_and_reads_operation_logs_newest_first() {
        let path = temp_config_path("ops").with_file_name("operation-log.jsonl");
        let first = OperationLogEntry {
            id: "op-1".to_string(),
            timestamp_unix_seconds: 1,
            action: "node.default".to_string(),
            target: "v18.0.0".to_string(),
            command: "nvm alias default v18.0.0".to_string(),
            success: true,
            stdout: "ok".to_string(),
            stderr: String::new(),
            summary: "成功设置默认 Node：v18.0.0".to_string(),
        };
        let second = OperationLogEntry {
            id: "op-2".to_string(),
            timestamp_unix_seconds: 2,
            target: "v20.0.0".to_string(),
            summary: "成功设置默认 Node：v20.0.0".to_string(),
            ..first.clone()
        };

        append_operation_log_to_path(&path, &first).unwrap();
        append_operation_log_to_path(&path, &second).unwrap();

        let entries = read_operation_log_from_path(&path, 10);
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].id, "op-2");
        assert_eq!(entries[1].id, "op-1");
    }

    #[test]
    fn previews_and_applies_managed_environment_update_with_backup() {
        let path = temp_config_path("apply");
        fs::write(&path, "export EXISTING=1\n").unwrap();
        let request = ManagedEnvironmentRequest {
            target_path: path.display().to_string(),
            path_entries: vec![
                "/usr/bin".to_string(),
                "/usr/bin".to_string(),
                "/definitely/missing/mac-env-test".to_string(),
            ],
            env_vars: vec![
                EditableEnvVar {
                    key: "JAVA_HOME".to_string(),
                    value: "/Library/Java/Home".to_string(),
                },
                EditableEnvVar {
                    key: "BAD-KEY".to_string(),
                    value: "ignored".to_string(),
                },
            ],
        };

        let preview = build_managed_environment_preview(&path, &request);
        assert!(preview.changed);
        assert!(preview
            .managed_block
            .contains("export PATH='/definitely/missing/mac-env-test':\"$PATH\""));
        assert!(preview
            .managed_block
            .contains("export JAVA_HOME='/Library/Java/Home'"));
        assert!(preview
            .warnings
            .iter()
            .any(|warning| warning.contains("重复 PATH")));
        assert!(preview
            .warnings
            .iter()
            .any(|warning| warning.contains("不应持久化")));
        assert!(preview
            .warnings
            .iter()
            .any(|warning| warning.contains("非法变量名")));

        let result = apply_managed_environment_update_to_path(&path, &request).unwrap();
        assert!(result.changed);
        assert!(result.backup_path.is_some());
        let written = fs::read_to_string(&path).unwrap();
        assert!(written.contains(MANAGED_START));
        assert!(written.contains("export EXISTING=1"));

        let second = apply_managed_environment_update_to_path(&path, &request).unwrap();
        assert!(!second.changed);
        assert!(second.backup_path.is_none());
    }

    #[test]
    fn preserves_environment_variable_whitespace_in_managed_blocks() {
        let request = ManagedEnvironmentRequest {
            target_path: "/tmp/.zshrc".to_string(),
            path_entries: Vec::new(),
            env_vars: vec![EditableEnvVar {
                key: "PROMPT_PART".to_string(),
                value: "  value  ".to_string(),
            }],
        };
        let block = build_managed_block(&request, &mut Vec::new());

        assert!(block.contains("export PROMPT_PART='  value  '"));
    }

    #[test]
    fn migrates_legacy_uv_python_path_exports_to_stable_bin_priority() {
        let content = concat!(
            ". \"$HOME/.local/bin/env\"\n",
            "export PATH=\"$HOME/.local/share/uv/python/cpython-3.10-macos-aarch64-none/bin:$PATH\"\n",
            "export PATH=\"$HOME/custom/bin:$HOME/.local/share/uv/python/cpython-3.11-macos-aarch64-none/bin:$PATH\"\n",
            "export PATH=\"/opt/custom/bin:$PATH\"\n",
            "export UV_CACHE_DIR=\"$HOME/.local/share/uv/python/cache\"\n",
        );

        let (next, removed) = migrate_legacy_uv_python_path_content(content);

        assert_eq!(removed, 2);
        assert!(!next.contains("cpython-3.10-macos-aarch64-none/bin"));
        assert!(!next.contains("cpython-3.11-macos-aarch64-none/bin"));
        assert!(next.contains("export PATH=\"$HOME/.local/bin:$PATH\""));
        assert!(next.contains("export PATH=\"$HOME/custom/bin:$PATH\""));
        assert!(next.contains("export PATH=\"/opt/custom/bin:$PATH\""));
        assert!(next.contains("export UV_CACHE_DIR="));
    }

    #[test]
    fn atomically_writes_config_and_preserves_existing_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let path = temp_config_path("atomic-write");
        fs::write(&path, "old\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();

        write_config_atomically(&path, "new\n").unwrap();

        assert_eq!(fs::read_to_string(&path).unwrap(), "new\n");
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o640
        );
        let temp_prefix = format!(
            ".{}.mac-env.tmp-",
            path.file_name().unwrap().to_string_lossy()
        );
        assert!(!fs::read_dir(path.parent().unwrap()).unwrap().any(|entry| {
            entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(&temp_prefix)
        }));
    }

    #[test]
    fn atomically_writes_through_existing_config_symlinks() {
        use std::os::unix::fs::symlink;

        let path = temp_config_path("atomic-symlink");
        let real_path = path.with_file_name("dotfiles-zshrc");
        fs::write(&real_path, "old\n").unwrap();
        symlink(&real_path, &path).unwrap();

        write_config_atomically(&path, "new\n").unwrap();

        assert!(fs::symlink_metadata(&path)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(fs::read_to_string(&real_path).unwrap(), "new\n");
    }

    #[test]
    fn classifies_runtime_and_manager_path_entries_as_not_persistent() {
        let context = PathSourceContext {
            system_sources: BTreeMap::new(),
            config_contents: Vec::new(),
            home: None,
        };

        let npm = classify_path_entry("/Users/me/project/node_modules/.bin", &context);
        assert_eq!(npm.scope, "runtime");
        assert!(!npm.safe_to_persist);

        let nvm = classify_path_entry("/Users/me/.nvm/versions/node/v20.15.0/bin", &context);
        assert_eq!(nvm.scope, "manager");
        assert!(!nvm.safe_to_persist);

        let uv = classify_path_entry(
            "/Users/me/.local/share/uv/python/cpython-3.12-macos-aarch64-none/bin",
            &context,
        );
        assert_eq!(uv.scope, "manager");
        assert!(!uv.safe_to_persist);

        let mut warnings = Vec::new();
        assert!(sanitize_path_entries(&[uv_path()], &mut warnings).is_empty());
        assert!(warnings.iter().any(|warning| warning.contains("uv Python")));
    }

    #[test]
    fn lists_and_restores_config_backups() {
        let path = temp_config_path("restore");
        fs::write(&path, "current\n").unwrap();
        let backup = backup_path_for(&path);
        fs::write(&backup, "backup\n").unwrap();

        let backups = list_config_backups_for_path(&path);
        assert_eq!(backups.len(), 1);
        assert_eq!(backups[0].path, backup.display().to_string());

        let result = restore_config_backup_for_path(&path, &backup).unwrap();
        assert_eq!(result.backup_path, backup.display().to_string());
        assert!(result.pre_restore_backup_path.is_some());
        assert_eq!(fs::read_to_string(&path).unwrap(), "backup\n");
    }

    #[test]
    fn reads_and_saves_full_zshrc_document_with_backup() {
        let path = temp_config_path("raw-edit");
        fs::write(&path, "export EXISTING=1\n").unwrap();
        let document = read_shell_file_document_for_path(&path).unwrap();
        assert_eq!(document.content, "export EXISTING=1\n");
        assert!(!document.managed_block_present);

        let result = save_shell_file_document_to_path(
            &path,
            &ShellFileWriteRequest {
                content: format!("export EXISTING=2\n{MANAGED_START}\n{MANAGED_END}\n"),
                expected_content: document.content,
            },
        )
        .unwrap();

        assert!(result.changed);
        assert!(result.backup_path.is_some());
        assert!(result.managed_block_present);
        assert!(fs::read_to_string(&path).unwrap().contains("EXISTING=2"));
    }

    #[test]
    fn refuses_to_overwrite_externally_modified_zshrc_document() {
        let path = temp_config_path("raw-conflict");
        fs::write(&path, "original\n").unwrap();
        fs::write(&path, "edited elsewhere\n").unwrap();

        let result = save_shell_file_document_to_path(
            &path,
            &ShellFileWriteRequest {
                content: "from app\n".to_string(),
                expected_content: "original\n".to_string(),
            },
        );

        assert!(result.is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "edited elsewhere\n");
    }

    #[test]
    fn restores_backup_through_existing_config_symlinks() {
        use std::os::unix::fs::symlink;

        let path = temp_config_path("restore-symlink");
        let real_path = path.with_file_name("dotfiles-zshrc");
        fs::write(&real_path, "current\n").unwrap();
        symlink(&real_path, &path).unwrap();
        let backup = backup_path_for(&path);
        fs::write(&backup, "backup\n").unwrap();

        restore_config_backup_for_path(&path, &backup).unwrap();

        assert!(fs::symlink_metadata(&path)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(fs::read_to_string(&real_path).unwrap(), "backup\n");
    }

    fn uv_path() -> String {
        "/Users/me/.local/share/uv/python/cpython-3.12-macos-aarch64-none/bin".to_string()
    }

    fn temp_config_path(name: &str) -> PathBuf {
        let mut dir = env::temp_dir();
        dir.push(format!("mac-env-{name}-{}", now_unix_millis()));
        fs::create_dir_all(&dir).unwrap();
        dir.join(".zshrc")
    }
}
