# 紧凑竖向窗口本地验收（1.1.1）

## 范围与源码

- 源码基线：`79766c7f3bd1fb88e4b473c96493e3ea32e7a089`（主体实现 `a301f14`，后续设置长标签修复 `79766c7`），本地分支 `fix/restore-legacy-ui`。
- 目标：默认约 504×896、按所在显示器工作区缩小、不锁比例；最小 360×560；八向拉伸和真实窗口圆角；响应式列表与自动保存。
- 使用现有 Rust、egui/eframe 0.31.1；没有更换框架、增加图表或树形层级。
- 所有应用自动验收均为 mock 或显式隔离配置，没有修改真实 GPU 偏好、启动真实应用、运行产品安装器或修改 Argus 配置。没有推送或发布。

## 已验证实现

- 隐藏来源/大小；窄屏名称与路径上下排列，GPU 列限制宽度并截断长标签；拉宽恢复独立路径列。
- 窄屏统计卡 2×2、独立搜索行、筛选和工具分行。设置返回位于内容区；设置行窄屏上下排列。
- 主列表固定剩余高度、完整内缩圆角边框、固定表头及独立滚动区；空/单行/长表和筛选后的旧 offset 均有回归。
- 删除 Save/Reset/字体选择 UI 及其专属状态；保留自动字体选择、正常字重优先、等宽资格和中文回退。来源/大小模型和扫描字段仍被合并及回归使用，因此没有盲目删除。
- 修改设置后调用现有事务性保存；初始化/无变化不写，缩放拖动或数值编辑期间不写，结束后提交。失败保留编辑，不每帧重试；再次编辑后可重新尝试。
- 保留未知字段、损坏配置备份、真实保存失败提示、GPU 验证、已有指定记录、单 GPU 选择限制和取消保护。
- 行悬停使用短促过渡，遵守动画关闭与跟随系统；静止后重绘收敛测试通过。不宣称测得 Argus 的动画参数。

## 测试与中间观察

- 工作区查询版 `cargo test --locked --all-targets`：110 通过，1 个手动诊断忽略；严格 Clippy 通过。随后对设置页已保存的长渲染器名称再补了宽度限制及独立回归，最终数量见下方精确构建记录。
- 先复现旧 Source 列仍显示，以及长 GPU 标签撑破窄列的红灯，再补修复。旧 Save 草稿测试替换为自动保存事务测试，未删掉底层保护测试。
- 首次原生脚本在首帧完成前检查，报告 `No explicit native rounded region`；其输出目录为 `artifacts/portrait-r2-native`。随后脚本改为等待 mock 截图/指标就绪；同一 r2 EXE 通过原生圆角及尺寸检查，不将这次脚本时序失败抹去。
- r2 EXE `E5229E63464E62D64B91209F7B720D1F92C0E12C96845E775529AC89382BF883` 的原生与最终性能检查通过，但后来补了真实工作区查询，因此 **r2 不是最终交付证据**。
- r3 EXE `35F7017C47D381604543D304368163FCCFC5AC8D6542D87FF7AF8DB404F5C3F0` 通过 staged/ZIP、原生区域和完整性能检查；80%/150% 原生边界截图脚本因目标窗口未取得前台权限而安全中止，未抓取其他窗口。未执行其后的 Setup 编译。随后补了设置页长渲染器标签限制，因此 **r3 也不是最终交付**。
- 历史精修 r2 曾出现 WARP 空闲 CPU 12.275%，同哈希独立复测为 0%；原因仍未确定，详见 `docs/ui-refinement-validation.md`，本轮不据此宣称已根治稳定性。
- Argus 仅目标窗口静态截图：`C:/Users/hc/AppData/Local/Temp/opencode/argus-target-reference-20261226-214125.png`，1016×710。未抓桌面、反编译或更改设置；静态图不能证明动画表现。

## 最终精确构建

- 最终目录：`artifacts/portrait-r4-candidate`；Release、staged/ZIP、硬件/WARP 各 10 次及两种后端空闲门槛均通过，均绑定下列同一 EXE 哈希。
- EXE SHA256：`F1FF8A176EC0932E4B32597B5C8983AB16ADD512112392D1F2D77DFED4BD388C`；13,579,264 bytes，完整运行集合 18,659,002 bytes，分别低于 15/20 MiB。
- 最终源码测试：111 通过、1 手动诊断忽略，严格 Clippy 通过；日志 `artifacts/portrait-final-settings-tests.log`、`artifacts/portrait-final-settings-clippy.log`。
- 约 10 秒空闲观察：硬件私有提交最大 153,911,296 bytes（约 146.78 MiB），WARP 134,320,128 bytes（约 128.10 MiB），均低于 150 MiB；观察窗口内全机 CPU 均为 0%。这不是长期稳定性保证。
- 原生证据：`artifacts/portrait-r4-native/native-window.json`；504×896 → 420×740 → 760×680 → 504×896，真实区域均排除角点并包含中心，干净退出。
- 截图：`artifacts/portrait-r4-candidate/staged-smoke/application.png`；深浅色设置分别为 `artifacts/portrait-r4-settings-dark/application.png`、`artifacts/portrait-r4-settings-light/application.png`。中英文/深浅色主页面见最终性能目录各样本截图。
- 性能原始记录：`artifacts/portrait-r4-final-validation/summary.json`；安装编译证据：`artifacts/portrait-r4-candidate/installer-compile.json`，运行集合清单逐项一致。
- Setup：`artifacts/portrait-r4-candidate/GpuRoute-v1.1.1-Setup.exe`，5,026,764 bytes，SHA256 `23F6E2157C31558D7EAD9BD5BAE101B05A9456B48D2939BC887D4798D8BAC346`。仅编译、未签名、未执行、未发布。
- 80%/150% 原生截图仍因前台权限未完成；不将 raw-input/绘制回归当作该项真人验收。用户随后要求减少测试：本轮不再追加测试，后续默认仅做针对性小测试。

## 尚未替代的真人/环境验收

- 原生自动测试检查实际窗口区域排除角点、包含中心，以及独立改变宽/高后的实际尺寸；raw-input 测试检查八向命中和 BeginResize 指令。它们不等同于真人逐边拖动。
- 尚未完整验收：跨显示器/高 DPI 切换、贴边与最大化/恢复组合、异常任务栏位置、干净机器安装、旧版升级/卸载、未签名提示、多物理 GPU 机器及 Windows 设置空白现象。
- 产品安装器仅编译，绝不自动执行。旧试用包保留，新版本不发布。

## 回退与试用

本轮没有覆盖旧包。需要回退试用时使用此前的 `artifacts/ui-refinement-r3-candidate`；不要把该目录的哈希或验收数据混入本轮。自动验收中的配置目录均独立，不需要恢复真实偏好。
