use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WordEntry {
    pub en: String,
    pub zh: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WordPack {
    pub name: String,
    pub words: Vec<WordEntry>,
    /// Path the pack was loaded from (not in JSON).
    #[serde(skip)]
    pub source: Option<PathBuf>,
}

impl WordPack {
    pub fn normalize(mut self) -> Self {
        self.words
            .retain(|w| !w.en.trim().is_empty() && !w.zh.trim().is_empty());
        for w in &mut self.words {
            w.en = w.en.trim().to_ascii_lowercase();
            w.zh = w.zh.trim().to_string();
        }
        // Dedup by English spelling, keep first.
        let mut seen = std::collections::HashSet::new();
        self.words.retain(|w| seen.insert(w.en.clone()));
        self
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }
}

pub fn load_word_pack_from_str(json: &str) -> Result<WordPack, String> {
    let pack: WordPack =
        serde_json::from_str(json).map_err(|e| format!("词包 JSON 解析失败: {e}"))?;
    let pack = pack.normalize();
    if pack.is_empty() {
        return Err("词包没有有效单词".into());
    }
    Ok(pack)
}

/// Plain-text pack: one pair per line.
///
/// Supported lines:
/// - `apple 苹果`  (space / multiple spaces)
/// - `ice cream | 冰淇淋`  (pipe for multi-word English)
/// - `good morning, 早上好`  / `dog，狗`  (comma)
/// - tab-separated
///
/// Optional header (anywhere, usually at top):
/// - `# 名称: 食物` or `# name: Food` or `# 食物`
///
/// Blank lines and other `#` comments are ignored.
pub fn load_word_pack_from_txt(text: &str, default_name: &str) -> Result<WordPack, String> {
    let mut name = default_name.trim().to_string();
    if name.is_empty() {
        name = "导入词库".into();
    }
    let mut words = Vec::new();
    let mut line_no = 0u32;

    for raw in text.lines() {
        line_no += 1;
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        // BOM-friendly
        let line = line.trim_start_matches('\u{feff}');
        if line.is_empty() {
            continue;
        }

        if let Some(rest) = line.strip_prefix('#') {
            let rest = rest.trim();
            if rest.is_empty() {
                continue;
            }
            // # 名称: xxx / # name: xxx / # 标题
            let lower = rest.to_ascii_lowercase();
            if let Some(v) = rest
                .strip_prefix("名称:")
                .or_else(|| rest.strip_prefix("名称："))
                .or_else(|| lower.strip_prefix("name:").map(|_| &rest["name:".len()..]))
                .or_else(|| {
                    lower
                        .strip_prefix("title:")
                        .map(|_| &rest["title:".len()..])
                })
            {
                let v = v.trim();
                if !v.is_empty() {
                    name = v.to_string();
                }
            } else if !rest.contains(' ') && !rest.contains('|') && !rest.is_ascii() {
                // `# 食物` short title
                name = rest.to_string();
            }
            // other comments ignored
            continue;
        }

        match parse_txt_pair(line) {
            Ok((en, zh)) => words.push(WordEntry { en, zh }),
            Err(hint) => {
                return Err(format!("第 {line_no} 行格式不对：{hint}\n内容：{line}"));
            }
        }
    }

    let pack = WordPack {
        name,
        words,
        source: None,
    }
    .normalize();
    if pack.is_empty() {
        return Err("文本词库没有有效单词（每行：apple 苹果）".into());
    }
    Ok(pack)
}

/// Parse a single non-comment line into (en, zh).
fn parse_txt_pair(line: &str) -> Result<(String, String), String> {
    // 1) Explicit delimiters (best for multi-word English).
    for sep in ["|", "｜", "\t", "，", ","] {
        if let Some((a, b)) = line.split_once(sep) {
            let en = a.trim();
            let zh = b.trim();
            if en.is_empty() || zh.is_empty() {
                return Err(format!("用「{sep}」分隔时，两边都不能为空"));
            }
            if !looks_like_english(en) {
                return Err("左边应是英文单词".into());
            }
            return Ok((en.to_string(), zh.to_string()));
        }
    }

    // 2) Space: `apple 苹果` or `ice cream 冰淇淋`
    //    Take the longest English-looking prefix (letters, spaces, hyphens, apostrophes),
    //    remainder is Chinese gloss.
    if let Some((en, zh)) = split_en_then_zh(line) {
        return Ok((en, zh));
    }

    Err("请写成「apple 苹果」或「ice cream | 冰淇淋」".into())
}

fn looks_like_english(s: &str) -> bool {
    let s = s.trim();
    if s.is_empty() {
        return false;
    }
    s.chars()
        .all(|c| c.is_ascii_alphabetic() || c == ' ' || c == '-' || c == '\'')
        && s.chars().any(|c| c.is_ascii_alphabetic())
}

/// Split `apple 苹果` / `good morning 早上好` by scanning from the left while chars are English-ish,
/// requiring at least one whitespace before the Chinese part when both sides use spaces.
fn split_en_then_zh(line: &str) -> Option<(String, String)> {
    let line = line.trim();
    // Prefer: last continuous non-ASCII / CJK-heavy tail as zh.
    // Find first char that is clearly not English word material and not a space mid-phrase.
    let chars: Vec<char> = line.chars().collect();
    // If the line starts with CJK, not our format.
    if chars
        .first()
        .map(|c| !c.is_ascii_alphabetic())
        .unwrap_or(true)
    {
        return None;
    }

    // Walk: consume English tokens separated by single spaces; stop when we hit non-English token.
    let mut i = 0usize;
    let mut last_en_end = 0usize;
    while i < chars.len() {
        // skip spaces between English words
        if chars[i] == ' ' || chars[i] == '\t' {
            // peek if rest is Chinese
            let rest: String = chars[i..].iter().collect::<String>().trim().to_string();
            if !rest.is_empty() && !looks_like_english(rest.split_whitespace().next().unwrap_or(""))
            {
                // everything from i is zh side (trim)
                if last_en_end == 0 {
                    return None;
                }
                let en: String = chars[..last_en_end]
                    .iter()
                    .collect::<String>()
                    .trim()
                    .into();
                let zh = rest;
                if looks_like_english(&en) && !zh.is_empty() {
                    return Some((en, zh));
                }
                return None;
            }
            // space inside multi-word English — continue
            i += 1;
            continue;
        }
        if chars[i].is_ascii_alphabetic() || chars[i] == '-' || chars[i] == '\'' {
            i += 1;
            last_en_end = i;
            continue;
        }
        // Hit non-English without space (e.g. apple苹果)
        if last_en_end == 0 {
            return None;
        }
        let en: String = chars[..last_en_end]
            .iter()
            .collect::<String>()
            .trim()
            .into();
        let zh: String = chars[i..].iter().collect::<String>().trim().into();
        if looks_like_english(&en) && !zh.is_empty() {
            return Some((en, zh));
        }
        return None;
    }
    None
}

pub fn load_word_pack_from_path(path: &Path) -> Result<WordPack, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("读取词包失败 {}: {e}", path.display()))?;
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let default_name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("导入词库");

    let mut pack = match ext.as_str() {
        "txt" | "text" | "csv" => load_word_pack_from_txt(&text, default_name)?,
        "json" => load_word_pack_from_str(&text)?,
        _ if text.trim_start().starts_with('{') => load_word_pack_from_str(&text)?,
        _ => {
            // Try txt first (parent-friendly), then JSON.
            load_word_pack_from_txt(&text, default_name)
                .or_else(|_| load_word_pack_from_str(&text))
                .map_err(|e| format!("无法识别词库格式（支持 txt / json）: {e}"))?
        }
    };
    pack.source = Some(path.to_path_buf());
    Ok(pack)
}

