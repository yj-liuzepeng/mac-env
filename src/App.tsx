import { useEffect, useMemo, useState } from 'react'
import type { ReactNode } from 'react'
import {
  applyManagedEnvironmentUpdate,
  collectEnvironmentSnapshot,
  getAutoLaunchState,
  isDesktopRuntime,
  listOperationLog,
  listConfigBackups,
  previewManagedEnvironmentUpdate,
  readZshrcDocument,
  readShellConfigState,
  restoreConfigBackup,
  saveZshrcDocument,
  setAutoLaunchEnabled,
  setJavaDefaultVersion,
  setNodeDefaultVersion,
  setPythonGlobalVersion,
} from './api'
import {
  configFileRole,
  countReadyTools,
  currentShellName,
  fileName,
  formatUnixSeconds,
  recommendedConfigPath,
  toolHealth,
} from './envUtils'
import type {
  AutoLaunchState,
  EditableEnvVar,
  EnvironmentSnapshot,
  ManagedEnvironmentPreview,
  ManagedEnvironmentRequest,
  OperationLogEntry,
  PathEntrySnapshot,
  ShellConfigState,
  ShellFileDocument,
  ToolSnapshot,
} from './types'
import './App.css'

type LoadState =
  | { status: 'loading'; snapshot: EnvironmentSnapshot | null; error: null }
  | { status: 'ready'; snapshot: EnvironmentSnapshot; error: null }
  | { status: 'error'; snapshot: null; error: string }

type WorkspaceView = 'overview' | 'versions' | 'configuration' | 'activity'

const workspaceViews: Array<{ id: WorkspaceView; label: string }> = [
  { id: 'overview', label: '概览' },
  { id: 'versions', label: '版本切换' },
  { id: 'configuration', label: 'Shell 配置' },
  { id: 'activity', label: '活动与设置' },
]

function paintLoadingState(): Promise<void> {
  return new Promise((resolve) => {
    requestAnimationFrame(() => {
      requestAnimationFrame(() => resolve())
    })
  })
}

function App() {
  const desktopRuntime = isDesktopRuntime()
  const [activeView, setActiveView] = useState<WorkspaceView>('overview')
  const [state, setState] = useState<LoadState>({
    status: 'loading',
    snapshot: null,
    error: null,
  })
  const [operationRefreshKey, setOperationRefreshKey] = useState(0)

  const loadSnapshot = async () => {
    setState((current) => ({ status: 'loading', snapshot: current.snapshot, error: null }) as LoadState)
    await paintLoadingState()
    try {
      const snapshot = await collectEnvironmentSnapshot()
      setState({ status: 'ready', snapshot, error: null })
    } catch (error) {
      setState({
        status: 'error',
        snapshot: null,
        error: error instanceof Error ? error.message : String(error),
      })
    }
  }

  useEffect(() => {
    void loadSnapshot()
  }, [])

  const snapshot = state.snapshot
  const readyCount = useMemo(() => (snapshot ? countReadyTools(snapshot) : 0), [snapshot])
  const handleOperationApplied = () => {
    setOperationRefreshKey((key) => key + 1)
    void loadSnapshot()
  }

  return (
    <main className="app-shell">
      <header className="topbar">
        <div className="app-identity">
          <span className="app-icon" aria-hidden="true">
            <span />
          </span>
          <div>
            <p className="eyebrow">mac-env</p>
            <h1>开发环境</h1>
            <p className="subtitle">管理本机运行时与 Shell 初始化配置</p>
          </div>
        </div>
        <button
          className={state.status === 'loading' ? 'refresh-button is-loading' : 'refresh-button'}
          type="button"
          disabled={state.status === 'loading'}
          onClick={() => void loadSnapshot()}
        >
          <span className={state.status === 'loading' ? 'refresh-symbol spinning' : 'refresh-symbol'} aria-hidden="true">
            &#8635;
          </span>
          {state.status === 'loading' ? '正在更新' : '刷新'}
        </button>
      </header>

      {state.status === 'error' && (
        <section className="notice error">
          <strong>读取环境失败</strong>
          <span>{state.error}</span>
        </section>
      )}

      {!desktopRuntime && (
        <section className="notice demo">
          <strong>浏览器演示模式</strong>
          <span>此页面只展示示例数据，无法切换本机版本或写入配置。请使用 mac-env 桌面窗口操作。</span>
        </section>
      )}

      {state.status === 'loading' && !snapshot && (
        <section className="notice">
          <strong>正在扫描本机环境</strong>
          <span>读取 nvm、uv、SDKMAN 和 shell 配置文件。</span>
        </section>
      )}

      {snapshot && (
        <>
          <nav className="workspace-nav" aria-label="功能区域">
            {workspaceViews.map((view) => (
              <button
                className={activeView === view.id ? 'active' : ''}
                key={view.id}
                type="button"
                aria-current={activeView === view.id ? 'page' : undefined}
                onClick={() => setActiveView(view.id)}
              >
                {view.label}
              </button>
            ))}
          </nav>

          {activeView === 'overview' && (
            <section className="summary-band">
              <div className="summary-copy">
                <StatusPill
                  label={readyCount === 3 ? '环境正常' : '需要检查'}
                  tone={readyCount === 3 ? 'success' : 'warning'}
                />
                <h2>{readyCount === 3 ? '所有核心工具均可使用' : `${readyCount}/3 个核心工具可用`}</h2>
                <p>版本切换会以新终端中的实际结果为准，Shell 配置写入前可先预览并自动备份。</p>
              </div>
              <div className="summary-metrics">
                <div>
                  <span className="metric">{readyCount}/3</span>
                  <span className="metric-label">工具就绪</span>
                </div>
                <div>
                  <span className="metric">{snapshot.pathEntries.length}</span>
                  <span className="metric-label">PATH 条目</span>
                </div>
                <div>
                  <span className="metric">{snapshot.configFiles.filter((file) => file.exists).length}</span>
                  <span className="metric-label">配置文件</span>
                </div>
                <div>
                  <span className="metric small">{formatUnixSeconds(snapshot.generatedAtUnixSeconds)}</span>
                  <span className="metric-label">最近更新</span>
                </div>
              </div>
            </section>
          )}

          <section className="workspace-content">
            <div className="workspace-panel" hidden={activeView !== 'overview'}>
              <SectionHeading title="运行时状态" note="新终端将使用以下运行时版本" />
              <section className="tool-grid">
                <ToolCard tool={snapshot.node} />
                <ToolCard tool={snapshot.python} />
                <ToolCard tool={snapshot.java} />
              </section>
            </div>

            <div className="workspace-panel" hidden={activeView !== 'versions'}>
              <SectionHeading title="默认版本" note="选择已安装版本并设为新终端默认值" />
              <section className="versions-layout">
                <aside className="versions-guide">
                  <StatusPill label="新终端生效" tone="neutral" />
                  <h3>统一默认运行时</h3>
                  <p>更改默认版本后，新打开的终端会直接使用所选环境。已经打开的终端需要重新载入对应初始化脚本。</p>
                  <div className="versions-guide-list" aria-label="运行时管理器">
                    <div>
                      <strong>Node.js</strong>
                      <span>nvm default</span>
                    </div>
                    <div>
                      <strong>Python</strong>
                      <span>uv global pin</span>
                    </div>
                    <div>
                      <strong>Java</strong>
                      <span>SDKMAN default</span>
                    </div>
                  </div>
                </aside>
                <div className="manager-grid version-manager-grid">
                  <NodeManagerPanel node={snapshot.node} onChanged={handleOperationApplied} />
                  <PythonManagerPanel python={snapshot.python} onChanged={handleOperationApplied} />
                  <JavaManagerPanel java={snapshot.java} onChanged={handleOperationApplied} />
                </div>
              </section>
            </div>

            <div className="workspace-panel" hidden={activeView !== 'configuration'}>
              <SectionHeading title="Shell 配置" note="直接管理当前终端加载的 ~/.zshrc" />
              <section className="single-grid">
                <ZshrcDocumentEditor onSaved={() => void loadSnapshot()} />
              </section>
            </div>

            <div className="workspace-panel" hidden={activeView !== 'activity'}>
              <SectionHeading title="活动与设置" note="启动方式、历史操作与当前环境" />
              <section className="content-grid">
                <AppSettingsPanel />
                <OperationLogPanel refreshKey={operationRefreshKey} />
              </section>
              <section className="single-grid">
                <Panel title="关键系统变量">
                  <div className="kv-list">
                    {snapshot.envVars.map((item) => (
                      <div className="kv-row" key={item.key}>
                        <span>{item.key}</span>
                        <code>{item.value}</code>
                      </div>
                    ))}
                  </div>
                </Panel>
              </section>
            </div>
          </section>
        </>
      )}
    </main>
  )
}

