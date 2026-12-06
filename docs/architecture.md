# Veil Browser 架构设计文档

## 1. 系统定位与目标
**Veil Browser** 是一个基于 Rust 构建的个人与小团队实战级指纹浏览器，聚焦以下核心能力：
- **多账号物理隔离**：每个环境（Profile）拥有独立的 `--user-data-dir` 物理目录、独立随机本地代理端口与独立生命周期。
- **确定性一致指纹**：同一 `seed` 结合目标操作系统（Windows / macOS / Linux）确定性生成相互自洽的硬件与软件指纹组合，确保环境重启后指纹保持稳定且无跨平台特征冲突。
- **零泄露本地代理网关**：Rust Tokio 异步代理网关为每个运行中环境提供独立 `127.0.0.1:<port>` 桥接，支持带账密认证的 HTTP / HTTPS / SOCKS5 上游代理，SOCKS5 强制使用域名远程解析（`ATYP=0x03`），上游异常严格 **Fail-Closed**（502 断连，绝不回退直连）。
- **双通道隐蔽注入与可演进内核**：同时支持 MV3 隐身扩展注入、无 `Runtime.enable` 的 CDP 注入，以及预留面向未来 C++ 魔改内核（`PatchedChromium`）的直传配置文件通道。
- **桌面端 + 本地 REST API + CLI**：Tauri v2（React + TypeScript）桌面端、本地 Axum REST API（支持 Playwright/Puppeteer `connectOverCDP`）与 `veil-cli` 共享同一核心引擎。

## 2. 总体分层架构

```mermaid
flowchart TD
    UI["Tauri v2 Desktop (React + TS)"] --> IPC["Tauri IPC Commands"]
    CLI["veil-cli"] --> PM["ProfileManager (veil-launcher)"]
    Auto["Playwright / Puppeteer"] --> API["Axum REST API (veil-api)"]
    IPC --> PM
    API --> PM

    PM --> Core["veil-core (Domain, Fingerprint, AES-256-GCM)"]
    PM --> Storage["veil-storage (SQLite + Isolated Profile Dirs)"]
    PM --> Proxy["veil-proxy (Tokio Local Gateway + IP Geo Probe)"]
    PM --> Stealth["veil-stealth (Stealth JS + MV3 Ext + Native Patch JSON)"]
    PM --> Kernel["Kernel Discovery & Process Lifecycle"]

    Proxy -->|"127.0.0.1:ephemeral_port (Fail-Closed)"| Browser["Chromium Process"]
    Stealth -->|"MV3 Ext / No-Runtime.enable CDP / --veil-fingerprint-config"| Browser
    Storage -->|"--user-data-dir"| Browser
```

## 3. 核心模块职责

| Crate | 职责 |
|---|---|
| `veil-core` | 统一错误类型 `VeilError`、AES-256-GCM 密钥盒 `SecretBox`、确定性指纹模型与一致性校验 `FingerprintGenerator`、Profile/Proxy/Kernel 领域模型 |
| `veil-storage` | SQLite（WAL 模式）持久化与迁移、敏感代理密码自动加解密、Profile 物理隔离目录管理器 `ProfileDirManager` |
| `veil-proxy` | 每环境独立 Tokio 异步本地代理网关（HTTP CONNECT / 明文 HTTP / SOCKS5 RFC1928+1929 远程 DNS）、出口 IP 地理信息与推荐语言探测 |
| `veil-stealth` | 幂等隐蔽注入脚本生成（Mulberry32 确定性微扰）、MV3 `world: "MAIN"` 扩展包生成、面向 C++ 魔改内核的配置导出 |
| `veil-launcher` | 系统/自定义 Chromium 内核扫描、防泄露启动参数构建、无 `Runtime.enable` 痕迹 CDP 注入器、`ProfileManager` 生命周期协调 |
| `veil-api` | Axum 0.8 本地 REST API（默认 `127.0.0.1:47890`），提供环境 CRUD、启停、CDP `wsEndpoint` 返回、代理测速与内核管理 |
| `veil-cli` | 命令行管理与常驻 API 守护入口 |
| `apps/desktop` | Tauri v2 + React + Vite + Tailwind CSS 桌面管理端 |

