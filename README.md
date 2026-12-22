# kite-ext-codehelper

Kite 的 **编码小助手**扩展（复刻 uTools「编码小助手 v2.1.1」），**Rust + CPUI 纯 CPU 立即模式渲染（kite-sdk 0.3 / 插件 ABI v1）**，无 WebView、无 GPU 依赖。当前版本 **0.2.2**，面向 Kite v0.4.0。

![编码小助手截图](docs/screenshot.png)

## 界面

界面按旧版 GPUI 扩展的视觉规格（旧源码的尺寸常量与 `SKY = 0x60A5FA` 配色）还原：

- **面板与标签栏**：`#10131A` 通栏面板（8px 圆角、由宿主面板的细边框包住）、38px 高的标签栏与 1px 分隔线；选中标签是 `#60A5FA` 蓝色 tint chip（26px 高、6px 圆角、11.5px semibold 蓝字、无边框），未选中是灰字（11.5px medium、无边框）。
- **输入行**：52px 高的一行，输入框 38px 高、8px 圆角、`#14171F` 底、`#60A5FA66` 蓝色细边、左内边距 12px、13.5px 字号（时间戳 / 哈希 / Base64 / URL / 进制页用等宽字体）；右侧是 26px 高的中性小按钮（「其他时区」）或两个 28px 高的「小写 / 大写」按钮。
- **结果卡片**：总高 48px（上下 10 + 1px 边框 / 左右 12 内边距、8px 圆角、卡片间距 8px、列距 10px）；标签 12px 弱化灰，标签列按旧版 `min 96 / max 200px` 的文字宽度自适应；结果值 12.5px 等宽正文色；右侧「复制」是 45×26 的蓝描边 + 淡蓝底 + 蓝字小按钮（无图标，6px 圆角、11.5px medium）。
- **底部提示**：26px 高、18px 左缩进、11px 三级灰说明文字；复制成功显示 `✓ 已复制「…」`，超长截断显示警告色提示。
- **浅色主题**：使用对应的浅色语义配色（白底、宿主蓝色强调色、浅灰卡片与蓝色描边按钮、深色正文），保持与深色主题一致的层级与可读性。

## 扩展功能

包含 10 个工具页。**ABI v1 下一个 DLL 只有一个唤起关键字**，本扩展沿用旧版首个命令的关键字 **`timestamp`**：

> 在 Kite 搜索框输入 `timestamp`（可带命令与参数，如 `timestamp md5 hello`、`timestamp base64decode SGVsbG8=`），按 **Enter** 或点击搜索结果进入；仅输入不会自动进入。进入后宿主只保留顶部的扩展标签头（名称、关键字、`×`、`Esc` 返回搜索、设置），**没有宿主搜索参数输入行**：按 `Esc` 或点击标签头的 `×` 返回搜索，按 `Ctrl+D` 分离独立窗口（标题栏下直接是插件界面，没有搜索框）。顶部标签栏可在 10 个工具之间切换。
> 旧版的多关键字 / 别名（`md5`、`uuid`、`base64encode` 等）**不再能直接唤起插件**，改为在插件内以「命令 + 参数」的形式使用，例如 `timestamp md5 hello`、`timestamp base64decode SGVsbG8=`。