function AppSettingsPanel() {
  const [state, setState] = useState<AutoLaunchState | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    getAutoLaunchState()
      .then((nextState) => {
        setState(nextState)
        setError(null)
      })
      .catch((loadError) => {
        setError(loadError instanceof Error ? loadError.message : String(loadError))
      })
  }, [])

  const toggleAutoLaunch = async (enabled: boolean) => {
    setBusy(true)
    setError(null)
    await paintLoadingState()
    try {
      setState(await setAutoLaunchEnabled(enabled))
    } catch (toggleError) {
      setError(toggleError instanceof Error ? toggleError.message : String(toggleError))
    } finally {
      setBusy(false)
    }
  }

  return (
    <Panel title="应用运行">
      <div className="settings-list">
        <label className="toggle-row">
          <input
            type="checkbox"
            checked={state?.enabled ?? false}
            disabled={!state || busy}
            onChange={(event) => void toggleAutoLaunch(event.target.checked)}
          />
          <span>
            <strong>开机自启</strong>
            <em className={busy ? 'setting-status busy' : 'setting-status'}>
              {busy && <LoadingSpinner />}
              {busy ? '正在更新...' : state?.enabled ? '已开启' : '未开启'}
            </em>
          </span>
        </label>
        <div className="settings-detail">
          <span>关闭窗口后会隐藏到后台；菜单栏 mac-env 可重新显示或退出。</span>
          {state && <code>{state.launchAgentPath}</code>}
          {state?.targetPath && <code>{state.targetPath}</code>}
        </div>
      </div>
      {state?.warnings.map((warning) => (
        <span className="action-error" key={warning}>
          {warning}
        </span>
      ))}
      {error && <span className="action-error">{error}</span>}
    </Panel>
  )
}

