# mac-env

`mac-env` 是一个使用 React、TypeScript 与 Tauri 构建的 macOS 本地开发环境管理工具。

## 已实现功能

- 扫描 Node.js / nvm、Python / uv、Java / SDKMAN 的当前状态与已安装版本。
- 查看关键环境变量、当前 `PATH` 条目及其来源分类。
- 切换 nvm 默认 Node、uv 管理的终端默认 Python 和 SDKMAN 默认 Java。
- 在应用中直接读取与编辑完整 `~/.zshrc`，保存前自动备份并防止覆盖外部新改动。
- 预览配置变更，自动备份并支持恢复最近备份。
- 记录版本切换操作，提供菜单栏驻留与 LaunchAgent 开机自启。

## 安全边界

- 应用只允许管理当前用户 home 目录下的 `~/.zshrc`。
- `.zshrc` 原文编辑器允许显式修改完整文件；保存前自动备份，且若文件已在外部改变则拒绝覆盖。
- 系统路径及 nvm、SDKMAN、uv、npm、Codex 等动态运行路径不会持久化到受控 `PATH`。
- 写入前创建备份，并通过同目录临时文件原子替换目标配置；已有符号链接会保留。
- Python 切换会维护 `~/.local/bin` 中稳定的 `python` / `python3` 入口，并迁移会阻止切换的旧式 uv 固定版本 PATH。

## 开发命令

```bash
npm install
npm run tauri:dev
```

质量检查：

```bash
npm run check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
npm audit --audit-level=moderate
```

前端开发服务器可使用 `npm run dev` 单独启动，非 Tauri 环境下页面使用演示数据。

## 当前待办

- 升级 Vite/Vitest 依赖链以处理开发依赖安全告警；升级前需要同步将 Node 从当前 `v20.15.0` 提升至 Vite 8 支持的版本。
- 为 Tauri WebView 配置合适的 Content Security Policy。
- 初始化 Git 仓库，并定期清理 `src-tauri/target` 本地编译产物。

详细核查与优化记录见 [docs/audit-and-optimization-2026-05-24.md](docs/audit-and-optimization-2026-05-24.md)。
