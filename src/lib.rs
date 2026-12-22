//! Kite 扩展：编码小助手（复刻 uTools 编码小助手 v2.1.1）。
//!
//! 基于 `kite-sdk` 0.2（Kite 插件 ABI v1）与 CPUI 0.4.2 的纯 CPU 立即模式界面：
//! 一个 DLL 只对应一个唤起关键字 [`CodeHelperPlugin::KEYWORD`]（`timestamp`），进入后通过
//! 顶部标签栏切换全部 10 个工具；`ctx.query()` 可以直接作为当前工具的输入，也可以用
//! 「旧关键字 + 参数」的形式（例如 `timestamp md5 hello`）切换到对应工具。
//!
//! 页面：
//! * 时间戳：任意时间格式 / 时间戳（秒、毫秒）互转，支持本地时区、UTC 与多时区对照；
//! * UUID：随机唯一值（UUID v4）的小写/大写/去横线格式，支持重新生成；
//! * 哈希：MD5、SHA1、SHA224、SHA256、SHA384、SHA512，支持大小写切换；
//! * Base64 编码 / 解码；
//! * URL 编码 / 解码（与 JS `encodeURIComponent` / `decodeURIComponent` 一致）；
//! * Unicode：码位、UTF-8、UTF-16、`\u{}`、HTML 实体（10/16 进制）互转；
//! * 进制转换：2 / 8 / 10 / 16 / 32 进制（支持 `0x`、`0b`、`0o` 前缀）；
//! * HTML 转义字符对照。
//!
//! 纯计算函数与界面分离，单元测试见文件末尾。输入光标、选区、IME 与复制粘贴由 CPUI 的
//! `text_input` 提供，不再需要旧版的自定义输入元素与 `kite_extension_*` 事件转发。

use std::borrow::Cow;

use base64::Engine as _;
use chrono::{DateTime, FixedOffset, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use cpui::{Color, CursorIcon, Font, FontWeight, Response, Style, Theme, Ui};
use kite_sdk::{HostApi, Plugin, PluginCtx, export_plugin};
use md5::Digest as _;
use uuid::Uuid;

/// 结果超过这个字符数时只截断显示，复制仍使用完整内容（与旧版 / uTools 行为一致）。
const DISPLAY_LIMIT: usize = 10_000;

// ---------------------------------------------------------------------------
// 旧版 GPUI 界面的尺寸（尽量逐项沿用，单位：逻辑像素）
// ---------------------------------------------------------------------------
//
// 旧版根节点的内边距是：标签栏 10、输入行 14、结果区 14、底部提示 18；标签 26px 高、
// 输入框 38px 高、卡片上下 10px / 左右 12px、行距 8px、结果卡片内列距 10px、按钮 26px 高。
//
// 宿主 CPUI 的插件页面已经给出一层 12px 内边距的圆角面板；本扩展在 `ui()` 里用等量的
// 负外边距把根节点拉回面板内沿（恢复旧版的通栏底色与分隔线）。根节点比旧版宽 4px
// （756 vs 752），因此下面的内边距是旧版数值 +2px，让 780px 宽预览里标签、输入框、
// 卡片、底部提示与旧截图落在同一列（x = 24 / 28 / 28 / 32）。
const HOST_PANEL_PAD: f32 = 12.0;

const TAB_STRIP_HEIGHT: f32 = 38.0;
const TAB_STRIP_PAD_X: f32 = 12.0;
const TAB_GAP: f32 = 2.0;
const TAB_HEIGHT: f32 = 26.0;
const TAB_PAD_X: f32 = 8.0;
const TAB_RADIUS: f32 = 6.0;
const TAB_FONT: f32 = 11.5;
/// CPUI 的 UI 字体在 11.5px 下比旧版 GPUI 的度量略窄（10 个标签合计窄约 10px）。
/// 补 0.2px 字距后，整行标签的起点 / 终点（24 → 663）与旧截图一致。
const TAB_TRACKING: f32 = 0.2;

const ROW_HEIGHT: f32 = 52.0;
const ROW_PAD_X: f32 = 16.0;
const ROW_GAP: f32 = 8.0;
const INPUT_HEIGHT: f32 = 38.0;
/// 旧版输入框文字从 x=42 开始（边框 1 + 内边距 12 + 字形左侧留白 1–2）；CPUI 的字形没有
/// 左侧留白，所以用 14px 内边距把文字起点也对齐到 x=42（输入框本身仍是 28..675）。
const INPUT_PAD_X: f32 = 14.0;
const INPUT_RADIUS: f32 = 8.0;

const BODY_PAD_X: f32 = 16.0;
const CARD_RADIUS: f32 = 8.0;
/// 相邻结果卡片之间的垂直间距（旧版列表 `gap(px(8.))`）。
const CARD_SPACING: f32 = 8.0;
const CARD_PAD_X: f32 = 12.0;
/// 旧版卡片是 `py(10) + border_1`（content-box），总高 48px；CPUI 的边框画在盒内，
/// 所以这里取 11px，卡片总高同样是 11 + 26 + 11 = 48px。
const CARD_PAD_Y: f32 = 11.0;
/// 卡片里标签 / 结果值 / 复制按钮之间的水平间距（旧版 `.gap(px(10.))`）。
const CARD_INNER_GAP: f32 = 10.0;
/// 旧版标签列是 `flex_none + min_w(96) + max_w(200)`：按文字宽度自适应，夹在 96–200 之间。
const CARD_LABEL_MIN: f32 = 96.0;
const CARD_LABEL_MAX: f32 = 200.0;
/// CPUI 的 UI 字体在 12px 下比旧版 GPUI 的度量窄约 3.5%（旧截图里第一张时间戳卡片
/// 的标签列是 173px，CPUI 直接量出来是 167px）。按比例放大后再夹到 96–200，让旧版
/// 里自适应到 173 / 200 的标签列仍把值列放在 x=223 / x=250。
const CARD_LABEL_SCALE: f32 = 1.035;
const CARD_LABEL_FONT: f32 = 12.0;
const CARD_VALUE_FONT: f32 = 12.5;
/// 旧版结果值用 Consolas 12.5（约 6.84px/字符）；CPUI 默认等宽字体同字号约 7.32px/字符，
/// 长哈希会提前换行。补 -0.47px 字距后，19 字符的时间与 32 字符的 MD5 宽度都和旧截图一致。
const CARD_VALUE_TRACKING: f32 = -0.47;
/// CPUI 的文本行盒把字形画得比旧版 GPUI 靠上约 2–3px；给标签 / 结果值补一点上内边距，
/// 让文字在卡片里的垂直位置与旧截图一致（且不移动右侧「复制」按钮的顶部）。
const CARD_LABEL_PAD_TOP: f32 = 2.0;
const CARD_VALUE_PAD_TOP: f32 = 3.0;

const BUTTON_HEIGHT: f32 = 26.0;
const BUTTON_PAD_X: f32 = 10.0;
const BUTTON_RADIUS: f32 = 6.0;
const BUTTON_FONT: f32 = 11.5;
/// 结果卡片右侧「复制」按钮的宽度（「复制」2 字 ≈ 23 + px10×2 + 1px 边框×2 = 45），
/// 用于给结果值算出精确的换行宽度。
const COPY_BUTTON_WIDTH: f32 = 45.0;
/// 旧版「其他时区 / 返回结果 / 重新生成」都是 4 个汉字，自然宽度 46 + px10×2 + 边框 ≈ 68。
/// 固定成旧版的 68px，输入框宽度（648px）与按钮右缘才能和旧截图完全一致。
const ACTION_BUTTON_WIDTH: f32 = 68.0;
/// 旧版「小写 / 大写」按钮的高度（26px 的「复制」按钮为 26，这一组为 28）。
const OUT_BUTTON_HEIGHT: f32 = 28.0;
/// 「小写 / 大写」两个字的自然宽度约 23 + px10×2 + 边框 ≈ 45（与「复制」按钮同宽）。
const OUT_BUTTON_WIDTH: f32 = 45.0;

const FOOTER_HEIGHT: f32 = 26.0;
const FOOTER_PAD_X: f32 = 20.0;
const FOOTER_FONT: f32 = 11.0;

// ---------------------------------------------------------------------------
// Pages, cards and timezone table
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum OutType {
    Lower,
    Upper,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Page {
    Timestamp,
    Uuid,
    Hash,
    Base64Encode,
    Base64Decode,
    UrlEncode,
    UrlDecode,
    Unicode,
    Hex,
    HtmlEscape,
}

impl Page {
    const ALL: [Page; 10] = [
        Page::Timestamp,
        Page::Uuid,
        Page::Hash,
        Page::Base64Encode,
        Page::Base64Decode,
        Page::UrlEncode,
        Page::UrlDecode,
        Page::Unicode,
        Page::Hex,
        Page::HtmlEscape,
    ];

    fn title(self) -> &'static str {
        match self {
            Page::Timestamp => "时间戳",
            Page::Uuid => "UUID",
            Page::Hash => "哈希",
            Page::Base64Encode => "Base64 编码",
            Page::Base64Decode => "Base64 解码",
            Page::UrlEncode => "URL 编码",
            Page::UrlDecode => "URL 解码",
            Page::Unicode => "Unicode",
            Page::Hex => "进制转换",
            Page::HtmlEscape => "HTML 转义",
        }
    }

    fn placeholder(self) -> &'static str {
        match self {
            Page::Timestamp => "任意时间格式，如 2024-01-01 12:00:00 或 1704067200",
            Page::Uuid => "",
            Page::Hash => "输入明文字符串",
            Page::Base64Encode => "输入字符串",
            Page::Base64Decode => "base64 编码字符串",
            Page::UrlEncode => "字符串",
            Page::UrlDecode => "URL 编码字符串",
            Page::Unicode => "字符串，支持 \\uXXXX、\\xXX、U+XXXX、&#xXXXX; 等写法",
            Page::Hex => "输入数字，如 255、0xFF、0b1010",
            Page::HtmlEscape => "",
        }
    }

    fn has_input(self) -> bool {
        !matches!(self, Page::Uuid | Page::HtmlEscape)
    }

    fn is_mono(self) -> bool {
        matches!(
            self,
            Page::Timestamp
                | Page::Hash
                | Page::Base64Encode
                | Page::Base64Decode
                | Page::UrlEncode
                | Page::UrlDecode
                | Page::Hex
        )
    }

    fn default_out_type(self) -> OutType {
        match self {
            Page::Unicode => OutType::Upper,
            _ => OutType::Lower,
        }
    }

    /// 把旧版的命令关键字 / 别名映射到工具页；哈希类命令还会带上应排在最前的算法。
    ///
    /// ABI v1 下一个 DLL 只有一个唤起关键字，所以这里只用于插件内的命令解析
    /// （`ctx.query()` 的第一个词），不再直接决定启动器关键字。
    fn from_command(keyword: &str) -> Option<(Page, Option<&'static str>)> {
        let key = keyword.trim().to_lowercase();
        let parsed = match key.as_str() {
            "timestamp" | "date" | "unixtime" | "时间戳" | "时间转换" | "时间格式" | "日期转换"
            | "时间" | "unix时间戳" => (Page::Timestamp, None),
            "uuid" | "guid" | "uuid生成" | "guid生成" | "随机唯一值" | "唯一值"
            | "uuid生成器" => (Page::Uuid, None),
            "md5" | "md5加密" | "md5哈希" | "md5sum" => (Page::Hash, Some("md5")),
            "sha1" | "sha-1" | "sha1加密" | "sha1哈希" => (Page::Hash, Some("sha1")),
            "sha224" | "sha224加密" | "sha224哈希" => (Page::Hash, Some("sha224")),
            "sha256" | "sha256加密" | "sha256哈希" => (Page::Hash, Some("sha256")),
            "sha384" | "sha384加密" | "sha384哈希" => (Page::Hash, Some("sha384")),
            "sha512" | "sha512加密" | "sha512哈希" => (Page::Hash, Some("sha512")),
            "hash" | "哈希" | "哈希加密" | "哈希计算" | "摘要" => (Page::Hash, None),
            "base64encode" | "base64" | "base64编码" | "b64encode" | "btoa" => {
                (Page::Base64Encode, None)
            }
            "base64decode" | "base64解码" | "b64decode" | "atob" => (Page::Base64Decode, None),
            "urlencode" | "url编码" | "url转码" | "urlencode编码" => (Page::UrlEncode, None),
            "urldecode" | "url解码" | "urldecode解码" | "url解码转换" => (Page::UrlDecode, None),
            "unicode" | "万国码" | "unicode编码" | "unicode转换" | "unicode编码转换"
            | "unicode编解码" => (Page::Unicode, None),
            "hex" | "进制转换" | "十六进制" | "二进制转换" | "hex转换" | "hexconvert" => {
                (Page::Hex, None)
            }
            "htmlescape" | "html转义" | "html转义字符" | "html实体" => (Page::HtmlEscape, None),
            _ => return None,
        };
        Some(parsed)
    }
}

