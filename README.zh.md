<div align="center">

# Epicode

## 给 AI 一个难忘的记忆

[![CI](https://github.com/sunormesky-max/epicode/actions/workflows/ci.yml/badge.svg)](https://github.com/sunormesky-max/epicode/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Version](https://img.shields.io/github/v/release/sunormesky-max/epicode)](https://github.com/sunormesky-max/epicode/releases)
[![Docker](https://img.shields.io/badge/Docker-ready-2496ED?logo=docker)](deploy/docker-compose.yml)
[![Rust](https://img.shields.io/badge/Rust-1.88+-orange?logo=rust)](https://www.rust-lang.org/)
[![React](https://img.shields.io/badge/React-19-61DAFB?logo=react)](https://react.dev/)
[![OpenSSF Scorecard](https://api.securityscorecards.dev/v2/github.com/sunormesky-max/epicode/badge)](https://securityscorecards.dev/viewer/?uri=github.com/sunormesky-max/epicode)
[![Security Policy](https://img.shields.io/badge/Security-Policy-blue)](SECURITY.md)
[![Contributions Welcome](https://img.shields.io/badge/Contributions-Welcome-brightgreen)](CONTRIBUTING.md)

[![GitHub stars](https://img.shields.io/github/stars/sunormesky-max/epicode?style=social)](https://github.com/sunormesky-max/epicode/stargazers)
[![GitHub Discussions](https://img.shields.io/github/discussions/sunormesky-max/epicode)](https://github.com/sunormesky-max/epicode/discussions)
[![Docs](https://img.shields.io/badge/Docs-epicode.cn-success)](https://epicode.cn/#/docs)
[![Live Demo](https://img.shields.io/badge/Live-epicode.cn-2ea44f)](https://epicode.cn)

[English](README.md) · [中文](README.zh.md) · [快速开始](#快速开始) · [文档](docs/) · [OpenAPI](backend/docs/openapi.yaml) · [Releases](https://github.com/sunormesky-max/epicode/releases)

</div>

---

Epicode 是一个开源的智能体记忆服务。记忆存放在带第四维（log₂ 压缩时间轴）的四面体空间里；自 v2.15 起这个四维空间可以作为默认检索通道（时间感知的几何排序）——epicode.cn 上已是默认，自托管部署设置 `EPICODE_SPACE4_LIVE=1` 即可开启——BM25 + HNSW 混合搜索只补尾部，以前的每种模式仍可按需指定。另有知识图谱、有效期窗口，以及由 13 个家族工具组成的 MCP 接口，用于跨会话回忆。

## 界面预览

<p align="center">
  <img src="docs/screenshots/landing.webp" alt="Epicode 首页——给 AI 一个永不遗忘的记忆" width="100%" />
</p>

<p align="center">
  <img src="docs/screenshots/dashboard.webp" alt="工作空间总览：记忆数、簇、知识图谱与 30 天增长趋势" width="49%" />
  <img src="docs/screenshots/quickstart.webp" alt="快速上手指南：注册、存入记忆、语义搜索" width="49%" />
</p>

<p align="center">
  <img src="docs/screenshots/api-reference.webp" alt="API 文档：可筛选的 REST 端点目录" width="49%" />
  <img src="docs/screenshots/smrp.webp" alt="SMRP 协议：结构化记忆响应协议" width="49%" />
</p>

<p align="center">
  <img src="docs/screenshots/l0-active-inference.webp" alt="L0 主动推理：记忆驱动意志的三大支柱" width="49%" />
</p>

<p align="center"><sub>截图来自在线服务 <a href="https://epicode.cn">epicode.cn</a>。</sub></p>

## 快速开始

用 Docker Compose 本地启动是最快的方式：

```bash
git clone https://github.com/sunormesky-max/epicode.git
cd epicode/deploy
cp .env.example .env
# 编辑 .env，填入 LLM_API_KEY 和其他密钥
docker compose up --build -d
```

然后存储并搜索一条记忆：

```bash
curl -X POST http://127.0.0.1:8080/api/v1/remember \
  -H "Content-Type: application/json" \
  -H "X-API-Key: your-api-key" \
  -d '{"content": "Epicode 让 AI 拥有持久化的空间记忆", "labels": ["ai", "memory"]}'

curl -X POST http://127.0.0.1:8080/api/v1/search \
  -H "Content-Type: application/json" \
  -H "X-API-Key: your-api-key" \
  -d '{"query": "AI 记忆"}'
```

> 💡 **在线演示：** [epicode.cn](https://epicode.cn)

## 核心特性

- **四维空间** — 记忆以五胞体放置在 (x, y, z, w) 中：语义拓扑加一条 log₂ 时间轴。查询 → 标签桥 → 时代邻近种子 → 顶点共享图上的空间 PPR，混合搜索只补尾部。在 epicode.cn 上，以及任何以 `EPICODE_SPACE4_LIVE=1` 启动的部署里，它是账号默认通道，`mode=space4` 返回纯 4D 排序；不开这个开关则检索行为不变。在一个生产账号上与原默认对比：时间锚定查询 nDCG 平均 +0.10（5/5 种子显著），真实查询由三位互不知情的 LLM 盲评给出 74 : 28——见 [Benchmarks](docs/benchmarks.md)。
- **混合搜索** — BM25 + HNSW 负责补默认排序的尾部，并作为显式模式保留，与 exact、semantic、graph(+PPR)、auto、fusion 并列。
- **知识图谱** — 自动关系提取，动态更新图谱。
- **MCP 集成** — 13 个家族工具覆盖 70 个操作：调用家族并指定 `operation` 与该操作的参数（如 `memory` 的 `operation="search"`）。平铺工具名仍可调用。涵盖记忆、身份、技能与 L0 意志通道。
- **L0 主动推理** — 携带证据的意志信号，支持 REST/MCP inbox 与执行回执。
- **SMRP 协议** — 与传输层正交的结构化记忆响应，包含 tier、检索来源及可选拓扑/安置元数据。
- **多租户 Cloud** — 用户管理、配额、邀请码和管理员控制。
- **自托管防御** — `epicode-guard` 监控 SSH/Web/蜜罐流量并自动封禁攻击者。

## 架构概览

```text
AI 代理 → POST /api/v1/remember
    → Nginx（剥离 /api 前缀）
    → 安全中间件（API Key + 速率限制 + 能量检查）
    → GatewayCenter（嵌入计算 → LLM 分类 → 空间放置）
    → 新四面体放入 Space（自动合并近距离顶点）
    → 知识图谱更新
    → 调度器后台运行：脉冲 / 自动链接 / 去重 / 梦境循环
```

更多细节见 [docs/architecture.md](docs/architecture.md)（英文）。

## 技术栈

| 层级 | 技术 |
|------|------|
| 前端 | React 19 · TypeScript · Vite 7 · Tailwind CSS |
| 后端 | Rust · Axum · Tokio · SQLite · ONNX Runtime |
| 搜索 | 四维空间 · HNSW · BM25 · ONNX 嵌入 |
| 认知 | DeepSeek LLM API |
| 防御 | Rust · nftables · firewalld · TCP 蜜罐 |
| 部署 | Docker · Docker Compose · Kubernetes · Nginx |

## 本地开发

```bash
# 前端
cd frontend
npm install
npm run dev        # http://localhost:5173

# 后端
cd backend
cargo build --release
cargo test --all-targets
./target/release/epicode --cloud   # Cloud 模式 :9111
```

完整开发环境配置见 [CONTRIBUTING.md](CONTRIBUTING.md)（英文）。

## Docker 部署

```bash
cd deploy
cp .env.example .env
# 填写 LLM_API_KEY、EPICODE_ADMIN_KEY、EPICODE_MASTER_KEY
docker compose up --build -d
```

本机 HTTP 网关地址为 `http://127.0.0.1:8080`。公网部署必须在其前方配置 TLS 代理；详见 [docs/deployment.md](docs/deployment.md)（英文）。

## 文档

- [Architecture](docs/architecture.md) — 数据流、空间模型、并发模型（英文）。
- [API Reference](docs/api-reference.md) — HTTP 端点与 MCP 工具（英文）。
- [执行者手册](backend/system_skills/epicode_system_manual.md) — 智能体/worker 接入的唯一权威手册与完整工具清单（由握手下发）。
- [MCP Protocol](docs/mcp-protocol.md) — SMRP 信封与代理集成（英文）。
- [Configuration](docs/configuration.md) — 环境变量与密钥（英文）。
- [Benchmarks](docs/benchmarks.md) — 性能数据与硬件需求（英文）。
- [Deployment](docs/deployment.md) — Docker、Kubernetes 与裸机部署（英文）。
- [Examples](docs/examples.md) — curl、Node.js、Python 示例（英文）。
- [Troubleshooting](docs/troubleshooting.md) — 常见问题与排查（英文）。

## SDK

### Python

```bash
pip install epicode-sdk
```

```python
from epicode import EpicodeClient

client = EpicodeClient("your-api-key")
client.remember("项目截止日期是6月15日")
results = client.search("截止日期")
```

### TypeScript / JavaScript

```bash
npm install epicode-sdk
```

```typescript
import { EpicodeClient } from "epicode-sdk";

const client = new EpicodeClient("your-api-key");
await client.remember("已部署 v2.3 到生产环境");
const results = await client.search("生产部署");
```

> **注意：** 旧包名 `tetramem-sdk` 已弃用，请使用 `epicode-sdk`。

## 社区与贡献

欢迎贡献！

- [Discussions](https://github.com/sunormesky-max/epicode/discussions) — 提问和交流想法。
- [Issues](https://github.com/sunormesky-max/epicode/issues) — Bug 报告和功能请求。
- [Contributing Guide](CONTRIBUTING.md) — 开发环境、提交规范、PR 流程（英文）。
- [Security Policy](SECURITY.md) — 安全漏洞私下报告方式。
- [Roadmap](ROADMAP.md) — 即将推出的功能和长期规划（英文）。

## 许可证

Epicode 采用 [MIT License](LICENSE) 开源许可证。

> **关于构建期依赖的说明。** 本地嵌入引擎（`backend/src/engine/vector.rs`）
> 依赖 [`ort`](https://crates.io/crates/ort) crate，首次构建后端时会从
> `ort-rs` 官方分发镜像（`cdn.pyke.io`）下载一个**采用 MIT 许可证**的预编译
> [ONNX Runtime](https://github.com/microsoft/onnxruntime)。这是第三方预编译二进制，
> 非源码。如需完全从源码构建，或改用系统自带的 ONNX Runtime，请在构建时设置
> `ORT_STRATEGY=system` / `ORT_LIB_DIR`（或 `ORT_STRATEGY=compile`）。详见
> [`ort` 文档](https://docs.rs/ort)。

---

<div align="center">

[![Star History Chart](https://api.star-history.com/svg?repos=sunormesky-max/epicode&type=Date)](https://star-history.com/#sunormesky-max/epicode&Date)

**Made with ❤️ by [sunormesky-max](https://github.com/sunormesky-max) and contributors.**

</div>
