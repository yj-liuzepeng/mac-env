import { describe, expect, it } from 'vitest'
import {
  configFileRole,
  configManagedLabel,
  configWriteGuidance,
  countReadyTools,
  currentShellName,
  fileName,
  recommendedConfigPath,
  toolHealth,
} from './envUtils'
import type { EnvironmentSnapshot, ToolSnapshot } from './types'

const tool = (overrides: Partial<ToolSnapshot>): ToolSnapshot => ({
  name: 'tool',
  available: false,
  current: null,
  runtimeVersion: null,
  version: null,
  installed: [],
  error: null,
  ...overrides,
})

const snapshot = (overrides: Partial<EnvironmentSnapshot> = {}): EnvironmentSnapshot => ({
  generatedAtUnixSeconds: 1,
  node: tool({}),
  python: tool({}),
  java: tool({}),
  envVars: [{ key: 'SHELL', value: '/bin/zsh' }],
  pathEntries: [],
  configFiles: [
    {
      path: '/Users/me/.zshrc',
      exists: true,
      managedBlockPresent: false,
      sizeBytes: 1,
      modifiedUnixSeconds: 1,
    },
    {
      path: '/Users/me/.zprofile',
      exists: true,
      managedBlockPresent: false,
      sizeBytes: 1,
      modifiedUnixSeconds: 1,
    },
    {
      path: '/Users/me/.bash_profile',
      exists: true,
      managedBlockPresent: false,
      sizeBytes: 1,
      modifiedUnixSeconds: 1,
    },
    {
      path: '/Users/me/.profile',
      exists: true,
      managedBlockPresent: false,
      sizeBytes: 1,
      modifiedUnixSeconds: 1,
    },
  ],
  ...overrides,
})

describe('environment view helpers', () => {
  it('classifies tool health from availability and errors', () => {
    expect(toolHealth(tool({ available: true }))).toBe('ready')
    expect(toolHealth(tool({ error: 'not found' }))).toBe('warning')
    expect(toolHealth(tool({}))).toBe('missing')
  })

  it('counts ready tools in a snapshot', () => {
    const readySnapshot = snapshot({
      node: tool({ available: true }),
      python: tool({ available: false }),
      java: tool({ available: true }),
    })

    expect(countReadyTools(readySnapshot)).toBe(2)
  })

  it('extracts the last path segment for config files', () => {
    expect(fileName('/Users/me/.zshrc')).toBe('.zshrc')
  })

  it('detects current shell from environment variables', () => {
    expect(currentShellName(snapshot())).toBe('zsh')
  })

  it('recommends zshrc for zsh shells', () => {
    const role = configFileRole('/Users/me/.zshrc', 'zsh')
    expect(role.recommended).toBe(true)
    expect(role.label).toBe('推荐')
    expect(recommendedConfigPath(snapshot())).toBe('/Users/me/.zshrc')
    expect(configWriteGuidance(snapshot())).toContain('zsh')
  })

  it('recommends bash_profile for bash shells', () => {
    const bashSnapshot = snapshot({
      envVars: [{ key: 'SHELL', value: '/bin/bash' }],
    })

    expect(configFileRole('/Users/me/.bash_profile', 'bash').recommended).toBe(true)
    expect(recommendedConfigPath(bashSnapshot)).toBe('/Users/me/.bash_profile')
  })

  it('formats managed state labels for config files', () => {
    expect(configManagedLabel(snapshot().configFiles[0])).toBe('未启用受控区块')
    expect(configManagedLabel({ ...snapshot().configFiles[0], managedBlockPresent: true })).toBe('已启用受控区块')
    expect(configManagedLabel({ ...snapshot().configFiles[0], exists: false })).toBe('未发现')
  })
})