/// 解析 `ctx.query()`（关键字之后的文本）：空查询、旧关键字命令（带参数）或当前工具的原始参数。
#[derive(Clone, Debug, PartialEq, Eq)]
enum QueryIntent<'a> {
    /// 没有任何参数：回到默认的时间戳工具并填入当前时间。
    Empty,
    /// 第一个词是旧关键字 / 别名：切换到对应工具，`rest` 作为输入。
    Command {
        page: Page,
        algorithm: Option<&'static str>,
        rest: &'a str,
    },
    /// 第一个词不是命令：整段文本作为一个参数（默认给当前工具，初始为时间戳）。
    Raw(&'a str),
}

fn parse_query(query: &str) -> QueryIntent<'_> {
    let text = query.trim();
    if text.is_empty() {
        return QueryIntent::Empty;
    }
    let (token, rest) = match text.find(|ch: char| ch.is_whitespace()) {
        Some(index) => (&text[..index], text[index..].trim()),
        None => (text, ""),
    };
    match Page::from_command(token) {
        Some((page, algorithm)) => QueryIntent::Command {
            page,
            algorithm,
            rest,
        },
        None => QueryIntent::Raw(text),
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Card {
    label: String,
    value: String,
}

impl Card {
    fn new(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
        }
    }
}

struct TimeZoneInfo {
    key: &'static str,
    name: &'static str,
    offset_secs: i32,
}

/// Stored as hour/minute offsets matching uTools' display order (west to east).
const TIMEZONES: &[TimeZoneInfo] = &[
    TimeZoneInfo { key: "-11", name: "中途岛标准时间", offset_secs: -11 * 3600 },
    TimeZoneInfo { key: "-10", name: "夏威夷-阿留申标准时间", offset_secs: -10 * 3600 },
    TimeZoneInfo { key: "-9:30", name: "马克萨斯群岛标准时间", offset_secs: -(9 * 3600 + 1800) },
    TimeZoneInfo { key: "-9", name: "阿拉斯加标准时间", offset_secs: -9 * 3600 },
    TimeZoneInfo { key: "-8", name: "太平洋标准时间", offset_secs: -8 * 3600 },
    TimeZoneInfo { key: "-7", name: "北美山区标准时间", offset_secs: -7 * 3600 },
    TimeZoneInfo { key: "-6", name: "北美中部标准时间", offset_secs: -6 * 3600 },
    TimeZoneInfo { key: "-5", name: "北美东部标准时间", offset_secs: -5 * 3600 },
    TimeZoneInfo { key: "-4", name: "大西洋标准时间", offset_secs: -4 * 3600 },
    TimeZoneInfo { key: "-3:30", name: "纽芬兰岛标准时间", offset_secs: -(3 * 3600 + 1800) },
    TimeZoneInfo { key: "-3", name: "南美标准时间", offset_secs: -3 * 3600 },
    TimeZoneInfo { key: "-2", name: "巴西时间", offset_secs: -2 * 3600 },
    TimeZoneInfo { key: "-1", name: "佛得角标准时间", offset_secs: -1 * 3600 },
    TimeZoneInfo { key: "+1", name: "欧洲中部时区", offset_secs: 3600 },
    TimeZoneInfo { key: "+2", name: "欧洲东部时区", offset_secs: 2 * 3600 },
    TimeZoneInfo { key: "+3", name: "莫斯科标准时间", offset_secs: 3 * 3600 },
    TimeZoneInfo { key: "+3:30", name: "伊朗标准时间", offset_secs: 3 * 3600 + 1800 },
    TimeZoneInfo { key: "+4", name: "海湾标准时间", offset_secs: 4 * 3600 },
    TimeZoneInfo { key: "+4:30", name: "阿富汗标准时间", offset_secs: 4 * 3600 + 1800 },
    TimeZoneInfo { key: "+5", name: "巴基斯坦标准时间", offset_secs: 5 * 3600 },
    TimeZoneInfo { key: "+5:30", name: "印度标准时间", offset_secs: 5 * 3600 + 1800 },
    TimeZoneInfo { key: "+5:45", name: "尼泊尔标准时间", offset_secs: 5 * 3600 + 2700 },
    TimeZoneInfo { key: "+6", name: "孟加拉国标准时间", offset_secs: 6 * 3600 },
    TimeZoneInfo { key: "+6:30", name: "缅甸标准时间", offset_secs: 6 * 3600 + 1800 },
    TimeZoneInfo { key: "+7", name: "科布多标准时间", offset_secs: 7 * 3600 },
    TimeZoneInfo { key: "+8", name: "中国标准时间", offset_secs: 8 * 3600 },
    TimeZoneInfo { key: "+9", name: "日本标准时间", offset_secs: 9 * 3600 },
    TimeZoneInfo { key: "+9:30", name: "澳大利亚中部标准时间", offset_secs: 9 * 3600 + 1800 },
    TimeZoneInfo { key: "+10", name: "澳大利亚东部标准时间", offset_secs: 10 * 3600 },
    TimeZoneInfo { key: "+11", name: "瓦努阿图标准时间", offset_secs: 11 * 3600 },
    TimeZoneInfo { key: "+12", name: "太平洋标准时间B", offset_secs: 12 * 3600 },
    TimeZoneInfo { key: "+12:45", name: "查塔姆群岛标准时间", offset_secs: 12 * 3600 + 2700 },
    TimeZoneInfo { key: "+13", name: "太平洋标准时间C", offset_secs: 13 * 3600 },
    TimeZoneInfo { key: "+14", name: "太平洋标准时间D", offset_secs: 14 * 3600 },
];

fn find_timezone(key: &str) -> Option<&'static TimeZoneInfo> {
    TIMEZONES.iter().find(|tz| tz.key == key)
}

// ---------------------------------------------------------------------------
// Pure conversions (unit tested below)
// ---------------------------------------------------------------------------

fn hex_digit_upper(value: u8) -> char {
    match value {
        0..=9 => (b'0' + value) as char,
        _ => (b'A' + (value - 10)) as char,
    }
}

fn hex_val(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Matches JavaScript `encodeURIComponent` (UTF-8, unreserved set `-_.!~*'()`).
fn encode_uri_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for &byte in input.as_bytes() {
        match byte {
            b'A'..=b'Z'
            | b'a'..=b'z'
            | b'0'..=b'9'
            | b'-'
            | b'_'
            | b'.'
            | b'!'
            | b'~'
            | b'*'
            | b'\''
            | b'('
            | b')' => out.push(byte as char),
            _ => {
                out.push('%');
                out.push(hex_digit_upper(byte >> 4));
                out.push(hex_digit_upper(byte & 0x0F));
            }
        }
    }
    out
}

/// Matches JavaScript `decodeURIComponent` (strict percent decoding, `+` is
/// kept as a literal plus sign).
fn decode_uri_component(input: &str) -> Result<String, String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err("不是有效的 URL 编码字符串".into());
            }
            let high = hex_val(bytes[i + 1]).ok_or_else(|| "不是有效的 URL 编码字符串".to_string())?;
            let low = hex_val(bytes[i + 2]).ok_or_else(|| "不是有效的 URL 编码字符串".to_string())?;
            out.push((high << 4) | low);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| "不是有效的 UTF-8 编码".to_string())
}

fn base64_encode_text(input: &str) -> String {
    base64::engine::general_purpose::STANDARD.encode(input.as_bytes())
}

/// Lenient Base64 decoder: accepts standard / URL-safe alphabets, missing
/// padding, embedded line breaks and `data:...;base64,` URLs.
fn base64_decode_text(raw: &str) -> Option<String> {
    let mut text = raw.trim();
    if let Some(rest) = text.strip_prefix("data:") {
        let comma = rest.find(',')?;
        let header = &rest[..comma];
        if !header.to_lowercase().contains("base64") {
            return None;
        }
        text = &rest[comma + 1..];
    }
    let mut cleaned = String::with_capacity(text.len());
    let mut padding = 0usize;
    for ch in text.chars() {
        match ch {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '+' | '/' => {
                if padding > 0 {
                    return None;
                }
                cleaned.push(ch);
            }
            '-' => {
                if padding > 0 {
                    return None;
                }
                cleaned.push('+');
            }
            '_' => {
                if padding > 0 {
                    return None;
                }
                cleaned.push('/');
            }
            '=' => {
                padding += 1;
                if padding > 2 {
                    return None;
                }
            }
            '\r' | '\n' | '\t' => {}
            _ => return None,
        }
    }
    if cleaned.is_empty() || cleaned.len() % 4 == 1 {
        return None;
    }
    if padding > 0 && (cleaned.len() + padding) % 4 != 0 {
        return None;
    }
    while cleaned.len() % 4 != 0 {
        cleaned.push('=');
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(cleaned.as_bytes())
        .ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn to_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0F) as usize] as char);
    }
    out
}

fn compute_hash(algorithm: &str, data: &[u8]) -> String {
    match algorithm {
        "md5" => {
            let mut hasher = md5::Md5::new();
            hasher.update(data);
            to_hex(&hasher.finalize())
        }
        "sha1" => {
            let mut hasher = sha1::Sha1::new();
            hasher.update(data);
            to_hex(&hasher.finalize())
        }
        "sha224" => {
            let mut hasher = sha2::Sha224::new();
            hasher.update(data);
            to_hex(&hasher.finalize())
        }
        "sha256" => {
            let mut hasher = sha2::Sha256::new();
            hasher.update(data);
            to_hex(&hasher.finalize())
        }
        "sha384" => {
            let mut hasher = sha2::Sha384::new();
            hasher.update(data);
            to_hex(&hasher.finalize())
        }
        "sha512" => {
            let mut hasher = sha2::Sha512::new();
            hasher.update(data);
            to_hex(&hasher.finalize())
        }
        _ => String::new(),
    }
}

