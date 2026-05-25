import { invoke } from '@tauri-apps/api/core'
import type {
  AutoLaunchState,
  ConfigBackupSnapshot,
  EnvironmentSnapshot,
  ManagedEnvironmentApplyResult,
  ManagedEnvironmentPreview,
  ManagedEnvironmentRequest,
  OperationLogEntry,
  RestoreBackupResult,
  ShellConfigState,
  ShellFileDocument,
  ShellFileWriteRequest,
  ShellFileWriteResult,
} from './types'

export function isDesktopRuntime(): boolean {
  return '__TAURI_INTERNALS__' in window
}

function desktopOnlyError(): Error {
  return new Error('当前为浏览器演示模式，不能修改本机环境。请在 mac-env 桌面窗口中执行此操作。')
}

export async function collectEnvironmentSnapshot(): Promise<EnvironmentSnapshot> {
  if (!isDesktopRuntime()) {
    return demoSnapshot()
  }

  return invoke<EnvironmentSnapshot>('collect_environment_snapshot')
}

export async function previewManagedEnvironmentUpdate(
  request: ManagedEnvironmentRequest,
): Promise<ManagedEnvironmentPreview> {
  if (!isDesktopRuntime()) {
    return demoPreview(request)
  }

  return invoke<ManagedEnvironmentPreview>('preview_managed_environment_update', { request })
}

export async function applyManagedEnvironmentUpdate(
  request: ManagedEnvironmentRequest,
): Promise<ManagedEnvironmentApplyResult> {
  if (!isDesktopRuntime()) {
    throw desktopOnlyError()
  }

  return invoke<ManagedEnvironmentApplyResult>('apply_managed_environment_update', { request })
}

export async function listConfigBackups(targetPath: string): Promise<ConfigBackupSnapshot[]> {
  if (!isDesktopRuntime()) {
    return [
      {
        path: `${targetPath}.mac-env.backup-demo`,
        modifiedUnixSeconds: Math.floor(Date.now() / 1000),
        sizeBytes: 1024,
      },
    ]
  }

  return invoke<ConfigBackupSnapshot[]>('list_config_backups', { targetPath })
}

export async function restoreConfigBackup(
  targetPath: string,
  backupPath: string,
): Promise<RestoreBackupResult> {
  if (!isDesktopRuntime()) {
    throw desktopOnlyError()
  }

  return invoke<RestoreBackupResult>('restore_config_backup', { targetPath, backupPath })
}

export async function readShellConfigState(targetPath: string): Promise<ShellConfigState> {
  if (!isDesktopRuntime()) {
    const managed = targetPath.endsWith('.zshrc')
    return {
      targetPath,
      exists: true,
      managedBlockPresent: managed,
      loadSource: managed ? 'managed' : 'unmanaged',
      pathEntries: managed ? ['/Users/demo/.local/share/uv/python/cpython-3.12/bin'] : [],
      envVars: managed ? [{ key: 'JAVA_HOME', value: '/Library/Java/Home' }] : [],
      warnings: managed ? [] : ['该文件尚未启用 mac-env 受控区块。可以直接编辑原文，或在受控配置编辑中新增安全管理区块。'],
    }
  }

  return invoke<ShellConfigState>('read_shell_config_state', { targetPath })
}

export async function readZshrcDocument(): Promise<ShellFileDocument> {
  if (!isDesktopRuntime()) {
    const content = [
      '# ~/.zshrc',
      'export PATH="$HOME/.local/bin:$PATH"',
      '',
      '# >>> mac-env managed >>>',
      "export JAVA_HOME='/Library/Java/Home'",
      '# <<< mac-env managed <<<',
      '',
    ].join('\n')
    return {
      path: '/Users/demo/.zshrc',
      exists: true,
      content,
      managedBlockPresent: true,
    }
  }

  return invoke<ShellFileDocument>('read_zshrc_document')
}

export async function saveZshrcDocument(request: ShellFileWriteRequest): Promise<ShellFileWriteResult> {
  if (!isDesktopRuntime()) {
    throw desktopOnlyError()
  }

  return invoke<ShellFileWriteResult>('save_zshrc_document', { request })
}

export async function setNodeDefaultVersion(version: string): Promise<OperationLogEntry> {
  if (!isDesktopRuntime()) {
    throw desktopOnlyError()
  }

  return invoke<OperationLogEntry>('set_node_default_version', { version })
}

export async function setJavaDefaultVersion(version: string): Promise<OperationLogEntry> {
  if (!isDesktopRuntime()) {
    throw desktopOnlyError()
  }

  return invoke<OperationLogEntry>('set_java_default_version', { version })
}

export async function setPythonGlobalVersion(version: string): Promise<OperationLogEntry> {
  if (!isDesktopRuntime()) {
    throw desktopOnlyError()
  }

  return invoke<OperationLogEntry>('set_python_global_version', { version })
}

export async function getAutoLaunchState(): Promise<AutoLaunchState> {
  if (!isDesktopRuntime()) {
    return demoAutoLaunchState(false)
  }

  return invoke<AutoLaunchState>('get_auto_launch_state')
}

export async function setAutoLaunchEnabled(enabled: boolean): Promise<AutoLaunchState> {
  if (!isDesktopRuntime()) {
    throw desktopOnlyError()
  }

  return invoke<AutoLaunchState>('set_auto_launch_enabled', { enabled })
}