function ZshrcDocumentEditor({ onSaved }: { onSaved: () => void }) {
  const [document, setDocument] = useState<ShellFileDocument | null>(null)
  const [content, setContent] = useState('')
  const [originalContent, setOriginalContent] = useState('')
  const [busyAction, setBusyAction] = useState<'load' | 'save' | 'restore' | null>('load')
  const [message, setMessage] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  const changed = document !== null && content !== originalContent

  const acceptDocument = (next: ShellFileDocument) => {
    setDocument(next)
    setContent(next.content)
    setOriginalContent(next.content)
  }

  const reloadDocument = async () => {
    setBusyAction('load')
    setMessage(null)
    setError(null)
    await paintLoadingState()
    try {
      acceptDocument(await readZshrcDocument())
      setMessage('已重新载入 ~/.zshrc')
    } catch (loadError) {
      setError(loadError instanceof Error ? loadError.message : String(loadError))
    } finally {
      setBusyAction(null)
    }
  }

  useEffect(() => {
    let cancelled = false
    void (async () => {
      await paintLoadingState()
      try {
        const initialDocument = await readZshrcDocument()
        if (cancelled) return
        setDocument(initialDocument)
        setContent(initialDocument.content)
        setOriginalContent(initialDocument.content)
      } catch (loadError) {
        if (cancelled) return
        setError(loadError instanceof Error ? loadError.message : String(loadError))
      } finally {
        if (!cancelled) setBusyAction(null)
      }
    })()

    return () => {
      cancelled = true
    }
  }, [])

  const saveDocument = async () => {
    if (!document || !changed) return
    setBusyAction('save')
    setMessage(null)
    setError(null)
    await paintLoadingState()
    try {
      const result = await saveZshrcDocument({
        content,
        expectedContent: originalContent,
      })
      setDocument({
        ...document,
        exists: true,
        content,
        managedBlockPresent: result.managedBlockPresent,
      })
      setOriginalContent(content)
      setMessage(result.backupPath ? `已保存，原内容已备份至 ${result.backupPath}` : '内容没有变化')
      onSaved()
    } catch (saveError) {
      setError(saveError instanceof Error ? saveError.message : String(saveError))
    } finally {
      setBusyAction(null)
    }
  }

  const restoreLatestBackup = async () => {
    if (!document) return
    setBusyAction('restore')
    setMessage(null)
    setError(null)
    await paintLoadingState()
    try {
      const backup = (await listConfigBackups(document.path))[0]
      if (!backup) {
        setMessage('还没有可恢复的 .zshrc 备份')
        return
      }
      if (!window.confirm(`恢复备份：${backup.path}`)) return
      await restoreConfigBackup(document.path, backup.path)
      acceptDocument(await readZshrcDocument())
      setMessage(`已从备份恢复：${backup.path}`)
      onSaved()
    } catch (restoreError) {
      setError(restoreError instanceof Error ? restoreError.message : String(restoreError))
    } finally {
      setBusyAction(null)
    }
  }

  return (
    <Panel title=".zshrc 原文编辑">
      <div className="raw-config-head">
        <div>
          <p className="panel-note">
            直接管理当前用户的主 zsh 配置文件。新终端会执行其中命令；保存前自动备份，外部改动时会阻止覆盖。
          </p>
          <code className="raw-config-path">{document?.path ?? '~/.zshrc'}</code>
        </div>
        {document && (
          <StatusPill
            label={document.managedBlockPresent ? '包含受控区块' : '自由配置文件'}
            tone={document.managedBlockPresent ? 'success' : 'neutral'}
          />
        )}
      </div>
      {busyAction === 'load' && <LoadingBar label="正在读取 ~/.zshrc..." />}
      <textarea
        className="raw-config-editor"
        aria-label=".zshrc 完整内容"
        spellCheck={false}
        value={content}
        disabled={!document || busyAction !== null}
        placeholder="# 在这里编辑 ~/.zshrc"
        onChange={(event) => setContent(event.target.value)}
      />
      <div className="editor-actions raw-config-actions">
        <button
          className={busyAction === 'load' ? 'refresh-button is-loading' : 'refresh-button'}
          type="button"
          disabled={busyAction !== null}
          onClick={() => void reloadDocument()}
        >
          {busyAction === 'load' ? (
            <span className="button-loading-content">
              <LoadingSpinner />
              正在载入
            </span>
          ) : '重新载入'}
        </button>
        <button
          className={busyAction === 'save' ? 'primary-button is-loading' : 'primary-button'}
          type="button"
          disabled={!changed || busyAction !== null}
          onClick={() => void saveDocument()}
        >
          {busyAction === 'save' ? (
            <span className="button-loading-content">
              <LoadingSpinner inverted />
              正在保存
            </span>
          ) : '保存 .zshrc'}
        </button>
        <button
          className={busyAction === 'restore' ? 'refresh-button is-loading' : 'refresh-button'}
          type="button"
          disabled={!document || busyAction !== null}
          onClick={() => void restoreLatestBackup()}
        >
          {busyAction === 'restore' ? (
            <span className="button-loading-content">
              <LoadingSpinner />
              正在恢复
            </span>
          ) : '恢复最近备份'}
        </button>
        {changed && !busyAction && <span className="action-pending">有未保存的修改</span>}
        {message && <span className="action-message">{message}</span>}
        {error && <span className="action-error">{error}</span>}
      </div>
    </Panel>
  )
}