const HASH_ALGORITHMS: [&str; 6] = ["md5", "sha1", "sha224", "sha256", "sha384", "sha512"];

fn hash_order_for(algorithm: Option<&str>) -> Vec<&'static str> {
    let mut order: Vec<&'static str> = HASH_ALGORITHMS.to_vec();
    if let Some(algorithm) = algorithm {
        if let Some(position) = order.iter().position(|item| *item == algorithm) {
            let selected = order.remove(position);
            order.insert(0, selected);
        }
    }
    order
}

fn hash_cards(input: &str, order: &[&'static str], out_type: OutType) -> Vec<Card> {
    order
        .iter()
        .map(|algorithm| {
            let value = compute_hash(algorithm, input.as_bytes());
            let value = if out_type == OutType::Upper {
                value.to_uppercase()
            } else {
                value
            };
            Card::new(algorithm.to_uppercase(), value)
        })
        .collect()
}

fn uuid_cards(uuid: &str) -> Vec<Card> {
    let lower = uuid.to_lowercase();
    let upper = lower.to_uppercase();
    let compact_lower = lower.replace('-', "");
    let compact_upper = compact_lower.to_uppercase();
    vec![
        Card::new("小写", lower),
        Card::new("大写", upper),
        Card::new("去掉[-]小写", compact_lower),
        Card::new("去掉[-]大写", compact_upper),
    ]
}

fn hex_case(value: u32, upper: bool) -> String {
    if upper {
        format!("{value:X}")
    } else {
        format!("{value:x}")
    }
}

fn hex_pad(value: u32, width: usize, upper: bool) -> String {
    if upper {
        format!("{value:0width$X}")
    } else {
        format!("{value:0width$x}")
    }
}

/// Detect `\uXXXX` / `\u{XXXX}` sequences and decode them into text.
fn decode_backslash_u(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut index = 0;
    let mut units: Vec<u32> = Vec::new();
    while index < bytes.len() {
        if bytes[index] != b'\\' || index + 1 >= bytes.len() {
            return None;
        }
        let marker = bytes[index + 1];
        if marker != b'u' && marker != b'U' {
            return None;
        }
        index += 2;
        if index < bytes.len() && bytes[index] == b'{' {
            index += 1;
            let start = index;
            while index < bytes.len() && bytes[index] != b'}' {
                if hex_val(bytes[index]).is_none() || index - start >= 6 {
                    return None;
                }
                index += 1;
            }
            if index >= bytes.len() || index == start {
                return None;
            }
            let hex = std::str::from_utf8(&bytes[start..index]).ok()?;
            units.push(u32::from_str_radix(hex, 16).ok()?);
            index += 1; // closing '}'
        } else {
            if index + 4 > bytes.len() {
                return None;
            }
            let mut value: u32 = 0;
            for offset in 0..4 {
                let digit = hex_val(bytes[index + offset])?;
                value = (value << 4) | digit as u32;
            }
            units.push(value);
            index += 4;
        }
    }
    if units.is_empty() {
        return None;
    }
    let mut out = String::new();
    let mut i = 0;
    while i < units.len() {
        let unit = units[i];
        if (0xD800..=0xDBFF).contains(&unit) && i + 1 < units.len() {
            let low = units[i + 1];
            if (0xDC00..=0xDFFF).contains(&low) {
                let combined = 0x10000 + ((unit - 0xD800) << 10) + (low - 0xDC00);
                out.push(char::from_u32(combined).unwrap_or('\u{FFFD}'));
                i += 2;
                continue;
            }
        }
        out.push(char::from_u32(unit).unwrap_or('\u{FFFD}'));
        i += 1;
    }
    Some(out)
}

/// Detect `\xXX` byte sequences and decode them as UTF-8.
fn decode_backslash_x(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    if bytes.len() < 4 || bytes.len() % 4 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4);
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'\\' || (bytes[index + 1] != b'x' && bytes[index + 1] != b'X') {
            return None;
        }
        let high = hex_val(bytes[index + 2])?;
        let low = hex_val(bytes[index + 3])?;
        out.push((high << 4) | low);
        index += 4;
    }
    Some(String::from_utf8_lossy(&out).into_owned())
}

/// Detect consecutive `U+XXXX` code point tokens.
fn decode_u_plus(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut index = 0;
    let mut out = String::new();
    let mut count = 0usize;
    while index < bytes.len() {
        if bytes.len() - index < 3 {
            return None;
        }
        if bytes[index] != b'U' && bytes[index] != b'u' {
            return None;
        }
        if bytes[index + 1] != b'+' {
            return None;
        }
        index += 2;
        let start = index;
        while index < bytes.len() && hex_val(bytes[index]).is_some() && index - start < 6 {
            index += 1;
        }
        if index == start || index - start < 2 {
            return None;
        }
        if index < bytes.len() && hex_val(bytes[index]).is_some() {
            return None;
        }
        let hex = std::str::from_utf8(&bytes[start..index]).ok()?;
        let code = u32::from_str_radix(hex, 16).ok()?;
        out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
        count += 1;
    }
    if count == 0 { None } else { Some(out) }
}

/// Detect consecutive HTML numeric entities (`&#123;` or `&#x1F600;`).
fn decode_html_entities(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut index = 0;
    let mut out = String::new();
    let mut count = 0usize;
    while index < bytes.len() {
        if bytes.len() - index < 2 || bytes[index] != b'&' || bytes[index + 1] != b'#' {
            return None;
        }
        index += 2;
        let mut radix = 10u32;
        if index < bytes.len() && (bytes[index] == b'x' || bytes[index] == b'X') {
            radix = 16;
            index += 1;
        }
        let start = index;
        while index < bytes.len() && bytes[index] != b';' {
            let digit_ok = match bytes[index] {
                b'0'..=b'9' => true,
                b'a'..=b'f' | b'A'..=b'F' => radix == 16,
                _ => false,
            };
            if !digit_ok || index - start >= 7 {
                return None;
            }
            index += 1;
        }
        if index >= bytes.len() || index == start {
            return None;
        }
        let digits = std::str::from_utf8(&bytes[start..index]).ok()?;
        let code = u32::from_str_radix(digits, radix).ok()?;
        out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
        index += 1; // closing ';'
        count += 1;
    }
    if count == 0 { None } else { Some(out) }
}

/// uTools' input heuristic: if the text is a sequence of escape tokens, decode
/// it first; otherwise treat it as literal text.
fn decode_unicode_input(input: &str) -> String {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Some(decoded) = decode_backslash_u(trimmed) {
        return decoded;
    }
    if let Some(decoded) = decode_backslash_x(trimmed) {
        return decoded;
    }
    if let Some(decoded) = decode_u_plus(trimmed) {
        return decoded;
    }
    if let Some(decoded) = decode_html_entities(trimmed) {
        return decoded;
    }
    if trimmed != input {
        // Keep the raw text if it only differs by surrounding whitespace and is
        // not an escape sequence.
        return input.to_string();
    }
    input.to_string()
}

fn unicode_cards(input: &str, out_type: OutType) -> Vec<Card> {
    let decoded = decode_unicode_input(input);
    let upper = out_type == OutType::Upper;
    let chars: Vec<char> = decoded.chars().collect();

    let mut codepoints = String::new();
    let mut utf8 = String::new();
    let mut utf16 = String::new();
    let mut brace = String::new();
    let mut decimal_entities = String::new();
    let mut hex_entities = String::new();

    for ch in &chars {
        let code = *ch as u32;
        codepoints.push_str("U+");
        codepoints.push_str(&hex_case(code, upper));

        if code <= 0x7F {
            utf8.push_str("\\x");
            utf8.push_str(&hex_pad(code, 2, upper));
        } else {
            let mut buffer = [0u8; 4];
            let encoded = ch.encode_utf8(&mut buffer);
            for byte in encoded.as_bytes() {
                utf8.push_str("\\x");
                utf8.push_str(&hex_pad(*byte as u32, 2, upper));
            }
        }

        if code <= 0xFFFF {
            utf16.push_str("\\u");
            utf16.push_str(&hex_pad(code, 4, upper));
        } else {
            let value = code - 0x10000;
            let high = 0xD800 + (value >> 10);
            let low = 0xDC00 + (value & 0x3FF);
            utf16.push_str("\\u");
            utf16.push_str(&hex_pad(high, 4, upper));
            utf16.push_str("\\u");
            utf16.push_str(&hex_pad(low, 4, upper));
        }

        brace.push_str("\\u{");
        brace.push_str(&hex_case(code, upper));
        brace.push('}');

        decimal_entities.push_str("&#");
        decimal_entities.push_str(&code.to_string());
        decimal_entities.push(';');

        hex_entities.push_str("&#x");
        hex_entities.push_str(&hex_case(code, upper));
        hex_entities.push(';');
    }

    vec![
        Card::new("码位", codepoints),
        Card::new("UTF-8编码", utf8),
        Card::new("UTF-16编码", utf16),
        Card::new("\\u{}表达码位", brace),
        Card::new("HTML实体(10进制)", decimal_entities),
        Card::new("HTML实体(16进制)", hex_entities),
    ]
}

// ---------------------------------------------------------------------------
// Time helpers
// ---------------------------------------------------------------------------

fn tz_key_for_offset(offset_secs: i32) -> String {
    let sign = if offset_secs < 0 { "-" } else { "+" };
    let abs = offset_secs.abs();
    let hours = abs / 3600;
    let minutes = (abs % 3600) / 60;
    if minutes > 0 {
        format!("{sign}{hours}:{minutes}")
    } else {
        format!("{sign}{hours}")
    }
}

fn local_offset_secs() -> i32 {
    Local::now().offset().local_minus_utc()
}

fn local_timezone_label() -> String {
    let offset = local_offset_secs();
    let key = tz_key_for_offset(offset);
    // JavaScript drops the '+' when the offset is zero (`UTC0 本地时间`).
    let display_key = if offset == 0 { "0".to_string() } else { key.clone() };
    match find_timezone(&key) {
        Some(tz) => format!("UTC{key} {}(本地时间)", tz.name),
        None => format!("UTC{display_key} 本地时间"),
    }
}

fn format_in_offset(instant: &DateTime<Utc>, offset_secs: i32) -> String {
    match FixedOffset::east_opt(offset_secs) {
        Some(offset) => instant
            .with_timezone(&offset)
            .format("%Y-%m-%d %H:%M:%S")
            .to_string(),
        None => String::new(),
    }
}

