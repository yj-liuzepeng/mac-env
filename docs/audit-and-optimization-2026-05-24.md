# 项目核查与优化记录（2026-05-24）

## 范围与基线

本次检查覆盖前端实现、Tauri/Rust 后端、测试与构建脚本、本机真实 shell 工具输出、依赖审计和项目工程状态。

检查基线：

- 项目为 React + TypeScript + Vite + Tauri 的 macOS 桌面应用。
- 修改前 `npm run check` 通过：前端 7 项测试、Rust 20 项测试、生产构建通过。
- 修改前 `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` 通过。
- 当前目录不是 Git 仓库。

## 已确认并完成修复

### 1. uv Python 版本路径误持久化

证据：

- 当前 shell 的 `PATH` 中包含 `/Users/liuzepeng/.local/share/uv/python/cpython-3.10-macos-aarch64-none/bin`。
- 原实现仅排除了 `~/.local/bin`，未排除 `~/.local/share/uv/python/.../bin`。

影响：

- 从当前 shell 导入配置后，可能把具体 Python 版本路径写死，抵消 `uv python pin --global` 的切换效果。

处理：

- 将 uv Python 版本目录识别为管理器动态路径，禁止写入受控 `PATH`。
- 增加回归测试，验证分类和写入过滤行为。

### 2. 外部命令大输出时可能阻塞

证据：

- 原实现将 stdout/stderr 设置为 pipe，但只在子进程退出后读取。
- 子进程输出超过管道容量时，可能无法退出并最终命中超时逻辑。

处理：

- 在命令运行期间并发读取 stdout/stderr，继续保留 20 秒超时保护。
- 增加大输出命令回归测试。

### 3. Shell 配置写入可靠性不足

证据：

- 原实现创建备份后直接调用 `fs::write` 覆盖目标配置文件。

影响：

- 中断或写入异常可能使 shell 配置文件出现部分写入。

处理：

- 改为同目录临时文件写入、同步后原子替换目标文件。
- 保留原文件权限，并在目标为符号链接时写入链接指向的文件，不破坏 dotfiles 链接。
- 增加权限与符号链接场景测试。

### 4. 配置预览 diff 会误报未修改内容

证据：

- 原 `simple_diff` 以相同行号比较；插入受控区块后，尾部相同内容会被误标为删除/新增。

处理：

- 使用共同前缀/共同后缀裁剪后仅展示变化区段，适配本应用单一区块写入模型。
- 增加“中部插入后不报告尾部内容变化”的测试。

### 5. 环境变量值首尾空格被静默改变

证据：

- 原清洗逻辑对环境变量 value 调用 `trim()`。

处理：

- 变量名继续规范化，变量值保留原输入语义。
- 增加保留首尾空格测试。

### 6. Python 全局版本切换后界面仍显示旧解析结果

证据：

- 执行 `uv python pin --global 3.11.15` 后，全局 pin 已更新。
- 原实现刷新时读取 `uv python find --show-version --no-project`；当前用户目录的 `~/.python-version` 会覆盖全局 pin，使该命令仍返回 `3.10.20`。

处理：

- Python 面板的当前选择改为读取 `uv python pin --global`，直接反映应用修改的目标状态。
- UI 标签改为“全局 pin”，并说明当前 shell 或项目级 pin 仍可能覆盖该设置。

### 7. 浏览器演示界面将写操作伪装为成功

证据：

- 浏览器访问 Vite 开发地址时不存在 Tauri IPC。
- 原前端 API 在非 Tauri 环境下为版本切换、开机自启和配置写入直接返回演示成功结果。
- 故障排查时本机没有生成 `~/.mac-env/operation-log.jsonl`，说明用户看到的切换反馈未到达桌面后端。

处理：

- 浏览器演示页面增加显著提示，说明无法修改本机环境。
- 非 Tauri 环境下的版本切换、开机自启、配置写入与恢复操作改为返回明确错误，不再显示伪成功。

### 8. 版本设置按钮缺少可见反馈与落地验证

证据：

- 三个版本设置按钮原先会先调用 `window.confirm`，在桌面 WebView 中用户可能看不到可操作反馈。
- 后端原先只依据切换命令的退出状态判定成功，没有再次读取设置目标。

处理：

- 移除版本设置按钮前的阻塞式原生确认，点击后立即展示执行中的反馈状态。
- 成功、失败与调用错误均在对应工具卡片下方以可读状态块展示，并添加 `aria-live` 通知。
- Node、Python、Java 切换命令成功后分别复核 nvm 默认别名、uv 全局 pin 与 SDKMAN 当前链接；复核不一致时按失败结果反馈。

### 9. Python 全局 pin 不等于终端 `python` 默认版本

证据：

- 用户切换 Python 后，`uv python pin --global` 已变为 `3.9.6`，但新 zsh 中的 `python --version` 仍返回 `3.10.20`。
- `~/.zshrc` 存在固定版本路径 `~/.local/share/uv/python/cpython-3.10-.../bin`，该路径优先于稳定入口。
- `uv python install --default` 会在 `~/.local/bin` 创建可跟随选择更新的 `python` 与 `python3` 入口。

处理：

- Python 操作改为同时执行 `uv python install --default --force <version>` 与 `uv python pin --global <version>`。
- 设置完成后使用新的交互式 zsh 校验 `python --version`，而不只校验 pin 文件。
- 对旧式 uv 固定版本 PATH 行进行定向迁移：备份 shell 配置、删除固定版本行，并显式确保 `~/.local/bin` 处于可执行搜索前列。
- UI 改为“Python 终端默认版本 / 设为终端默认”，避免把 pin 与终端命令含义混淆。