function NodeManagerPanel({
  node,
  onChanged,
}: {
  node: ToolSnapshot
  onChanged: () => void
}) {
  const versions = useMemo(
    () => node.installed.filter((version) => version && version !== 'system'),
    [node.installed],
  )
  const [selectedVersion, setSelectedVersion] = useState('')
  const [result, setResult] = useState<OperationLogEntry | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [pendingMessage, setPendingMessage] = useState<string | null>(null)
  const currentNodeVersion = node.current

  useEffect(() => {
    setSelectedVersion(currentNodeVersion && versions.includes(currentNodeVersion) ? currentNodeVersion : versions[0] || '')
  }, [currentNodeVersion, versions])

  const setDefaultVersion = async () => {
    if (!selectedVersion) return

    setBusy(true)
    setResult(null)
    setError(null)
    setPendingMessage(`正在设置默认 Node 为 ${selectedVersion}...`)
    await paintLoadingState()
    try {
      const operation = await setNodeDefaultVersion(selectedVersion)
      setResult(operation)
      onChanged()
    } catch (setErrorValue) {
      setError(setErrorValue instanceof Error ? setErrorValue.message : String(setErrorValue))
    } finally {
      setPendingMessage(null)
      setBusy(false)
    }
  }

  return (
    <Panel title="Node 默认版本">
      <div className="version-action">
        <div>
          <span className="field-label">新终端实际版本</span>
          <strong>{node.current ?? '暂无数据'}</strong>
        </div>
        <div className="version-control">
          <select
            value={selectedVersion}
            disabled={!node.available || busy || versions.length === 0}
            onChange={(event) => setSelectedVersion(event.target.value)}
          >
            {versions.map((version) => (
              <option key={version} value={version}>
                {version}
              </option>
            ))}
          </select>
          <button
            className={busy ? 'primary-button is-loading' : 'primary-button'}
            type="button"
            disabled={!node.available || busy || !selectedVersion}
            onClick={setDefaultVersion}
          >
            {busy ? (
              <span className="button-loading-content">
                <LoadingSpinner inverted />
                正在设置
              </span>
            ) : '设为默认'}
          </button>
        </div>
      </div>
      <p className="panel-note">
        这里设置 nvm 默认 Node，并验证新终端的 node -v。已打开的终端不会被桌面应用改写；需要立即切换时在该终端执行 nvm use default。
      </p>
      {!node.available && <p className="tool-error">{node.error ?? 'nvm 不可用'}</p>}
      {pendingMessage && <OperationPending message={pendingMessage} />}
      {result && <OperationResult operation={result} />}
      {error && <OperationError message={error} />}
    </Panel>
  )
}

function PythonManagerPanel({
  python,
  onChanged,
}: {
  python: ToolSnapshot
  onChanged: () => void
}) {
  const currentPythonVersion = python.current
  const versions = useMemo(() => {
    return Array.from(new Set(python.installed.filter(Boolean)))
  }, [python.installed])
  const [selectedVersion, setSelectedVersion] = useState('')
  const [result, setResult] = useState<OperationLogEntry | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [pendingMessage, setPendingMessage] = useState<string | null>(null)

  useEffect(() => {
    setSelectedVersion(currentPythonVersion && versions.includes(currentPythonVersion) ? currentPythonVersion : versions[0] || '')
  }, [currentPythonVersion, versions])

  const setGlobalVersion = async () => {
    if (!selectedVersion) return

    setBusy(true)
    setResult(null)
    setError(null)
    setPendingMessage(`正在设置终端默认 Python 为 ${selectedVersion}...`)
    await paintLoadingState()
    try {
      const operation = await setPythonGlobalVersion(selectedVersion)
      setResult(operation)
      onChanged()
    } catch (setErrorValue) {
      setError(setErrorValue instanceof Error ? setErrorValue.message : String(setErrorValue))
    } finally {
      setPendingMessage(null)
      setBusy(false)
    }
  }

  return (
    <Panel title="Python 终端默认版本">
      <div className="version-action">
        <div>
          <span className="field-label">当前全局 pin</span>
          <strong>{python.current ?? '暂无数据'}</strong>
        </div>
        <div className="version-control">
          <select
            value={selectedVersion}
            disabled={!python.available || busy || versions.length === 0}
            onChange={(event) => setSelectedVersion(event.target.value)}
          >
            {versions.map((version) => (
              <option key={version} value={version}>
                {version}
              </option>
            ))}
          </select>
          <button
            className={busy ? 'primary-button is-loading' : 'primary-button'}
            type="button"
            disabled={!python.available || busy || !selectedVersion}
            onClick={setGlobalVersion}
          >
            {busy ? (
              <span className="button-loading-content">
                <LoadingSpinner inverted />
                正在设置
              </span>
            ) : '设为终端默认'}
          </button>
        </div>
      </div>
      <p className="panel-note">
        这里只列出 uv 管理的已安装版本；设置后会更新全局 pin 与默认 python/python3 入口，并验证新终端版本。已打开的终端需要执行 source ~/.zshrc 后再检查。
      </p>
      {currentPythonVersion && !versions.includes(currentPythonVersion) && (
        <p className="tool-error">
          当前全局 pin {currentPythonVersion} 不在 uv 管理的已安装版本中，请选择列表内的版本以设置终端默认入口。
        </p>
      )}
      {!python.available && <p className="tool-error">{python.error ?? 'uv 不可用'}</p>}
      {pendingMessage && <OperationPending message={pendingMessage} />}
      {result && <OperationResult operation={result} />}
      {error && <OperationError message={error} />}
    </Panel>
  )
}