/// Parse either a unix timestamp (9-10 digits seconds, 12-13 digits millis,
/// 16/19 digits truncated to millis) or a date string such as
/// `2024-01-01`, `2024/1/1 12:30:00`, `2024-01-01T12:30:00Z`.
fn parse_time_input(raw: &str) -> Option<DateTime<Utc>> {
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }
    if text.bytes().all(|byte| byte.is_ascii_digit()) {
        let length = text.len();
        let millis: i64 = match length {
            9 | 10 => text.parse::<i64>().ok()?.checked_mul(1000)?,
            12 | 13 => text.parse::<i64>().ok()?,
            16 | 19 => text.get(..13)?.parse::<i64>().ok()?,
            _ => return None,
        };
        return DateTime::<Utc>::from_timestamp_millis(millis);
    }

    let (date_part, time_part) = match text.find([' ', 'T', 't']) {
        Some(index) => (&text[..index], Some(text[index + 1..].trim())),
        None => (text, None),
    };
    let date_pieces: Vec<&str> = date_part.split(['-', '/', '.']).collect();
    if date_pieces.len() != 3 || date_pieces[0].len() != 4 {
        return None;
    }
    for piece in &date_pieces {
        if piece.is_empty() || !piece.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
    }
    let year: i32 = date_pieces[0].parse().ok()?;
    let month: u32 = date_pieces[1].parse().ok()?;
    let day: u32 = date_pieces[2].parse().ok()?;
    let date = NaiveDate::from_ymd_opt(year, month, day)?;

    let mut is_utc = false;
    let time = match time_part {
        None => NaiveTime::from_hms_opt(0, 0, 0)?,
        Some(candidate) => {
            let mut candidate = candidate;
            if candidate.is_empty() {
                NaiveTime::from_hms_opt(0, 0, 0)?
            } else {
                if candidate.ends_with('Z') || candidate.ends_with('z') {
                    is_utc = true;
                    candidate = &candidate[..candidate.len() - 1];
                }
                let (clock, fraction) = match candidate.find('.') {
                    Some(index) => (&candidate[..index], Some(&candidate[index + 1..])),
                    None => (candidate, None),
                };
                let clock_pieces: Vec<&str> = clock.split(':').collect();
                if clock_pieces.len() != 3 {
                    return None;
                }
                for piece in &clock_pieces {
                    if piece.is_empty() || !piece.bytes().all(|byte| byte.is_ascii_digit()) {
                        return None;
                    }
                }
                let hour: u32 = clock_pieces[0].parse().ok()?;
                let minute: u32 = clock_pieces[1].parse().ok()?;
                let second: u32 = clock_pieces[2].parse().ok()?;
                let mut nanos: u32 = 0;
                if let Some(fraction) = fraction {
                    if fraction.is_empty()
                        || fraction.len() > 9
                        || !fraction.bytes().all(|byte| byte.is_ascii_digit())
                    {
                        return None;
                    }
                    let mut value: u32 = fraction.parse().ok()?;
                    for _ in fraction.len()..9 {
                        value *= 10;
                    }
                    nanos = value;
                }
                NaiveTime::from_hms_nano_opt(hour, minute, second, nanos)?
            }
        }
    };

    let naive = NaiveDateTime::new(date, time);
    if is_utc {
        Some(Utc.from_utc_datetime(&naive))
    } else {
        match Local.from_local_datetime(&naive) {
            chrono::LocalResult::Single(value) => Some(value.with_timezone(&Utc)),
            chrono::LocalResult::Ambiguous(earlier, _) => Some(earlier.with_timezone(&Utc)),
            chrono::LocalResult::None => None,
        }
    }
}

fn timestamp_cards(instant: &DateTime<Utc>, selected_timezones: &[&'static str]) -> Vec<Card> {
    let local_offset = local_offset_secs();
    let label = local_timezone_label();
    let local_text = format_in_offset(instant, local_offset);
    let date_text = local_text.get(..10).unwrap_or(&local_text).to_string();
    let millis = instant.timestamp_millis();

    let mut cards = vec![
        Card::new(label.clone(), local_text),
        Card::new(format!("{label},日期"), date_text),
        Card::new("时间戳(秒)", millis.div_euclid(1000).to_string()),
        Card::new("时间戳(毫秒)", millis.to_string()),
        Card::new(
            "标准时间(UTC)",
            instant.format("%Y-%m-%d %H:%M:%S").to_string(),
        ),
    ];
    for key in selected_timezones {
        if let Some(tz) = find_timezone(key) {
            cards.push(Card::new(
                format!("UTC{} {}", tz.key, tz.name),
                format_in_offset(instant, tz.offset_secs),
            ));
        }
    }
    cards
}

// ---------------------------------------------------------------------------
// Radix helpers
// ---------------------------------------------------------------------------

const MAX_SAFE_INTEGER: u128 = 9_007_199_254_740_991;

fn parse_hex_number(raw: &str) -> Option<u64> {
    let text = raw.trim();
    if text.is_empty() {
        return None;
    }
    let (radix, digits) = if let Some(rest) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        (16u32, rest)
    } else if let Some(rest) = text.strip_prefix("0b").or_else(|| text.strip_prefix("0B")) {
        (2u32, rest)
    } else if let Some(rest) = text.strip_prefix("0o").or_else(|| text.strip_prefix("0O")) {
        (8u32, rest)
    } else {
        (10u32, text)
    };
    if digits.is_empty() {
        return None;
    }
    let mut value: u128 = 0;
    let mut overflowed = false;
    for ch in digits.chars() {
        let digit = ch.to_digit(radix)?;
        if overflowed {
            continue;
        }
        value = value * radix as u128 + digit as u128;
        if value > MAX_SAFE_INTEGER {
            value = MAX_SAFE_INTEGER;
            overflowed = true;
        }
    }
    Some(value as u64)
}

fn to_base32(mut value: u64) -> String {
    const DIGITS: &[u8; 32] = b"0123456789abcdefghijklmnopqrstuv";
    if value == 0 {
        return "0".to_string();
    }
    let mut buffer = Vec::new();
    while value > 0 {
        buffer.push(DIGITS[(value % 32) as usize] as char);
        value /= 32;
    }
    buffer.iter().rev().collect()
}

fn hex_cards(input: &str) -> Option<Vec<Card>> {
    let number = parse_hex_number(input)?;
    Some(vec![
        Card::new("10 进制", number.to_string()),
        Card::new("16 进制", format!("{number:x}")),
        Card::new("8 进制", format!("{number:o}")),
        Card::new("2 进制", format!("{number:b}")),
        Card::new("32 进制", to_base32(number)),
    ])
}

fn html_escape_cards() -> Vec<Card> {
    vec![
        Card::new("双引号 \"", "&quot;"),
        Card::new("与和符 &", "&amp;"),
        Card::new("小于号 <", "&lt;"),
        Card::new("大于号 >", "&gt;"),
        Card::new("不断开空格(non-breaking space)", "&nbsp;"),
    ]
}

/// 结果值用于显示时的文本：超过 [`DISPLAY_LIMIT`] 个字符就截断并追加 `......`。
/// 复制按钮始终使用 [`Card::value`] 里的完整内容。
fn display_value(value: &str) -> Cow<'_, str> {
    if value.chars().count() > DISPLAY_LIMIT {
        let truncated: String = value.chars().take(DISPLAY_LIMIT).collect();
        Cow::Owned(format!("{truncated}......"))
    } else {
        Cow::Borrowed(value)
    }
}

// ---------------------------------------------------------------------------
// Plugin state
// ---------------------------------------------------------------------------

/// 一次点击 / 选择产生的动作；在界面绘制结束后统一应用，避免同一帧前后状态不一致。
enum Action {
    Page(Page),
    Copy { label: String, value: String },
    RegenerateUuid,
    ToggleTimezonePanel,
    ToggleTimezone(&'static str),
}

pub struct CodeHelperPlugin {
    page: Page,
    input: String,
    out_type: OutType,
    hash_order: Vec<&'static str>,
    uuid_value: String,
    show_timezone: bool,
    selected_timezones: Vec<&'static str>,
    notice: Option<String>,
    /// 上一帧看到的 `ctx.query()`。搜索栏里的文本变化时才重新解析；插件自己的输入框
    /// 不会修改搜索栏，所以两者互不覆盖。
    last_query: Option<String>,
}

impl CodeHelperPlugin {
    /// 切换到某个工具页并重置该页的状态（与旧版 `set_page` 行为一致）。
    fn show_page(&mut self, page: Page, algorithm: Option<&'static str>) {
        self.page = page;
        self.out_type = page.default_out_type();
        self.hash_order = hash_order_for(algorithm);
        self.show_timezone = false;
        self.notice = None;
        if page == Page::Timestamp {
            self.input = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        } else {
            self.input.clear();
        }
        if page == Page::Uuid {
            self.uuid_value = Uuid::new_v4().to_string();
        }
    }

    /// 用 `ctx.query()` 预填界面：空参数回到时间戳，旧关键字命令切换工具，其余作为当前工具输入。
    fn apply_query(&mut self, query: &str) {
        match parse_query(query) {
            QueryIntent::Empty => self.show_page(Page::Timestamp, None),
            QueryIntent::Command {
                page,
                algorithm,
                rest,
            } => {
                self.show_page(page, algorithm);
                if page.has_input() {
                    self.input = rest.to_string();
                    if page == Page::Timestamp && self.input.is_empty() {
                        self.input = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
                    }
                }
            }
            QueryIntent::Raw(text) => {
                self.notice = None;
                if self.page.has_input() {
                    self.input = text.to_string();
                }
            }
        }
    }

    fn switch_page(&mut self, page: Page) {
        if self.page != page {
            self.show_page(page, None);
        }
    }