### 10. 应用进程旧 PATH 会污染新终端版本验证

证据：

- Tauri 进程可能继承启动它的旧 Node/Python/Java 动态 PATH。
- 即使默认设置已切换，原快照仍可能沿用继承路径报告旧 runtime。

处理：

- 新增模拟新终端的执行路径，在加载用户 zsh 配置前移除继承来的 nvm、uv Python、SDKMAN 与 Codex 动态目录。
- Node、Python、Java runtime 及环境 PATH 快照统一使用该路径。
- Node 设置成功后验证新终端实际 `node -v`，而不只验证 alias 内容。

### 11. Python 下拉列表包含不可作为 uv 默认入口的外部版本

证据：

- `uv python list --only-installed` 同时报告 Homebrew/System 与 uv 管理的 Python。
- 操作记录中选择 Homebrew 发现的 `3.14.5` 后，`uv python install --default` 失败，因为该请求没有 uv 可安装的下载目标。

处理：

- Python 可选列表改用 `uv python list --only-installed --managed-python`。
- 当现存全局 pin 不在可管理列表中时，界面显示解释性警告并引导选择可落地版本。

### 12. Python PATH 迁移可能删除同一行中的用户自定义目录

证据：

- 原迁移逻辑检测到固定 uv 版本路径后会删除整条 `export PATH=...`。
- 例如一行同时包含 `$HOME/custom/bin` 与固定 uv 目录时，自定义目录也会丢失。

处理：

- 迁移改为只删除 `PATH` 内的 uv 固定版本片段，并保留其他目录及 `$PATH`。
- 增加同一行混合自定义目录的回归测试。

### 13. 恢复备份未复用安全写入路径

证据：

- 正常配置写入已经使用原子替换并保护符号链接，但恢复备份仍直接 `fs::copy` 到目标路径。

影响：

- 恢复时中断可能留下不完整配置；目标为 dotfiles 符号链接时行为也与正常写入不一致。

处理：

- 读取备份内容后通过统一的原子写入函数恢复。
- 增加恢复到符号链接配置文件的回归测试。

## 已确认、待后续实施

### 1. 前端工具链安全告警

- `npm audit --audit-level=moderate` 确认存在 5 项中等级别开发依赖告警，涉及 `vite@5.4.21`、`vitest@2.1.9` 和 `esbuild` 链。
- npm 建议修复路径包含 `vite@8.0.14` 和 `vitest@4.1.7`。
- 当前 Node 为 `v20.15.0`，而 `vite@8.0.14` 要求 `^20.19.0 || >=22.12.0`。

后续动作：

1. 先升级并固定项目使用的 Node 版本。
2. 再升级 Vite、Vitest 与相应 React 插件。
3. 重新执行开发启动、构建、单测和 `npm audit`。

### 2. WebView Content Security Policy

- `src-tauri/tauri.conf.json` 当前配置 `"csp": null`。

后续动作：

- 根据打包资源和 Tauri 开发/生产加载方式配置最小可用 CSP，并对开发与安装包分别验证。

### 3. 工程管理与存储空间

- 当前目录没有 `.git`。
- `src-tauri/target` 在检查时占用约 `4.0G`。

后续动作：

- 初始化 Git 版本管理。
- 清理可再生成的 Rust 编译产物，并保留 `.gitignore` 规则。

### 4. 环境刷新性能

- `collect_environment_snapshot` 为读取 PATH、Node、Python、Java 状态会多次启动交互式 zsh。
- 包含真实 shell 初始化的 Rust 测试目前约需 4 秒，界面手动刷新也会承受相似等待。

后续动作：

- 合并新终端中的 runtime/PATH 探测为一次调用，再分别解析结果。
- 为快照刷新添加耗时观察，避免 shell 初始化配置增长后界面逐渐变慢。

## 验证记录

修复完成后的实际结果：

- `cargo fmt --manifest-path src-tauri/Cargo.toml --check`：通过。
- `npm run check`：通过；前端 7 项测试通过，Rust 测试由基线的 20 项增加至 28 项并全部通过，生产构建通过。
- `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`：通过。
- `npm audit --audit-level=moderate`：仍报告 5 项中等级别工具链告警，与待处理的 Vite/Vitest/esbuild 升级事项一致。
- 浏览器访问开发地址时已显示只读演示提示，且 Python 面板标签已变更为“全局 pin”。
- 浏览器演示页点击版本设置按钮已验证会即时显示明确失败反馈，不再无响应或伪成功。
- 真实命令冒烟验证：`uv python pin --global` 临时从 `3.10` 切换至 `3.11.15` 并恢复成功；`sdk default java` 临时从 `8.0.492-zulu` 切换至 `17.0.12-tem` 并恢复成功。
- Python 终端切换已落地验证：按当前已选目标将默认入口设置为 `3.9.6` 后，新的交互式 zsh 中 `python --version` 与 `python3 --version` 均返回 `Python 3.9.6`；原 `~/.zshrc` 已备份为 `~/.zshrc.mac-env.backup-python-terminal-20260524213946`。
- Node 已通过 `v18.20.8` 与 `v20.15.0` 的切换操作验证，并在新终端 runtime 核查中确认默认值与实际 `node -v` 一致。
- Python 可选列表现仅包含 uv 管理版本；恢复备份现复用原子写入并已覆盖符号链接目标的测试。