## 4. 确定性指纹一致性模型
1. **Seed 驱动**：使用 `ChaCha8Rng::seed_from_u64(seed)` 决定屏幕分辨率、DPI、CPU 核心数、内存大小与 GPU 型号，保证相同 `seed` 每次重算结果完全一致。
2. **OS-硬件强绑定**：
   - `Windows` -> `Win32` + `Windows NT 10.0; Win64; x64` + ANGLE Direct3D11（NVIDIA/AMD/Intel）+ Windows 常见字体集。
   - `MacOS` -> `MacIntel` + `Macintosh; Intel Mac OS X 10_15_7` + Apple Silicon M1/M2/M3 GPU + macOS 字体集。
   - `Linux` -> `Linux x86_64` + `X11; Linux x86_64` + Mesa Intel/AMD GPU + Linux 字体集。
3. **冲突自检**：`validate_consistency()` 自动检查 `platform`、`user_agent`、`webgl_renderer` 与 `os` 是否自洽，避免跨系统特征混搭。

## 5. 双通道隐蔽注入与内核演进契约
针对品牌版 Chrome 137+ 禁用 `--load-extension` 的现实限制，启动器按内核类型自动路由：
1. **`ChromiumForTesting` / Ungoogled Chromium**：生成 MV3 扩展（`run_at: "document_start"`, `world: "MAIN"`, `all_frames: true`）通过 `--load-extension` 注入。
2. **`StandardChrome`（或开启自动化 CDP 时）**：启动后经 `tokio-tungstenite` 连接页面 WS，发送：
   - `Page.addScriptToEvaluateOnNewDocument`
   - `Emulation.setTimezoneOverride`
   - `Emulation.setLocaleOverride`
   - `Emulation.setGeolocationOverride`
   - `Emulation.setUserAgentOverride`（含完整 `userAgentMetadata` Client Hints）
   全程**不调用 `Runtime.enable`**，避免触发常规 CDP 检测器；注入完成后释放 WS 连接以便外部 Playwright/Puppeteer 接管。
3. **`PatchedChromium`（未来 C++ 魔改内核）**：通过 `--veil-fingerprint-config=<path>` 直接读取 `<data_dir>/profiles/<uuid>/veil_config.json`，关闭 JS/CDP 双重 Hook。

## 6. 代理网关与防泄露机制
- 浏览器强制通过 `--proxy-server=http://127.0.0.1:<local_port>` 与 `--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1` 阻断本地 DNS 解析。
- 上游为 SOCKS5 时，网关严格发送 `ATYP=0x03` 域名请求，将 DNS 解析完全留在代理远端。
- 任何上游建连、认证或握手异常均立即向浏览器返回 `502 Bad Gateway` 并断连（Fail-Closed）。
- 架构上通过 `ProxyProtocol` 与 `connect_upstream` 抽象预留代理链及 `sing-box` Sidecar 接入点。

## 7. 数据安全与多机同步预留
- 本地生成 32 字节随机主密钥保存于数据目录 `master.key`，代理密码等敏感字段通过 `AES-256-GCM` 加密为 `v1:<base64(nonce || ciphertext)>` 后写入 SQLite。
- `profiles` 与 `kernels` 表均内置 UUID 主键、`created_at`、`updated_at` 与 `sync_version`，为后续加密环境包导入导出及 WebDAV/S3/R2 云同步提供平滑演进基础。

## 8. 分期路线图
- **Milestone 1（当前垂直切片）**：完成全 Rust Workspace、确定性指纹与加密、SQLite 与物理隔离目录、HTTP/SOCKS5 本地代理网关与出口探测、双通道隐蔽注入、Axum REST API + CLI 与 Tauri v2 桌面端闭环。
- **Milestone 2（工程增强）**：内置固定版本 Chromium 下载器（Chrome for Testing / Ungoogled）、Cookie 批量导入导出、用户自定义扩展托管、加密 `.veilprofile` 环境包导入导出。
- **Milestone 3（团队协作与强对抗）**：WebDAV/R2 云端增量同步与环境占用锁、Win32 多窗口群控同步器、对接自编译 C++ 魔改 Chromium 内核与 `sing-box` 全协议节点。
