//! Kite 扩展：编码小助手（复刻 uTools 编码小助手 v2.1.1）。
//!
//! 包含以下页面（通过启动器关键字直接打开，也可在扩展顶部标签间切换）：
//! * 时间戳：任意时间格式 / 时间戳（秒、毫秒）互转，支持本地时区、UTC 与多时区对照；
//! * UUID：随机唯一值（UUID v4）的小写/大写/去横线格式，支持重新生成；
//! * 哈希：MD5、SHA1、SHA224、SHA256、SHA384、SHA512，支持大小写切换；
//! * Base64 编码 / 解码；
//! * URL 编码 / 解码（与 JS `encodeURIComponent` / `decodeURIComponent` 一致）；
//! * Unicode：码位、UTF-8、UTF-16、`\u{}`、HTML 实体（10/16 进制）互转；
//! * 进制转换：2 / 8 / 10 / 16 / 32 进制（支持 `0x`、`0b`、`0o` 前缀）；
//! * HTML 转义字符对照。
//!
//! 键盘/文本输入由启动器通过可选的 `kite_extension_input_v1` 导出转发进来，
//! 这样扩展可以在不升级 ABI 的情况下接收完整的编辑事件。

use base64::Engine as _;
use chrono::{DateTime, FixedOffset, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use kite_sdk::gpui::{
    App, Bounds, ClickEvent, Element, ElementId, Entity, FontWeight, GlobalElementId,
    InspectorElementId, LayoutId, Pixels, Rgba, SharedString, Style, Window, div, prelude::*,
    px, rgb, rgba,
};
use kite_sdk::{Extension, ExtensionHost, export_extension};
use md5::Digest as _;
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Input event tags (must match kite-launcher's `input_element` constants)
// ---------------------------------------------------------------------------

const INPUT_TEXT: u32 = 0;
const INPUT_BACKSPACE: u32 = 1;
const INPUT_DELETE: u32 = 2;
const INPUT_LEFT: u32 = 3;
const INPUT_RIGHT: u32 = 4;
const INPUT_SELECT_LEFT: u32 = 5;
const INPUT_SELECT_RIGHT: u32 = 6;
const INPUT_UP: u32 = 7;
const INPUT_DOWN: u32 = 8;
const INPUT_HOME: u32 = 9;
const INPUT_END: u32 = 10;
const INPUT_SELECT_ALL: u32 = 11;
const INPUT_PASTE: u32 = 12;
const INPUT_COPY: u32 = 13;
const INPUT_CUT: u32 = 14;
const INPUT_ENTER: u32 = 15;

// ---------------------------------------------------------------------------
// Palette
// ---------------------------------------------------------------------------

const SKY: u32 = 0x60A5FA;

fn text_primary() -> Rgba {
    rgb(0xE6EAF2)
}
fn text_muted() -> Rgba {
    rgb(0x8D96AD)
}
fn text_dim() -> Rgba {
    rgb(0x5F6880)
}
fn white(alpha: u8) -> Rgba {
    rgba((0xFFFFFF << 8) | alpha as u32)
}
fn accent() -> Rgba {
    rgb(SKY)
}
fn success() -> Rgba {
    rgb(0x34D399)
}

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

    fn id(self) -> &'static str {
        match self {
            Page::Timestamp => "timestamp",
            Page::Uuid => "uuid",
            Page::Hash => "hash",
            Page::Base64Encode => "base64encode",
            Page::Base64Decode => "base64decode",
            Page::UrlEncode => "urlencode",
            Page::UrlDecode => "urldecode",
            Page::Unicode => "unicode",
            Page::Hex => "hex",
            Page::HtmlEscape => "htmlescape",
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

    /// Map a launcher keyword to the initial page and (for hash commands) the
    /// algorithm that should be listed first.
    fn from_keyword(keyword: &str) -> (Page, Option<&'static str>) {
        let key = keyword.trim().to_lowercase();
        match key.as_str() {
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
            "urldecode" | "url解码" | "urldecode解码" => (Page::UrlDecode, None),
            "unicode" | "万国码" | "unicode编码" | "unicode转换" | "unicode编码转换"
            | "unicode编解码" => (Page::Unicode, None),
            "hex" | "进制转换" | "十六进制" | "二进制转换" | "hex转换" | "hexconvert" => {
                (Page::Hex, None)
            }
            "htmlescape" | "html转义" | "html转义字符" | "html实体" => (Page::HtmlEscape, None),
            _ => (Page::Timestamp, None),
        }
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

fn normalize_single_line(text: &str) -> String {
    text.chars()
        .map(|ch| match ch {
            '\r' | '\n' | '\t' => ' ',
            other => other,
        })
        .collect()
}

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

// ---------------------------------------------------------------------------
// Cursor helpers
// ---------------------------------------------------------------------------

fn prev_boundary(text: &str, index: usize) -> usize {
    let mut cursor = index.min(text.len());
    if cursor == 0 {
        return 0;
    }
    cursor -= 1;
    while cursor > 0 && !text.is_char_boundary(cursor) {
        cursor -= 1;
    }
    cursor
}

fn next_boundary(text: &str, index: usize) -> usize {
    let mut cursor = index.min(text.len());
    if cursor >= text.len() {
        return text.len();
    }
    cursor += 1;
    while cursor < text.len() && !text.is_char_boundary(cursor) {
        cursor += 1;
    }
    cursor
}

// ---------------------------------------------------------------------------
// Extension state
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum UiAction {
    Page(Page),
    CopyCard(usize),
    RegenerateUuid,
    ToggleTimezonePanel,
    ToggleTimezone(usize),
    OutType(OutType),
}

/// Invisible element that replaces the input caret; it reports the caret
/// rectangle to the launcher so the IME candidate window is shown next to it.
struct CaretProbe {
    entity: Entity<CodeHelperExtension>,
}

impl Element for CaretProbe {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = px(1.).into();
        style.size.height = px(18.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        _window: &mut Window,
        cx: &mut App,
    ) {
        let _ = self.entity.update(cx, |ext, _| {
            ext.caret_bounds = Some([
                bounds.left().as_f32(),
                bounds.top().as_f32(),
                1.0,
                bounds.size.height.as_f32(),
            ]);
        });
    }
}

struct CodeHelperExtension {
    host: ExtensionHost,
    page: Page,
    input: String,
    cursor: usize,
    sel_anchor: Option<usize>,
    notice: Option<String>,
    outputs: Vec<Card>,
    hint: Option<String>,
    out_type: OutType,
    hash_order: Vec<&'static str>,
    uuid_value: String,
    show_timezone: bool,
    selected_timezones: Vec<&'static str>,
    /// Caret rectangle in window logical pixels, reported to the launcher
    /// through `kite_extension_caret_v1` so the IME candidate window follows.
    caret_bounds: Option<[f32; 4]>,
}

impl CodeHelperExtension {
    fn selection(&self) -> Option<(usize, usize)> {
        let anchor = self.sel_anchor?;
        if anchor == self.cursor {
            return None;
        }
        Some((anchor.min(self.cursor), anchor.max(self.cursor)))
    }

    fn delete_selection(&mut self) -> bool {
        if let Some((start, end)) = self.selection() {
            self.input.replace_range(start..end, "");
            self.cursor = start;
            self.sel_anchor = None;
            true
        } else {
            false
        }
    }

    fn insert_text(&mut self, text: &str) {
        let cleaned = normalize_single_line(text);
        if cleaned.is_empty() && self.selection().is_none() {
            return;
        }
        self.delete_selection();
        let position = self.cursor.min(self.input.len());
        self.input.insert_str(position, &cleaned);
        self.cursor = position + cleaned.len();
        self.sel_anchor = None;
        self.notice = None;
    }

    fn backspace(&mut self) {
        if self.delete_selection() {
            return;
        }
        if self.cursor == 0 {
            return;
        }
        let previous = prev_boundary(&self.input, self.cursor);
        self.input.replace_range(previous..self.cursor, "");
        self.cursor = previous;
        self.notice = None;
    }

    fn delete_forward(&mut self) {
        if self.delete_selection() {
            return;
        }
        if self.cursor >= self.input.len() {
            return;
        }
        let next = next_boundary(&self.input, self.cursor);
        self.input.replace_range(self.cursor..next, "");
        self.notice = None;
    }

    fn move_cursor(&mut self, direction: i32, extend: bool) {
        if !extend {
            if let Some((start, end)) = self.selection() {
                self.cursor = if direction < 0 { start } else { end };
                self.sel_anchor = None;
                return;
            }
        }
        let target = if direction < 0 {
            prev_boundary(&self.input, self.cursor)
        } else {
            next_boundary(&self.input, self.cursor)
        };
        if extend {
            if self.sel_anchor.is_none() {
                self.sel_anchor = Some(self.cursor);
            }
            self.cursor = target;
            if self.sel_anchor == Some(self.cursor) {
                self.sel_anchor = None;
            }
        } else {
            self.cursor = target;
            self.sel_anchor = None;
        }
        self.notice = None;
    }

    fn move_home(&mut self) {
        self.cursor = 0;
        self.sel_anchor = None;
        self.notice = None;
    }

    fn move_end(&mut self) {
        self.cursor = self.input.len();
        self.sel_anchor = None;
        self.notice = None;
    }

    fn select_all(&mut self) {
        self.sel_anchor = Some(0);
        self.cursor = self.input.len();
    }

    fn copy_selection_or_all(&mut self, cx: &mut Context<Self>) {
        let content = match self.selection() {
            Some((start, end)) => self.input[start..end].to_string(),
            None => self.input.clone(),
        };
        if content.is_empty() {
            return;
        }
        self.host.copy_to_clipboard(cx, content);
        self.notice = Some("已复制输入内容".into());
    }

    fn cut_selection(&mut self, cx: &mut Context<Self>) {
        if let Some((start, end)) = self.selection() {
            let content = self.input[start..end].to_string();
            self.host.copy_to_clipboard(cx, content);
            self.delete_selection();
            self.notice = Some("已剪切输入内容".into());
        }
    }

    fn refresh(&mut self) {
        self.cursor = self.cursor.min(self.input.len());
        if !self.input.is_char_boundary(self.cursor) {
            self.cursor = prev_boundary(&self.input, self.cursor);
        }
        if let Some(anchor) = self.sel_anchor {
            let clamped = anchor.min(self.input.len());
            self.sel_anchor = if clamped == self.cursor {
                None
            } else {
                Some(clamped)
            };
        }

        self.outputs.clear();
        self.hint = None;
        let page = self.page;
        match page {
            Page::Timestamp => {
                if self.input.trim().is_empty() {
                    self.hint = Some(format!("输入日期或时间戳，例如 {}、1704067200", {
                        Local::now().format("%Y-%m-%d %H:%M:%S")
                    }));
                } else if let Some(instant) = parse_time_input(&self.input) {
                    self.outputs = timestamp_cards(&instant, &self.selected_timezones);
                } else {
                    self.hint = Some("无法识别的时间格式".into());
                }
            }
            Page::Uuid => {
                self.outputs = uuid_cards(&self.uuid_value);
            }
            Page::Hash => {
                if self.input.is_empty() {
                    self.hint = Some("输入明文字符串后自动计算哈希".into());
                } else {
                    self.outputs = hash_cards(&self.input, &self.hash_order, self.out_type);
                }
            }
            Page::Base64Encode => {
                if self.input.is_empty() {
                    self.hint = Some("输入字符串后自动进行 Base64 编码".into());
                } else {
                    self.outputs = vec![Card::new("结果", base64_encode_text(&self.input))];
                }
            }
            Page::Base64Decode => {
                let trimmed = self.input.trim();
                if trimmed.is_empty() {
                    self.hint = Some("输入 Base64 编码字符串后自动解码".into());
                } else if let Some(decoded) = base64_decode_text(trimmed) {
                    self.outputs = vec![Card::new("结果", decoded)];
                } else {
                    self.hint = Some("不是有效的 Base64 字符串".into());
                }
            }
            Page::UrlEncode => {
                if self.input.is_empty() {
                    self.hint = Some("输入字符串后自动进行 URL 编码".into());
                } else {
                    self.outputs = vec![Card::new("结果", encode_uri_component(&self.input))];
                }
            }
            Page::UrlDecode => {
                if self.input.is_empty() {
                    self.hint = Some("输入 URL 编码字符串后自动解码".into());
                } else {
                    match decode_uri_component(&self.input) {
                        Ok(decoded) => self.outputs = vec![Card::new("结果", decoded)],
                        Err(error) => self.hint = Some(error),
                    }
                }
            }
            Page::Unicode => {
                if self.input.is_empty() {
                    self.hint = Some("输入字符串后自动转换 Unicode 编码".into());
                } else {
                    self.outputs = unicode_cards(&self.input, self.out_type);
                }
            }
            Page::Hex => {
                if self.input.trim().is_empty() {
                    self.hint = Some("输入数字后自动转换进制（支持 0x、0b、0o 前缀）".into());
                } else if let Some(cards) = hex_cards(&self.input) {
                    self.outputs = cards;
                } else {
                    self.hint = Some("无效的数字".into());
                }
            }
            Page::HtmlEscape => {
                self.outputs = html_escape_cards();
            }
        }
    }

    fn seed_input_for(&self, page: Page) -> String {
        match page {
            Page::Timestamp => {
                Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
            }
            _ => String::new(),
        }
    }

    fn set_page(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.page == page {
            return;
        }
        self.page = page;
        self.out_type = page.default_out_type();
        self.show_timezone = false;
        self.sel_anchor = None;
        self.notice = None;
        self.input = self.seed_input_for(page);
        self.cursor = self.input.len();
        match page {
            Page::Uuid => {
                self.uuid_value = Uuid::new_v4().to_string();
            }
            Page::Hash => {
                self.hash_order = hash_order_for(None);
            }
            _ => {}
        }
        self.refresh();
        self.host.notify(cx);
    }

    fn copy_value(&mut self, label: &str, value: &str, cx: &mut Context<Self>) {
        if value.is_empty() {
            return;
        }
        self.host.copy_to_clipboard(cx, value.to_string());
        self.notice = Some(format!("已复制「{label}」"));
    }

    fn on_action(&mut self, action: UiAction, cx: &mut Context<Self>) {
        match action {
            UiAction::Page(page) => {
                self.set_page(page, cx);
                return;
            }
            UiAction::CopyCard(index) => {
                if let Some(card) = self.outputs.get(index).cloned() {
                    self.copy_value(&card.label, &card.value, cx);
                }
            }
            UiAction::RegenerateUuid => {
                self.uuid_value = Uuid::new_v4().to_string();
                self.notice = None;
                self.refresh();
            }
            UiAction::ToggleTimezonePanel => {
                self.show_timezone = !self.show_timezone;
            }
            UiAction::ToggleTimezone(index) => {
                if let Some(tz) = TIMEZONES.get(index) {
                    if let Some(position) = self
                        .selected_timezones
                        .iter()
                        .position(|key| *key == tz.key)
                    {
                        self.selected_timezones.remove(position);
                    } else {
                        self.selected_timezones.push(tz.key);
                    }
                    self.notice = None;
                    self.refresh();
                }
            }
            UiAction::OutType(out_type) => {
                if self.out_type != out_type {
                    self.out_type = out_type;
                    self.notice = None;
                    self.refresh();
                }
            }
        }
        self.host.notify(cx);
    }

    fn on_input_event(&mut self, kind: u32, text: &str, cx: &mut Context<Self>) {
        if !self.page.has_input() {
            return;
        }
        match kind {
            INPUT_TEXT => self.insert_text(text),
            INPUT_ENTER => return,
            INPUT_BACKSPACE => self.backspace(),
            INPUT_DELETE => self.delete_forward(),
            INPUT_LEFT => self.move_cursor(-1, false),
            INPUT_RIGHT => self.move_cursor(1, false),
            INPUT_SELECT_LEFT => self.move_cursor(-1, true),
            INPUT_SELECT_RIGHT => self.move_cursor(1, true),
            INPUT_UP => self.move_home(),
            INPUT_DOWN => self.move_end(),
            INPUT_HOME => self.move_home(),
            INPUT_END => self.move_end(),
            INPUT_SELECT_ALL => self.select_all(),
            INPUT_PASTE => {
                if let Some(content) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    self.insert_text(&content);
                } else {
                    return;
                }
            }
            INPUT_COPY => self.copy_selection_or_all(cx),
            INPUT_CUT => self.cut_selection(cx),
            _ => return,
        }
        self.refresh();
        self.host.notify(cx);
    }

    // -----------------------------------------------------------------------
    // Rendering helpers
    // -----------------------------------------------------------------------

    fn tab_button(page: Page, active: bool, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id(SharedString::from(format!("ch-tab-{}", page.id())))
            .flex_none()
            .h(px(26.))
            .px(px(8.))
            .rounded(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .bg(if active {
                rgba(0x60A5FA2E)
            } else {
                rgba(0x00000000)
            })
            .text_size(px(11.5))
            .font_weight(if active {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::MEDIUM
            })
            .text_color(if active { accent() } else { text_muted() })
            .cursor_pointer()
            .hover(move |style| {
                if active {
                    style
                } else {
                    style.bg(white(0x0C)).text_color(text_primary())
                }
            })
            .child(page.title())
            .on_click(
                cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    this.on_action(UiAction::Page(page), cx);
                }),
            )
    }

    fn small_button(
        id: String,
        label: &'static str,
        action: UiAction,
        accented: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id(SharedString::from(id))
            .flex_none()
            .h(px(26.))
            .px(px(10.))
            .rounded(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .bg(if accented {
                rgba(0x60A5FA1F)
            } else {
                white(0x08)
            })
            .border_1()
            .border_color(if accented {
                rgba(0x60A5FA55)
            } else {
                white(0x14)
            })
            .text_size(px(11.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if accented { accent() } else { text_muted() })
            .cursor_pointer()
            .hover(|style| style.bg(white(0x16)).text_color(text_primary()))
            .active(|style| style.opacity(0.8))
            .child(label)
            .on_click(
                cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    this.on_action(action, cx);
                }),
            )
    }

    fn out_type_button(
        id: &'static str,
        label: &'static str,
        value: OutType,
        current: OutType,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active = value == current;
        div()
            .id(SharedString::from(id))
            .flex_none()
            .h(px(28.))
            .px(px(10.))
            .rounded(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .bg(if active {
                rgba(0x60A5FA2E)
            } else {
                white(0x06)
            })
            .border_1()
            .border_color(if active {
                rgba(0x60A5FAAA)
            } else {
                white(0x12)
            })
            .text_size(px(11.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(if active { accent() } else { text_muted() })
            .cursor_pointer()
            .hover(|style| style.bg(white(0x12)))
            .child(label)
            .on_click(
                cx.listener(move |this, _: &ClickEvent, _window, cx| {
                    this.on_action(UiAction::OutType(value), cx);
                }),
            )
    }

    fn timezone_row(
        index: usize,
        timezone: &'static TimeZoneInfo,
        selected: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let checkbox = div()
            .flex_none()
            .w(px(15.))
            .h(px(15.))
            .rounded(px(4.))
            .border_1()
            .border_color(if selected { accent() } else { white(0x28) })
            .bg(if selected {
                accent()
            } else {
                rgba(0x00000000)
            })
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(10.))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(0x0B1020))
            .child(if selected { "✓" } else { "" });

        div()
            .id(SharedString::from(format!("ch-tz-{index}")))
            .flex_none()
            .h(px(32.))
            .px(px(8.))
            .rounded(px(6.))
            .flex()
            .items_center()
            .gap(px(10.))
            .cursor_pointer()
            .hover(|style| style.bg(white(0x0A)))
            .child(checkbox)
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(if selected {
                        text_primary()
                    } else {
                        text_muted()
                    })
                    .child(format!("UTC{} {}", timezone.key, timezone.name)),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _window, cx| {
                this.on_action(UiAction::ToggleTimezone(index), cx);
            }))
    }

    fn card_view(index: usize, card: &Card, cx: &mut Context<Self>) -> impl IntoElement {
        let has_value = !card.value.is_empty();
        let display_value = if card.value.chars().count() > 10_000 {
            let truncated: String = card.value.chars().take(10_000).collect();
            format!("{truncated}......")
        } else {
            card.value.clone()
        };

        let mut row = div()
            .w_full()
            .flex_none()
            .px(px(12.))
            .py(px(10.))
            .rounded(px(8.))
            .bg(white(0x05))
            .border_1()
            .border_color(white(0x0F))
            .flex()
            .items_start()
            .gap(px(10.))
            .child(
                div()
                    .flex_none()
                    .min_w(px(96.))
                    .max_w(px(200.))
                    .text_size(px(12.))
                    .text_color(text_muted())
                    .child(card.label.clone()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .font_family("Consolas")
                    .text_size(px(12.5))
                    .text_color(if has_value { text_primary() } else { text_dim() })
                    .child(if has_value {
                        display_value
                    } else {
                        "—".to_string()
                    }),
            );
        if has_value {
            row = row.child(Self::small_button(
                format!("ch-copy-{index}"),
                "复制",
                UiAction::CopyCard(index),
                true,
                cx,
            ));
        }
        row
    }

    /// Single-line text editor view showing a window of the text around the
    /// cursor, the selection highlight and a caret.
    fn input_text_view(
        entity: Entity<Self>,
        input: &str,
        cursor: usize,
        selection: Option<(usize, usize)>,
        placeholder: &str,
        mono: bool,
    ) -> impl IntoElement {
        let base = div()
            .flex()
            .items_center()
            .min_w(px(0.))
            .overflow_hidden()
            .text_size(px(13.5));
        let base = if mono {
            base.font_family("Consolas")
        } else {
            base
        };

        let caret = || {
            div()
                .flex_none()
                .w(px(1.5))
                .h(px(18.))
                .rounded(px(1.))
                .bg(accent())
                .child(CaretProbe {
                    entity: entity.clone(),
                })
        };

        if input.is_empty() {
            return base
                .gap(px(2.))
                .child(caret())
                .child(
                    div()
                        .flex_none()
                        .text_color(text_dim())
                        .child(placeholder.to_string()),
                );
        }

        let chars: Vec<char> = input.chars().collect();
        let total = chars.len();
        let cursor = cursor.min(input.len());
        let cursor_char = input[..cursor].chars().count().min(total);
        let max_chars = if mono { 60 } else { 36 };
        let mut start = cursor_char.saturating_sub(max_chars * 3 / 4);
        let mut end = (start + max_chars).min(total);
        if end == total {
            start = total.saturating_sub(max_chars);
        }
        if end < start {
            end = start;
        }

        let selection_chars = selection.map(|(sel_start, sel_end)| {
            let s = input[..sel_start.min(input.len())].chars().count();
            let e = input[..sel_end.min(input.len())].chars().count();
            (s.min(e), s.max(e))
        });

        let slice = |from: usize, to: usize| -> String {
            let from = from.min(total);
            let to = to.min(total);
            if from >= to {
                String::new()
            } else {
                chars[from..to].iter().collect()
            }
        };

        let mut row = base;
        if start > 0 {
            row = row.child(
                div()
                    .flex_none()
                    .text_color(text_dim())
                    .child("…".to_string()),
            );
        }

        match selection_chars {
            Some((sel_start, sel_end)) if sel_end > sel_start && sel_end > start && sel_start < end => {
                let visible_start = sel_start.max(start);
                let visible_end = sel_end.min(end);
                if visible_start > start {
                    row = row.child(
                        div()
                            .flex_none()
                            .text_color(text_primary())
                            .child(slice(start, visible_start)),
                    );
                }
                if cursor_char <= sel_start {
                    row = row.child(caret());
                }
                if visible_end > visible_start {
                    row = row.child(
                        div()
                            .flex_none()
                            .rounded(px(2.))
                            .bg(rgba(0x60A5FA55))
                            .text_color(text_primary())
                            .child(slice(visible_start, visible_end)),
                    );
                }
                if cursor_char > sel_start {
                    row = row.child(caret());
                }
                if end > visible_end {
                    row = row.child(
                        div()
                            .flex_none()
                            .text_color(text_primary())
                            .child(slice(visible_end, end)),
                    );
                }
            }
            _ => {
                let display_cursor = cursor_char.clamp(start, end);
                if display_cursor > start {
                    row = row.child(
                        div()
                            .flex_none()
                            .text_color(text_primary())
                            .child(slice(start, display_cursor)),
                    );
                }
                row = row.child(caret());
                if end > display_cursor {
                    row = row.child(
                        div()
                            .flex_none()
                            .text_color(text_primary())
                            .child(slice(display_cursor, end)),
                    );
                }
            }
        }

        if end < total {
            row = row.child(
                div()
                    .flex_none()
                    .text_color(text_dim())
                    .child("…".to_string()),
            );
        }
        row
    }

    fn render_timezone_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut list = div()
            .id("ch-tz-list")
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(2.))
            .pb(px(6.))
            .child(
                div()
                    .flex_none()
                    .px(px(8.))
                    .pb(px(6.))
                    .text_size(px(11.5))
                    .text_color(text_dim())
                    .child("其他时区（勾选后在结果中显示对应时间）"),
            );
        for (index, timezone) in TIMEZONES.iter().enumerate() {
            let selected = self.selected_timezones.contains(&timezone.key);
            list = list.child(Self::timezone_row(index, timezone, selected, cx));
        }
        list
    }
}

