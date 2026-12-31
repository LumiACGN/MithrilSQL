/// Result of applying a default safety `LIMIT N+1` clause to a query.
#[derive(Debug, Clone)]
pub struct LimitTransform {
    /// SQL statement to send to the database engine.
    pub sql: String,
    /// Configured limit `N` if injected, else `None`.
    pub applied_limit: Option<u32>,
    /// Maximum number of rows to keep in memory (`N`). When the server yields
    /// row `N+1`, we mark `truncated = true` and stop reading immediately.
    pub fetch_limit: Option<usize>,
}

/// Top-level SQL keywords extracted while ignoring quotes, identifiers, and comments.
#[derive(Debug, Clone)]
struct TopToken {
    word: String,
    depth: usize,
}

fn tokenize_keywords(sql: &str) -> Vec<TopToken> {
    let bytes = sql.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut depth: usize = 0;
    let mut in_single = false;
    let mut in_double = false;
    let mut in_backtick = false;
    let mut in_line_comment = false;
    let mut in_block_comment = false;
    let mut tokens = Vec::new();

    while i < len {
        let b = bytes[i];
        let next = if i + 1 < len { bytes[i + 1] } else { 0 };

        if in_line_comment {
            if b == b'\n' {
                in_line_comment = false;
            }
            i += 1;
            continue;
        }
        if in_block_comment {
            if b == b'*' && next == b'/' {
                in_block_comment = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if in_single {
            if b == b'\\' && i + 1 < len {
                i += 2;
            } else if b == b'\'' && next == b'\'' {
                i += 2;
            } else {
                if b == b'\'' {
                    in_single = false;
                }
                i += 1;
            }
            continue;
        }
        if in_double {
            if b == b'\\' && i + 1 < len {
                i += 2;
            } else if b == b'"' && next == b'"' {
                i += 2;
            } else {
                if b == b'"' {
                    in_double = false;
                }
                i += 1;
            }
            continue;
        }
        if in_backtick {
            if b == b'`' && next == b'`' {
                i += 2;
            } else {
                if b == b'`' {
                    in_backtick = false;
                }
                i += 1;
            }
            continue;
        }

        // Comment starts
        if b == b'-' && next == b'-' {
            in_line_comment = true;
            i += 2;
            continue;
        }
        if b == b'#' {
            in_line_comment = true;
            i += 1;
            continue;
        }
        if b == b'/' && next == b'*' {
            in_block_comment = true;
            i += 2;
            continue;
        }

        // Quote starts
        if b == b'\'' {
            in_single = true;
            i += 1;
            continue;
        }
        if b == b'"' {
            in_double = true;
            i += 1;
            continue;
        }
        if b == b'`' {
            in_backtick = true;
            i += 1;
            continue;
        }

        if b == b'(' {
            depth += 1;
            i += 1;
            continue;
        }
        if b == b')' {
            depth = depth.saturating_sub(1);
            i += 1;
            continue;
        }

        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            if depth == 0 {
                let word = String::from_utf8_lossy(&bytes[start..i]).to_ascii_uppercase();
                tokens.push(TopToken { word, depth });
            }
            continue;
        }

        i += 1;
    }

    tokens
}

fn strip_trailing_semicolon(sql: &str) -> &str {
    let mut trimmed = sql.trim();
    while let Some(without) = trimmed.strip_suffix(';') {
        trimmed = without.trim_end();
    }
    trimmed
}

/// Injects `LIMIT {n+1}` on top-level `SELECT` / `WITH ... SELECT` statements
/// that do not already declare a top-level `LIMIT`, `FORMAT`, `INTO`, or locking clause.
pub fn apply_default_limit(raw_sql: &str, limit: Option<u32>) -> LimitTransform {
    let clean = strip_trailing_semicolon(raw_sql);
    let Some(n) = limit else {
        return LimitTransform {
            sql: clean.to_string(),
            applied_limit: None,
            fetch_limit: None,
        };
    };

    if clean.is_empty() || n == 0 {
        return LimitTransform {
            sql: clean.to_string(),
            applied_limit: None,
            fetch_limit: None,
        };
    }

    let tokens = tokenize_keywords(clean);
    let Some(first) = tokens.first() else {
        return LimitTransform {
            sql: clean.to_string(),
            applied_limit: None,
            fetch_limit: None,
        };
    };

    if first.word != "SELECT" && first.word != "WITH" {
        return LimitTransform {
            sql: clean.to_string(),
            applied_limit: None,
            fetch_limit: None,
        };
    }

    let has_blocking_clause = tokens.iter().any(|t| {
        t.depth == 0
            && matches!(
                t.word.as_str(),
                "LIMIT" | "FORMAT" | "OUTFILE" | "DUMPFILE" | "SETTINGS"
            )
    });

    // Skip MySQL locking clauses (`FOR UPDATE`, `LOCK IN SHARE MODE`)
    let has_locking_clause = tokens.windows(2).any(|w| {
        (w[0].word == "FOR" && (w[1].word == "UPDATE" || w[1].word == "SHARE"))
            || (w[0].word == "LOCK" && w[1].word == "IN")
    });

    if has_blocking_clause || has_locking_clause {
        return LimitTransform {
            sql: clean.to_string(),
            applied_limit: None,
            fetch_limit: None,
        };
    }

    // Also skip statements where `WITH` is actually a DDL/INSERT/UPDATE/DELETE body
    if first.word == "WITH"
        && tokens.iter().any(|t| {
            matches!(
                t.word.as_str(),
                "INSERT" | "UPDATE" | "DELETE" | "REPLACE"
            )
        })
    {
        return LimitTransform {
            sql: clean.to_string(),
            applied_limit: None,
            fetch_limit: None,
        };
    }

    let probe_limit = n.saturating_add(1);
    LimitTransform {
        sql: format!("{clean}\nLIMIT {probe_limit}"),
        applied_limit: Some(n),
        fetch_limit: Some(n as usize),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn injects_limit_plus_one_for_plain_select() {
        let out = apply_default_limit("SELECT * FROM users;", Some(200));
        assert_eq!(out.applied_limit, Some(200));
        assert_eq!(out.fetch_limit, Some(200));
        assert_eq!(out.sql, "SELECT * FROM users\nLIMIT 201");
    }

    #[test]
    fn respects_subquery_limit_and_still_injects_outer_limit() {
        let sql = "WITH cte AS (SELECT id FROM t LIMIT 5) SELECT * FROM cte;";
        let out = apply_default_limit(sql, Some(200));
        assert_eq!(out.applied_limit, Some(200));
        assert!(out.sql.ends_with("LIMIT 201"));
    }

    #[test]
    fn skips_when_top_level_limit_exists() {
        let sql = "SELECT * FROM users LIMIT 50;";
        let out = apply_default_limit(sql, Some(200));
        assert_eq!(out.applied_limit, None);
        assert_eq!(out.fetch_limit, None);
        assert_eq!(out.sql, "SELECT * FROM users LIMIT 50");
    }

    #[test]
    fn ignores_limit_inside_string_or_comment() {
        let sql = "-- LIMIT 10\nSELECT 'LIMIT 5' AS note FROM users";
        let out = apply_default_limit(sql, Some(100));
        assert_eq!(out.applied_limit, Some(100));
        assert!(out.sql.ends_with("LIMIT 101"));
    }

    #[test]
    fn skips_non_select_and_clickhouse_format_and_none() {
        let upd = apply_default_limit("UPDATE users SET a = 1", Some(200));
        assert_eq!(upd.applied_limit, None);

        let show = apply_default_limit("SHOW TABLES", Some(200));
        assert_eq!(show.applied_limit, None);

        let ch_fmt = apply_default_limit("SELECT 1 FORMAT JSON", Some(200));
        assert_eq!(ch_fmt.applied_limit, None);

        let unlimited = apply_default_limit("SELECT * FROM users", None);
        assert_eq!(unlimited.applied_limit, None);
        assert_eq!(unlimited.fetch_limit, None);
    }
}