fn is_pack_extension(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "json" | "txt" | "text" | "csv"
    )
}

/// Load all word packs from a directory (non-recursive): `*.json` and `*.txt`.
pub fn load_word_packs_from_dir(dir: &Path) -> Vec<WordPack> {
    let mut packs = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return packs;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        if !is_pack_extension(ext) {
            continue;
        }
        match load_word_pack_from_path(&path) {
            Ok(pack) => packs.push(pack),
            Err(err) => eprintln!("跳过词包 {}: {err}", path.display()),
        }
    }
    packs.sort_by(|a, b| a.name.cmp(&b.name));
    packs
}

/// Load packs from several directories. Later dirs add packs; same source path is not duplicated.
/// If nothing is found, returns empty (caller may insert a demo fallback).
pub fn load_word_packs_from_dirs(dirs: &[PathBuf]) -> Vec<WordPack> {
    let mut packs = Vec::new();
    let mut seen_paths = std::collections::HashSet::new();
    let mut seen_names = std::collections::HashSet::new();

    for dir in dirs {
        let canon = fs::canonicalize(dir).unwrap_or_else(|_| dir.clone());
        if !seen_paths.insert(canon) {
            continue;
        }
        for pack in load_word_packs_from_dir(dir) {
            if seen_names.insert(pack.name.clone()) {
                packs.push(pack);
            }
        }
    }
    packs.sort_by(|a, b| a.name.cmp(&b.name));
    packs
}