impl Extension for CodeHelperExtension {
    fn new(_cx: &mut Context<Self>, host: &ExtensionHost) -> Self {
        let keyword = host.keyword().to_string();
        let (page, hash_algorithm) = Page::from_keyword(&keyword);
        let args = host.args().trim().to_string();

        let mut input = String::new();
        let mut uuid_value = String::new();
        match page {
            Page::Timestamp => {
                if args.is_empty() {
                    input = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
                } else {
                    input = args;
                }
            }
            Page::Uuid => {
                uuid_value = Uuid::new_v4().to_string();
            }
            Page::HtmlEscape => {}
            _ => {
                input = args;
            }
        }
        let cursor = input.len();

        let mut extension = Self {
            host: host.clone(),
            page,
            input,
            cursor,
            sel_anchor: None,
            notice: None,
            outputs: Vec::new(),
            hint: None,
            out_type: page.default_out_type(),
            hash_order: hash_order_for(hash_algorithm),
            uuid_value,
            show_timezone: false,
            selected_timezones: Vec::new(),
            caret_bounds: None,
        };
        extension.refresh();
        extension
    }

    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = self.page;

        // ---- Tab strip -----------------------------------------------------
        let mut tabs = div()
            .h(px(38.))
            .w_full()
            .flex_none()
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(2.))
            .overflow_hidden()
            .border_b_1()
            .border_color(white(0x0C));
        for item in Page::ALL {
            tabs = tabs.child(Self::tab_button(item, item == page, cx));
        }

        // ---- Input / action row -------------------------------------------
        let row = if page.has_input() {
            let input_box = div()
                .id("ch-input")
                .flex_1()
                .min_w(px(0.))
                .h(px(38.))
                .px(px(12.))
                .rounded(px(8.))
                .bg(rgb(0x14171F))
                .border_1()
                .border_color(rgba(0x60A5FA66))
                .flex()
                .items_center()
                .overflow_hidden()
                .cursor_text()
                .child(Self::input_text_view(
                    cx.entity(),
                    &self.input,
                    self.cursor,
                    self.selection(),
                    page.placeholder(),
                    page.is_mono(),
                ));

            let mut row = div()
                .h(px(52.))
                .w_full()
                .flex_none()
                .px(px(14.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(input_box);
            match page {
                Page::Hash | Page::Unicode => {
                    row = row
                        .child(Self::out_type_button(
                            "ch-case-lower",
                            "小写",
                            OutType::Lower,
                            self.out_type,
                            cx,
                        ))
                        .child(Self::out_type_button(
                            "ch-case-upper",
                            "大写",
                            OutType::Upper,
                            self.out_type,
                            cx,
                        ));
                }
                Page::Timestamp => {
                    let label = if self.show_timezone {
                        "返回结果"
                    } else {
                        "其他时区"
                    };
                    row = row.child(Self::small_button(
                        "ch-tz-toggle".to_string(),
                        label,
                        UiAction::ToggleTimezonePanel,
                        false,
                        cx,
                    ));
                }
                _ => {}
            }
            row
        } else if page == Page::Uuid {
            div()
                .h(px(52.))
                .w_full()
                .flex_none()
                .px(px(14.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .text_size(px(12.5))
                        .text_color(text_muted())
                        .child("随机唯一值（UUID v4）"),
                )
                .child(Self::small_button(
                    "ch-uuid-refresh".to_string(),
                    "重新生成",
                    UiAction::RegenerateUuid,
                    false,
                    cx,
                ))
        } else {
            div()
                .h(px(44.))
                .w_full()
                .flex_none()
                .px(px(14.))
                .flex()
                .items_center()
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(text_muted())
                        .child("HTML 转义字符对照表"),
                )
        };

        // ---- Body ----------------------------------------------------------
        let body = if page == Page::Timestamp && self.show_timezone {
            self.render_timezone_panel(cx).into_any_element()
        } else if self.outputs.is_empty() {
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .px(px(16.))
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(text_dim())
                        .text_center()
                        .child(self.hint.clone().unwrap_or_default()),
                )
                .into_any_element()
        } else {
            let mut list = div()
                .id("ch-results")
                .flex_1()
                .min_h(px(0.))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(8.))
                .pb(px(6.));
            let outputs = self.outputs.clone();
            for (index, card) in outputs.iter().enumerate() {
                list = list.child(Self::card_view(index, card, cx));
            }
            list.into_any_element()
        };

        let body_wrapper = div()
            .flex_1()
            .min_h(px(0.))
            .w_full()
            .px(px(14.))
            .pb(px(2.))
            .flex()
            .flex_col()
            .child(body);

        // ---- Footer: copy notices -----------------------------------------
        let footer_inner = match &self.notice {
            Some(notice) => div()
                .text_size(px(11.))
                .text_color(success())
                .child(format!("✓ {notice}")),
            None => div()
                .text_size(px(11.))
                .text_color(text_dim())
                .child("内容实时转换 · 点击结果右侧“复制”按钮复制"),
        };
        let footer = div()
            .h(px(26.))
            .w_full()
            .flex_none()
            .px(px(18.))
            .pb(px(4.))
            .flex()
            .items_center()
            .child(footer_inner);

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x10131A))
            .child(tabs)
            .child(row)
            .child(body_wrapper)
            .child(footer)
    }
}

