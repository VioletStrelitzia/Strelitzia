# Strelitzia · 鹤望兰

AI 时代的轻量级个人编辑工作站

*A lightweight personal editing workstation for the AI era.*

一份笔记可以和它引用的代码、观测表、PDF、远程文件放在同一个窗口。标题栏负责找到文件与操作，左侧负责切换工作区工具，右侧负责当前文档的导航。编辑区保留给内容。打开轨迹文件时，消息、工具调用和原文沿用同一套查找、撤销与保存操作。

## 飞鹤标识

![Strelitzia 应用图标](../assets/brand/strelitzia.png)

从[六款图形选稿](brand/concepts.svg)中选用 E。展开的铜橙折翼向左上，鹤首和蓝色颈部向右。小尺寸保留翼、尾、颈的方向，合并最细的折面。界面中的标识直接引用 SVG，深浅主题共用同一轮廓。

| 场景 | 资源 |
|---|---|
| 标准彩色图形 | [透明底 SVG](../assets/brand/strelitzia.svg) |
| 16、20、24 像素 | [简化 SVG](../assets/brand/strelitzia-small.svg) |
| 跟随文字颜色 | [单色 SVG](../assets/brand/strelitzia-symbolic.svg) |
| 文档与横向组合 | [字标 SVG](../assets/brand/strelitzia-wordmark.svg)，衬线文字保留为可编辑文本 |
| Linux 应用菜单 | [SVG](../assets/violet.svg) 和 [256px PNG](../assets/brand/strelitzia.png) |
| Windows 程序和安装器 | [多尺寸 ICO](../assets/violet.ico)，16、20、24、32、40、48、64、128、256 像素 |

用 Inkscape、ImageMagick 和 Node.js 运行 `sh tools/brand.sh` 可从标准和简化图形重新生成桌面资源及横向字标。品牌图形使用赤铜橙 `#D97757`、深铜 `#8C5945`、矿物靛蓝 `#7886AD`。小号界面文字单独设置颜色。

## 植物石墨 · Botanical Graphite

[深色主题](../assets/themes/graphite-dark.toml)和[浅色主题](../assets/themes/graphite-light.toml)定义实际色值。`theme = "system"` 跟随系统，`"dark"` 和 `"light"` 固定明暗。切换不改变正文布局。

| 用途 | 深色 | 浅色 | 用法 |
|---|---|---|---|
| `paper` | `#262624` | `#FAF9F5` | 正文画布、选中的标签 |
| `panel` | `#20201E` | `#F5F4ED` | 窗框、活动栏与侧栏 |
| `raised` | `#30302E` | `#F0EEE6` | 输入框、浮层 |
| `hover` | `#383835` | `#ECEAE2` | 指针经过 |
| `active` | `#49352D` | `#F4DFD2` | 当前文件、视图或单元格 |
| `prose` | `#ECEAE3` | `#2C2B27` | 文档正文 |
| `muted` | `#C2C0B6` | `#3D3D3A` | 常规工具文字 |
| `faint` | `#A8A99E` | `#605F59` | 路径、次要说明 |
| `link` | `#ED9C78` | `#8A3F27` | 当前操作、交互文字 |
| `focus` | `#A6B7DF` | `#445C8A` | 键盘焦点与辅助强调 |
| `selected` | `#384359` | `#DCE4F4` | 导航选区，配合勾选框辨别批量修改 |
| `match_current` | `#765135` | `#EFC289` | 原文与可见文本映射后的命中 |
| `success` | `#AAC896` | `#456632` | 已连接、改动中新增的内容 |
| `warning` | `#E3BD84` | `#8C571A` | 未保存、需要核对的状态 |
| `error` | `#E59A94` | `#A5342F` | 连接失败、删除、文件冲突 |

采用 4px 间距单位，标题栏 38px，标签栏 36px，状态栏 24px。文件树每行 28px。操作按钮使用 Lucide 图标和 13–14px 无衬线文字，标题栏名称使用 20px 衬线体。保留 19px 正文、1.68 倍行高和 16px 等宽代码。输入和切换文档立即响应，状态变化通过明度、色条、选框、图标和文字表达。

## 应用窗口

0.2.2 首页只保留飞鹤与字标，常用操作在下方。最近工作区用两行显示名称和上级路径。宽窗口左右并排，窄窗口依次排列。没有打开文档时隐藏标签栏和分栏按钮。

[实际使用观察](experience.md) · [示例选择](brand/examples.png) · [编辑表格值](brand/cell.png) · [分栏](brand/split.png) · [退出前保存](brand/save.png)

[阅读与大纲](brand/desktop.png) · [启动页](brand/home.png) · [代码](brand/code.png) · [文件名与正文](brand/filenames.png) · [表格查找](brand/search.png) · [结构树](brand/tree.png) · [轨迹](brand/trace.png) · [标签菜单](brand/tabs.png) · [连接表单](brand/connect.png)

Windows 安装版在独立 Wine 环境中显示的[浅色首页](brand/windows-home.png)、[快速打开](brand/windows-picker.png)和[文件名搜索](brand/windows-filenames.png)单独记录。

在项目目录运行 `python3 -B tools/brand-kit.py --out dist`，可把六份 SVG 原稿、定稿及其桌面格式、配色和界面稿一起导出。已有同名包时请改用新的输出目录。

## 布局稿

以下为 SVG 设计稿。预览使用仓库中的梯度下降示例、训练代码、观测表和虚构的连接地址。

[中文写作与大纲](brand/writing.svg) · [CSV 检索](brand/table.svg) · [代码导航](brand/source.svg) · [远程连接](brand/remote.svg)

左侧活动栏宽 48px。文件面板默认 232px，右侧大纲 216px。搜索、文件、版本控制和远程面板分别保留当前窗口内的拖动宽度。编辑区不足 640px、或分屏不足 840px 时，先让大纲浮出，再将左侧面板改为按需打开的浮层。`F11` 切换专注模式。

操作入口和快捷键见[工作区指南](workspace.md)。标题栏、活动栏、空白页和命令面板共享[命令定义](../crates/violet-app/src/commands/catalog.rs)。新命令在这里标记所属分类、默认键位、图标、别名及可用条件，在[语言目录](../crates/violet-app/src/language.rs)添加中文显示名。
