# Veil Browser

基于 Rust 编写的轻量级实战指纹浏览器（Antidetect Browser）：提供多账号物理隔离、确定性自洽指纹、Tokio 异步防泄露本地代理网关、环境模板与克隆、本地 REST API（支持 Playwright / Puppeteer CDP 接管）以及 Tauri v2 + React 桌面客户端。

> 详细架构与模块设计请参阅 [docs/architecture.md](docs/architecture.md)。

## 核心特性

- **多账号物理隔离**：每个环境（Profile）拥有独立 `--user-data-dir`、独立加密存储与独立生命周期。
- **确定性一致指纹**：基于 `ChaCha8Rng` 与单一 `seed` 生成 OS / User-Agent / Client Hints / WebGL / 屏幕 / 字体 / CPU / 内存自洽组合，支持一键克隆并强制分配全新 `seed`。
- **双通道隐蔽注入**：
  - 针对 Chrome for Testing / Ungoogled Chromium 生成 MV3 `world: "MAIN"` + `document_start` 扩展；
  - 针对标准版 Chrome 137+ 启动持久 Browser-level CDP Guard（`Target.setAutoAttach` + `Page.addScriptToEvaluateOnNewDocument` + `Emulation.*`），全程**不调用 `Runtime.enable`**；
  - 预留 `PatchedChromium`（`--veil-fingerprint-config`）直传配置接口。
- **零泄露本地代理网关**：每实例绑定独立 `127.0.0.1:<port>`，支持 HTTP / HTTPS / SOCKS5（含账密认证与 `ATYP=0x03` 远程 DNS），上游异常严格 **Fail-Closed**（502 断连，绝不回退直连）；支持自动检测本机系统代理/本地端口，以及导入 TXT / CSV / JSON / Sing-box / Clash YAML 配置与出口 IP 地区同步。
- **环境模板与本地持久化**：SQLite（WAL 模式）持久化环境、内核与自定义模板，代理密码采用本地主密钥 + `AES-256-GCM` 加密落盘；内置跨境电商、社媒、macOS 办公、指纹检测 4 套开箱模板。
- **自动化友好**：内置 Axum REST API（默认 `127.0.0.1:47890`）与 `veil-cli`，启动环境即返回 `ws_endpoint` 供 Playwright / Puppeteer 直接 `connectOverCDP`。

## Workspace 结构

| 路径 | 职责 |
|---|---|
| `crates/veil-core` | 领域模型、内置模板预设、AES-256-GCM `SecretBox`、确定性指纹生成与一致性校验 |
| `crates/veil-storage` | SQLite WAL 持久化（环境/内核/模板）与物理隔离目录管理 |
| `crates/veil-proxy` | Tokio 本地代理网关、本机代理检测、多格式配置导入解析与出口 IP 探测 |
| `crates/veil-stealth` | 幂等隐蔽注入脚本、MV3 扩展包生成与原生魔改配置导出 |
| `crates/veil-launcher` | 内核扫描发现、启动参数构建、持久 CDP Stealth Guard 与 `ProfileManager` |
| `crates/veil-api` | Axum 0.8 本地 REST API 服务 |
| `crates/veil-cli` | 命令行管理与常驻 API 守护入口 |
| `apps/desktop` | Tauri v2 + React + TypeScript + Tailwind CSS 桌面管理端 |

## 快速开始

### 环境要求
- Rust (`1.75+`, 本项目验证环境 `1.100.1`)
- Node.js (`20+`) & `pnpm`
- Windows / macOS / Linux（桌面端需对应平台 WebView 运行时，如 Windows WebView2）

### 启动桌面客户端（开发模式）

```powershell
Set-Location apps/desktop
pnpm install
pnpm tauri dev
```

### 构建桌面客户端（独立 Release）

```powershell
Set-Location apps/desktop
pnpm install
pnpm tauri build --no-bundle
```

独立可执行文件默认输出到 `target/release/veil-desktop.exe`（如需生成 MSI / NSIS 安装包，可运行 `pnpm tauri build`；如在 `pnpm build` 后直接调用 `cargo`，需加上 `--features custom-protocol`）。

### 启动本地 API / CLI

```powershell
cargo run -p veil-cli -- serve --port 47890
```

### 运行测试

```powershell
cargo test --workspace --exclude veil-desktop
```

## License

MIT