export_extension! {
    extension: CodeHelperExtension,
    id: "kite.codehelper",
    name: "编码小助手",
    version: "0.1.1",
    author: "Kite",
    description: "时间转换、base64编解码、URL编解码、哈希加密、Unicode、UUID、进制转换、HTML转义",
    icon: "icons/terminal.svg",
    accent: SKY,
    commands: [
        {
            keyword: "timestamp",
            keywords: "date,unixtime,时间戳,时间转换,时间格式,日期转换,时间",
            title: "时间戳转换",
            subtitle: "时间戳、日期与多时区时间互转",
            icon: "icons/clock.svg",
            accent: SKY,
        },
        {
            keyword: "uuid",
            keywords: "guid,uuid生成,guid生成,随机唯一值,唯一值,uuid生成器",
            title: "UUID 生成",
            subtitle: "随机唯一值 UUID / GUID 生成与格式转换",
            icon: "icons/key.svg",
            accent: SKY,
        },
        {
            keyword: "md5",
            keywords: "md5加密,md5哈希,md5sum",
            title: "MD5 哈希",
            subtitle: "计算 MD5 与 SHA 系列哈希值",
            icon: "icons/shield.svg",
            accent: SKY,
        },
        {
            keyword: "sha1",
            keywords: "sha1加密,sha1哈希,sha-1",
            title: "SHA1 哈希",
            subtitle: "计算 SHA1 与其它哈希值",
            icon: "icons/shield.svg",
            accent: SKY,
        },
        {
            keyword: "sha224",
            keywords: "sha224加密,sha224哈希",
            title: "SHA224 哈希",
            subtitle: "计算 SHA224 与其它哈希值",
            icon: "icons/shield.svg",
            accent: SKY,
        },
        {
            keyword: "sha256",
            keywords: "sha256加密,sha256哈希",
            title: "SHA256 哈希",
            subtitle: "计算 SHA256 与其它哈希值",
            icon: "icons/shield.svg",
            accent: SKY,
        },
        {
            keyword: "sha384",
            keywords: "sha384加密,sha384哈希",
            title: "SHA384 哈希",
            subtitle: "计算 SHA384 与其它哈希值",
            icon: "icons/shield.svg",
            accent: SKY,
        },
        {
            keyword: "sha512",
            keywords: "sha512加密,sha512哈希",
            title: "SHA512 哈希",
            subtitle: "计算 SHA512 与其它哈希值",
            icon: "icons/shield.svg",
            accent: SKY,
        },
        {
            keyword: "hash",
            keywords: "哈希,哈希加密,哈希计算,摘要",
            title: "哈希计算",
            subtitle: "MD5、SHA1、SHA224、SHA256、SHA384、SHA512",
            icon: "icons/shield.svg",
            accent: SKY,
        },
        {
            keyword: "base64encode",
            keywords: "base64,base64编码,base64encode,b64encode,btoa",
            title: "Base64 编码",
            subtitle: "字符串 Base64 编码",
            icon: "icons/code.svg",
            accent: SKY,
        },
        {
            keyword: "base64decode",
            keywords: "base64解码,base64decode,b64decode,atob",
            title: "Base64 解码",
            subtitle: "Base64 字符串解码",
            icon: "icons/code.svg",
            accent: SKY,
        },
        {
            keyword: "urlencode",
            keywords: "url编码,urlencode,url转码",
            title: "URL 编码",
            subtitle: "字符串 URL（UTF-8 百分号）编码",
            icon: "icons/link.svg",
            accent: SKY,
        },
        {
            keyword: "urldecode",
            keywords: "url解码,urldecode,url解码转换",
            title: "URL 解码",
            subtitle: "URL 百分号编码解码",
            icon: "icons/link.svg",
            accent: SKY,
        },
        {
            keyword: "unicode",
            keywords: "万国码,unicode编码,unicode转换,unicode编码转换,unicode编解码",
            title: "Unicode 编码转换",
            subtitle: "字符与码位、UTF-8、UTF-16、HTML 实体互转",
            icon: "icons/text.svg",
            accent: SKY,
        },
        {
            keyword: "hex",
            keywords: "进制转换,十六进制,hex,二进制转换,hex转换,hexconvert",
            title: "进制转换",
            subtitle: "2 / 8 / 10 / 16 / 32 进制互转",
            icon: "icons/cpu.svg",
            accent: SKY,
        },
        {
            keyword: "htmlescape",
            keywords: "html转义,html转义字符,html实体,htmlescape",
            title: "HTML 转义字符",
            subtitle: "常用 HTML 转义字符对照",
            icon: "icons/globe.svg",
            accent: SKY,
        },
    ],
}

