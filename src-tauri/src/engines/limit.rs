/// Result of inspecting a query to determine its streaming safety limit
/// **without** rewriting the user's original SQL statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LimitPolicy {
    /// Trimmed SQL statement without trailing semicolons — NEVER rewritten.
    pub sql: String,
    /// Configured limit `N` when a read query lacks a top-level `LIMIT`, else `None`.
    pub applied_limit: Option<u32>,
    /// Maximum number of rows to retain in memory (`N`). The streaming reader
    /// reads up to row `N + 1`: if row `N + 1` exists, it discards that row,
    /// sets `truncated = true`, and stops immediately.
    pub fetch_limit: Option<usize>,
    /// True for read-only result queries (`SELECT`, non-DML `WITH`, DuckDB `FROM` shorthand).
    pub is_read_query: bool,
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

/// Resolves the streaming/server safety row limit for a free SQL statement
/// without modifying the SQL text itself.
pub fn resolve_limit_policy(raw_sql: &str, configured_limit: Option<u32>) -> LimitPolicy {
    let clean = strip_trailing_semicolon(raw_sql);
    if clean.is_empty() {
        return LimitPolicy {
            sql: String::new(),
            applied_limit: None,
            fetch_limit: None,
            is_read_query: false,
        };
    }

    let tokens = tokenize_keywords(clean);
    let Some(first) = tokens.first() else {
        return LimitPolicy {
            sql: clean.to_string(),
            applied_limit: None,
            fetch_limit: None,
            is_read_query: false,
        };
    };

    // Determine whether this is a read query (SELECT / non-DML WITH / DuckDB `FROM tbl` shorthand)
    let is_with_dml = first.word == "WITH"
        && tokens.iter().any(|t| {
            t.depth == 0
                && matches!(t.word.as_str(), "INSERT" | "UPDATE" | "DELETE" | "REPLACE")
        });
    let is_read_query =
        matches!(first.word.as_str(), "SELECT" | "FROM") || (first.word == "WITH" && !is_with_dml);

    if !is_read_query {
        return LimitPolicy {
            sql: clean.to_string(),
            applied_limit: None,
            fetch_limit: None,
            is_read_query: false,
        };
    }

    let Some(n) = configured_limit.filter(|&v| v > 0) else {
        return LimitPolicy {
            sql: clean.to_string(),
            applied_limit: None,
            fetch_limit: None,
            is_read_query: true,
        };
    };

    let has_blocking_clause = tokens.iter().any(|t| {
        t.depth == 0
            && matches!(t.word.as_str(), "LIMIT" | "OUTFILE" | "DUMPFILE")
    });

    // Skip MySQL locking clauses (`FOR UPDATE`, `LOCK IN SHARE MODE`)
    let has_locking_clause = tokens.windows(2).any(|w| {
        (w[0].word == "FOR" && (w[1].word == "UPDATE" || w[1].word == "SHARE"))
            || (w[0].word == "LOCK" && w[1].word == "IN")
    });

    if has_blocking_clause || has_locking_clause {
        return LimitPolicy {
            sql: clean.to_string(),
            applied_limit: None,
            fetch_limit: None,
            is_read_query: true,
        };
    }

    LimitPolicy {
        sql: clean.to_string(),
        applied_limit: Some(n),
        fetch_limit: Some(n as usize),
        is_read_query: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_plain_select_verbatim_and_returns_limit_policy() {
        let out = resolve_limit_policy("SELECT * FROM users;", Some(200));
        assert_eq!(out.sql, "SELECT * FROM users");
        assert_eq!(out.applied_limit, Some(200));
        assert_eq!(out.fetch_limit, Some(200));
        assert!(out.is_read_query);
    }

    #[test]
    fn respects_subquery_limit_without_rewriting_outer_sql() {
        let sql = "WITH cte AS (SELECT id FROM t LIMIT 5) SELECT * FROM cte;";
        let out = resolve_limit_policy(sql, Some(200));
        assert_eq!(out.sql, "WITH cte AS (SELECT id FROM t LIMIT 5) SELECT * FROM cte");
        assert_eq!(out.applied_limit, Some(200));
        assert_eq!(out.fetch_limit, Some(200));
        assert!(out.is_read_query);
    }

    #[test]
    fn respects_explicit_top_level_limit() {
        let sql = "SELECT * FROM users LIMIT 5000;";
        let out = resolve_limit_policy(sql, Some(200));
        assert_eq!(out.sql, "SELECT * FROM users LIMIT 5000");
        assert_eq!(out.applied_limit, None);
        assert_eq!(out.fetch_limit, None);
        assert!(out.is_read_query);
    }

    #[test]
    fn ignores_limit_inside_string_or_comment() {
        let sql = "-- LIMIT 10\nSELECT 'LIMIT 5' AS note FROM users";
        let out = resolve_limit_policy(sql, Some(100));
        assert_eq!(out.sql, sql);
        assert_eq!(out.applied_limit, Some(100));
        assert!(out.is_read_query);
    }

    #[test]
    fn detects_duckdb_from_shorthand() {
        let out = resolve_limit_policy("FROM users;", Some(200));
        assert_eq!(out.sql, "FROM users");
        assert_eq!(out.applied_limit, Some(200));
        assert!(out.is_read_query);
    }

    #[test]
    fn skips_non_read_queries_and_unlimited_mode() {
        let upd = resolve_limit_policy("UPDATE users SET a = 1", Some(200));
        assert_eq!(upd.applied_limit, None);
        assert!(!upd.is_read_query);

        let show = resolve_limit_policy("SHOW TABLES", Some(200));
        assert_eq!(show.applied_limit, None);
        assert!(!show.is_read_query);

        let with_ins = resolve_limit_policy("WITH cte AS (SELECT 1) INSERT INTO t SELECT * FROM cte", Some(200));
        assert_eq!(with_ins.applied_limit, None);
        assert!(!with_ins.is_read_query);

        let unlimited = resolve_limit_policy("SELECT * FROM users", None);
        assert_eq!(unlimited.applied_limit, None);
        assert_eq!(unlimited.fetch_limit, None);
        assert!(unlimited.is_read_query);
    }
}