| 工具 | 旧关键字（现为插件内命令） | 常用别名（现同为插件内命令） | 说明 |
| --- | --- | --- | --- |
| 时间戳转换 | `timestamp` | `date`、`unixtime`、`时间戳`、`时间转换`、`时间格式`、`日期转换` | 任意日期格式 / 秒级、毫秒级时间戳互转；显示本地时区、日期、UTC 标准时间，并可勾选 34 个常用时区同时对照 |
| UUID 生成 | `uuid` | `guid`、`随机唯一值`、`唯一值` | 随机 UUID v4：小写 / 大写 / 去掉 `-` 小写 / 去掉 `-` 大写，可点击「重新生成」 |
| 哈希计算 | `md5`、`sha1`、`sha224`、`sha256`、`sha384`、`sha512`、`hash` | `哈希`、`哈希加密`、`哈希计算`、`md5加密` 等 | 一次计算 MD5 / SHA1 / SHA224 / SHA256 / SHA384 / SHA512；触发的算法排在最前；支持小写 / 大写切换 |
| Base64 编码 | `base64encode` | `base64`、`base64编码`、`b64encode`、`btoa` | 文本 UTF-8 → 标准 Base64 |
| Base64 解码 | `base64decode` | `base64解码`、`b64decode`、`atob` | 标准 / URL-safe、缺省填充、换行以及 `data:...;base64,` 数据 URL 均可解码 |
| URL 编码 | `urlencode` | `url编码`、`url转码` | 与 JS `encodeURIComponent` 一致（保留 `-_.!~*'()`） |
| URL 解码 | `urldecode` | `url解码`、`urldecode解码`、`url解码转换` | 与 JS `decodeURIComponent` 一致（`+` 保持为加号） |
| Unicode 编码转换 | `unicode` | `万国码`、`unicode编码`、`unicode转换` | 输出码位 `U+XXXX`、UTF-8 `\xXX`、UTF-16 `\uXXXX`、`\u{}`、HTML 实体（10/16 进制），支持小写 / 大写切换；输入 `\uXXXX`、`\u{...}`、`\xXX`、`U+XXXX`、`&#...;`、`&#x...;` 时自动识别并还原为字符 |
| 进制转换 | `hex` | `进制转换`、`十六进制`、`二进制转换` | 2 / 8 / 10 / 16 / 32 进制互转，支持 `0x`、`0b`、`0o` 前缀，超出 `Number.MAX_SAFE_INTEGER` 时按 uTools 行为截断 |
| HTML 转义字符 | `htmlescape` | `html转义`、`html转义字符`、`html实体` | `&quot;`、`&amp;`、`&lt;`、`&gt;`、`&nbsp;` 对照表 |

## 使用方式

- **进入扩展**：输入 `timestamp`（可带命令 / 参数）后按 **Enter** 或点击结果进入；默认显示「时间戳」工具，输入框自动填入当前时间并实时计算。
- **标签栏**：点击顶部 10 个标签切换工具，当前工具高亮。哈希 / Unicode 页可在输入框右侧切换「小写 / 大写」；时间戳页点击「其他时区」可勾选 34 个时区对照，点「返回结果」回到结果列表。
- **插件内命令（进入时生效）**：`ctx.query()` 的第一个词若是旧关键字 / 别名（不区分大小写），就切换到对应工具并把剩余文本作为输入；否则整段文本作为当前工具的输入（初始为时间戳）：
  - `timestamp 1700000000`、`timestamp 2024-01-01 12:00:00` → 时间戳工具；
  - `timestamp md5 hello` → 哈希页，MD5 排最前，输入 `hello`；`timestamp sha256 hello`、`timestamp hash hello` 同理；
  - `timestamp base64encode hello 世界`、`timestamp base64decode SGVsbG8gV29ybGQ=`；
  - `timestamp urlencode a b`、`timestamp urldecode a%20b`；
  - `timestamp unicode U+4F60U+597D`、`timestamp hex 0xFF`；
  - `timestamp uuid`、`timestamp htmlescape`。
- **输入编辑**：输入框使用 CPUI 的 `text_input`，自带光标、Shift 选区、IME、复制 / 粘贴 / 剪切、撤销 / 重做等。查询参数只在进入时经 `ctx.query()` 预填一次；进入后宿主搜索框不再显示，后续键入直接修改插件内的输入框，不会写回搜索栏。切换标签会重置该工具的输入（时间戳自动填当前时间，UUID 重新生成）。
- **结果与复制**：每个结果卡片右侧带旧版样式的蓝描边「复制」按钮，点击后复制完整结果，底部显示 `✓ 已复制「…」`，宿主同时弹出「已复制到剪贴板」提示；超过 1 万字符的结果只截断显示（追加 `......`），底部给出提示，复制仍是完整内容。结果值也可以直接拖选后复制。
- 在启动器中搜索「编码小助手」同样可以在结果中找到它，再按 **Enter** 或点击打开。

