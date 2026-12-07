//! 英文单词词典增强：音标、词性释义查询与在线发音音频代理。

use std::time::Duration;

use serde_json::Value;

use super::client;
use crate::models::{WordDictEntry, WordMeaning};

const DICT_TIMEOUT_MS: u64 = 1500;
const AUDIO_TIMEOUT_MS: u64 = 3500;
const MAX_AUDIO_BYTES: usize = 512 * 1024;

/// 判断输入是否为单个英文单词（允许内部连字符或撇号，长度 1..=48）。
pub fn is_single_english_word(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.len() > 48 {
        return false;
    }
    let mut chars = trimmed.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_alphabetic() {
        return false;
    }
    chars.all(|ch| ch.is_ascii_alphabetic() || ch == '-' || ch == '\'')
        && !trimmed.ends_with('-')
        && !trimmed.ends_with('\'')
}

/// 并发查询英文单词的音标与词性释义；超时或解析失败返回 `None` 静默降级。
pub async fn lookup_word(word: &str) -> Option<WordDictEntry> {
    if !is_single_english_word(word) {
        return None;
    }
    let clean = word.trim();
    let mut url = reqwest::Url::parse("https://dict.youdao.com/jsonapi_s").ok()?;
    url.query_pairs_mut()
        .append_pair("doctype", "json")
        .append_pair("jsonversion", "4")
        .append_pair("q", clean);

    let res = client(false)
        .ok()?
        .get(url)
        .timeout(Duration::from_millis(DICT_TIMEOUT_MS))
        .send()
        .await
        .ok()?;
    if !res.status().is_success() {
        return None;
    }
    let data = res.json::<Value>().await.ok()?;
    parse_youdao_dict(clean, &data)
}

/// 从有道词典 JSON 中提取英/美音标与分条词性释义。
pub(crate) fn parse_youdao_dict(query: &str, data: &Value) -> Option<WordDictEntry> {
    let entry = data
        .get("ec")
        .and_then(|ec| ec.get("word"))
        .and_then(|arr| arr.get(0))
        .or_else(|| data.get("ec").and_then(|ec| ec.get("word")))?;

    let word = entry
        .get("return-phrase")
        .and_then(|rp| rp.get("l"))
        .and_then(|l| l.get("i"))
        .and_then(Value::as_str)
        .unwrap_or(query)
        .trim()
        .to_string();

    let uk_phonetic = entry
        .get("ukphone")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string();
    let us_phonetic = entry
        .get("usphone")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string();

    let mut meanings: Vec<WordMeaning> = Vec::new();
    if let Some(trs) = entry.get("trs").and_then(Value::as_array) {
        for item in trs {
            let line = item
                .get("tr")
                .and_then(|arr| arr.get(0))
                .and_then(|t| t.get("l"))
                .and_then(|l| l.get("i"))
                .and_then(|arr| arr.get(0))
                .and_then(Value::as_str)
                .or_else(|| item.get("tran").and_then(Value::as_str))
                .unwrap_or_default()
                .trim();
            if line.is_empty() {
                continue;
            }
            let (pos, rest) = split_pos_and_defs(line);
            let defs: Vec<String> = rest
                .split(['；', ';'])
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .collect();
            if !defs.is_empty() {
                meanings.push(WordMeaning {
                    pos,
                    definitions: defs,
                });
            }
        }
    }

    if uk_phonetic.is_empty() && us_phonetic.is_empty() && meanings.is_empty() {
        return None;
    }

    Some(WordDictEntry {
        word,
        uk_phonetic,
        us_phonetic,
        meanings,
    })
}

fn split_pos_and_defs(line: &str) -> (String, &str) {
    // 常见词性前缀如 "n. 工具"、"vt. 加工"、"adj. 快的"、"pron. ..."。
    if let Some(dot_idx) = line.find('.') {
        let prefix = &line[..=dot_idx];
        if !prefix.is_empty()
            && prefix.len() <= 8
            && prefix[..dot_idx]
                .chars()
                .all(|ch| ch.is_ascii_alphabetic() || ch == '/')
        {
            return (prefix.to_string(), line[dot_idx + 1..].trim());
        }
    }
    (String::new(), line)
}

/// 代理拉取英文单词真人发音音频，返回 `data:audio/mpeg;base64,...`。
pub async fn fetch_pronunciation_audio(word: &str, accent: &str) -> Result<String, String> {
    if !is_single_english_word(word) {
        return Err("[PARAM] 仅支持单个英文单词发音".into());
    }
    let voice_type = if accent.eq_ignore_ascii_case("uk") {
        "1"
    } else {
        "2"
    };
    let mut url = reqwest::Url::parse("https://dict.youdao.com/dictvoice")
        .map_err(|e| format!("构造发音地址失败: {e}"))?;
    url.query_pairs_mut()
        .append_pair("audio", word.trim())
        .append_pair("type", voice_type);

    let res = client(false)?
        .get(url)
        .timeout(Duration::from_millis(AUDIO_TIMEOUT_MS))
        .send()
        .await
        .map_err(|e| format!("拉取发音失败: {e}"))?;
    if !res.status().is_success() {
        return Err(format!("发音服务返回 HTTP {}", res.status()));
    }
    let bytes = res
        .bytes()
        .await
        .map_err(|e| format!("读取发音数据失败: {e}"))?;
    if bytes.is_empty() || bytes.len() > MAX_AUDIO_BYTES {
        return Err("发音音频体积异常".into());
    }
    Ok(format!("data:audio/mpeg;base64,{}", encode_base64(&bytes)))
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{encode_base64, is_single_english_word, parse_youdao_dict};

    #[test]
    fn validates_single_english_word() {
        assert!(is_single_english_word("tool"));
        assert!(is_single_english_word(" well-known "));
        assert!(is_single_english_word("don't"));
        assert!(!is_single_english_word("hello world"));
        assert!(!is_single_english_word("工具"));
        assert!(!is_single_english_word("tool-"));
    }

    #[test]
    fn parses_youdao_word_entry() {
        let payload = json!({
            "ec": {
                "word": [{
                    "ukphone": "tuːl",
                    "usphone": "tuːl",
                    "return-phrase": { "l": { "i": "tool" } },
                    "trs": [
                        { "tr": [{ "l": { "i": ["n. 工具；器械"] } }] },
                        { "tr": [{ "l": { "i": ["vt. 用工具加工；装备"] } }] }
                    ]
                }]
            }
        });
        let entry = parse_youdao_dict("tool", &payload).expect("should parse word");
        assert_eq!(entry.word, "tool");
        assert_eq!(entry.uk_phonetic, "tuːl");
        assert_eq!(entry.us_phonetic, "tuːl");
        assert_eq!(entry.meanings.len(), 2);
        assert_eq!(entry.meanings[0].pos, "n.");
        assert_eq!(entry.meanings[0].definitions, vec!["工具", "器械"]);
    }

    #[test]
    fn encodes_base64_correctly() {
        assert_eq!(encode_base64(b"Man"), "TWFu");
        assert_eq!(encode_base64(b"Ma"), "TWE=");
        assert_eq!(encode_base64(b"M"), "TQ==");
    }
}