function JavaManagerPanel({
  java,
  onChanged,
}: {
  java: ToolSnapshot
  onChanged: () => void
}) {
  const currentJavaVersion = normalizeJavaVersion(java.current)
  const versions = useMemo(() => {
    const values = [...java.installed]
    if (currentJavaVersion) values.unshift(currentJavaVersion)
    return Array.from(new Set(values.filter(Boolean)))
  }, [currentJavaVersion, java.installed])
  const [selectedVersion, setSelectedVersion] = useState('')
  const [result, setResult] = useState<OperationLogEntry | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [pendingMessage, setPendingMessage] = useState<string | null>(null)

  useEffect(() => {
    setSelectedVersion(currentJavaVersion && versions.includes(currentJavaVersion) ? currentJavaVersion : versions[0] || '')
  }, [currentJavaVersion, versions])

  const setDefaultVersion = async () => {
    if (!selectedVersion) return

    setBusy(true)
    setResult(null)
    setError(null)
    setPendingMessage(`正在设置默认 JDK 为 ${selectedVersion}...`)
    await paintLoadingState()
    try {
      const operation = await setJavaDefaultVersion(selectedVersion)
      setResult(operation)
      onChanged()
    } catch (setErrorValue) {
      setError(setErrorValue instanceof Error ? setErrorValue.message : String(setErrorValue))
    } finally {
      setPendingMessage(null)
      setBusy(false)
    }
  }

  return (
    <Panel title="Java 默认版本">
      <div className="version-action">
        <div>
          <span className="field-label">当前 SDKMAN</span>
          <strong>{java.current ?? '暂无数据'}</strong>
        </div>
        <div className="version-control">
          <select
            value={selectedVersion}
            disabled={!java.available || busy || versions.length === 0}
            onChange={(event) => setSelectedVersion(event.target.value)}
          >
            {versions.map((version) => (
              <option key={version} value={version}>
                {version}
              </option>
            ))}
          </select>
          <button
            className={busy ? 'primary-button is-loading' : 'primary-button'}
            type="button"
            disabled={!java.available || busy || !selectedVersion}
            onClick={setDefaultVersion}
          >
            {busy ? (
              <span className="button-loading-content">
                <LoadingSpinner inverted />
                正在设置
              </span>
            ) : '设为默认'}
          </button>
        </div>
      </div>
      <p className="panel-note">
        这里执行 sdk default java，更新 SDKMAN 默认 JDK；已打开终端可能需要重新打开或重新 source SDKMAN 初始化脚本。
      </p>
      {!java.available && <p className="tool-error">{java.error ?? 'SDKMAN 不可用'}</p>}
      {pendingMessage && <OperationPending message={pendingMessage} />}
      {result && <OperationResult operation={result} />}
      {error && <OperationError message={error} />}
    </Panel>
  )
}

function normalizeJavaVersion(version: string | null): string | null {
  if (!version) return null
  return version.split(/\s+/)[0] || version
}

function OperationLogPanel({ refreshKey }: { refreshKey: number }) {
  const [entries, setEntries] = useState<OperationLogEntry[]>([])
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    listOperationLog()
      .then((items) => {
        setEntries(items)
        setError(null)
      })
      .catch((listError) => {
        setError(listError instanceof Error ? listError.message : String(listError))
      })
  }, [refreshKey])

  return (
    <Panel title="最近操作">
      {entries.length === 0 && <div className="empty-editor-state">还没有操作记录。</div>}
      {error && <span className="action-error">{error}</span>}
      <div className="operation-list">
        {entries.slice(0, 6).map((entry) => (
          <div className="operation-row" key={entry.id}>
            <div>
              <strong>{entry.summary}</strong>
              <span>{formatUnixSeconds(entry.timestampUnixSeconds)}</span>
              <code>{entry.command}</code>
            </div>
            <StatusPill label={entry.success ? '成功' : '失败'} tone={entry.success ? 'success' : 'warning'} />
          </div>
        ))}
      </div>
    </Panel>
  )
}

function OperationResult({ operation }: { operation: OperationLogEntry }) {
  return (
    <div
      className={operation.success ? 'operation-result success' : 'operation-result warning'}
      role={operation.success ? 'status' : 'alert'}
      aria-live="polite"
    >
      <strong>{operation.summary}</strong>
      {operation.stdout && <pre>{operation.stdout}</pre>}
      {operation.stderr && <pre>{operation.stderr}</pre>}
    </div>
  )
}

function OperationPending({ message }: { message: string }) {
  return (
    <div className="operation-result pending" role="status" aria-live="polite">
      <strong className="pending-label">
        <LoadingSpinner />
        {message}
      </strong>
    </div>
  )
}

function OperationError({ message }: { message: string }) {
  return (
    <div className="operation-result error" role="alert" aria-live="assertive">
      <strong>操作未执行</strong>
      <span>{message}</span>
    </div>
  )
}