![`timestamp md5 hello`：自动切到哈希页并预填 hello](docs/screenshot-query.png)

上图：在搜索栏输入 `timestamp md5 hello` 并按 Enter 进入后，自动切到「哈希」页、把 MD5 排在最前，并把 `hello` 预填进输入框。

## 与旧版的差异与已知限制

- ABI v1 下只注册一个关键字 `timestamp`；旧版可直接唤起各工具的关键字 / 别名改为插件内命令（`timestamp md5 hello` 等，见上表）。
- 界面按旧版 GPUI 规格还原，底层改为 CPUI 纯 CPU 即时渲染；输入框由 CPUI `text_input` 提供。
- 当前版本聚焦文本转换；uTools 中通过拖拽图片 / 文件触发的 Base64 图片编码与文件 Hash 暂未实现。

## 兼容性与安装

- **宿主**：Kite **v0.4.0** 及以上（Windows x64 MSVC）；
- **依赖与 ABI**：`kite-sdk` 0.3（Kite 插件 ABI v1：`Plugin` trait + `export_plugin!`，DLL 导出 `kite_plugin_*` 六个必选符号 + 可选 `kite_plugin_metadata` 元数据导出）、`cpui = "=0.4.2"`（必须与宿主精确一致）；
- **当前版本**：**0.2.2**。旧版 GPUI 扩展 DLL 无法在新宿主中运行，请用本仓库的新版本替换旧的 `kite_ext_codehelper.dll`。

