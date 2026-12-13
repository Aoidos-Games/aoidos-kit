# 分层与演进路线

本工作区采用 Aoidos-Games 统一的可复用 crate 分层设计：`aoidos-*` 承载与具体产品无关的组织级基础设施与引擎/框架组件，具体产品仓库（如 `historia-*`、`echo-*`）只做领域规则、内容与薄装配。

## 当前工作区

| 工作区 crate | 等级 | 职责 | 外部依赖 |
| --- | --- | --- | --- |
| `aoidos-platform` | L1 平台基础 | 可移植相对路径、目录包含边界、换行规范化、系统标准目录、原子写入、超时进程树与可选 OS 原语 | 无（默认纯标准库；可选原生 feature） |
| `aoidos-foundation` | L1 空间基础 | 右手米制世界坐标、向量、四元数旋转与基础轴对齐包围盒几何（后续按需扩展 ID、诊断与序列化基础约定） | [`glam`](../standards/dependencies.md) |
| `aoidos-media` | L2 媒体适配 | 安全媒体类型、组件化 SDK 锁定、PCM 重采样、ASS 光栅化与 FFmpeg 解码抽象 | 默认仅 `aoidos-platform`；可选原生 feature 对接 `aoidos-sdk` 组件 |
| `aoidos-xtask` | L2 工程调度 | 跨仓库可复用的分层检查、Miri、覆盖率、增量验证与 Git hooks 内核 | `aoidos-platform`、`serde_json`、可选 `sha2` |

`aoidos-platform` 与 `aoidos-foundation` 最初在 `aoidos-historia` 中以独立元数据、零上层耦合的 L1 crate 形式孵化，现已迁入 `aoidos-kit` 作为组织级共享工作区的首批成员。`aoidos-media` 作为 L2 适配层承接原生媒体运行时，具体契约见[媒体适配](media.md)。

## 规划中的 `aoidos-*` 演进分层

遵循“**按为什么会改拆、不提前拆空 crate**”原则：先在现有 crate 内收敛公开 API，仅当出现第二个消费者、独立生命周期或编译/链接隔离需求时才升格为独立 crate。虚线表示有真实需求再创建的候选 crate：

```mermaid
flowchart TD
    subgraph bevyAdapters["候选引擎适配层：唯一允许依赖 Bevy（按需引入）"]
        Bridge["aoidos-bevy-bridge · 模拟状态 <-> ECS 同步"]
        Render["aoidos-bevy-render"]
        Ui["aoidos-bevy-ui"]
        Input["aoidos-bevy-input"]
        Audio["aoidos-bevy-audio（暂缓）"]
        Physics["aoidos-bevy-physics（暂缓）"]
    end

    Media["L2：aoidos-media · FFmpeg / libass 纯 C FFI 安全封装（零 cxx）"]
    Script["候选 L3：aoidos-script · Luau 沙箱与宿主 API"]
    Sim["候选 L2：aoidos-sim · 确定性时钟 / 调度 / RNG / 命令协议"]
    Platform["L1：aoidos-platform · 路径、目录边界、换行、标准目录"]
    Foundation["L1：aoidos-foundation · 数学 glam、ID、诊断、序列化"]

    Bridge --> Script
    Bridge --> Sim
    Render --> Foundation
    Ui --> Foundation
    Input --> Foundation
    Audio -.-> Foundation
    Physics -.-> Foundation

    Media --> Platform
    Script --> Sim
    Script --> Platform
    Sim --> Foundation
    Sim --> Platform
```

## 原生 FFI 边界约定（`aoidos-sdk` ↔ `aoidos-kit` ↔ 产品仓）

- **`aoidos-sdk` 保持纯原生构建仓**：只放 C/C++/CMake 构建脚本、纯 C++ Sidecar（`aoidos-asr-worker`、`aoidos-llm-worker`，AI 侧零 Rust FFI）与三平台预编译产物。v1.0.0 起媒体产物按 `ffmpeg`、`media-bridge`、`libass` 及文本依赖组件发布，C99 桥 ABI 主版本保持为 1。
- **`aoidos-kit` 收口所有媒体 `unsafe` FFI**：`aoidos-media` 承接 FFmpeg 与 `libass` 这两个纯 C 库的 Rust 绑定与安全抽象（`AssRenderer`、解复用/重采样安全句柄），并通过 `sdk-lock.toml` 按目标平台和组件包强绑定 `aoidos-sdk` 版本与 SHA-256。组件组装、环境变量与时间轴约定见[媒体适配](media.md)。
- **不使用 `cxx`**：FFmpeg 与 `libass` 均为纯 C API，采用薄 `extern "C"` + Safe Rust 封装，避免无谓的 C++ 桥接层与下游本机 `libclang`/C++ 编译器依赖。
- **产品仓零裸 FFI**：`aoidos-echo` 等产品仓只消费 `aoidos-kit` 的安全 Rust 抽象，保持纯安全 Rust。

## 核心架构原则

1. **按“为什么会改”拆，而非按目录拆**：平台抽象、数学/标识基础、媒体 FFI 适配、确定性模拟、脚本宿主、引擎适配与工程工具的变更原因彼此独立，不因文件相邻而耦合。
2. **不提前拆空 crate**：没有真实消费者时不预建空 crate（特别是音频、物理与完整 3D 渲染适配）。
3. **引擎与原生类型不得泄漏出适配层**：`aoidos-platform`、`aoidos-foundation` 及未来的 `aoidos-sim`、`aoidos-script` 均不得出现 `bevy` / `slint` / `wgpu` / FFmpeg / `libass` 裸类型；跨层只走纯 Rust 公开 API 与纯数据 DTO。
4. **工具不链接进运行时**：`xtask`、资产烘焙、编辑器与发布工具可以依赖 `aoidos-*` 的公开 API，但产品运行时二进制不得反向链接工程工具。
5. **单向消费与单一权威源**：产品仓库（`aoidos-historia`、`aoidos-echo` 等）单向依赖 `aoidos-kit`；`aoidos-kit` 维持 Apache-2.0 协议边界，严禁回流 GPLv3 专属代码。
