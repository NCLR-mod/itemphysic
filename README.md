# 物品物理掉落 1.4.0（NCLR / Horizon）

参考 [ItemPhysic Lite](https://github.com/CreativeMD/ItemPhysicLite) 的视觉效果，在本仓库已有 Rust 移植基础上新增掉落物渲染器。新增代码为 NCLR API 实现，没有复制 Java 源码。

## 效果

- 掉落物抛出、下落时翻滚，落地后平躺、停止旋转和上下浮动。
- 立体方块类物品保持底面着地。堆叠显示数量上限为五份。
- 挖掘、击杀、玩家投掷等来源都经过同一个 `minecraft:item` 渲染器。
- 保留原版自动拾取、实体合并、消失和碰撞，同时保留原有可配置的投掷、弹跳和摩擦设置。
- 按右方括号 `]` 打开设置；关闭“启用物品物理”会恢复近似原版的浮动与旋转。

## 兼容性

采用 NCLR 客户端 tick 和实体渲染器接口，每 tick 采样最多 512 个实际渲染过的掉落物，不使用 iOS 兼容配置不支持的 render-state modifier 回调。方块类型惰性查询，每 tick 最多 16 项。标准模型的贴地偏移是估计值；自定义资源包和特殊模型需要实机检查。

不要同时启用 `realisticdrops` 或其他替换 `minecraft:item` 渲染器的模组，注册顺序可能覆盖效果。

## 测试

- `rustc --edition 2024 --test src/pose.rs -o pose-tests`，然后执行测试程序。
- 使用 NCLR 对应 SDK 的 `cargo horizon-mod build --wasm` 构建安装包。
- 实机验收：分别丢出剑、苹果、石头、附魔工具、堆叠物品；挖掘方块和击杀生物；检查空中翻滚、落地稳定、半砖和楼梯、水中与自动拾取、设置开关。
- 运行大量掉落物的场景，检查低端设备帧率及其他模组兼容性。
