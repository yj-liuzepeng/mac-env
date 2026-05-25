export type ToolSnapshot = {
  name: string
  available: boolean
  current: string | null
  runtimeVersion: string | null
  version: string | null
  installed: string[]
  error: string | null
}

export type EnvVarSnapshot = {
  key: string
  value: string
}

export type PathEntrySnapshot = {
  value: string
  exists: boolean
  duplicate: boolean
  sourceLabel: string
  sourceDetail: string
  scope: 'user' | 'system' | 'runtime' | 'manager' | 'unknown'
  editable: boolean
  safeToPersist: boolean
}

export type ConfigFileSnapshot = {
  path: string
  exists: boolean
  managedBlockPresent: boolean
  sizeBytes: number | null
  modifiedUnixSeconds: number | null
}

export type EnvironmentSnapshot = {
  generatedAtUnixSeconds: number
  node: ToolSnapshot
  python: ToolSnapshot
  java: ToolSnapshot
  envVars: EnvVarSnapshot[]
  pathEntries: PathEntrySnapshot[]
  configFiles: ConfigFileSnapshot[]
}

export type EditableEnvVar = {
  key: string
  value: string
}

export type ManagedEnvironmentRequest = {
  targetPath: string
  pathEntries: string[]
  envVars: EditableEnvVar[]
}

export type ManagedEnvironmentPreview = {
  targetPath: string
  managedBlock: string
  diff: string[]
  warnings: string[]
  changed: boolean
}

export type ManagedEnvironmentApplyResult = {
  targetPath: string
  backupPath: string | null
  changed: boolean
  diff: string[]
  warnings: string[]
}

export type ConfigBackupSnapshot = {
  path: string
  modifiedUnixSeconds: number | null
  sizeBytes: number | null
}

export type RestoreBackupResult = {
  targetPath: string
  backupPath: string
  preRestoreBackupPath: string | null
}

export type ShellConfigState = {
  targetPath: string
  exists: boolean
  managedBlockPresent: boolean
  loadSource: 'managed' | 'unmanaged' | 'new'
  pathEntries: string[]
  envVars: EditableEnvVar[]
  warnings: string[]
}

export type ShellFileDocument = {
  path: string
  exists: boolean
  content: string
  managedBlockPresent: boolean
}

export type ShellFileWriteRequest = {
  content: string
  expectedContent: string
}

export type ShellFileWriteResult = {
  path: string
  backupPath: string | null
  changed: boolean
  managedBlockPresent: boolean
}

export type OperationLogEntry = {
  id: string
  timestampUnixSeconds: number
  action: string
  target: string
  command: string
  success: boolean
  stdout: string
  stderr: string
  summary: string
}

export type AutoLaunchState = {
  enabled: boolean
  launchAgentPath: string
  executablePath: string
  targetPath: string | null
  valid: boolean
  warnings: string[]
}
