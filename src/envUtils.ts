import type { ConfigFileSnapshot, EnvironmentSnapshot, ToolSnapshot } from './types'

export type HealthState = 'ready' | 'warning' | 'missing'
export type ConfigFileRole = {
  label: string
  detail: string
  group: 'recommended' | 'secondary' | 'compat'
  recommended: boolean
}

export function toolHealth(tool: ToolSnapshot): HealthState {
  if (tool.available) return 'ready'
  if (tool.error) return 'warning'
  return 'missing'
}

export function countReadyTools(snapshot: EnvironmentSnapshot): number {
  return [snapshot.node, snapshot.python, snapshot.java].filter((tool) => tool.available).length
}

export function formatUnixSeconds(value: number): string {
  return new Intl.DateTimeFormat(undefined, {
    dateStyle: 'medium',
    timeStyle: 'medium',
  }).format(new Date(value * 1000))
}

export function fileName(path: string): string {
  return path.split('/').filter(Boolean).pop() ?? path
}

export function currentShellName(snapshot: EnvironmentSnapshot): string {
  const shellPath = snapshot.envVars.find((item) => item.key === 'SHELL')?.value ?? ''
  return fileName(shellPath) || 'unknown'
}

export function configFileRole(path: string, shellName: string): ConfigFileRole {
  const name = fileName(path)
  const shell = shellName.toLowerCase()

  if (shell.includes('zsh')) {
    if (name === '.zshrc') {
      return {
        label: '推荐',
        detail: 'zsh 交互式终端读取，适合 nvm、SDKMAN、PATH 和开发变量。',
        group: 'recommended',
        recommended: true,
      }
    }
    if (name === '.zprofile') {
      return {
        label: '登录环境',
        detail: 'zsh 登录 shell 读取，适合少量全局变量。',
        group: 'secondary',
        recommended: false,
      }
    }
    return {
      label: '兼容',
      detail: '当前默认 shell 不是 bash，通常只有手动进入 bash 时才会读取。',
      group: 'compat',
      recommended: false,
    }
  }

  if (shell.includes('bash')) {
    if (name === '.bash_profile') {
      return {
        label: '推荐',
        detail: 'bash 登录 shell 读取，适合当前 bash 默认环境。',
        group: 'recommended',
        recommended: true,
      }
    }
    if (name === '.profile') {
      return {
        label: '兼容',
        detail: 'bash 在没有 .bash_profile 时可能读取。',
        group: 'secondary',
        recommended: false,
      }
    }
    return {
      label: '兼容',
      detail: '当前默认 shell 不是 zsh，通常不会自动读取。',
      group: 'compat',
      recommended: false,
    }
  }

  if (name === '.profile') {
    return {
      label: '推荐',
      detail: '通用 POSIX 配置文件，适合作为未知 shell 的保守目标。',
      group: 'recommended',
      recommended: true,
    }
  }

  return {
    label: '兼容',
    detail: '当前 shell 未明确匹配，建议谨慎写入。',
    group: 'compat',
    recommended: false,
  }
}

export function recommendedConfigPath(snapshot: EnvironmentSnapshot): string {
  const shell = currentShellName(snapshot)
  const recommended = snapshot.configFiles.find((config) => configFileRole(config.path, shell).recommended)
  return recommended?.path ?? snapshot.configFiles.find((config) => config.exists)?.path ?? snapshot.configFiles[0]?.path ?? ''
}

export function configWriteGuidance(snapshot: EnvironmentSnapshot): string {
  const shell = currentShellName(snapshot)
  if (shell.includes('zsh')) {
    return '当前默认 shell 是 zsh，通常写入 .zshrc；.zprofile 只用于登录 shell 初始化。'
  }
  if (shell.includes('bash')) {
    return '当前默认 shell 是 bash，通常写入 .bash_profile；.profile 更偏兼容用途。'
  }
  return '当前 shell 未明确识别，应用会优先推荐 .profile，并保留其他文件作为兼容选择。'
}

export function configManagedLabel(config: ConfigFileSnapshot): string {
  if (!config.exists) return '未发现'
  return config.managedBlockPresent ? '已启用受控区块' : '未启用受控区块'
}
