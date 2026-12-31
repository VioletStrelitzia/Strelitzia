# 电子书与 PDF 批注

两版都能直接打开本地电子书和 PDF。按 `Ctrl+O` 选择文件，或把文件拖入窗口。不需要安装模块。

在首页点击「打开示例」，选择 EPUB 或 PDF。也可以下载[中文 EPUB](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-Golden-angle-zh-CN.epub)、[英文 EPUB](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-Golden-angle-en.epub) 或[两页插图 PDF](https://github.com/VioletStrelitzia/Strelitzia/releases/download/v0.2.7/Strelitzia-0.2.7-r2-Spiral-study.pdf)。用 `Ctrl+G` 跳到电子书第三章，选中一段文字，按 `Ctrl+Alt+C` 写下第一条评论。

![阅读第三章《飞往群星》，在侧栏查看高亮与完整评论](brand/0.2.6-ui-book.png)

## 从目录读到正文

- 点击章号或页码，或按 `Ctrl+G` 输入编号跳转。电子书工具栏的目录按钮和 `Ctrl+Shift+B` 都能打开目录。EPUB 按出版者给出的阅读顺序翻章，支持 EPUB 3 的导航文档和 EPUB 2 的 NCX 目录。目录缺失时按章节文件名列出。单击书内链接可以跳转，`Alt+Left` 返回。
- `←` 和 `→` 切换章节，`Ctrl+PageUp` 和 `Ctrl+PageDown` 也可用。`PageUp`、`PageDown` 和空格按屏阅读。滚动到章节边缘后继续滚动可以翻章。
- 独立打开 PDF 时默认连续滚动。滚轮或触控板可平滑跨页，`PageUp`、`PageDown` 和空格按屏移动，`←`、`→` 仍按整页跳转。点击页码右侧的「连续滚动」（窄窗口显示叠层图标）可切回单页翻页，选择会自动保存。也可在命令面板搜索「连续滚动」，或在 `settings.toml` 中设置 `pdf_continuous = false`。
- 两页同时可见时，可直接在任一页上框选、选字或添加批注。一次选区限于一页。TeX 编译预览仍按单页显示。
- 在 EPUB、FB2、传统 MOBI 和 PalmDOC 中按 `Ctrl+F` 搜索正文，选择结果并按回车。`F3` 和 `Shift+F3` 可跨章继续查找。CBZ 搜索图片文件名。搜索按需扫描章节，修改关键词会取消旧任务。最多列出 512 处匹配，单次扫描的解压内容预算为 160 MiB。达到上限或跳过不可读章节时，界面会标明结果不完整。
- 关闭书或正常退出后再打开，可从上次的章节或 PDF 页继续阅读。进度独立于工作区会话恢复。书籍标签中的两个窗格共享当前章节。

![连续滚动时同时阅读图示和下一页的解释](brand/0.2.7-ui-flow.png)

## 标出段落，留下评论

| 操作 | 快捷键 | 用法 |
| --- | --- | --- |
| 高亮 | `Ctrl+Alt+H` | 选中文字或拖动框选图像，再点「高亮」。 |
| 评论 | `Ctrl+Alt+C` | 为选区写评论。没有选区时，评论附在当前章节或页面。 |
| 保存评论 | `Ctrl+Enter` 或 `Ctrl+S` | 回车可以换行。放弃未保存评论前会要求确认。 |
| 批注列表 | `Ctrl+Alt+Y` | 点击正文中的高亮可以展开完整评论，点击摘录回到原处。彩色圆圈按次切换黄、绿、蓝、粉四种颜色。铅笔编辑，垃圾桶删除。 |
| PDF 文字选择 | `Ctrl+Alt+Q` | 开启后拖选文字，再复制、高亮或评论。 |

独立打开的 PDF 默认可框选区域，扫描页也能用。按 `Ctrl+Alt+Q` 启用文字选择，再拖动选词。宽窗口直接显示「选文字」和「框选」，窄窗口以文字框和方框图标表示。文字选择和搜索需要 PATH 中的 `pdftotext`，目录使用 `mutool`。Linux 页面显示依赖 Poppler，Windows 沿用系统 PDF 渲染。TeX 的临时编译预览只用于校对。要写批注，请打开实际 PDF 文件。

### 大 PDF 的打开与切换

打开 PDF 时，工具栏会显示当前加载状态。跳转到已显示或已预读的页面时可复用画面。切换到其他标签后，阅读器会释放屏幕外的预读页和高清图块，保留当前画面。在同一窗口的几本 PDF 之间切换时，页码、缩放与页内位置分别保留。即使高清图块已被回收，重新渲染也会回到原来的阅读位置。关闭标签后仍按已保存的页码恢复。

Linux 启动时直接指定一本 PDF，会在准备窗口的同时渲染目标页。最近切出的两本 PDF 共用最多 8 MiB 的额外底图缓存。它只保留画面，不额外保留高清图块。跨页画面超过预算时优先保留焦点页，回切后补齐相邻页。放大滚动时，已有高清图块的重合区域会继续显示。

Linux 默认优先从 Poppler 的 `pdftoppm` 直接读取页面像素，不在临时目录写入页图。如缺少此工具或输出不合要求，会尝试 `pdftocairo`。如果个别文档的字体或透明图层显示异常，可用 `VIOLET_PDF_RENDERER=cairo violet "书名.pdf"` 单次切换渲染器。Windows 继续使用系统 PDF 组件。

## 导出批注

1. 按 `Ctrl+Alt+Y` 打开批注列表，点击底部「导出为 Markdown」。
2. 在新建的 `annotations.md` 草稿中核对书名、页码或章号、摘录和评论。按 `Ctrl+S` 选择保存位置。
3. 导出只包含文字。要在另一台设备继续使用彩色高亮、框选坐标和阅读进度，请保留原书并备份下面的目录。

## 批注保存在哪里

![在独立 PDF 中标出标题、框选插图并在右侧查看评论](brand/0.2.6-ui-pdf.png)

批注按书保存在当前用户的本地状态目录。Linux 默认是 `~/.local/state/violet/reading-v1/`，设置 `XDG_STATE_HOME` 时使用其下的 `violet/reading-v1/`。Windows 使用 `%LOCALAPPDATA%\Violet\State\reading-v1`。备份时复制整个目录。

每本书对应一个 JSON 批注文件和独立的进度记录。文件里包含摘录、评论与位置，采用明文存储。批注不会写入原文件，也不会随书同步到其他设备或出现在别的 PDF 阅读器里。更新后的书籍内容或较大 PDF 的时间戳变化可能产生新的记录。旧记录会保留。多个窗口同时修改时，较晚的过期写入会被拒绝。保留编辑框里的评论，重新打开书后再试。

一本书最多容纳 4,096 条批注，合计不超过 4 MiB。每条评论最多 16 KiB。文本高亮以章节和文字偏移定位，缩放图片和 PDF 时按页面比例重绘。

## 格式与资源边界

- **EPUB** 支持未加密的 EPUB 2 / 3 常见可重排 XHTML 正文、标题、段落、列表、强调、引用、内部链接和内嵌位图。使用应用自己的字体和主题。复杂 CSS、固定版式、交互脚本、外部网页与 DRM 内容不在支持范围内。
- **[MOBI](https://wiki.mobileread.com/wiki/MOBI) 与 [PalmDOC](https://wiki.mobileread.com/wiki/PalmDOC)**　支持未加密的传统 MOBI、同格式的 PRC 与 AZW，以及有 PalmDOC 文件标志的 PDB。支持无压缩和 PalmDOC 压缩。按记录建立索引，用分页标记、标题和分段窗口组织阅读，按需加载当前段和插图。目录中的文件位置链接定位到相应段落所在章节。正文最多 64 MiB。纯 KF8（常见于 AZW3）、HUFF/CDIC、KFX 和加密内容不在支持范围内。可使用出版方提供的 EPUB 版。
- **FictionBook** 可打开 `.fb2`、`.fb2.zip`、`.fbz`。压缩包内需有且只有一本 FB2。FB2 按单份 XML 阅读，最多 16 MiB。
- **CBZ** 按文件名中的自然数字顺序翻页。图片支持 PNG、JPEG、GIF 和 WebP。没有 OCR。图像文字请用框选标注。
- **内存和文件** EPUB 与 CBZ 从压缩包按需读取，支持存储和 Deflate 压缩。最多 32,768 个条目、8,192 个章节或漫画页。单个 XHTML 章节最多 8 MiB，单张内嵌图片最多 16 MiB。图片解码另受视口预览预算限制。XML 正文使用 UTF-8 或带字节序标记的 UTF-16。书内路径只在压缩包内解析，阅读时不展开到磁盘。