// ---------------------------------------------------------------------------
// Keyboard / text input bridge
// ---------------------------------------------------------------------------
//
// The launcher invokes `kite_extension_input_v1` on the instance pointer it
// received from `HostView` whenever the extension is open. The macro-generated
// `__KiteInstance` (from `export_extension!` above) owns the extension entity,
// which lets this shim update it without changing the published SDK ABI.

#[unsafe(no_mangle)]
pub extern "C" fn kite_extension_input_v1(
    instance: *mut std::ffi::c_void,
    kind: u32,
    text_ptr: *const u8,
    text_len: usize,
    cx: &mut App,
) {
    if instance.is_null() {
        return;
    }
    let text = if text_ptr.is_null() || text_len == 0 {
        String::new()
    } else {
        // SAFETY: the launcher passes a pointer to a UTF-8 string that lives
        // for the duration of this call.
        let bytes = unsafe { std::slice::from_raw_parts(text_ptr, text_len) };
        String::from_utf8_lossy(bytes).into_owned()
    };
    // SAFETY: the instance pointer is created by `__kite_create` and stays
    // valid while the host view is alive.
    let instance = unsafe { &*(instance as *const __KiteInstance) };
    let host = instance._host.clone();
    instance.entity.update(cx, |ext, cx| {
        ext.on_input_event(kind, &text, cx);
    });
    host.notify(cx);
}