// Kept as an exported compatibility surface while direct ~/.zshrc editing is the only rendered shell editor.
export function EnvironmentEditor({
  snapshot,
  onApplied,
}: {
  snapshot: EnvironmentSnapshot
  onApplied: () => void
}) {
  const [targetPath, setTargetPath] = useState('')
  const [pathEntries, setPathEntries] = useState<string[]>([])
  const [envVars, setEnvVars] = useState<EditableEnvVar[]>([])
  const [preview, setPreview] = useState<ManagedEnvironmentPreview | null>(null)
  const [configState, setConfigState] = useState<ShellConfigState | null>(null)
  const [busy, setBusy] = useState(false)
  const [loadingConfig, setLoadingConfig] = useState(false)
  const [busyAction, setBusyAction] = useState<'preview' | 'apply' | 'restore' | null>(null)
  const [message, setMessage] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  const shell = currentShellName(snapshot)
  const recommendedConfigs = snapshot.configFiles.filter((config) => configFileRole(config.path, shell).recommended)
  const compatibleConfigs = snapshot.configFiles.filter((config) => !configFileRole(config.path, shell).recommended)
  const selectedRole = targetPath ? configFileRole(targetPath, shell) : null

  useEffect(() => {
    setTargetPath(recommendedConfigPath(snapshot))
    setPathEntries([])
    setEnvVars([])
    setConfigState(null)
    setPreview(null)
    setMessage(null)
    setError(null)
  }, [snapshot])

  useEffect(() => {
    if (!targetPath) return
    let cancelled = false
    setLoadingConfig(true)
    setError(null)
    setPreview(null)

    void (async () => {
      await paintLoadingState()
      try {
        const state = await readShellConfigState(targetPath)
        if (cancelled) return
        setConfigState(state)
        setPathEntries(state.pathEntries)
        setEnvVars(state.envVars)
        setMessage(configStateMessage(state))
      } catch (loadError) {
        if (cancelled) return
        setError(loadError instanceof Error ? loadError.message : String(loadError))
      } finally {
        if (!cancelled) setLoadingConfig(false)
      }
    })()

    return () => {
      cancelled = true
    }
  }, [targetPath])

  const request = (): ManagedEnvironmentRequest => ({
    targetPath,
    pathEntries,
    envVars,
  })

  const clearPreview = () => {
    setPreview(null)
    setMessage(null)
    setError(null)
  }

  const updatePathEntry = (index: number, value: string) => {
    clearPreview()
    setPathEntries((entries) => entries.map((entry, current) => (current === index ? value : entry)))
  }

  const movePathEntry = (index: number, direction: -1 | 1) => {
    clearPreview()
    setPathEntries((entries) => {
      const nextIndex = index + direction
      if (nextIndex < 0 || nextIndex >= entries.length) return entries
      const next = [...entries]
      const [item] = next.splice(index, 1)
      next.splice(nextIndex, 0, item)
      return next
    })
  }

  const removePathEntry = (index: number) => {
    clearPreview()
    setPathEntries((entries) => entries.filter((_, current) => current !== index))
  }

  const dedupePathEntries = () => {
    clearPreview()
    const seen = new Set<string>()
    setPathEntries((entries) =>
      entries.filter((entry) => {
        const trimmed = entry.trim()
        if (!trimmed || seen.has(trimmed)) return false
        seen.add(trimmed)
        return true
      }),
    )
  }

  const updateEnvVar = (index: number, field: keyof EditableEnvVar, value: string) => {
    clearPreview()
    setEnvVars((items) =>
      items.map((item, current) => (current === index ? { ...item, [field]: value } : item)),
    )
  }

  const removeEnvVar = (index: number) => {
    clearPreview()
    setEnvVars((items) => items.filter((_, current) => current !== index))
  }

  const importFromCurrentShell = () => {
    clearPreview()
    setPathEntries(currentShellPersistablePaths(snapshot))
    setEnvVars(currentShellEditableEnvVars(snapshot))
    setMessage('已从当前 shell 导入可持久化候选项，预览后再写入。')
  }

  const previewChanges = async () => {
    setBusy(true)
    setBusyAction('preview')
    setError(null)
    setMessage(null)
    await paintLoadingState()
    try {
      const result = await previewManagedEnvironmentUpdate(request())
      setPreview(result)
      setMessage(result.changed ? '已生成预览' : '没有检测到变更')
    } catch (previewError) {
      setError(previewError instanceof Error ? previewError.message : String(previewError))
    } finally {
      setBusy(false)
      setBusyAction(null)
    }
  }

  const applyChanges = async () => {
    setBusy(true)
    setBusyAction('apply')
    setError(null)
    setMessage(null)
    await paintLoadingState()
    try {
      const result = await applyManagedEnvironmentUpdate(request())
      setMessage(result.backupPath ? `已写入，备份：${result.backupPath}` : '没有检测到变更')
      setPreview(null)
      onApplied()
    } catch (applyError) {
      setError(applyError instanceof Error ? applyError.message : String(applyError))
    } finally {
      setBusy(false)
      setBusyAction(null)
    }
  }

  const restoreLatestBackup = async () => {
    setBusy(true)
    setBusyAction('restore')
    setError(null)
    setMessage(null)
    await paintLoadingState()
    try {
      const backups = await listConfigBackups(targetPath)
      const latest = backups[0]
      if (!latest) {
        setMessage('没有可恢复的备份')
        return
      }
      if (!window.confirm(`恢复备份：${latest.path}`)) {
        return
      }
      const result = await restoreConfigBackup(targetPath, latest.path)
      setMessage(
        result.preRestoreBackupPath
          ? `已恢复，恢复前备份：${result.preRestoreBackupPath}`
          : '已恢复备份',
      )
      setPreview(null)
      onApplied()
    } catch (restoreError) {
      setError(restoreError instanceof Error ? restoreError.message : String(restoreError))
    } finally {
      setBusy(false)
      setBusyAction(null)
    }
  }

  return (
    <Panel title="受控配置编辑">
      <div className="editor-grid">
        <section className="editor-section">
          <div className="section-head">
            <h3>目标文件</h3>
            <select
              value={targetPath}
              onChange={(event) => {
                clearPreview()
                setTargetPath(event.target.value)
              }}
            >
              <optgroup label="推荐">
                {recommendedConfigs.map((config) => (
                  <option key={config.path} value={config.path}>
                    {fileName(config.path)} - {configFileRole(config.path, shell).label}
                  </option>
                ))}
              </optgroup>
              <optgroup label="兼容文件">
                {compatibleConfigs.map((config) => (
                  <option key={config.path} value={config.path}>
                    {fileName(config.path)} - {configFileRole(config.path, shell).label}
                  </option>
                ))}
              </optgroup>
            </select>
          </div>
          <p className="target-note">
            当前 shell：{shell}。{selectedRole?.detail}
          </p>
          {loadingConfig && <LoadingBar label="正在读取目标文件..." />}
          {configState && (
            <div className="config-state-bar">
              <StatusPill
                label={
                  configState.managedBlockPresent
                    ? '从受控区块加载'
                    : configState.loadSource === 'new'
                      ? '新文件'
                      : '未启用受控区块'
                }
                tone={configState.managedBlockPresent ? 'success' : 'warning'}
              />
              <span>
                {configState.managedBlockPresent
                  ? '下面内容来自当前目标文件的 mac-env 受控区块。'
                  : '下面编辑区为空；可以从当前 shell 导入候选项，或手动新增。'}
              </span>
            </div>
          )}
          {configState?.warnings.map((warning) => (
            <div className="inline-warning" key={warning}>
              {warning}
            </div>
          ))}

          <div className="path-editor">
            <div className="section-head">
              <h3>PATH 前缀</h3>
              <div className="button-row">
                <button
                  type="button"
                  onClick={() => {
                    clearPreview()
                    setPathEntries((entries) => [...entries, ''])
                  }}
                >
                  新增
                </button>
                <button type="button" onClick={dedupePathEntries}>
                  去重
                </button>
                <button
                  type="button"
                  onClick={importFromCurrentShell}
                >
                  从当前 shell 导入
                </button>
              </div>
            </div>
            <p className="target-note">
              这里只写入用户可持久化路径，并以前缀方式保留现有 "$PATH"；系统、nvm、SDKMAN、npm 和 Codex 临时路径不会被写死。
            </p>
            {pathEntries.map((entry, index) => {
              const known = snapshot.pathEntries.find((item) => item.value === entry)
              const duplicate = pathEntries.findIndex((item) => item.trim() === entry.trim()) !== index
              return (
                <div className="path-editor-row" key={`${index}-${entry}`}>
                  <span>{index + 1}</span>
                  <div className="path-input-stack">
                    <input value={entry} onChange={(event) => updatePathEntry(index, event.target.value)} />
                    <em>{known?.sourceDetail ?? '新增路径：写入前请确认它不是临时运行时路径。'}</em>
                  </div>
                  <StatusPill
                    label={
                      duplicate
                        ? '重复'
                        : known?.exists === false
                          ? '不存在'
                          : known?.sourceLabel ?? '待验证'
                    }
                    tone={duplicate || known?.exists === false ? 'warning' : known ? 'success' : 'muted'}
                  />
                  <button type="button" onClick={() => movePathEntry(index, -1)}>
                    上移
                  </button>
                  <button type="button" onClick={() => movePathEntry(index, 1)}>
                    下移
                  </button>
                  <button type="button" onClick={() => removePathEntry(index)}>
                    删除
                  </button>
                </div>
              )
            })}
            {!loadingConfig && pathEntries.length === 0 && (
              <div className="empty-editor-state">当前目标文件没有受控 PATH 前缀。</div>
            )}
          </div>
        </section>

        <section className="editor-section">
          <PathSourcesPanel entries={snapshot.pathEntries} />

          <div className="section-head">
            <h3>环境变量</h3>
            <button
              type="button"
              onClick={() => {
                clearPreview()
                setEnvVars((items) => [...items, { key: '', value: '' }])
              }}
            >
              新增
            </button>
          </div>
          <div className="env-editor">
            {envVars.map((item, index) => (
              <div className="env-editor-row" key={`${index}-${item.key}`}>
                <input
                  aria-label="变量名"
                  value={item.key}
                  onChange={(event) => updateEnvVar(index, 'key', event.target.value)}
                />
                <input
                  aria-label="变量值"
                  value={item.value}
                  onChange={(event) => updateEnvVar(index, 'value', event.target.value)}
                />
                <button type="button" onClick={() => removeEnvVar(index)}>
                  删除
                </button>
              </div>
            ))}
          </div>
        </section>
      </div>

      <div className="editor-actions">
        <button
          className={busyAction === 'preview' ? 'refresh-button is-loading' : 'refresh-button'}
          type="button"
          disabled={busy || !targetPath}
          onClick={previewChanges}
        >
          {busyAction === 'preview' ? (
            <span className="button-loading-content">
              <LoadingSpinner />
              正在预览
            </span>
          ) : '预览变更'}
        </button>
        <button
          className={busyAction === 'apply' ? 'primary-button is-loading' : 'primary-button'}
          type="button"
          disabled={busy || !preview?.changed}
          onClick={applyChanges}
        >
          {busyAction === 'apply' ? (
            <span className="button-loading-content">
              <LoadingSpinner inverted />
              正在写入
            </span>
          ) : '写入配置'}
        </button>
        <button
          className={busyAction === 'restore' ? 'refresh-button is-loading' : 'refresh-button'}
          type="button"
          disabled={busy || !targetPath}
          onClick={restoreLatestBackup}
        >
          {busyAction === 'restore' ? (
            <span className="button-loading-content">
              <LoadingSpinner />
              正在恢复
            </span>
          ) : '恢复最近备份'}
        </button>
        {busyAction && <LoadingBar label="正在处理，请稍候..." compact />}
        {message && <span className="action-message">{message}</span>}
        {error && <span className="action-error">{error}</span>}
      </div>

      {preview && (
        <div className="preview-grid">
          {preview.warnings.length > 0 && (
            <div className="warning-list">
              {preview.warnings.map((warning) => (
                <span key={warning}>{warning}</span>
              ))}
            </div>
          )}
          <pre className="managed-block">{preview.managedBlock}</pre>
          <pre className="diff-block">{preview.diff.length ? preview.diff.join('\n') : 'No changes'}</pre>
        </div>
      )}
    </Panel>
  )
}

