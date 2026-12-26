# 1.1.1 精修试用版验证

## 本轮范围

本轮保留五列平面表，按已确认的 Fluent / 炭灰 Bento 方向精修，不添加图表或树形分组，不更换 Rust 技术栈。

- 移除扫描警告抽屉、设置页显卡/字体/渲染器/配置路径诊断段落及额外技术说明。
- 空闲时无底部状态栏和常驻显卡型号；任务进度、关闭等待、真实操作错误仍显示。
- 设置保留实际保存失败、配置读取异常的简短提醒及必要重启提示。
- 警告仍保留在控制器内存中；自动模拟验收的 `smoke.json` 新增 `scan_warning_count`。没有新增默认明文路径日志，也没有声称扫描完全成功。
- 单张可寻址物理 GPU 时只提供系统默认、节能、高性能；0 张、重复 ID、软件适配器、不完整 ID 不会误开启指定选项。至少两个不同有效 ID 才允许新选指定 GPU。
- 应用下拉/右键菜单共用控制器选项；程序自身渲染器选择复用相同资格策略。已有显式指定保留，不在启动、绘制或选择列表生成时改写。
- 自身渲染器的已保存设备显示友好名称而非硬件 ID；不可用的历史选择仍保留，不静默替换。
- 8px 控件、10–12px 容器圆角、弱语义色填充、细边框、单色占位图标、整行悬停、选择细标记与更易读的次级文字。
- 统计卡仅保留标题/语义圆点/放大等宽数字，移除多余硬件副标题。

## 已观察与未宣称

- 用户反馈 Windows 系统设置在单卡显式指定后显示空白：本轮未复现、未试写真实偏好，不能声称已修复 Windows 显示行为。通过不再提供单卡新建指定来避免继续引导该操作；历史记录不会自动转换。
- 未运行产品 Setup，未执行实际升级/卸载、真实应用启动、多物理显卡切换或干净 Windows 10/11 验收。
- 深浅色、中英文、缩放/字体极值的自动生产帧测试属于布局回归，不等于完整真人输入和原生 DPI 验收。

## 构建与证据

第一轮红灯：`artifacts/ui-refinement-red.log` 中两项测试失败，分别覆盖选项顺序/策略和诊断文字外露。
第一轮实现：58 库 + 43 程序测试通过，1 项既有原生只读诊断忽略；严格 Clippy 和 Release 构建日志均记录成功。PowerShell 工具汇总退出码为 1，不作为独立通过证据；随后新包通过版本/图标/哈希/实际启动校验。

第一轮真实截图检查后进一步移除底部常驻显卡行和卡片副标题，增大统计数字，补软件名称过滤反例、设置全高度可见与真实错误/重启提示回归。

第二轮唯一产物目录：

- `artifacts/ui-refinement-r2-{tests,clippy,build}.log`
- `artifacts/ui-refinement-r2-candidate/`
- `artifacts/ui-refinement-r2-settings-{dark,light}/application.png`
- `artifacts/ui-refinement-r2-ui/summary.json`

第二轮程序 SHA256：`4594E4731315AE5E1E9E5DA8CDCB9D72C366934C4484D7B08AC71AAA77D3047F`。

- 完整测试 58 库 + 44 程序 = **102 通过**，1 项原生只读手动诊断仍忽略；严格 Clippy、Release、staged/ZIP mock 均通过。
- 程序 **13,580,800 bytes**，完整运行集合 **18,660,538 bytes**，均通过体积门槛。
- 硬件与 WARP 各 10 次、5000 行 mock 均通过；深浅色设置页截图已读图检查，设置页全高度生产帧验证覆盖底部保存区与错误/重启提示。
- 初次观察硬件私有提交峰值 **155,230,208 bytes**，WARP **137,289,728 bytes**，均小于 150 MiB。
- **性能异常保留：**初次 WARP 空闲观察测得进程折算全机 CPU **12.275%**，未通过 `<1%` 门槛；同轮硬件为 0%。不得把本轮写成全部性能验收通过。增加静止指针与动画收敛生产帧回归，并对相同哈希做一次独立复测，保留两次全部记录，不删除失败样本。

本地 Setup：`artifacts/ui-refinement-r2-candidate/GpuRoute-v1.1.1-Setup.exe`，**5,025,717 bytes**，文件版本 `1.1.1.0`，SHA256
`E2A71E52DEB3A9E65939D9CDF02696D628BF401591EC5866941D226172603FBA`。

固定编译器校验、安装器精确运行集合、版本与编译记录验证通过。仅编译，未运行、未签名、未发布，没有覆盖早先本地试用包。所有内存、体积与哈希以本轮精确构建为准，不引用旧版数字作为验收。

## 最终交付：r3

源码提交：`02c15a957cb4c1a4c25a7c7d91fba1d325f0d021`。静止指针/动画收敛回归加入后，全量 **58 + 45 = 103 项通过**，1 项手动原生只读诊断忽略，严格 Clippy / Release 成功。日志为 `artifacts/ui-refinement-r2-final-{tests,clippy,build}.log`。

最终重新编译产生不同程序哈希，因此没有沿用 r2 安装器或性能证据；新建 r3 唯一目录，重新完成包身份、图标/PE 版本、staged/ZIP 模拟、两主题设置截图以及硬件/WARP 各 10 次与空闲观察。截图均已读图检查。

- 程序 SHA256：`C32ED9E3F8FB00F7CEC71CFBE961D51F42BBC8B086BDEF0AB7408D6B31701041`。
- 程序 **13,580,800 bytes**；运行集合 **18,660,538 bytes**。
- `artifacts/ui-refinement-r3-ui/summary.json`：硬件私有提交 **154,681,344 bytes**、折算全机 CPU **0.0129%**；WARP 私有提交 **133,988,352 bytes**、CPU **0%**。本轮体积、内存、空闲 CPU 门槛通过，仅代表此机此观察窗口。
- r2 同哈希独立复测 `artifacts/ui-refinement-r2-idle-recheck/summary.json` 两种渲染器 CPU 均为 0%；仍保留首次 12.275% 失败，不宣称已确定其根因或已修复稳定性问题。
- 最终 Setup：`artifacts/ui-refinement-r3-candidate/GpuRoute-v1.1.1-Setup.exe`，**5,025,430 bytes**（约 4.79 MiB），版本 `1.1.1.0`。
- Setup SHA256：`BACD71F9197CE610B0C1253F90D4C77BCB4C83C07C605671552867FA5CDDB7CB`。
- 编译器固定哈希、运行集合、版本与安装器编译记录校验通过。未运行安装器，未签名、未发布、未覆盖旧包。沿用产品安装身份，试装前仍建议备份配置。

预览：`artifacts/ui-refinement-r3-candidate/staged-smoke/application.png`；设置截图：`artifacts/ui-refinement-r3-settings-{dark,light}/application.png`。这些是隔离 mock 的真实 Rust 窗口，不是实际应用清单或单卡 Windows 设置复现证据。