从本仓库的 [Releases](https://github.com/kite-official/kite-ext-codehelper/releases) 下载 **v0.2.2**（或更新的 0.2.x）的
`kite-ext-codehelper-windows-x64.zip`，解压得到 `kite_ext_codehelper.dll`，放到以下任一位置：

- `%APPDATA%\Kite\extensions\`（推荐；也可把 zip / DLL 拖到 Kite 窗口上安装，在「设置 → 扩展管理」中查看）；
- `kite.exe` 同级的 `extensions\` 目录；
- 设置环境变量 `KITE_PLUGIN_DIR` 指向 DLL 所在目录（设置后宿主只扫描该目录，适合本地开发与自动化测试）。

> `v0.1.x` 的 Release 是旧版 GPUI 协议包，不能在 Kite v0.4.0 中加载。

重启 Kite，在 **设置 → 扩展管理** 中确认「编码小助手」已加载，然后在搜索框输入 `timestamp`（可带命令参数），按 **Enter** 或点击搜索结果进入扩展。

## 本地开发

`Cargo.toml` 通过 `../kite/crates/kite-sdk` 引用 SDK，因此需要把 Kite 仓库（提供 `kite-sdk` 0.3 与 CPUI 0.4.2）与本仓库放在同一级目录：

```text
kite-official/
  kite/                  # Kite 宿主与 crates/kite-sdk 0.3（CPUI 0.4.2）
  kite-ext-codehelper/   # 本仓库
```

```powershell
git clone https://github.com/kite-official/kite.git ..\kite   # 若还没有 Kite 仓库
cd ..\kite-ext-codehelper

# 纯逻辑单元测试：时间解析、哈希、Base64、URL、Unicode、进制、HTML 转义、命令解析、截断等
cargo test --target-dir target

# 构建 cdylib（产物 target\release\kite_ext_codehelper.dll）
cargo build --release --target-dir target
```

安装到本地 Kite 验证：

```powershell
# 方式一：复制到用户扩展目录（之后每次重新构建都要再复制一次）
New-Item -ItemType Directory -Force "$env:APPDATA\Kite\extensions" | Out-Null
Copy-Item target\release\kite_ext_codehelper.dll "$env:APPDATA\Kite\extensions\" -Force

# 方式二：只让本次启动的 Kite 扫描构建目录
$env:KITE_PLUGIN_DIR = "$PWD\target\release"
```

重启 Kite 后，在 **设置 → 扩展管理** 中应看到「编码小助手」；在搜索框输入 `timestamp`（可带命令参数）后按 **Enter** 或点击结果即可进入。

开发期还可以用 Kite 自带的离屏预览工具（`crates/kite-launcher/src/bin/kite-preview.rs`，不打开窗口、不占用桌面）检查渲染：

```powershell
$preview = "..\kite\target\debug\kite-preview.exe"   # 在 Kite 仓库执行 cargo build -p kite-launcher --bin kite-preview；按实际构建目录调整
$w = "$env:TEMP\kite-codehelper-preview"
New-Item -ItemType Directory -Force "$w\plugins", "$w\data" | Out-Null
Copy-Item target\release\kite_ext_codehelper.dll "$w\plugins\" -Force
$env:KITE_DATA_DIR = "$w\data"; $env:KITE_PLUGIN_DIR = "$w\plugins"
& $preview "$w\shot.bmp" --ext-keyword timestamp --frames 4
& $preview "$w\shot-query.bmp" --ext-keyword timestamp --query "timestamp md5 hello" --frames 4
```

预览产物是 BMP（可转成 PNG）；`docs/screenshot.png` 即由 `--ext-keyword timestamp` 的预览图转换而来。预览 stdout 应包含 `plugin: 编码小助手 (timestamp) v0.2.2`，且没有 `plugin error`。

构建要求与注意事项：

- Windows x64 + MSVC 工具链，edition 2024（Rust 1.85+；本项目在 1.100 工具链上构建验证）；
- `cpui = "=0.4.2"` 必须与宿主加载的 CPUI 版本**完全一致**；`kite-sdk` 使用同一份 Kite 仓库的 0.2（插件 ABI v1）；
- `[lib] crate-type = ["cdylib"]`，不要设置 `panic = "abort"`：SDK 依赖 `catch_unwind` 在 ABI 边界拦截 panic；
- 自包含的 `Cargo.lock` 已提交，`cargo test --locked --target-dir target` / `cargo build --release --locked --target-dir target` 可直接复现。

## CI 与发布

本仓库的 `.github/workflows/release.yml` 是自包含的工作流：在 `windows-latest` 上固定工具链 `1.100.0-x86_64-pc-windows-msvc`，检出本仓库到 `extension/`、Kite（`ref: main`，提供 `kite-sdk` 0.3 / CPUI 0.4.2）到 `kite/` 为同级目录 → 在 `extension/` 执行 `cargo test --locked --target-dir target` → `cargo build --release --locked --target-dir target` → 打包 `kite-ext-codehelper-windows-x64.zip` 并上传 artifact。

- 推送 `main`、PR 或手动 `workflow_dispatch` 会运行测试 / 构建并上传 zip artifact；
- 推送 `v*` 标签时额外创建 / 更新 GitHub Release 并附带该 zip；
- Kite 发布 `v0.4.0` 之后可把工作流里的 `ref` 固定到该标签。

## 目录结构

```text
Cargo.toml                      包名、cdylib 目标、kite-sdk 0.3 / CPUI 0.4.2 依赖
Cargo.lock                      依赖锁定（含 kite-sdk 0.3、cpui 0.4.2）
src/lib.rs                      纯计算函数（时间解析、哈希、Base64、URL、Unicode、进制、HTML 转义）、
                                CPUI 界面、Plugin 实现、export_plugin!、单元测试
.github/workflows/release.yml   自包含的测试 / 构建 / 打包 / 发布工作流
docs/screenshot.png             CPUI 界面预览截图（kite-preview 生成）
docs/screenshot-query.png       `timestamp md5 hello` 查询预填效果截图
README.md
LICENSE
```

## 相关链接

- Kite 官网：<https://kite-official.github.io/>
- 扩展开发指南（GUIDE）：<https://kite-official.github.io/GUIDE.md>
- Kite 主仓库：<https://github.com/kite-official/kite>
- 本仓库 Releases：<https://github.com/kite-official/kite-ext-codehelper/releases>

## 许可

MIT