export async function listOperationLog(): Promise<OperationLogEntry[]> {
  if (!isDesktopRuntime()) {
    return [
      {
        id: 'op-demo',
        timestampUnixSeconds: Math.floor(Date.now() / 1000),
        action: 'node.default',
        target: 'v20.15.0',
        command: 'nvm alias default v20.15.0',
        success: true,
        stdout: 'default -> v20.15.0',
        stderr: '',
        summary: '成功设置默认 Node：v20.15.0',
      },
      {
        id: 'op-demo-java',
        timestampUnixSeconds: Math.floor(Date.now() / 1000) - 60,
        action: 'java.default',
        target: '21.0.4-tem',
        command: 'sdk default java 21.0.4-tem',
        success: true,
        stdout: 'Default java version set to 21.0.4-tem',
        stderr: '',
        summary: '成功设置默认 JDK：21.0.4-tem',
      },
      {
        id: 'op-demo-python',
        timestampUnixSeconds: Math.floor(Date.now() / 1000) - 120,
        action: 'python.global',
        target: '3.12.13',
        command: 'uv python pin --global 3.12.13',
        success: true,
        stdout: 'Pinned .python-version to 3.12.13',
        stderr: '',
        summary: '成功设置全局 Python：3.12.13',
      },
    ]
  }

  return invoke<OperationLogEntry[]>('list_operation_log')
}

function demoAutoLaunchState(enabled: boolean): AutoLaunchState {
  return {
    enabled,
    launchAgentPath: '/Users/demo/Library/LaunchAgents/com.liuzepeng.macenv.plist',
    executablePath: '/Applications/mac-env.app/Contents/MacOS/mac-env',
    targetPath: enabled ? '/Applications/mac-env.app/Contents/MacOS/mac-env' : null,
    valid: true,
    warnings: [],
  }
}

function demoPreview(request: ManagedEnvironmentRequest): ManagedEnvironmentPreview {
  const pathValue = request.pathEntries.filter(Boolean).join(':')
  const envLines = request.envVars
    .filter((item) => item.key.trim())
    .map((item) => `export ${item.key.trim()}='${item.value}'`)
  const managedBlock = [
    '# >>> mac-env managed >>>',
    '# Managed by mac-env. Use the app to update this block.',
    pathValue ? `export PATH='${pathValue}':"$PATH"` : '',
    ...envLines,
    '# <<< mac-env managed <<<',
  ]
    .filter(Boolean)
    .join('\n')

  return {
    targetPath: request.targetPath,
    managedBlock,
    diff: [`+${managedBlock}`],
    warnings: [],
    changed: true,
  }
}

function demoSnapshot(): EnvironmentSnapshot {
  return {
    generatedAtUnixSeconds: Math.floor(Date.now() / 1000),
    node: {
      name: 'Node.js / nvm',
      available: true,
      current: 'v20.15.0',
      runtimeVersion: 'v20.15.0',
      version: null,
      installed: ['v18.20.4', 'v20.15.0', 'v22.12.0'],
      error: null,
    },
    python: {
      name: 'Python / uv',
      available: true,
      current: '3.12.13',
      runtimeVersion: '3.10.20',
      version: 'uv 0.5.x',
      installed: ['3.12.13', '3.11.15', '3.10.20'],
      error: null,
    },
    java: {
      name: 'Java / SDKMAN',
      available: true,
      current: '21.0.4-tem',
      runtimeVersion: '17.0.12 2024-07-16',
      version: null,
      installed: ['21.0.4-tem', '17.0.12-tem'],
      error: null,
    },
    envVars: [
      { key: 'SHELL', value: '/bin/zsh' },
      { key: 'PATH', value: '/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin' },
      { key: 'NVM_DIR', value: '/Users/demo/.nvm' },
      { key: 'SDKMAN_DIR', value: '/Users/demo/.sdkman' },
    ],
    pathEntries: [
      {
        value: '/opt/homebrew/bin',
        exists: true,
        duplicate: false,
        sourceLabel: '系统路径',
        sourceDetail: '来自 /etc/paths.d/homebrew。',
        scope: 'system',
        editable: false,
        safeToPersist: false,
      },
      {
        value: '/usr/local/bin',
        exists: true,
        duplicate: false,
        sourceLabel: '系统路径',
        sourceDetail: '来自 /etc/paths。',
        scope: 'system',
        editable: false,
        safeToPersist: false,
      },
      {
        value: '/Users/demo/.local/share/uv/python/cpython-3.12/bin',
        exists: true,
        duplicate: false,
        sourceLabel: '用户配置',
        sourceDetail: '在 .zshrc 中发现。',
        scope: 'user',
        editable: true,
        safeToPersist: true,
      },
      {
        value: '/Users/demo/project/node_modules/.bin',
        exists: false,
        duplicate: false,
        sourceLabel: 'npm 临时路径',
        sourceDetail: 'npm 运行脚本时注入。',
        scope: 'runtime',
        editable: false,
        safeToPersist: false,
      },
    ],
    configFiles: [
      {
        path: '/Users/demo/.zshrc',
        exists: true,
        managedBlockPresent: false,
        sizeBytes: 2048,
        modifiedUnixSeconds: Math.floor(Date.now() / 1000),
      },
    ],
  }
}
