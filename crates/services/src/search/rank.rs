//! How well a few typed letters fit a name.

/// Lower case without accents, so "eteinte" finds "Éteinte" and "istanbul" finds "İstanbul".
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii() {
            out.push(c.to_ascii_lowercase());
            continue;
        }
        match c {
            'ß' => out.push_str("ss"),
            'æ' | 'Æ' => out.push_str("ae"),
            'œ' | 'Œ' => out.push_str("oe"),
            'þ' | 'Þ' => out.push_str("th"),
            '\u{300}'..='\u{36f}' => {}
            _ => match base(c) {
                Some(b) => out.push(b),
                None => out.extend(c.to_lowercase()),
            },
        }
    }
    out
}
fn base(c: char) -> Option<char> {
    Some(match c {
        'À'..='Å' | 'à'..='å' | 'Ā'..='ą' | 'Ǎ' | 'ǎ' | 'Ạ'..='ặ' => 'a',
        'Ç' | 'ç' | 'Ć'..='č' => 'c',
        'Ď'..='đ' | 'Ð' | 'ð' => 'd',
        'È'..='Ë' | 'è'..='ë' | 'Ē'..='ě' | 'Ẹ'..='ệ' => 'e',
        'Ĝ'..='ģ' => 'g',
        'Ĥ'..='ħ' => 'h',
        'Ì'..='Ï' | 'ì'..='ï' | 'Ĩ'..='ı' | 'Ỉ'..='ị' => 'i',
        'Ĵ' | 'ĵ' => 'j',
        'Ķ' | 'ķ' => 'k',
        'Ĺ'..='ł' => 'l',
        'Ñ' | 'ñ' | 'Ń'..='ň' => 'n',
        'Ò'..='Ö' | 'Ø' | 'ò'..='ö' | 'ø' | 'Ō'..='ő' | 'Ơ' | 'ơ' | 'Ọ'..='ợ' => 'o',
        'Ŕ'..='ř' => 'r',
        'Ś'..='š' | 'Ș' | 'ș' => 's',
        'Ţ'..='ŧ' | 'Ț' | 'ț' => 't',
        'Ù'..='Ü' | 'ù'..='ü' | 'Ũ'..='ų' | 'Ư' | 'ư' | 'Ụ'..='ự' => 'u',
        'Ŵ' | 'ŵ' => 'w',
        'Ý' | 'ý' | 'ÿ' | 'Ŷ'..='Ÿ' | 'Ỳ'..='ỹ' => 'y',
        'Ź'..='ž' => 'z',
        _ => return None,
    })
}

/// A name prepared once and compared often.
#[derive(Clone, Debug)]
pub struct Name {
    text: String,
    /// Byte offsets where words start; "PowerPoint 2" has three.
    starts: Vec<u32>,
}
impl Name {
    pub fn new(s: &str) -> Name {
        let mut starts = vec![];
        let mut text = String::new();
        let mut prev = ' ';
        for c in s.chars().take(200) {
            let new = c.is_alphanumeric()
                && (!prev.is_alphanumeric() || (prev.is_lowercase() && c.is_uppercase()) || (prev.is_alphabetic() && c.is_numeric()));
            if new {
                starts.push(text.len() as u32);
            }
            text.push_str(&fold(c.encode_utf8(&mut [0; 4])));
            prev = c;
        }
        Name { text, starts }
    }
    fn at(&self, i: usize) -> &str {
        &self.text[self.starts[i] as usize..]
    }
}

/// 0..=100, or `None` when it does not fit. `q` must be folded and trimmed.
pub fn score(q: &str, n: &Name) -> Option<f32> {
    if q.is_empty() || n.text.is_empty() {
        return None;
    }
    // Among equals, the shorter name is the better guess.
    let extra = (n.text.len().saturating_sub(q.len()) as f32 * 0.12).min(6.);
    if n.text == q {
        return Some(100.);
    }
    if n.text.starts_with(q) {
        return Some(92. - extra);
    }
    let word = (0..n.starts.len()).any(|i| n.at(i).starts_with(q));
    if word {
        return Some(82. - extra);
    }
    let mut tokens = q.split_whitespace();
    if q.contains(' ') && tokens.all(|t| (0..n.starts.len()).any(|i| n.at(i).starts_with(t))) {
        return Some(76. - extra);
    }
    let compact: String = q.chars().filter(|c| c.is_alphanumeric()).collect();
    if compact.len() >= 2 {
        if let Some(cost) = pieces(&compact, n, 0, 0) {
            return Some(74. - cost as f32 * 5. - extra);
        }
    }
    if q.len() >= 2 && n.text.contains(q) {
        return Some(56. - extra);
    }
    if compact.len() >= 4 {
        if (0..n.starts.len()).any(|i| one_off(&compact, n.at(i))) {
            return Some(46. - extra);
        }
        return scattered(&compact, &n.text).map(|s| s - extra);
    }
    None
}