    /// 根据当前页面与输入计算结果卡片或提示（每帧在输入框绘制之后调用）。
    fn compute_outputs(&self) -> (Vec<Card>, Option<String>) {
        let mut outputs = Vec::new();
        let mut hint = None;
        match self.page {
            Page::Timestamp => {
                if self.input.trim().is_empty() {
                    hint = Some(format!("输入日期或时间戳，例如 {}、1704067200", {
                        Local::now().format("%Y-%m-%d %H:%M:%S")
                    }));
                } else if let Some(instant) = parse_time_input(&self.input) {
                    outputs = timestamp_cards(&instant, &self.selected_timezones);
                } else {
                    hint = Some("无法识别的时间格式".into());
                }
            }
            Page::Uuid => {
                outputs = uuid_cards(&self.uuid_value);
            }
            Page::Hash => {
                if self.input.is_empty() {
                    hint = Some("输入明文字符串后自动计算哈希".into());
                } else {
                    outputs = hash_cards(&self.input, &self.hash_order, self.out_type);
                }
            }
            Page::Base64Encode => {
                if self.input.is_empty() {
                    hint = Some("输入字符串后自动进行 Base64 编码".into());
                } else {
                    outputs = vec![Card::new("结果", base64_encode_text(&self.input))];
                }
            }
            Page::Base64Decode => {
                let trimmed = self.input.trim();
                if trimmed.is_empty() {
                    hint = Some("输入 Base64 编码字符串后自动解码".into());
                } else if let Some(decoded) = base64_decode_text(trimmed) {
                    outputs = vec![Card::new("结果", decoded)];
                } else {
                    hint = Some("不是有效的 Base64 字符串".into());
                }
            }
            Page::UrlEncode => {
                if self.input.is_empty() {
                    hint = Some("输入字符串后自动进行 URL 编码".into());
                } else {
                    outputs = vec![Card::new("结果", encode_uri_component(&self.input))];
                }
            }
            Page::UrlDecode => {
                if self.input.is_empty() {
                    hint = Some("输入 URL 编码字符串后自动解码".into());
                } else {
                    match decode_uri_component(&self.input) {
                        Ok(decoded) => outputs = vec![Card::new("结果", decoded)],
                        Err(error) => hint = Some(error),
                    }
                }
            }
            Page::Unicode => {
                if self.input.is_empty() {
                    hint = Some("输入字符串后自动转换 Unicode 编码".into());
                } else {
                    outputs = unicode_cards(&self.input, self.out_type);
                }
            }
            Page::Hex => {
                if self.input.trim().is_empty() {
                    hint = Some("输入数字后自动转换进制（支持 0x、0b、0o 前缀）".into());
                } else if let Some(cards) = hex_cards(&self.input) {
                    outputs = cards;
                } else {
                    hint = Some("无效的数字".into());
                }
            }
            Page::HtmlEscape => {
                outputs = html_escape_cards();
            }
        }
        (outputs, hint)
    }
}

// ---------------------------------------------------------------------------
// Palette: 旧版 GPUI 配色（深色）与语义一致的浅色配色
// ---------------------------------------------------------------------------

/// 旧版 GPUI 的配色是写死的深色主题：`SKY = 0x60A5FA`、`#10131A` 面板底、
/// `#8D96AD` 弱化文字、`#5F6880` 提示文字。深色模式逐项沿用旧版源码 / 旧截图里的颜色；
/// 浅色模式给出一组语义相同、对比度足够的浅色值，保证宿主切到浅色主题后仍然可读。
struct Palette {
    panel: Color,
    divider: Color,
    text: Color,
    muted: Color,
    dim: Color,
    accent: Color,
    success: Color,
    warning: Color,
    /// 选中标签的蓝色 tint chip 底色。
    tab_active_bg: Color,
    tab_hover_bg: Color,
    input_bg: Color,
    input_border: Color,
    card_bg: Color,
    card_border: Color,
    /// 结果卡片里的「复制」按钮：蓝描边 + 淡蓝底 + 蓝字。
    copy_bg: Color,
    copy_border: Color,
    /// 「其他时区」「重新生成」等中性操作按钮。
    control_bg: Color,
    control_border: Color,
    hover_bg: Color,
    /// 小写 / 大写切换按钮。
    out_active_bg: Color,
    out_active_border: Color,
    out_idle_bg: Color,
    out_idle_border: Color,
    out_hover_bg: Color,
    /// 时区列表：悬停行底色、未选中复选框描边、勾选标记颜色。
    tz_hover_bg: Color,
    checkbox_border: Color,
    checkmark: Color,
}

impl Palette {
    fn for_theme(theme: &Theme) -> Self {
        if theme.is_dark() {
            // 深色：逐项对齐旧版 GPUI 的实测颜色（SKY=#60A5FA，底 #10131A）。
            Self {
                panel: Color::hex(0x10131A),
                divider: Color::hex(0x1B1E25),
                text: Color::hex(0xE6EAF2),
                muted: Color::hex(0x8D96AD),
                dim: Color::hex(0x5F6880),
                accent: Color::hex(0x60A5FA),
                success: Color::hex(0x34D399),
                warning: Color::hex(0xFBBF24),
                tab_active_bg: Color::hex(0x1E2D42),
                tab_hover_bg: Color::hex(0x1B1E25),
                input_bg: Color::hex(0x14171F),
                input_border: Color::hex(0x325077),
                card_bg: Color::hex(0x15181E),
                card_border: Color::hex(0x23262B),
                copy_bg: Color::hex(0x1E2939),
                copy_border: Color::hex(0x345279),
                control_bg: Color::hex(0x171A21),
                control_border: Color::hex(0x292C32),
                hover_bg: Color::hex(0x25272E),
                out_active_bg: Color::hex(0x1E2D42),
                out_active_border: Color::hex(0x4574AF),
                out_idle_bg: Color::hex(0x16181F),
                out_idle_border: Color::hex(0x21242A),
                out_hover_bg: Color::hex(0x21242A),
                tz_hover_bg: Color::hex(0x191C23),
                checkbox_border: Color::hex(0x373C46),
                checkmark: Color::hex(0x0B1020),
            }
        } else {
            // 浅色：沿用宿主的蓝色强调色（theme.accent），其余为白底上的高对比度近似。
            let accent = theme.accent;
            Self {
                panel: Color::hex(0xFFFFFF),
                divider: Color::hex(0xE7EAF1),
                text: Color::hex(0x1B2130),
                muted: Color::hex(0x69748F),
                dim: Color::hex(0x8A93AA),
                accent,
                success: Color::hex(0x18A078),
                warning: Color::hex(0xC2720A),
                tab_active_bg: Color::hex(0xE9EDFD),
                tab_hover_bg: Color::hex(0xF0F2F8),
                input_bg: Color::hex(0xFFFFFF),
                input_border: Color::hex(0x9FB0F5),
                card_bg: Color::hex(0xF8F9FC),
                card_border: Color::hex(0xE4E8F0),
                copy_bg: Color::hex(0xEEF2FE),
                copy_border: Color::hex(0xB4C2F7),
                control_bg: Color::hex(0xF5F6FA),
                control_border: Color::hex(0xD8DDE8),
                hover_bg: Color::hex(0xECEEF4),
                out_active_bg: Color::hex(0xE9EDFD),
                out_active_border: Color::hex(0x8EA2F4),
                out_idle_bg: Color::hex(0xF7F8FB),
                out_idle_border: Color::hex(0xDDE1EA),
                out_hover_bg: Color::hex(0xEEF0F5),
                tz_hover_bg: Color::hex(0xF3F5FA),
                checkbox_border: Color::hex(0xC9D0DF),
                checkmark: Color::hex(0xFFFFFF),
            }
        }
    }
}

/// 全透明色：旧版里未选中的标签 / 复选框 / 按钮用的是 `transparent` 底色。
fn clear() -> Color {
    Color::hex(0).alpha(0.0)
}

// ---------------------------------------------------------------------------
// CPUI views（复用旧版 GPUI 的尺寸、圆角、颜色与字重）
// ---------------------------------------------------------------------------

/// 旧版 `tab_button`：26px 高、6px 圆角、左右 8px，选中时是蓝色 tint chip（没有边框），
/// 未选中是灰字、无底无边框；悬停时未选中标签出现淡色底。
fn tab_button(ui: &mut Ui<'_>, label: &'static str, active: bool, pal: &Palette) -> Response {
    let hover_bg = pal.tab_hover_bg;
    let (_, response) = ui
        .container(
            Style::row()
                .h(TAB_HEIGHT)
                .px(TAB_PAD_X)
                .items_center()
                .justify_center()
                .rounded(TAB_RADIUS)
                .bg(if active { pal.tab_active_bg } else { clear() }),
        )
        .hover(move |style| if active { style } else { style.bg(hover_bg) })
        .children_with_response(|ui| {
            ui.text(label)
                .text_size(TAB_FONT)
                .letter_spacing(TAB_TRACKING)
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(if active { pal.accent } else { pal.muted });
        });
    if response.hovered() {
        ui.set_cursor(CursorIcon::Pointer);
    }
    response
}

/// 旧版 `small_button`：26px 高、6px 圆角、1px 边框、左右 10px、11.5px 中等字重，无图标。
/// `accented = true` → 蓝描边 + 淡蓝底 + 蓝字（结果卡片的「复制」）；
/// `accented = false` → 淡白底 + 淡白描边 + 灰字（「其他时区」「重新生成」）。
fn small_button(
    ui: &mut Ui<'_>,
    label: &'static str,
    accented: bool,
    width: f32,
    pal: &Palette,
) -> Response {
    let (bg, border, text) = if accented {
        (pal.copy_bg, pal.copy_border, pal.accent)
    } else {
        (pal.control_bg, pal.control_border, pal.muted)
    };
    let hover_bg = pal.hover_bg;
    let (_, response) = ui
        .container(
            Style::row()
                .h(BUTTON_HEIGHT)
                .w(width)
                .px(BUTTON_PAD_X)
                .rounded(BUTTON_RADIUS)
                .items_center()
                .justify_center()
                .bg(bg)
                .border(1.0, border),
        )
        .hover(move |style| style.bg(hover_bg))
        .active(|style| style.opacity(0.8))
        .children_with_response(|ui| {
            ui.text(label)
                .text_size(BUTTON_FONT)
                .font_weight(FontWeight::MEDIUM)
                .text_color(text);
        });
    if response.hovered() {
        ui.set_cursor(CursorIcon::Pointer);
    }
    response
}

/// 旧版「小写 / 大写」是两个独立的小按钮（28px 高、6px 圆角、1px 边框、左右 10px），
/// 不是 CPUI 的 segmented 分段控件；选中的那个是蓝色 tint + 蓝字。
fn out_type_button(ui: &mut Ui<'_>, label: &'static str, active: bool, pal: &Palette) -> Response {
    let hover_bg = pal.out_hover_bg;
    let (_, response) = ui
        .container(
            Style::row()
                .h(OUT_BUTTON_HEIGHT)
                .w(OUT_BUTTON_WIDTH)
                .px(BUTTON_PAD_X)
                .rounded(BUTTON_RADIUS)
                .items_center()
                .justify_center()
                .bg(if active {
                    pal.out_active_bg
                } else {
                    pal.out_idle_bg
                })
                .border(
                    1.0,
                    if active {
                        pal.out_active_border
                    } else {
                        pal.out_idle_border
                    },
                ),
        )
        .hover(move |style| style.bg(hover_bg))
        .children_with_response(|ui| {
            ui.text(label)
                .text_size(BUTTON_FONT)
                .font_weight(FontWeight::MEDIUM)
                .text_color(if active { pal.accent } else { pal.muted });
        });
    if response.hovered() {
        ui.set_cursor(CursorIcon::Pointer);
    }
    response
}

/// 旧版的大号单行输入框：38px 高、8px 圆角、`#14171F` 底、`#60A5FA66` 细边、左内边距 12px，
/// 13.5px 字号（时间戳 / 哈希 / Base64 / URL / 进制页用等宽字体）。
///
/// 这里使用 CPUI 的 `unframed` `text_input` 提供光标、选区、IME、撤销重做与复制粘贴，
/// 外层容器负责画出旧版的输入框框体；点击框内任意位置（包括上下留白）都会聚焦输入框。
fn input_box(
    ui: &mut Ui<'_>,
    value: &mut String,
    placeholder: &str,
    mono: bool,
    pal: &Palette,
) -> (Response, Response) {
    let focus_border = pal.accent;
    let (input_response, box_response) = ui
        .container(
            Style::row()
                .w_fill()
                .h(INPUT_HEIGHT)
                .px(INPUT_PAD_X)
                .rounded(INPUT_RADIUS)
                .bg(pal.input_bg)
                .border(1.0, pal.input_border)
                .items_center(),
        )
        .hover(move |style| style.border(1.0, focus_border))
        .children_with_response(|ui| {
            let mut input = ui
                .text_input(value)
                .placeholder(placeholder)
                .autofocus()
                .unframed()
                .w_fill();
            if mono {
                input = input.mono();
            }
            input.response()
        });
    if box_response.hovered() {
        ui.set_cursor(CursorIcon::Text);
    }
    if box_response.clicked() {
        ui.focus(&input_response);
    }
    (input_response, box_response)
}

/// 结果卡片：左侧标签、中间等宽结果值（可选中）、右侧蓝描边「复制」按钮。
///
/// 完全按旧版 `card_view`：左右 12px / 上下 10px、8px 圆角、8px 行距、10px 列距，
/// 标签列宽 = 文字自然宽度夹在 96–200px 之间，值用 12.5px 等宽字体，复制按钮 45×26。
/// 返回 `true` 表示这一帧点击了复制。
fn card_view(ui: &mut Ui<'_>, card: &Card, pal: &Palette) -> bool {
    let has_value = !card.value.is_empty();
    let display = display_value(&card.value);
    let mut copy_clicked = false;

    ui.container(
        Style::row()
            .w_fill()
            .px(CARD_PAD_X)
            .py(CARD_PAD_Y)
            .gap(CARD_INNER_GAP)
            .items_start()
            .rounded(CARD_RADIUS)
            .bg(pal.card_bg)
            .border(1.0, pal.card_border),
    )
    .children(|ui| {
        let available = ui.available_width();
        // 旧版标签列：`flex_none().min_w(px(96.)).max_w(px(200.))`，即按文字宽度自适应、
        // 最短 96、最长 200。这样时间戳页第一张卡片的短标签不会像固定 200px 那样把值推远，
        // 「…,日期」这类长标签则正好封顶 200，与旧截图里每张卡片值列的起点一致。
        let label_font = Font::ui(ui.theme().text_size(CARD_LABEL_FONT));
        let label_width = card_label_width(ui.font_system().measure(label_font, &card.label));
        // 给结果值一个确定的宽度，让长串（哈希、Base64 等没有空格的长词）也能在卡片内换行，
        // 不会把右侧「复制」按钮挤出卡片（旧版是 flex_1 + min_w(0)）。
        let value_width = (available - label_width - CARD_INNER_GAP * 2.0 - COPY_BUTTON_WIDTH).max(96.0);

        ui.container(
            Style::column()
                .w(label_width)
                .pt(CARD_LABEL_PAD_TOP)
                .items_start(),
        )
            .children(|ui| {
                ui.text(&card.label)
                    .text_size(CARD_LABEL_FONT)
                    .text_color(pal.muted);
            });
        if has_value {
            ui.container(
                Style::column()
                    .w(value_width)
                    .pt(CARD_VALUE_PAD_TOP)
                    .items_start(),
            )
            .children(|ui| {
                ui.text(display.as_ref())
                    .mono()
                    .text_size(CARD_VALUE_FONT)
                    .letter_spacing(CARD_VALUE_TRACKING)
                    .text_color(pal.text)
                    .w(value_width)
                    .selectable();
            });
            if small_button(ui, "复制", true, COPY_BUTTON_WIDTH, pal).clicked() {
                copy_clicked = true;
            }
        } else {
            ui.container(
                Style::column()
                    .w(value_width)
                    .pt(CARD_VALUE_PAD_TOP)
                    .items_start(),
            )
            .children(|ui| {
                ui.text("—")
                    .mono()
                    .text_size(CARD_VALUE_FONT)
                    .text_color(pal.dim)
                    .w(value_width);
            });
        }
    });

    copy_clicked
}

/// 旧版标签列宽：文字自然宽度（向上取整）按 CPUI 的字体度量差补偿后，夹在 96–200px。
/// 抽成纯函数，便于单测检查旧截图里 173 / 200 / 96 三个典型列宽。
fn card_label_width(measured: f32) -> f32 {
    (measured.ceil() * CARD_LABEL_SCALE)
        .ceil()
        .clamp(CARD_LABEL_MIN, CARD_LABEL_MAX)
}

/// 时区勾选行：与旧版一致，整行 32px 高、左右 8px、6px 圆角，整行可点击；
/// 15px 方框 + 10px 间距，选中时方框为强调色并显示深色 ✓，文字变为正文色。
fn timezone_row(
    ui: &mut Ui<'_>,
    timezone: &'static TimeZoneInfo,
    selected: bool,
    pal: &Palette,
) -> bool {
    let hover_bg = pal.tz_hover_bg;
    let (_, response) = ui
        .container(
            Style::row()
                .w_fill()
                .h(32.0)
                .px(8.0)
                .gap(10.0)
                .items_center()
                .rounded(6.0),
        )
        .hover(move |style| style.bg(hover_bg))
        .children_with_response(|ui| {
            ui.container(
                Style::row()
                    .size(15.0, 15.0)
                    .items_center()
                    .justify_center()
                    .rounded(4.0)
                    .border(1.0, if selected { pal.accent } else { pal.checkbox_border })
                    .bg(if selected { pal.accent } else { clear() }),
            )
            .children(|ui| {
                if selected {
                    ui.text("✓")
                        .text_size(10.0)
                        .font_weight(FontWeight::BOLD)
                        .text_color(pal.checkmark);
                }
            });
            ui.text(format!("UTC{} {}", timezone.key, timezone.name))
                .text_size(12.5)
                .text_color(if selected { pal.text } else { pal.muted });
        });
    if response.hovered() {
        ui.set_cursor(CursorIcon::Pointer);
    }
    response.clicked()
}

impl Plugin for CodeHelperPlugin {
    const ID: &'static str = "kite.codehelper";
    const NAME: &'static str = "编码小助手";
    /// ABI v1 一个 DLL 只有一个唤起关键字；沿用旧版第一个命令 `timestamp`。
    /// 其余工具通过插件内标签栏或 `timestamp <旧关键字> <参数>` 命令形式使用。
    const KEYWORD: &'static str = "timestamp";
    const DESCRIPTION: &'static str = "时间戳、UUID、哈希、Base64、URL、Unicode、进制转换与 HTML 转义";
    const VERSION: &'static str = "0.2.2";

