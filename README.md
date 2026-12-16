# kite-ext-codehelper

Kite 的 **编码小助手**扩展（复刻 uTools「编码小助手 v2.1.1」），原生 Rust + GPUI 实现，无 WebView。

![编码小助手截图](docs/screenshot.png)

## 扩展功能

包含 10 个工具页，可用对应关键字直接打开，也可以在扩展顶部的标签间随时切换：

| 工具 | 关键字 | 常用别名 | 说明 |
| --- | --- | --- | --- |
| 时间戳转换 | `timestamp` | `date`、`unixtime`、`时间戳`、`时间转换`、`时间格式`、`日期转换` | 任意日期格式 / 秒级、毫秒级时间戳互转；显示本地时区、日期、UTC 标准时间，并可勾选 34 个常用时区同时对照 |
| UUID 生成 | `uuid` | `guid`、`随机唯一值`、`唯一值` | 随机 UUID v4：小写 / 大写 / 去掉 `-` 小写 / 去掉 `-` 大写，可点击「重新生成」 |
| 哈希计算 | `md5`、`sha1`、`sha224`、`sha256`、`sha384`、`sha512`、`hash` | `哈希`、`哈希加密`、`哈希计算`、`md5加密` 等 | 一次计算 MD5 / SHA1 / SHA224 / SHA256 / SHA384 / SHA512；触发的算法排在最前；支持小写 / 大写切换 |
| Base64 编码 | `base64encode` | `base64`、`base64编码`、`b64encode`、`btoa` | 文本 UTF-8 → 标准 Base64 |
| Base64 解码 | `base64decode` | `base64解码`、`b64decode`、`atob` | 标准 / URL-safe、缺省填充、换行以及 `data:...;base64,` 数据 URL 均可解码 |
| URL 编码 | `urlencode` | `url编码`、`urlencode` | 与 JS `encodeURIComponent` 一致（保留 `-_.!~*'()`） |
| URL 解码 | `urldecode` | `url解码`、`urldecode` | 与 JS `decodeURIComponent` 一致（`+` 保持为加号） |
| Unicode 编码转换 | `unicode` | `万国码`、`unicode编码`、`unicode转换` | 输出码位 `U+XXXX`、UTF-8 `\xXX`、UTF-16 `\uXXXX`、`\u{}`、HTML 实体（10/16 进制），支持小写 / 大写切换；输入 `\uXXXX`、`\u{...}`、`\xXX`、`U+XXXX`、`&#...;`、`&#x...;` 时自动识别并还原为字符 |
| 进制转换 | `hex` | `进制转换`、`十六进制`、`hex` | 2 / 8 / 10 / 16 / 32 进制互转，支持 `0x`、`0b`、`0o` 前缀，超出 `Number.MAX_SAFE_INTEGER` 时按 uTools 行为截断 |
| HTML 转义字符 | `htmlescape` | `html转义`、`html转义字符`、`html实体` | `&quot;`、`&amp;`、`&lt;`、`&gt;`、`&nbsp;` 对照表 |

界面与交互：

- 每个结果卡片右侧带「复制」按钮，复制后底部显示 `✓ 已复制「…」` 提示；超过 1 万字符的结果按 uTools 方式截断显示（复制仍为完整内容）；
- 输入框支持光标移动、Shift 选区、`Ctrl+A/C/V/X`、`Home/End`、退格与删除；
- 支持在关键字后直接跟参数（保留原始大小写）：`md5 hello`、`base64decode SGVsbG8gV29ybGQ=`、
  `urldecode a%20b`、`urlencode 你好`、`hex 0xFF`、`unicode U+4F60`、`timestamp 1700000000`；
- 在启动器中搜索「编码小助手」会列出全部工具。

> 说明：当前版本聚焦文本转换；uTools 中通过拖拽图片 / 文件触发的 Base64 图片编码与文件 Hash 暂未实现。

## 安装

从本仓库的 [Releases](https://github.com/kite-official/kite-ext-codehelper/releases) 下载最新的
`kite-ext-codehelper-windows-x64.zip`，解压得到 `kite_ext_codehelper.dll`，放到 `kite.exe` 同级目录的
`extensions\` 下（或 `%APPDATA%\Kite\extensions\`）：

```text
kite.exe
extensions/
  kite_ext_codehelper.dll
```

打开 Kite 输入 `timestamp`、`md5`、`uuid`、`base64encode` 等关键字即可看到对应工具，回车打开。
扩展 DLL 需要与 Kite 启动器来自同一构建渠道（同一 `kite-sdk` / `gpui` / 工具链，CI 已自动保证）。
键盘/文本输入通过扩展导出的 `kite_extension_input_v1` 转发到扩展，需要支持该约定的 Kite 启动器。

## 本地开发

本地联调时把本仓库放进 Kite 源码的 `extensions/` 目录下构建，确保产物与启动器 ABI 一致：

```powershell
git clone https://github.com/kite-official/kite.git ..\kite
# 将本仓库放到 ..\kite\extensions\kite-ext-codehelper（或直接在该目录开发）
cd ..\kite
cargo test -p kite-ext-codehelper
cargo build --workspace
# 运行 target\debug\kite.exe；扩展 DLL 位于同一 target 目录
```

也可以直接推送到 GitHub 让 Actions 构建（推荐）。仓库自带的 `.github/workflows/release.yml` 调用
[kite-build-actions](https://github.com/kite-official/kite-build-actions) 的 `build-extension.yml`：
检出 `kite_ref` 指定的 Kite 工作区 → 拷入扩展 → 运行 `cargo test` / `cargo build --release` →
打包 `kite-ext-codehelper-windows-x64.zip` 并在推送 `v*` 标签时创建 Release。

## 目录结构

```text
Cargo.toml                      包名、cdylib 目标、kite-sdk 路径依赖（../../crates/kite-sdk）
src/lib.rs                      各工具纯函数实现（时间解析、哈希、Base64、URL、Unicode、进制、HTML 转义）、
                                GPUI 界面、export_extension!、kite_extension_input_v1、单元测试
.github/workflows/release.yml   调用 kite-build-actions 构建并发布 DLL
README.md
LICENSE
```

## 许可

MIT