/// The query split over the starts of words, in order: "vscode" = V|isual S|tudio Code. Returns how
/// many words were passed over.
fn pieces(q: &str, n: &Name, word: usize, skipped: u32) -> Option<u32> {
    if q.is_empty() {
        return Some(skipped);
    }
    if word >= n.starts.len().min(10) || skipped > 3 {
        return None;
    }
    let end = n.starts.get(word + 1).map_or(n.text.len(), |e| *e as usize);
    let w = &n.text[n.starts[word] as usize..end];
    let common = q.bytes().zip(w.bytes()).take_while(|(a, b)| a == b).count();
    // Longest piece first: it is nearly always the right one.
    for k in (1..=common).rev() {
        if q.is_char_boundary(k) {
            if let Some(s) = pieces(&q[k..], n, word + 1, skipped) {
                return Some(s);
            }
        }
    }
    pieces(q, n, word + 1, skipped + 1)
}

/// One wrong, missing, extra or swapped letter against the start of `w`. The first letter must be
/// right: people rarely miss that one.
fn one_off(q: &str, w: &str) -> bool {
    let (q, w) = (q.as_bytes(), w.as_bytes());
    if q.first() != w.first() {
        return false;
    }
    let i = q.iter().zip(w).take_while(|(a, b)| a == b).count();
    let ok = |a: Option<&[u8]>, b: Option<&[u8]>| matches!((a, b), (Some(a), Some(b)) if b.starts_with(a));
    i == q.len()
        || ok(q.get(i + 1..), w.get(i + 1..))
        || ok(q.get(i + 1..), w.get(i..))
        || ok(q.get(i..), w.get(i + 1..))
        || (w.len() > i + 1 && q.len() > i + 1 && q[i] == w[i + 1] && q[i + 1] == w[i] && ok(q.get(i + 2..), w.get(i + 2..)))
}

/// All letters in order somewhere, not too far apart.
fn scattered(q: &str, t: &str) -> Option<f32> {
    let (mut it, mut first, mut last) = (t.bytes().enumerate(), None, 0);
    for b in q.bytes() {
        let (i, _) = it.find(|(_, c)| *c == b)?;
        first.get_or_insert(i);
        last = i;
    }
    let gaps = (last - first? + 1 - q.len()) as f32;
    (gaps <= q.len() as f32).then(|| 38. - gaps * 2.)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn best<'a>(q: &str, names: &[&'a str]) -> Vec<&'a str> {
        let mut v: Vec<_> = names.iter().filter_map(|n| Some((score(&fold(q), &Name::new(n))?, *n))).collect();
        v.sort_by(|a, b| b.0.total_cmp(&a.0));
        v.into_iter().map(|x| x.1).collect()
    }
    const APPS: [&str; 14] = [
        "Visual Studio Code", "Visual Studio 2022", "VLC media player", "Microsoft Edge", "PowerPoint", "Microsoft PowerToys", "Paint",
        "Adobe Photoshop 2026", "Photos", "Windows PowerShell", "Éditeur de texte", "Word", "WordPad", "Control Panel",
    ];
    #[test]
    fn ranking() {
        assert_eq!(best("vscode", &APPS)[0], "Visual Studio Code");
        assert_eq!(best("vsc", &APPS)[0], "Visual Studio Code");
        assert_eq!(best("visual code", &APPS), ["Visual Studio Code"]);
        assert_eq!(best("word", &APPS)[..2], ["Word", "WordPad"]);
        assert_eq!(best("pho", &APPS)[..2], ["Photos", "Adobe Photoshop 2026"]);
        assert_eq!(best("pp", &APPS)[0], "PowerPoint");
        assert_eq!(best("edge", &APPS)[0], "Microsoft Edge");
        assert_eq!(best("editeur", &APPS), ["Éditeur de texte"]);
        assert_eq!(best("ph 26", &APPS), [""; 0]);
        assert_eq!(best("ps 2026", &APPS), [""; 0]);
    }
    #[test]
    fn typing_mistakes() {
        for q in ["phtos", "photso", "photoz", "phootos"] {
            assert_eq!(best(q, &APPS)[0], "Photos", "{q}");
        }
        assert!(best("zzzz", &APPS).is_empty());
    }
    #[test]
    fn any_script_is_safe() {
        for n in ["日本語 アプリ", "Ελληνικά", "🎮 Game", "İstanbul", "ﬃ", ""] {
            for q in ["a", "ga", "日本", "istan", "ελ", "🎮", "gmae", "é"] {
                let _ = score(&fold(q), &Name::new(n));
            }
        }
        assert_eq!(best("istanbul", &["İstanbul Kart"]).len(), 1);
        assert_eq!(best("日本", &["日本語 アプリ"]).len(), 1);
        assert_eq!(fold("Straße Łódź Việt"), "strasse lodz viet");
    }
}