    const AUTHOR: &'static str = "Kite";
    const ICON: &'static str = "Clock";
    const ACCENT: u32 = 0x60A5FA;
    const HOMEPAGE: &'static str = "https://github.com/kite-official/kite-ext-codehelper";
    fn new(_host: &HostApi) -> Self {
        Self {
            page: Page::Timestamp,
            input: String::new(),
            out_type: OutType::Lower,
            hash_order: hash_order_for(None),
            uuid_value: Uuid::new_v4().to_string(),
            show_timezone: false,
            selected_timezones: Vec::new(),
            notice: None,
            last_query: None,
        }
    }

    fn ui(&mut self, ui: &mut Ui<'_>, ctx: &mut PluginCtx<'_>) {
        // 搜索栏（ctx.query()）变化时重新预填；之后在插件输入框里的编辑不会被覆盖。
        let query = ctx.query();
        if self.last_query.as_deref() != Some(query) {
            self.last_query = Some(query.to_owned());
            self.apply_query(query);
        }

        let theme = ui.theme();
        let pal = Palette::for_theme(&theme);
        let page = self.page;
        let mut action: Option<Action> = None;

        // 宿主把插件内容放进一个带 12px 内边距的圆角面板；旧版 GPUI 的根节点则铺满整个面板
        // （#10131A 通栏底、标签栏底部分隔线通栏）。用 -12px 外边距 + w_fill/h_fill 把根节点
        // 拉回面板内沿，恢复旧版的通栏布局；宿主面板的 1px 边框与 8px 圆角仍由宿主绘制。
        ui.container(
            Style::column()
                .w_fill()
                .h_fill()
                .m(-HOST_PANEL_PAD)
                .rounded(8.0)
                .bg(pal.panel),
        )
        .children(|ui| {
            // ---- 顶部标签栏：10 个工具（旧版 38px 高的通栏 tabs strip + 底部分隔线）----
            ui.container(
                Style::row()
                    .w_fill()
                    .h(TAB_STRIP_HEIGHT)
                    .px(TAB_STRIP_PAD_X)
                    .gap(TAB_GAP)
                    .items_center(),
            )
            .children(|ui| {
                for item in Page::ALL {
                    let active = item == page;
                    if tab_button(ui, item.title(), active, &pal).clicked() && !active {
                        action = Some(Action::Page(item));
                    }
                }
            });
            ui.container(Style::row().w_fill().h(1.0).bg(pal.divider))
                .children(|_| {});

            // ---- 输入框与工具条（旧版 52px 高的一行）--------------------------------
            ui.container(
                Style::row()
                    .w_fill()
                    .h(ROW_HEIGHT)
                    .px(ROW_PAD_X)
                    .gap(ROW_GAP)
                    .items_center(),
            )
            .children(|ui| {
                if page.has_input() {
                    let (input_response, box_response) =
                        input_box(ui, &mut self.input, page.placeholder(), page.is_mono(), &pal);
                    if input_response.changed() {
                        self.notice = None;
                    }
                    if box_response.clicked() {
                        ui.focus(&input_response);
                    }
                    match page {
                        Page::Hash | Page::Unicode => {
                            if out_type_button(
                                ui,
                                "小写",
                                self.out_type == OutType::Lower,
                                &pal,
                            )
                            .clicked()
                            {
                                self.out_type = OutType::Lower;
                                self.notice = None;
                            }
                            if out_type_button(
                                ui,
                                "大写",
                                self.out_type == OutType::Upper,
                                &pal,
                            )
                            .clicked()
                            {
                                self.out_type = OutType::Upper;
                                self.notice = None;
                            }
                        }
                        Page::Timestamp => {
                            let label = if self.show_timezone {
                                "返回结果"
                            } else {
                                "其他时区"
                            };
                            if small_button(ui, label, false, ACTION_BUTTON_WIDTH, &pal).clicked()
                            {
                                action = Some(Action::ToggleTimezonePanel);
                            }
                        }
                        _ => {}
                    }
                } else if page == Page::Uuid {
                    ui.text("随机唯一值（UUID v4）")
                        .text_size(12.5)
                        .text_color(pal.muted);
                    ui.spacer();
                    if small_button(ui, "重新生成", false, ACTION_BUTTON_WIDTH, &pal).clicked() {
                        action = Some(Action::RegenerateUuid);
                    }
                } else {
                    ui.text("HTML 转义字符对照表")
                        .text_size(12.5)
                        .text_color(pal.muted);
                }
            });

            // ---- 结果（在输入框绘制之后计算，输入当帧即时生效）-------------------
            let (outputs, hint) = self.compute_outputs();
            let truncated = outputs
                .iter()
                .any(|card| card.value.chars().count() > DISPLAY_LIMIT);

            ui.container(
                Style::column()
                    .w_fill()
                    .h_fill()
                    .px(BODY_PAD_X)
                    .pb(2.0),
            )
            .children(|ui| {
                if page == Page::Timestamp && self.show_timezone {
                    ui.scroll()
                        .w_fill()
                        .h_fill()
                        .gap(2.0)
                        .pb(6.0)
                        .children(|ui| {
                            ui.container(Style::column().w_fill().px(8.0).pb(6.0))
                                .children(|ui| {
                                    ui.text("其他时区（勾选后在结果中显示对应时间）")
                                        .text_size(11.5)
                                        .text_color(pal.dim);
                                });
                            for timezone in TIMEZONES.iter() {
                                let selected = self.selected_timezones.contains(&timezone.key);
                                if timezone_row(ui, timezone, selected, &pal) {
                                    action = Some(Action::ToggleTimezone(timezone.key));
                                }
                            }
                        });
                } else if outputs.is_empty() {
                    ui.container(
                        Style::column()
                            .w_fill()
                            .h_fill()
                            .items_center()
                            .justify_center()
                            .px(16.0),
                    )
                    .children(|ui| {
                        // 旧版空状态提示用更暗的三级文字（text_dim）。
                        ui.text(hint.unwrap_or_default())
                            .text_size(12.5)
                            .text_color(pal.dim)
                            .text_align(cpui::Align::Center);
                    });
                } else {
                    // 不调用 scrollbar_gutter：旧版滚动条不占结果列宽，卡片通栏到结果区右缘。
                    ui.scroll()
                        .w_fill()
                        .h_fill()
                        .gap(CARD_SPACING)
                        .pb(6.0)
                        .children(|ui| {
                            for card in &outputs {
                                if card_view(ui, card, &pal) {
                                    action = Some(Action::Copy {
                                        label: card.label.clone(),
                                        value: card.value.clone(),
                                    });
                                }
                            }
                        });
                }
            });

            // ---- 底部状态：复制反馈 / 截断提示 / 默认说明（旧版 26px 高、18px 左缩进）--
            ui.container(
                Style::row()
                    .w_fill()
                    .h(FOOTER_HEIGHT)
                    .px(FOOTER_PAD_X)
                    .pb(4.0)
                    .items_center(),
            )
            .children(|ui| {
                if let Some(notice) = &self.notice {
                    ui.text(format!("✓ {notice}"))
                        .text_size(FOOTER_FONT)
                        .text_color(pal.success);
                } else if truncated {
                    ui.text(format!(
                        "结果超过 {DISPLAY_LIMIT} 字符，已截断显示；点击「复制」仍得到完整内容"
                    ))
                    .text_size(FOOTER_FONT)
                    .text_color(pal.warning);
                } else {
                    // 与旧版一致：说明文字为三级灰，按钮名用弯引号 “复制” 包裹。
                    ui.text("内容实时转换 · 点击结果右侧“复制”按钮复制")
                        .text_size(FOOTER_FONT)
                        .text_color(pal.dim);
                }
            });
        });

        // ---- 应用本帧的点击动作（下一帧重绘时生效）---------------------------
        if let Some(action) = action {
            match action {
                Action::Page(page) => self.switch_page(page),
                Action::Copy { label, value } => {
                    if !value.is_empty() {
                        // 完整内容进入系统剪贴板；宿主会弹出「已复制到剪贴板」提示。
                        ctx.copy_text(&value);
                        self.notice = Some(format!("已复制「{label}」"));
                    }
                }
                Action::RegenerateUuid => {
                    self.uuid_value = Uuid::new_v4().to_string();
                    self.notice = None;
                }
                Action::ToggleTimezonePanel => {
                    self.show_timezone = !self.show_timezone;
                    self.notice = None;
                }
                Action::ToggleTimezone(key) => {
                    if let Some(position) = self.selected_timezones.iter().position(|item| *item == key)
                    {
                        self.selected_timezones.remove(position);
                    } else {
                        self.selected_timezones.push(key);
                    }
                    self.notice = None;
                }
            }
        }
    }
}

export_plugin!(CodeHelperPlugin);

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn test_host() -> HostApi {
        HostApi {
            abi_version: kite_sdk::ABI_VERSION,
            cpui_version: kite_sdk::FfiStr::empty(),
            host: std::ptr::null_mut(),
            copy_text: None,
            open_url: None,
            notify: None,
            set_query: None,
            close: None,
            hide: None,
        }
    }

