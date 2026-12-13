# 空间基础 `aoidos-foundation`

`aoidos-foundation` 提供无引擎的 3D 世界空间数学与基础几何约定，供需要 3D 空间表达的 Aoidos 应用复用。

## 坐标系与单位契约

- 世界空间采用**右手坐标系**：`+X` 向右，`+Y` 向上（`UP = Vec3::Y`），`+Z` 向后；无旋转时局部前方为 `-Z`（`FORWARD = Vec3::NEG_Z`）。
- 位置、尺寸与位移以**米（m）**计，速度以**米每秒（m/s）**计，角度以**弧度（rad）**计。
- 欧拉角转四元数使用 `YXZ` 顺序（`view_rotation(yaw_rad, pitch_rad)`）：偏航绕 `+Y`，俯仰绕局部 `+X`，翻滚为零。
- 提供以米为单位的轴对齐包围盒 `Aabb`（`from_center_size`、`center`、`size`、`intersects_axis_segment`）及沿 XZ 平面的无穿透滑动扫掠 `slide_xz`。

## 依赖对齐约定

- `aoidos-foundation` 直接依赖锁定版本的 [`glam`](../standards/dependencies.md)，重新导出 `Vec3` 与 `Quat`。
- 升级 `glam` 时须同步核对下游引擎消费仓（如 `aoidos-historia` 锁定的 Bevy `bevy_math`）实际解析的 `glam` 版本，避免工作区出现多版本 `glam` 冲突。