/// Copy a pack into `dest_dir` and return the loaded pack.
/// `.txt` sources stay as editable `.txt`; JSON stays JSON.
pub fn import_word_pack_file(src: &Path, dest_dir: &Path) -> Result<WordPack, String> {
    let pack = load_word_pack_from_path(src)?;
    fs::create_dir_all(dest_dir)
        .map_err(|e| format!("创建导入目录失败 {}: {e}", dest_dir.display()))?;

    let src_ext = src
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("txt")
        .to_ascii_lowercase();
    // Prefer keeping parent-editable txt when source was plain text.
    let keep_txt =
        matches!(src_ext.as_str(), "txt" | "text" | "csv") || !src_ext.eq_ignore_ascii_case("json");

    let stem = sanitize_filename(&pack.name);
    let ext = if keep_txt && src_ext != "json" {
        "txt"
    } else if src_ext == "json" {
        "json"
    } else {
        "txt"
    };

    // If source is already inside dest_dir, just return.
    if let (Ok(src_c), Ok(dir_c)) = (fs::canonicalize(src), fs::canonicalize(dest_dir))
        && src_c.starts_with(&dir_c)
    {
        return Ok(pack);
    }

    let mut dest = dest_dir.join(format!("{stem}.{ext}"));
    let mut n = 1u32;
    while dest.exists() {
        if let (Ok(a), Ok(b)) = (fs::canonicalize(src), fs::canonicalize(&dest))
            && a == b
        {
            return Ok(pack);
        }
        dest = dest_dir.join(format!("{stem}_{n}.{ext}"));
        n += 1;
        if n > 99 {
            return Err("导入文件名冲突过多".into());
        }
    }

    let text = if ext == "txt" {
        format_pack_as_txt(&pack)
    } else {
        let export = serde_json::json!({
            "name": pack.name,
            "words": pack.words.iter().map(|w| serde_json::json!({
                "en": w.en,
                "zh": w.zh,
            })).collect::<Vec<_>>(),
        });
        serde_json::to_string_pretty(&export).map_err(|e| format!("写出词包失败: {e}"))?
    };
    fs::write(&dest, text).map_err(|e| format!("保存导入词包失败 {}: {e}", dest.display()))?;

    let mut loaded = pack;
    loaded.source = Some(dest);
    Ok(loaded)
}

/// Write a human-editable text pack.
pub fn format_pack_as_txt(pack: &WordPack) -> String {
    let mut out = String::new();
    out.push_str(&format!("# 名称: {}\n", pack.name));
    out.push_str("# 格式：一行一组，英文 中文（多词英文用 | 分隔）\n");
    out.push_str("# 例：apple 苹果\n");
    out.push_str("# 例：ice cream | 冰淇淋\n\n");
    for w in &pack.words {
        if w.en.contains(' ') {
            out.push_str(&format!("{} | {}\n", w.en, w.zh));
        } else {
            out.push_str(&format!("{} {}\n", w.en, w.zh));
        }
    }
    out
}

fn sanitize_filename(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let s = s.trim_matches('_').to_string();
    if s.is_empty() {
        "imported".into()
    } else {
        s.chars().take(48).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_normalize() {
        let json = r#"{
            "name": "t",
            "words": [
                { "en": " Apple ", "zh": " 苹果 " },
                { "en": "apple", "zh": "重复" },
                { "en": "", "zh": "空" }
            ]
        }"#;
        let pack = load_word_pack_from_str(json).unwrap();
        assert_eq!(pack.words.len(), 1);
        assert_eq!(pack.words[0].en, "apple");
        assert_eq!(pack.words[0].zh, "苹果");
    }

    #[test]
    fn reject_empty_pack() {
        let json = r#"{ "name": "t", "words": [] }"#;
        assert!(load_word_pack_from_str(json).is_err());
    }

    #[test]
    fn parse_txt_simple_space() {
        let text = r#"
# 名称: 水果
apple 苹果
banana 香蕉
dog 狗
"#;
        let pack = load_word_pack_from_txt(text, "x").unwrap();
        assert_eq!(pack.name, "水果");
        assert_eq!(pack.words.len(), 3);
        assert_eq!(pack.words[0].en, "apple");
        assert_eq!(pack.words[0].zh, "苹果");
    }

    #[test]
    fn parse_txt_pipe_multiword() {
        let text = "ice cream | 冰淇淋\ngood morning, 早上好\n";
        let pack = load_word_pack_from_txt(text, "短语").unwrap();
        assert_eq!(pack.words.len(), 2);
        assert_eq!(pack.words[0].en, "ice cream");
        assert_eq!(pack.words[0].zh, "冰淇淋");
        assert_eq!(pack.words[1].en, "good morning");
    }

    #[test]
    fn parse_txt_no_space_cjk() {
        let pack = load_word_pack_from_txt("cat猫\n", "t").unwrap();
        assert_eq!(pack.words[0].en, "cat");
        assert_eq!(pack.words[0].zh, "猫");
    }

    #[test]
    fn parse_txt_multiword_space_zh() {
        let pack = load_word_pack_from_txt("ice cream 冰淇淋\n", "t").unwrap();
        assert_eq!(pack.words[0].en, "ice cream");
        assert_eq!(pack.words[0].zh, "冰淇淋");
    }

    #[test]
    fn bundled_wordpacks_all_load() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join("wordpacks");
        let packs = load_word_packs_from_dir(&dir);
        assert!(
            packs.len() >= 4,
            "expected bundled word packs in {}",
            dir.display()
        );
        assert!(packs.iter().all(|pack| !pack.words.is_empty()));
    }
}