function PathSourcesPanel({ entries }: { entries: PathEntrySnapshot[] }) {
  const missingCount = entries.filter((entry) => !entry.exists).length
  const runtimeCount = entries.filter((entry) => entry.scope === 'runtime').length
  const safeCount = entries.filter((entry) => entry.safeToPersist && entry.editable).length

  return (
    <div className="path-source-panel">
      <div className="section-head">
        <h3>当前 PATH 来源</h3>
        <span className="mini-summary">
          {safeCount} 可写 / {missingCount} 不存在 / {runtimeCount} 临时
        </span>
      </div>
      <div className="path-source-list">
        {entries.map((entry, index) => (
          <div className="path-source-row" key={`${entry.value}-${index}`}>
            <span className="path-index">{index + 1}</span>
            <div>
              <code>{entry.value}</code>
              <em>{entry.sourceDetail}</em>
            </div>
            <div className="path-pills">
              <StatusPill label={entry.sourceLabel} tone={pathScopeTone(entry)} />
              <StatusPill
                label={entry.exists ? '存在' : '不存在'}
                tone={entry.exists ? 'success' : 'warning'}
              />
            </div>
          </div>
        ))}
      </div>
    </div>
  )
}

function pathScopeTone(entry: PathEntrySnapshot): 'success' | 'warning' | 'neutral' | 'muted' {
  if (entry.scope === 'user') return 'success'
  if (entry.scope === 'runtime') return 'warning'
  if (entry.scope === 'system' || entry.scope === 'manager') return 'neutral'
  return 'muted'
}