/// Report the caret rectangle (window logical pixels) to the launcher so the
/// IME candidate window is shown next to it. Returns false when unknown.
#[unsafe(no_mangle)]
pub extern "C" fn kite_extension_caret_v1(
    instance: *mut std::ffi::c_void,
    cx: &mut App,
    out: *mut [f32; 4],
) -> bool {
    if instance.is_null() || out.is_null() {
        return false;
    }
    // SAFETY: the instance pointer is created by `__kite_create` and stays
    // valid while the host view is alive; `out` is a valid 4-float buffer.
    let instance = unsafe { &*(instance as *const __KiteInstance) };
    let rect = instance.entity.read(cx).caret_bounds;
    match rect {
        Some(rect) => {
            unsafe { *out = rect };
            true
        }
        None => false,
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(
            encode_uri_component("-_.!~*'()"),
            "-_.!~*'()"
        );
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
    fn keyword_routing() {
        assert_eq!(Page::from_keyword("timestamp").0, Page::Timestamp);
        assert_eq!(Page::from_keyword("uuid").0, Page::Uuid);
        assert_eq!(Page::from_keyword("md5"), (Page::Hash, Some("md5")));
        assert_eq!(Page::from_keyword("sha256"), (Page::Hash, Some("sha256")));
        assert_eq!(Page::from_keyword("hash"), (Page::Hash, None));
        assert_eq!(Page::from_keyword("base64encode").0, Page::Base64Encode);
        assert_eq!(Page::from_keyword("base64decode").0, Page::Base64Decode);
        assert_eq!(Page::from_keyword("urlencode").0, Page::UrlEncode);
        assert_eq!(Page::from_keyword("urldecode").0, Page::UrlDecode);
        assert_eq!(Page::from_keyword("unicode").0, Page::Unicode);
        assert_eq!(Page::from_keyword("hex").0, Page::Hex);
        assert_eq!(Page::from_keyword("htmlescape").0, Page::HtmlEscape);
        assert_eq!(Page::from_keyword("编码小助手").0, Page::Timestamp);
    }
}
