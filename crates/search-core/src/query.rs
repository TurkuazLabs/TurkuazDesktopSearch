// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/search-core/src/query.rs
// Amac: Sinirli dosya adi sorgusu, joker karakter ve harf esitligi.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.07 platformdan bagimsiz sorgu derleme ve eslestirme.
// Bagimli Oldugu Katman: Search Core

use std::borrow::Cow;
use std::path::Path;

pub const MAX_QUERY_UNITS: usize = 512;
const MAX_TERMS: usize = 16;
const MAX_EXTENSIONS: usize = 16;
const MAX_EXTENSION_UNITS: usize = 32;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CaseMode {
    #[default]
    Unicode,
    Turkish,
    Sensitive,
}

impl CaseMode {
    fn fold(self, value: &str) -> String {
        match self {
            Self::Unicode => value.to_lowercase(),
            Self::Turkish => value
                .chars()
                .map(|ch| match ch {
                    'I' => 'ı',
                    'İ' => 'i',
                    other => other,
                })
                .collect::<String>()
                .to_lowercase(),
            Self::Sensitive => value.to_owned(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum QueryError {
    TooLong,
    Syntax,
    TooManyTerms,
}

enum Term {
    Contains(String),
    Glob(String),
}

// @dev-id TDS-QUERY-003
// @purpose Prepare Unicode and Turkish keys once when a path is indexed.
// @reason Avoid converting Windows UTF-16 names and folding them on every Turkish query.
// @contract Keep one boxed UTF-8 buffer; append a Turkish variant only when different.
pub(crate) struct NameKeys {
    bytes: Box<str>,
    unicode_len: usize,
}

impl NameKeys {
    pub(crate) fn new(name: &str) -> Self {
        let mut text = CaseMode::Unicode.fold(name);
        let unicode_len = text.len();
        if name.contains('I') || name.contains('İ') {
            let turkish = CaseMode::Turkish.fold(name);
            if turkish != text {
                text.push_str(&turkish);
            }
        }
        Self {
            bytes: text.into_boxed_str(),
            unicode_len,
        }
    }

    pub(crate) fn unicode(&self) -> &str {
        &self.bytes[..self.unicode_len]
    }

    fn turkish(&self) -> &str {
        if self.unicode_len == self.bytes.len() {
            self.unicode()
        } else {
            &self.bytes[self.unicode_len..]
        }
    }
}

/// Compiled name predicate, independent of filesystem access and entry type.
/// The caller must enforce file-only semantics for an extension filter.
pub struct NameQuery {
    case: CaseMode,
    terms: Vec<Term>,
    extensions: Vec<String>,
}

impl NameQuery {
    /// Legacy literal substring behavior for existing API callers.
    pub fn literal(text: &str) -> Result<Self, QueryError> {
        if text.encode_utf16().count() > MAX_QUERY_UNITS {
            return Err(QueryError::TooLong);
        }
        let case = CaseMode::Unicode;
        let terms = if text.is_empty() {
            Vec::new()
        } else {
            vec![Term::Contains(case.fold(text))]
        };
        Ok(Self {
            case,
            terms,
            extensions: Vec::new(),
        })
    }

    // @dev-id TDS-QUERY-001
    // @purpose Parse a small bounded name-query grammar once per request.
    // @reason Avoid regex compilation and accidental interpretation as filesystem paths.
    // @contract AND terms, quoted literal phrases, whole-name globs, one ext: list.
    pub fn parse(text: &str, case: CaseMode) -> Result<Self, QueryError> {
        if text.encode_utf16().count() > MAX_QUERY_UNITS {
            return Err(QueryError::TooLong);
        }
        let mut query = Self {
            case,
            terms: Vec::new(),
            extensions: Vec::new(),
        };
        let mut chars = text.chars().peekable();
        let mut token_count = 0;
        loop {
            while chars.peek().is_some_and(|ch| ch.is_whitespace()) {
                chars.next();
            }
            let Some(first) = chars.next() else {
                break;
            };
            if token_count == MAX_TERMS {
                return Err(QueryError::TooManyTerms);
            }
            token_count += 1;
            let quoted = first == '"';
            let mut token = String::new();
            if quoted {
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some(ch) if !ch.is_control() => token.push(ch),
                        _ => return Err(QueryError::Syntax),
                    }
                }
                if token.is_empty() || chars.peek().is_some_and(|ch| !ch.is_whitespace()) {
                    return Err(QueryError::Syntax);
                }
            } else {
                token.push(first);
                while chars.peek().is_some_and(|ch| !ch.is_whitespace()) {
                    token.push(chars.next().unwrap());
                }
                if token.chars().any(|ch| ch == '"' || ch.is_control()) {
                    return Err(QueryError::Syntax);
                }
            }
            if !quoted
                && token
                    .get(..4)
                    .is_some_and(|prefix| prefix.eq_ignore_ascii_case("ext:"))
            {
                if !query.extensions.is_empty() {
                    return Err(QueryError::Syntax);
                }
                for extension in token[4..].split(',') {
                    let extension = extension.strip_prefix('.').unwrap_or(extension);
                    if extension.is_empty()
                        || extension.encode_utf16().count() > MAX_EXTENSION_UNITS
                        || !extension
                            .chars()
                            .all(|ch| ch.is_alphanumeric() || matches!(ch, '_' | '-' | '+'))
                    {
                        return Err(QueryError::Syntax);
                    }
                    if query.extensions.len() == MAX_EXTENSIONS {
                        return Err(QueryError::TooManyTerms);
                    }
                    query.extensions.push(case.fold(extension));
                }
                continue;
            }
            if !quoted && token.contains(':') {
                return Err(QueryError::Syntax);
            }
            let value = case.fold(&token);
            if !quoted && (value.contains('*') || value.contains('?')) {
                query.terms.push(Term::Glob(value));
            } else {
                query.terms.push(Term::Contains(value));
            }
        }
        Ok(query)
    }

    pub fn is_empty(&self) -> bool {
        self.terms.is_empty() && self.extensions.is_empty()
    }

    pub fn requires_file(&self) -> bool {
        !self.extensions.is_empty()
    }

    pub(crate) fn matches(&self, path: &Path, keys: &NameKeys) -> bool {
        if self.is_empty() {
            return false;
        }
        let name = match self.case {
            CaseMode::Unicode => Cow::Borrowed(keys.unicode()),
            CaseMode::Sensitive => {
                let Some(name) = path.file_name() else {
                    return false;
                };
                name.to_string_lossy()
            }
            CaseMode::Turkish => Cow::Borrowed(keys.turkish()),
        };
        if !self.extensions.is_empty() {
            let Some((stem, extension)) = name.rsplit_once('.') else {
                return false;
            };
            if stem.is_empty()
                || extension.is_empty()
                || !self.extensions.iter().any(|item| item == extension)
            {
                return false;
            }
        }
        self.terms.iter().all(|term| match term {
            Term::Contains(text) => name.contains(text.as_str()),
            Term::Glob(pattern) => glob(pattern, &name),
        })
    }
}

// @dev-id TDS-QUERY-002
// @purpose Match a whole filename using Unicode scalar wildcards.
// @reason Common prefix/suffix patterns stay cheap; no regex engine or recursion.
// @contract A question mark consumes one scalar of the chosen folded name;
// a star consumes zero or more. Retry only the most recent star.
fn glob(pattern: &str, name: &str) -> bool {
    if !pattern.contains('?') {
        let body = pattern.trim_matches('*');
        if !body.contains('*') {
            return match (pattern.starts_with('*'), pattern.ends_with('*')) {
                (true, true) => name.contains(body),
                (true, false) => name.ends_with(body),
                (false, true) => name.starts_with(body),
                (false, false) => name == body,
            };
        }
    }
    let mut p = 0;
    let mut n = 0;
    let mut star = None;
    while n < name.len() {
        let current = name[n..].chars().next().unwrap();
        match pattern[p..].chars().next() {
            Some('*') => {
                p += 1;
                star = Some((p, n));
            }
            Some(ch) if ch == '?' || ch == current => {
                p += ch.len_utf8();
                n += current.len_utf8();
            }
            _ => {
                let Some((after, matched)) = star else {
                    return false;
                };
                let Some(next) = name[matched..].chars().next() else {
                    return false;
                };
                n = matched + next.len_utf8();
                p = after;
                star = Some((after, n));
            }
        }
    }
    pattern[p..].bytes().all(|byte| byte == b'*')
}

#[cfg(test)]
mod tests;