function currentShellPersistablePaths(snapshot: EnvironmentSnapshot): string[] {
  return snapshot.pathEntries
    .filter((entry) => entry.safeToPersist && entry.editable)
    .map((entry) => entry.value)
}

function currentShellEditableEnvVars(snapshot: EnvironmentSnapshot): EditableEnvVar[] {
  return snapshot.envVars
    .filter((item) => !['PATH', 'SHELL'].includes(item.key))
    .map((item) => ({ key: item.key, value: item.value }))
}

function configStateMessage(state: ShellConfigState): string {
  if (state.managedBlockPresent) return '已加载目标文件的 mac-env 受控区块'
  if (state.loadSource === 'new') return '目标文件不存在，写入时会创建'
  return '目标文件存在，但尚未启用 mac-env 受控区块'
}

function ToolCard({ tool }: { tool: ToolSnapshot }) {
  const health = toolHealth(tool)
  return (
    <article className="tool-card">
      <div className="tool-card-header">
        <h2>{tool.name}</h2>
        <StatusPill
          label={health === 'ready' ? '可用' : health === 'warning' ? '需检查' : '未发现'}
          tone={health === 'ready' ? 'success' : health === 'warning' ? 'warning' : 'muted'}
        />
      </div>
      <dl>
        <div>
          <dt>当前</dt>
          <dd>{tool.current ?? '暂无数据'}</dd>
        </div>
        <div>
          <dt>终端命令</dt>
          <dd>{tool.runtimeVersion ?? '暂无数据'}</dd>
        </div>
        <div>
          <dt>版本</dt>
          <dd>{tool.version ?? '由管理器提供'}</dd>
        </div>
        <div>
          <dt>已发现</dt>
          <dd>{tool.installed.length} 项</dd>
        </div>
      </dl>
      {tool.error && <p className="tool-error">{tool.error}</p>}
      {tool.installed.length > 0 && (
        <ul className="installed-list">
          {tool.installed.slice(0, 6).map((item) => (
            <li key={item}>{item}</li>
          ))}
        </ul>
      )}
    </article>
  )
}

function Panel({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="panel">
      <h2>{title}</h2>
      {children}
    </section>
  )
}

function StatusPill({
  label,
  tone,
}: {
  label: string
  tone: 'success' | 'warning' | 'neutral' | 'muted'
}) {
  return <span className={`status-pill ${tone}`}>{label}</span>
}

function LoadingSpinner({ inverted = false }: { inverted?: boolean }) {
  return <span className={inverted ? 'loading-spinner inverted' : 'loading-spinner'} aria-hidden="true" />
}

function LoadingBar({ label, compact = false }: { label: string; compact?: boolean }) {
  return (
    <div className={compact ? 'loading-bar compact' : 'loading-bar'} role="status" aria-live="polite">
      <span className="loading-bar-track" aria-hidden="true">
        <span />
      </span>
      <span>{label}</span>
    </div>
  )
}

function SectionHeading({ title, note }: { title: string; note: string }) {
  return (
    <div className="workspace-heading">
      <h2>{title}</h2>
      <p>{note}</p>
    </div>
  )
}

export default App