    fn test_plugin() -> CodeHelperPlugin {
        CodeHelperPlugin::new(&test_host())
    }

    #[test]
    fn hashes_match_known_vectors() {
        assert_eq!(compute_hash("md5", b"hello"), "5d41402abc4b2a76b9719d911017c592");
        assert_eq!(compute_hash("sha1", b"hello"), "aaf4c61ddcc5e8a2dabede0f3b482cd9aea9434d");
        assert_eq!(
            compute_hash("sha224", b"hello"),
            "ea09ae9cc6768c50fcee903ed054556e5bfc8347907f12598aa24193"
        );
        assert_eq!(
            compute_hash("sha256", b"hello"),
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
        assert_eq!(
            compute_hash("sha384", b"hello"),
            "59e1748777448c69de6b800d7a33bbfb9ff1b463e44354c3553bcdb9c666fa90125a3c79f90397bdf5f6a13de828684f"
        );
        assert_eq!(
            compute_hash("sha512", b"hello"),
            "9b71d224bd62f3785d96d46ad3ea3d73319bfbc2890caadae2dff72519673ca72323c3d99ba5c11d7c7acc6e14b8c5da0c4663475c2e5c3adef46f73bcdec043"
        );
        let order = hash_order_for(Some("sha256"));
        assert_eq!(order[0], "sha256");
        let cards = hash_cards("hello", &order, OutType::Upper);
        assert_eq!(cards[0].label, "SHA256");
        assert_eq!(cards[0].value, compute_hash("sha256", b"hello").to_uppercase());
        assert_eq!(cards.len(), 6);
    }

    #[test]
    fn uuid_formats() {
        let uuid = Uuid::new_v4().to_string();
        let cards = uuid_cards(&uuid);
        assert_eq!(cards.len(), 4);
        assert_eq!(cards[0].value, uuid);
        assert_eq!(cards[1].value, uuid.to_uppercase());
        assert_eq!(cards[2].value, uuid.replace('-', ""));
        assert_eq!(cards[3].value, uuid.replace('-', "").to_uppercase());
        assert_eq!(cards[2].value.len(), 32);
    }

    #[test]
    fn base64_roundtrip_and_lenient_decode() {
        let encoded = base64_encode_text("hello 世界");
        assert_eq!(encoded, "aGVsbG8g5LiW55WM");
        assert_eq!(base64_decode_text(&encoded).unwrap(), "hello 世界");
        assert_eq!(base64_decode_text("aGVsbG8").unwrap(), "hello");
        assert_eq!(base64_decode_text("aGVs\nbG8=\n").unwrap(), "hello");
        assert_eq!(
            base64_decode_text("data:text/plain;base64,aGVsbG8=").unwrap(),
            "hello"
        );
        assert!(base64_decode_text("hello world").is_none());
        assert!(base64_decode_text("a").is_none());
        let url_safe = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode("??>>");
        assert_eq!(base64_decode_text(&url_safe).unwrap(), "??>>");
    }

    #[test]
    fn url_encode_decode_matches_js() {
        assert_eq!(
            encode_uri_component("a b+c/d?e=f&g=你好"),
            "a%20b%2Bc%2Fd%3Fe%3Df%26g%3D%E4%BD%A0%E5%A5%BD"
        );
        assert_eq!(encode_uri_component("-_.!~*'()"), "-_.!~*'()");
        assert_eq!(
            decode_uri_component("a%20b%2Bc%2Fd%3Fe%3Df%26g%3D%E4%BD%A0%E5%A5%BD").unwrap(),
            "a b+c/d?e=f&g=你好"
        );
        assert_eq!(decode_uri_component("a+b").unwrap(), "a+b");
        assert!(decode_uri_component("%ZZ").is_err());
        assert!(decode_uri_component("%2").is_err());
    }

    #[test]
    fn unicode_cards_and_input_decoding() {
        let cards = unicode_cards("A你", OutType::Upper);
        assert_eq!(cards[0].label, "码位");
        assert_eq!(cards[0].value, "U+41U+4F60");
        assert_eq!(cards[1].value, "\\x41\\xE4\\xBD\\xA0");
        assert_eq!(cards[2].value, "\\u0041\\u4F60");
        assert_eq!(cards[3].value, "\\u{41}\\u{4F60}");
        assert_eq!(cards[4].value, "&#65;&#20320;");
        assert_eq!(cards[5].value, "&#x41;&#x4F60;");

        let lower = unicode_cards("A", OutType::Lower);
        assert_eq!(lower[0].value, "U+41");
        assert_eq!(lower[1].value, "\\x41");
        assert_eq!(lower[5].value, "&#x41;");

        let emoji = unicode_cards("😀", OutType::Upper);
        assert_eq!(emoji[0].value, "U+1F600");
        assert_eq!(emoji[2].value, "\\uD83D\\uDE00");
        assert_eq!(emoji[3].value, "\\u{1F600}");

        assert_eq!(decode_unicode_input(r"\u4F60\u597D"), "你好");
        assert_eq!(decode_unicode_input(r"\u{4F60}\u{597D}"), "你好");
        assert_eq!(decode_unicode_input(r"\uD83D\uDE00"), "😀");
        assert_eq!(decode_unicode_input(r"\xE4\xBD\xA0"), "你");
        assert_eq!(decode_unicode_input("U+4F60U+597D"), "你好");
        assert_eq!(decode_unicode_input("&#20320;&#22909;"), "你好");
        assert_eq!(decode_unicode_input("&#x4F60;&#x597D;"), "你好");
        assert_eq!(decode_unicode_input("plain"), "plain");
        assert_eq!(unicode_cards(r"\u4F60", OutType::Upper)[0].value, "U+4F60");
    }

    #[test]
    fn timestamp_parsing_and_cards() {
        let instant = parse_time_input("1700000000").unwrap();
        assert_eq!(instant.timestamp(), 1_700_000_000);
        assert_eq!(instant.format("%Y-%m-%d %H:%M:%S").to_string(), "2023-11-14 22:13:20");
        assert_eq!(
            parse_time_input("1700000000000").unwrap().timestamp_millis(),
            1_700_000_000_000
        );
        assert_eq!(
            parse_time_input("1700000000000000").unwrap().timestamp_millis(),
            1_700_000_000_000
        );
        assert!(parse_time_input("12345678901").is_none());
        assert_eq!(
            parse_time_input("2023-11-14T22:13:20Z")
                .unwrap()
                .format("%Y-%m-%d %H:%M:%S")
                .to_string(),
            "2023-11-14 22:13:20"
        );
        assert!(parse_time_input("2023-11-14 22:13:20").is_some());
        assert!(parse_time_input("2023/11/14 22:13:20.500").is_some());
        assert!(parse_time_input("2024-02-29").is_some());
        assert!(parse_time_input("2023-02-29").is_none());
        assert!(parse_time_input("2023-13-01").is_none());
        assert!(parse_time_input("abc").is_none());

        let cards = timestamp_cards(&instant, &["+8", "+9"]);
        assert_eq!(cards.len(), 7);
        assert_eq!(cards[2].label, "时间戳(秒)");
        assert_eq!(cards[2].value, "1700000000");
        assert_eq!(cards[3].value, "1700000000000");
        assert_eq!(cards[4].label, "标准时间(UTC)");
        assert_eq!(cards[4].value, "2023-11-14 22:13:20");
        assert_eq!(cards[5].label, "UTC+8 中国标准时间");
        assert_eq!(cards[5].value, "2023-11-15 06:13:20");
        assert_eq!(cards[6].label, "UTC+9 日本标准时间");
        assert_eq!(cards[6].value, "2023-11-15 07:13:20");
        assert!(cards[1].label.ends_with(",日期"));
        assert_eq!(cards[1].value.len(), 10);
    }

    #[test]
    fn timezone_keys() {
        assert_eq!(tz_key_for_offset(8 * 3600), "+8");
        assert_eq!(tz_key_for_offset(5 * 3600 + 1800), "+5:30");
        assert_eq!(tz_key_for_offset(-(3 * 3600 + 1800)), "-3:30");
        assert!(find_timezone("+8").is_some());
        assert_eq!(find_timezone("-2").unwrap().name, "巴西时间");
        assert_eq!(TIMEZONES.len(), 34);
    }

    #[test]
    fn radix_conversion() {
        let cards = hex_cards("255").unwrap();
        assert_eq!(cards[0], Card::new("10 进制", "255"));
        assert_eq!(cards[1], Card::new("16 进制", "ff"));
        assert_eq!(cards[2], Card::new("8 进制", "377"));
        assert_eq!(cards[3], Card::new("2 进制", "11111111"));
        assert_eq!(cards[4], Card::new("32 进制", "7v"));
        assert_eq!(hex_cards("0xFF").unwrap()[0].value, "255");
        assert_eq!(hex_cards("0b1010").unwrap()[0].value, "10");
        assert_eq!(hex_cards("0o17").unwrap()[0].value, "15");
        assert_eq!(hex_cards("0").unwrap()[0].value, "0");
        assert!(hex_cards("xyz").is_none());
        assert!(hex_cards("12a").is_none());
        let clamped = hex_cards("9007199254740992").unwrap();
        assert_eq!(clamped[0].value, "9007199254740991");
        assert_eq!(to_base32(0), "0");
        assert_eq!(to_base32(35), "13");
    }

    #[test]
    fn html_escape_table() {
        let cards = html_escape_cards();
        assert_eq!(cards.len(), 5);
        assert_eq!(cards[0], Card::new("双引号 \"", "&quot;"));
        assert_eq!(cards[1], Card::new("与和符 &", "&amp;"));
        assert_eq!(cards[2], Card::new("小于号 <", "&lt;"));
        assert_eq!(cards[3], Card::new("大于号 >", "&gt;"));
        assert_eq!(cards[4].value, "&nbsp;");
    }

    #[test]
    fn command_routing() {
        assert_eq!(Page::from_command("timestamp"), Some((Page::Timestamp, None)));
        assert_eq!(Page::from_command("date"), Some((Page::Timestamp, None)));
        assert_eq!(Page::from_command("uuid"), Some((Page::Uuid, None)));
        assert_eq!(Page::from_command("md5"), Some((Page::Hash, Some("md5"))));
        assert_eq!(Page::from_command("SHA256"), Some((Page::Hash, Some("sha256"))));
        assert_eq!(Page::from_command("hash"), Some((Page::Hash, None)));
        assert_eq!(Page::from_command("base64encode"), Some((Page::Base64Encode, None)));
        assert_eq!(Page::from_command("base64decode"), Some((Page::Base64Decode, None)));
        assert_eq!(Page::from_command("urlencode"), Some((Page::UrlEncode, None)));
        assert_eq!(Page::from_command("urldecode"), Some((Page::UrlDecode, None)));
        assert_eq!(Page::from_command("url解码转换"), Some((Page::UrlDecode, None)));
        assert_eq!(Page::from_command("unicode"), Some((Page::Unicode, None)));
        assert_eq!(Page::from_command("hex"), Some((Page::Hex, None)));
        assert_eq!(Page::from_command("htmlescape"), Some((Page::HtmlEscape, None)));
        // ABI v1 下这些旧关键字不再直接唤起插件；不认识的词按当前工具的原始输入处理。
        assert_eq!(Page::from_command("编码小助手"), None);
        assert_eq!(Page::from_command("hello"), None);
    }

    #[test]
    fn query_parsing_supports_old_keyword_commands() {
        assert_eq!(parse_query(""), QueryIntent::Empty);
        assert_eq!(parse_query("   "), QueryIntent::Empty);
        assert_eq!(
            parse_query("md5 hello"),
            QueryIntent::Command {
                page: Page::Hash,
                algorithm: Some("md5"),
                rest: "hello"
            }
        );
        assert_eq!(
            parse_query("MD5   hello world "),
            QueryIntent::Command {
                page: Page::Hash,
                algorithm: Some("md5"),
                rest: "hello world"
            }
        );
        assert_eq!(
            parse_query("sha256"),
            QueryIntent::Command {
                page: Page::Hash,
                algorithm: Some("sha256"),
                rest: ""
            }
        );
        assert_eq!(
            parse_query("base64decode SGVsbG8="),
            QueryIntent::Command {
                page: Page::Base64Decode,
                algorithm: None,
                rest: "SGVsbG8="
            }
        );
        assert_eq!(
            parse_query("timestamp 1700000000"),
            QueryIntent::Command {
                page: Page::Timestamp,
                algorithm: None,
                rest: "1700000000"
            }
        );
        assert_eq!(parse_query("hello world"), QueryIntent::Raw("hello world"));
        assert_eq!(parse_query("1700000000"), QueryIntent::Raw("1700000000"));
    }

    #[test]
    fn query_prefill_drives_plugin_state() {
        // 旧关键字形式：切换到对应工具并带入剩余参数。
        let mut plugin = test_plugin();
        plugin.apply_query("md5 hello");
        assert_eq!(plugin.page, Page::Hash);
        assert_eq!(plugin.hash_order[0], "md5");
        assert_eq!(plugin.input, "hello");
        let (cards, hint) = plugin.compute_outputs();
        assert!(hint.is_none());
        assert_eq!(cards.len(), 6);
        assert_eq!(cards[0].label, "MD5");
        assert_eq!(cards[0].value, "5d41402abc4b2a76b9719d911017c592");

        let mut plugin = test_plugin();
        plugin.apply_query("base64decode SGVsbG8=");
        assert_eq!(plugin.page, Page::Base64Decode);
        assert_eq!(plugin.input, "SGVsbG8=");
        assert_eq!(plugin.compute_outputs().0[0].value, "Hello");

        // 空参数：时间戳页填入当前时间，可直接得到结果。
        let mut plugin = test_plugin();
        plugin.apply_query("");
        assert_eq!(plugin.page, Page::Timestamp);
        assert!(parse_time_input(&plugin.input).is_some());
        assert_eq!(plugin.compute_outputs().0.len(), 5);

        // 裸参数：初始页是时间戳，整段文本就是输入。
        let mut plugin = test_plugin();
        plugin.apply_query("1700000000");
        assert_eq!(plugin.page, Page::Timestamp);
        assert_eq!(plugin.input, "1700000000");
        assert_eq!(plugin.compute_outputs().0[2].value, "1700000000");

        // 先在插件内切到 URL 编码，再从搜索栏输入裸参数：保持在当前工具。
        let mut plugin = test_plugin();
        plugin.switch_page(Page::UrlEncode);
        plugin.apply_query("a b");
        assert_eq!(plugin.page, Page::UrlEncode);
        assert_eq!(plugin.input, "a b");
        assert_eq!(plugin.compute_outputs().0[0].value, "a%20b");

        // 标签切换会重置输入；UUID 页每次进入都会换一个新的 v4。
        let mut plugin = test_plugin();
        plugin.switch_page(Page::Uuid);
        let first = plugin.uuid_value.clone();
        assert_eq!(plugin.page, Page::Uuid);
        assert_eq!(plugin.uuid_value.len(), 36);
        plugin.switch_page(Page::Uuid);
        assert_eq!(plugin.uuid_value, first);
        plugin.switch_page(Page::Hash);
        assert!(plugin.input.is_empty());
        assert_eq!(plugin.hash_order[0], "md5");
        plugin.switch_page(Page::Uuid);
        assert_ne!(plugin.uuid_value, first);
    }

    #[test]
    fn long_values_are_truncated_for_display_only() {
        let exact = "a".repeat(DISPLAY_LIMIT);
        assert_eq!(display_value(&exact).as_ref(), exact.as_str());

        let long = "a".repeat(DISPLAY_LIMIT + 1);
        let shown = display_value(&long);
        assert_eq!(shown.chars().count(), DISPLAY_LIMIT + 6);
        assert!(shown.ends_with("......"));
        // 卡片保存的仍是完整结果，复制按钮使用完整内容。
        let card = Card::new("结果", long.clone());
        assert_eq!(card.value, long);

        // 按字符而不是字节截断，多字节字符不会被截坏。
        let wide = "你".repeat(DISPLAY_LIMIT + 1);
        let shown = display_value(&wide);
        assert_eq!(shown.chars().count(), DISPLAY_LIMIT + 6);
        assert!(shown.starts_with("你"));
    }

    #[test]
    fn dark_palette_keeps_old_gpui_tokens() {
        // 深色模式逐项沿用旧版 GPUI 源码 / 旧截图里的颜色（SKY=#60A5FA，底 #10131A）。
        let pal = Palette::for_theme(&Theme::dark());
        assert_eq!(pal.panel, Color::hex(0x10131A));
        assert_eq!(pal.accent, Color::hex(0x60A5FA));
        assert_eq!(pal.text, Color::hex(0xE6EAF2));
        assert_eq!(pal.muted, Color::hex(0x8D96AD));
        assert_eq!(pal.dim, Color::hex(0x5F6880));
        assert_eq!(pal.card_bg, Color::hex(0x15181E));
        assert_eq!(pal.card_border, Color::hex(0x23262B));
        assert_eq!(pal.tab_active_bg, Color::hex(0x1E2D42));
        assert_eq!(pal.input_bg, Color::hex(0x14171F));
        assert_eq!(pal.input_border, Color::hex(0x325077));
        // 「复制」按钮：蓝描边 + 淡蓝底 + 蓝字；旧的未选中标签 / 复选框是透明的。
        assert_eq!(pal.copy_bg, Color::hex(0x1E2939));
        assert_eq!(pal.copy_border, Color::hex(0x345279));
        assert_eq!(clear().a, 0.0);

        // 浅色模式沿用宿主强调色，其余语义色与深色不同，保证白底上可读。
        let light_theme = Theme::light();
        let light = Palette::for_theme(&light_theme);
        assert_eq!(light.accent, light_theme.accent);
        assert_ne!(light.panel, pal.panel);
        assert_ne!(light.card_bg, pal.card_bg);
        assert_ne!(light.text, pal.text);
        assert_ne!(light.copy_bg, pal.copy_bg);
    }

    #[test]
    fn label_column_matches_old_min_and_max() {
        // 旧截图里时间戳第一张卡片的标签列是 173px（自然宽度），第二张「…,日期」封顶 200px，
        // 短标签「时间戳(秒)」取下限 96px；值列据此定位在 x=223 / 250 / 146。
        assert_eq!(card_label_width(166.6), 173.0);
        assert_eq!(card_label_width(193.0), 200.0);
        assert_eq!(card_label_width(55.0), 96.0);
        assert_eq!(card_label_width(300.0), 200.0);
    }
}
