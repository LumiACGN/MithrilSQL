use crate::error::{AppError, ErrorCode};

pub const READ_ONLY_BLOCKED_MSG: &str =
    "当前连接已开启只读保护，如需执行请在连接设置中临时关闭";

#[derive(Debug, Clone, PartialEq, Eq)]
struct DepthToken {
    word: String,
    depth: usize,
}

fn read_only_error() -> AppError {
    AppError::new(ErrorCode::ReadOnlyBlocked, READ_ONLY_BLOCKED_MSG)
}

/// Splits SQL into top-level statements separated by `;` outside quotes and comments,
/// returning depth-0 uppercase keyword/word tokens for each non-empty statement.
fn tokenize_statements(sql: &str) -> Vec<Vec<DepthToken>> {
    let bytes = sql.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut depth: usize = 0;
    let mut in_single = false;
    let mut in_double = false;
    let mut in_backtick = false;
    let mut in_line_comment = false;
    let mut in_block_comment = false;

    let mut statements: Vec<Vec<DepthToken>> = Vec::new();
    let mut current: Vec<DepthToken> = Vec::new();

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

        // Statement terminator
        if b == b';' {
            if !current.is_empty() {
                statements.push(std::mem::take(&mut current));
            }
            depth = 0;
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

        if b == b'=' && depth == 0 {
            current.push(DepthToken {
                word: "=".to_string(),
                depth,
            });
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
                current.push(DepthToken { word, depth });
            }
            continue;
        }

        i += 1;
    }

    if !current.is_empty() {
        statements.push(current);
    }

    statements
}

fn contains_write_keyword(tokens: &[DepthToken]) -> bool {
    tokens.iter().any(|t| {
        t.depth == 0
            && matches!(
                t.word.as_str(),
                "INSERT"
                    | "UPDATE"
                    | "DELETE"
                    | "REPLACE"
                    | "MERGE"
                    | "CREATE"
                    | "DROP"
                    | "ALTER"
                    | "TRUNCATE"
                    | "RENAME"
                    | "COPY"
                    | "ATTACH"
                    | "DETACH"
                    | "INSTALL"
                    | "LOAD"
                    | "EXPORT"
                    | "GRANT"
                    | "REVOKE"
            )
    })
}

fn has_select_side_effect(tokens: &[DepthToken]) -> bool {
    tokens.windows(2).any(|w| {
        (w[0].word == "INTO" && (w[1].word == "OUTFILE" || w[1].word == "DUMPFILE"))
            || (w[0].word == "FOR" && w[1].word == "UPDATE")
            || (w[0].word == "LOCK" && w[1].word == "IN")
    })
}

/// Validates that every statement in `sql` is safe to run on a Read-Only connection.
/// Never logs raw SQL text.
pub fn check_read_only_sql(sql: &str) -> Result<(), AppError> {
    let statements = tokenize_statements(sql);
    for tokens in statements {
        let Some(first) = tokens.first() else {
            continue;
        };

        let allowed_lead = matches!(
            first.word.as_str(),
            "SELECT"
                | "WITH"
                | "SHOW"
                | "DESCRIBE"
                | "DESC"
                | "EXPLAIN"
                | "USE"
                | "PRAGMA"
                | "SUMMARIZE"
                | "FROM"
                | "VALUES"
                | "TABLE"
        );
        if !allowed_lead {
            return Err(read_only_error());
        }

        match first.word.as_str() {
            "WITH" => {
                if contains_write_keyword(&tokens) || has_select_side_effect(&tokens) {
                    return Err(read_only_error());
                }
            }
            "SELECT" => {
                if has_select_side_effect(&tokens) {
                    return Err(read_only_error());
                }
            }
            "PRAGMA" => {
                if tokens.iter().any(|t| t.word == "=") || contains_write_keyword(&tokens[1..]) {
                    return Err(read_only_error());
                }
            }
            "EXPLAIN" => {
                if tokens.get(1).map(|t| t.word.as_str()) == Some("ANALYZE")
                    && contains_write_keyword(&tokens[1..])
                {
                    return Err(read_only_error());
                }
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_safe_read_only_queries_and_ignores_strings_or_comments() {
        assert!(check_read_only_sql("SELECT * FROM users").is_ok());
        assert!(check_read_only_sql("SELECT 'DROP TABLE users' AS txt").is_ok());
        assert!(check_read_only_sql("/* multi\nline */ -- note\nSELECT 1").is_ok());
        assert!(check_read_only_sql("WITH cte AS (SELECT 1) SELECT * FROM cte").is_ok());
        assert!(check_read_only_sql("SHOW TABLES").is_ok());
        assert!(check_read_only_sql("DESCRIBE users").is_ok());
        assert!(check_read_only_sql("DESC users").is_ok());
        assert!(check_read_only_sql("EXPLAIN SELECT * FROM users").is_ok());
        assert!(check_read_only_sql("USE app_core").is_ok());
        assert!(check_read_only_sql("SUMMARIZE SELECT * FROM events").is_ok());
        assert!(check_read_only_sql("PRAGMA table_info('users')").is_ok());
        assert!(check_read_only_sql("PRAGMA database_size").is_ok());
    }

    #[test]
    fn blocks_write_ddl_commented_delete_and_statement_smuggling() {
        let cases = [
            "/* multi\nline */\nDELETE FROM users WHERE id = 1",
            "-- comment\nUPDATE users SET name = 'a' WHERE id = 1",
            "DROP TABLE users",
            "TRUNCATE TABLE users",
            "ALTER TABLE users ADD COLUMN x INT",
            "INSERT INTO users VALUES (1)",
            "WITH cte AS (SELECT 1) DELETE FROM users",
            "WITH cte AS (SELECT 1) INSERT INTO users SELECT * FROM cte",
            "SELECT 1; DROP TABLE users",
            "SELECT * FROM users INTO OUTFILE '/tmp/x'",
            "SELECT * FROM users FOR UPDATE",
            "EXPLAIN ANALYZE DELETE FROM users WHERE id = 1",
            "PRAGMA threads = 4",
            "PRAGMA memory_limit='2GB'",
            "INSTALL httpfs",
            "LOAD httpfs",
            "EXPORT DATABASE '/tmp/out'",
        ];
        for sql in cases {
            let err = check_read_only_sql(sql).expect_err(&format!("expected block for: {sql}"));
            assert_eq!(err.code, ErrorCode::ReadOnlyBlocked);
            assert_eq!(err.message, READ_ONLY_BLOCKED_MSG);
        }
    }
}
