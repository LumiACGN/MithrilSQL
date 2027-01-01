use std::collections::HashSet;

use serde_json::Value;

use crate::engines::guard::check_read_only_sql;
use crate::error::{AppError, AppResult, ErrorCode};
use crate::models::{ClickHouseEstimate, ColumnMeta, ExplainBadge, MysqlExplainStep};

/// Validates that the SQL is a single read-only `SELECT` or `WITH` statement
/// safe to pass to `EXPLAIN`, returning the trimmed SQL without trailing `;`.
pub fn validate_explainable_sql(sql: &str) -> AppResult<String> {
    check_read_only_sql(sql)?;
    let trimmed = sql.trim().trim_end_matches(';').trim();
    if trimmed.is_empty() {
        return Err(AppError::new(
            ErrorCode::SqlError,
            "EXPLAIN 语句不能为空",
        ));
    }

    let first_word = extract_first_keyword(trimmed);
    if !matches!(first_word.as_str(), "SELECT" | "WITH" | "FROM") {
        return Err(AppError::new(
            ErrorCode::SqlError,
            "EXPLAIN 仅支持 SELECT、WITH 或 DuckDB FROM 查询语句",
        ));
    }
    Ok(trimmed.to_string())
}

fn extract_first_keyword(sql: &str) -> String {
    let bytes = sql.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() || b == b'(' {
            i += 1;
            continue;
        }
        // -- line comment
        if b == b'-' && i + 1 < bytes.len() && bytes[i + 1] == b'-' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // # line comment (MySQL)
        if b == b'#' {
            i += 1;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // /* block comment */
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        break;
    }

    let start = i;
    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
        i += 1;
    }
    sql[start..i].to_ascii_uppercase()
}

fn push_unique_badge(list: &mut Vec<ExplainBadge>, seen: &mut HashSet<String>, badge: ExplainBadge) {
    let key = format!("{}:{}", badge.level, badge.label);
    if seen.insert(key) {
        list.push(badge);
    }
}

fn analyze_mysql_badges(steps: &[MysqlExplainStep]) -> (Vec<ExplainBadge>, Vec<ExplainBadge>) {
    let mut warnings = Vec::new();
    let mut positives = Vec::new();
    let mut seen_w = HashSet::new();
    let mut seen_p = HashSet::new();

    for step in steps {
        let tbl = &step.table;
        if let Some(ref at) = step.access_type {
            let lower = at.to_ascii_lowercase();
            if lower == "all" {
                push_unique_badge(
                    &mut warnings,
                    &mut seen_w,
                    ExplainBadge {
                        level: "danger".to_string(),
                        label: format!("全表扫描 (ALL) · {tbl}"),
                        detail: step.rows.map(|r| format!("预估扫描 {r} 行")),
                    },
                );
            } else if matches!(lower.as_str(), "const" | "eq_ref" | "ref" | "system") {
                push_unique_badge(
                    &mut positives,
                    &mut seen_p,
                    ExplainBadge {
                        level: "positive".to_string(),
                        label: format!("{lower} 命中索引 · {tbl}"),
                        detail: step.key.clone(),
                    },
                );
            }
        }
        if let Some(ref extra) = step.extra {
            let lower = extra.to_ascii_lowercase();
            if lower.contains("using filesort") {
                push_unique_badge(
                    &mut warnings,
                    &mut seen_w,
                    ExplainBadge {
                        level: "danger".to_string(),
                        label: format!("Using filesort · {tbl}"),
                        detail: Some("触发文件/内存排序，可考虑增加索引覆盖 ORDER BY".to_string()),
                    },
                );
            }
            if lower.contains("using temporary") {
                push_unique_badge(
                    &mut warnings,
                    &mut seen_w,
                    ExplainBadge {
                        level: "danger".to_string(),
                        label: format!("Using temporary · {tbl}"),
                        detail: Some("创建临时表，常见于 GROUP BY / DISTINCT 未命中索引".to_string()),
                    },
                );
            }
            if lower.contains("using index") && !lower.contains("using index condition") {
                push_unique_badge(
                    &mut positives,
                    &mut seen_p,
                    ExplainBadge {
                        level: "positive".to_string(),
                        label: format!("覆盖索引 (Using index) · {tbl}"),
                        detail: step.key.clone(),
                    },
                );
            }
        }
    }

    (warnings, positives)
}

fn value_as_u64(v: &Value) -> Option<u64> {
    match v {
        Value::Number(n) => n.as_u64().or_else(|| n.as_f64().map(|f| f.max(0.0) as u64)),
        Value::String(s) => s.trim().parse::<u64>().ok(),
        _ => None,
    }
}

fn value_as_f64(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().trim_end_matches('%').parse::<f64>().ok(),
        _ => None,
    }
}

fn value_as_opt_string(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.clone()),
        Value::Array(arr) => {
            let parts: Vec<String> = arr
                .iter()
                .filter_map(|item| item.as_str().map(ToOwned::to_owned))
                .collect();
            if parts.is_empty() {
                None
            } else {
                Some(parts.join(", "))
            }
        }
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn collect_mysql_json_node(
    node: &Value,
    select_id: Option<String>,
    pending_extra: &[&'static str],
    steps: &mut Vec<MysqlExplainStep>,
) {
    let Some(obj) = node.as_object() else {
        if let Some(arr) = node.as_array() {
            for item in arr {
                collect_mysql_json_node(item, select_id.clone(), pending_extra, steps);
            }
        }
        return;
    };

    let current_id = obj
        .get("select_id")
        .and_then(value_as_u64)
        .map(|n| n.to_string())
        .or(select_id);

    let mut local_extra: Vec<&'static str> = pending_extra.to_vec();
    if obj.get("using_filesort").and_then(Value::as_bool) == Some(true)
        && !local_extra.contains(&"Using filesort")
    {
        local_extra.push("Using filesort");
    }
    if obj.get("using_temporary_table").and_then(Value::as_bool) == Some(true)
        && !local_extra.contains(&"Using temporary")
    {
        local_extra.push("Using temporary");
    }

    if let Some(table_val) = obj.get("table").and_then(Value::as_object) {
        let mut extras: Vec<String> = local_extra.iter().map(|s| (*s).to_string()).collect();
        if table_val.get("using_index").and_then(Value::as_bool) == Some(true) {
            extras.push("Using index".to_string());
        }
        if table_val.get("using_join_buffer").is_some() {
            extras.push("Using join buffer".to_string());
        }
        if table_val.get("attached_condition").is_some() {
            extras.push("Using where".to_string());
        }

        let cost = table_val
            .get("cost_info")
            .and_then(Value::as_object)
            .and_then(|c| {
                c.get("prefix_cost")
                    .or_else(|| c.get("read_cost"))
                    .and_then(value_as_opt_string)
            });

        steps.push(MysqlExplainStep {
            id: current_id.clone(),
            select_type: None,
            table: table_val
                .get("table_name")
                .and_then(Value::as_str)
                .unwrap_or("(table)")
                .to_string(),
            access_type: table_val.get("access_type").and_then(value_as_opt_string),
            possible_keys: table_val.get("possible_keys").and_then(value_as_opt_string),
            key: table_val.get("key").and_then(value_as_opt_string),
            key_len: table_val.get("key_length").and_then(value_as_opt_string),
            rows: table_val
                .get("rows_examined_per_scan")
                .or_else(|| table_val.get("rows"))
                .and_then(value_as_u64),
            filtered: table_val.get("filtered").and_then(value_as_f64),
            extra: if extras.is_empty() {
                None
            } else {
                Some(extras.join("; "))
            },
            cost,
        });

        if let Some(mat) = table_val.get("materialized_from_subquery") {
            collect_mysql_json_node(mat, current_id.clone(), &[], steps);
        }
        if let Some(sub) = table_val.get("attached_subqueries") {
            collect_mysql_json_node(sub, current_id.clone(), &[], steps);
        }
        return;
    }

    for key in [
        "query_block",
        "ordering_operation",
        "grouping_operation",
        "duplicates_removal",
        "nested_loop",
        "union_result",
        "query_specifications",
        "attached_subqueries",
        "optimized_away_subqueries",
        "materialized_from_subquery",
    ] {
        if let Some(child) = obj.get(key) {
            // Propagate filesort / temporary flags only within the current block wrapper.
            let propagate = if matches!(
                key,
                "query_block"
                    | "ordering_operation"
                    | "grouping_operation"
                    | "duplicates_removal"
                    | "nested_loop"
                    | "table"
            ) {
                &local_extra[..]
            } else {
                &[]
            };
            collect_mysql_json_node(child, current_id.clone(), propagate, steps);
        }
    }
}

pub fn parse_mysql_explain_json(
    raw_json: &str,
) -> AppResult<(Vec<MysqlExplainStep>, Vec<ExplainBadge>, Vec<ExplainBadge>)> {
    let val: Value = serde_json::from_str(raw_json).map_err(|e| {
        AppError::new(
            ErrorCode::SqlError,
            format!("解析 MySQL EXPLAIN JSON 失败: {e}"),
        )
    })?;
    let mut steps = Vec::new();
    collect_mysql_json_node(&val, None, &[], &mut steps);
    let (warnings, positives) = analyze_mysql_badges(&steps);
    Ok((steps, warnings, positives))
}

pub fn parse_mysql_explain_table(
    columns: &[ColumnMeta],
    rows: &[Vec<Option<String>>],
) -> (Vec<MysqlExplainStep>, Vec<ExplainBadge>, Vec<ExplainBadge>) {
    let find_col = |target: &str| -> Option<usize> {
        columns
            .iter()
            .position(|c| c.name.eq_ignore_ascii_case(target))
    };

    let idx_id = find_col("id");
    let idx_sel = find_col("select_type");
    let idx_tbl = find_col("table");
    let idx_type = find_col("type");
    let idx_pos_keys = find_col("possible_keys");
    let idx_key = find_col("key");
    let idx_key_len = find_col("key_len");
    let idx_rows = find_col("rows");
    let idx_filtered = find_col("filtered");
    let idx_extra = find_col("extra");

    let mut steps = Vec::with_capacity(rows.len());
    for row in rows {
        let get = |idx: Option<usize>| -> Option<String> {
            idx.and_then(|i| row.get(i)).and_then(|c| c.clone())
        };
        steps.push(MysqlExplainStep {
            id: get(idx_id),
            select_type: get(idx_sel),
            table: get(idx_tbl).unwrap_or_else(|| "(table)".to_string()),
            access_type: get(idx_type),
            possible_keys: get(idx_pos_keys),
            key: get(idx_key),
            key_len: get(idx_key_len),
            rows: get(idx_rows).and_then(|s| s.trim().parse::<u64>().ok()),
            filtered: get(idx_filtered).and_then(|s| s.trim().parse::<f64>().ok()),
            extra: get(idx_extra),
            cost: None,
        });
    }

    let (warnings, positives) = analyze_mysql_badges(&steps);
    (steps, warnings, positives)
}

pub fn parse_clickhouse_estimate(
    columns: &[ColumnMeta],
    rows: &[Vec<Option<String>>],
) -> Option<ClickHouseEstimate> {
    if rows.is_empty() {
        return None;
    }
    let find_col = |target: &str| -> Option<usize> {
        columns
            .iter()
            .position(|c| c.name.eq_ignore_ascii_case(target))
    };
    let idx_db = find_col("database");
    let idx_tb = find_col("table");
    let idx_parts = find_col("parts");
    let idx_rows = find_col("rows");
    let idx_marks = find_col("marks");

    let mut parts = 0u64;
    let mut marks = 0u64;
    let mut total_rows = 0u64;
    let mut tables = Vec::new();

    for row in rows {
        let get = |idx: Option<usize>| -> Option<&str> {
            idx.and_then(|i| row.get(i)).and_then(|v| v.as_deref())
        };
        if let Some(p) = get(idx_parts).and_then(|s| s.parse::<u64>().ok()) {
            parts = parts.saturating_add(p);
        }
        if let Some(m) = get(idx_marks).and_then(|s| s.parse::<u64>().ok()) {
            marks = marks.saturating_add(m);
        }
        if let Some(r) = get(idx_rows).and_then(|s| s.parse::<u64>().ok()) {
            total_rows = total_rows.saturating_add(r);
        }
        if let Some(tb) = get(idx_tb) {
            let full = match get(idx_db) {
                Some(db) if !db.is_empty() => format!("{db}.{tb}"),
                _ => tb.to_string(),
            };
            if !tables.contains(&full) {
                tables.push(full);
            }
        }
    }

    Some(ClickHouseEstimate {
        parts,
        marks,
        rows: total_rows,
        tables,
    })
}

pub fn analyze_clickhouse_plan_badges(
    plan_text: &str,
    est: Option<&ClickHouseEstimate>,
) -> (Vec<ExplainBadge>, Vec<ExplainBadge>) {
    let mut warnings = Vec::new();
    let mut positives = Vec::new();
    let mut seen_w = HashSet::new();
    let mut seen_p = HashSet::new();

    let mut current_index = String::new();
    for line in plan_text.lines() {
        let trimmed = line.trim();
        if matches!(trimmed, "PrimaryKey" | "Skip" | "MinMax" | "Partition") {
            current_index = trimmed.to_string();
            continue;
        }
        if let Some(pos) = trimmed.find("Granules:") {
            let ratio_part = trimmed[pos + "Granules:".len()..].trim();
            let mut split = ratio_part.split('/');
            if let (Some(a_str), Some(b_str)) = (split.next(), split.next()) {
                let a_clean: String = a_str.chars().take_while(|c| c.is_ascii_digit()).collect();
                let b_clean: String = b_str.chars().take_while(|c| c.is_ascii_digit()).collect();
                if let (Ok(used), Ok(total)) = (a_clean.parse::<u64>(), b_clean.parse::<u64>()) {
                    let idx_label = if current_index.is_empty() {
                        "Index".to_string()
                    } else {
                        current_index.clone()
                    };
                    if total > 0 && used < total {
                        push_unique_badge(
                            &mut positives,
                            &mut seen_p,
                            ExplainBadge {
                                level: "positive".to_string(),
                                label: format!("{idx_label} 剪枝命中 ({used}/{total})"),
                                detail: Some("成功过滤无效数据颗粒".to_string()),
                            },
                        );
                    } else if total > 10 && used == total {
                        push_unique_badge(
                            &mut warnings,
                            &mut seen_w,
                            ExplainBadge {
                                level: "warn".to_string(),
                                label: format!("{idx_label} 全量扫描 ({used}/{total})"),
                                detail: Some("未触发有效剪枝，建议检查排序键/分区键条件".to_string()),
                            },
                        );
                    }
                }
            }
        }
    }

    if let Some(e) = est {
        if e.rows >= 10_000_000 {
            push_unique_badge(
                &mut warnings,
                &mut seen_w,
                ExplainBadge {
                    level: "danger".to_string(),
                    label: format!("预估扫描行数偏高 ({} 行)", e.rows),
                    detail: Some("建议增加时间分区或主键过滤条件".to_string()),
                },
            );
        }
        if e.parts >= 100 {
            push_unique_badge(
                &mut warnings,
                &mut seen_w,
                ExplainBadge {
                    level: "warn".to_string(),
                    label: format!("扫描 Parts 较多 ({} 个)", e.parts),
                    detail: Some("活跃分片过多可能影响查询 IO 延迟".to_string()),
                },
            );
        }
    }

    (warnings, positives)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::LogicalType;

    #[test]
    fn validates_explainable_sql_and_blocks_writes() {
        let ok = validate_explainable_sql("  -- comment\n  /* multi */ SELECT * FROM t; ").unwrap();
        assert_eq!(ok, "-- comment\n  /* multi */ SELECT * FROM t");
        let with_ok = validate_explainable_sql("WITH cte AS (SELECT 1) SELECT * FROM cte").unwrap();
        assert!(with_ok.starts_with("WITH"));
        let from_ok = validate_explainable_sql("FROM 'events.parquet' WHERE id > 1").unwrap();
        assert!(from_ok.starts_with("FROM"));
        assert!(validate_explainable_sql("DELETE FROM t WHERE id = 1").is_err());
        assert!(validate_explainable_sql("SHOW TABLES").is_err());
        assert!(validate_explainable_sql("SELECT 1; DROP TABLE t").is_err());
    }

    #[test]
    fn parses_mysql_explain_json_badges() {
        let json = r#"{
            "query_block": {
                "select_id": 1,
                "ordering_operation": {
                    "using_filesort": true,
                    "using_temporary_table": true,
                    "nested_loop": [
                        {
                            "table": {
                                "table_name": "orders",
                                "access_type": "ALL",
                                "rows_examined_per_scan": 12000,
                                "filtered": 10.0,
                                "cost_info": { "read_cost": "1250.5" }
                            }
                        },
                        {
                            "table": {
                                "table_name": "users",
                                "access_type": "eq_ref",
                                "key": "PRIMARY",
                                "key_length": "8",
                                "rows_examined_per_scan": 1,
                                "filtered": 100.0,
                                "using_index": true
                            }
                        }
                    ]
                }
            }
        }"#;
        let (steps, warnings, positives) = parse_mysql_explain_json(json).unwrap();
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0].table, "orders");
        assert_eq!(steps[0].access_type.as_deref(), Some("ALL"));
        assert_eq!(steps[0].rows, Some(12000));
        assert!(warnings.iter().any(|b| b.label.contains("ALL")));
        assert!(warnings.iter().any(|b| b.label.contains("filesort")));
        assert!(warnings.iter().any(|b| b.label.contains("temporary")));
        assert!(positives.iter().any(|b| b.label.contains("eq_ref")));
        assert!(positives.iter().any(|b| b.label.contains("Using index")));
    }

    #[test]
    fn parses_mysql_explain_table_fallback() {
        let cols = vec![
            ColumnMeta { name: "id".into(), raw_type: "bigint".into(), logical_type: LogicalType::Integer, nullable: true },
            ColumnMeta { name: "select_type".into(), raw_type: "varchar".into(), logical_type: LogicalType::String, nullable: true },
            ColumnMeta { name: "table".into(), raw_type: "varchar".into(), logical_type: LogicalType::String, nullable: true },
            ColumnMeta { name: "type".into(), raw_type: "varchar".into(), logical_type: LogicalType::String, nullable: true },
            ColumnMeta { name: "key".into(), raw_type: "varchar".into(), logical_type: LogicalType::String, nullable: true },
            ColumnMeta { name: "rows".into(), raw_type: "bigint".into(), logical_type: LogicalType::Integer, nullable: true },
            ColumnMeta { name: "Extra".into(), raw_type: "varchar".into(), logical_type: LogicalType::String, nullable: true },
        ];
        let rows = vec![vec![
            Some("1".into()),
            Some("SIMPLE".into()),
            Some("logs".into()),
            Some("ref".into()),
            Some("idx_created".into()),
            Some("42".into()),
            Some("Using index".into()),
        ]];
        let (steps, warnings, positives) = parse_mysql_explain_table(&cols, &rows);
        assert_eq!(steps.len(), 1);
        assert_eq!(steps[0].key.as_deref(), Some("idx_created"));
        assert!(warnings.is_empty());
        assert_eq!(positives.len(), 2);
    }

    #[test]
    fn parses_clickhouse_estimate_and_pruning_badges() {
        let cols = vec![
            ColumnMeta { name: "database".into(), raw_type: "String".into(), logical_type: LogicalType::String, nullable: false },
            ColumnMeta { name: "table".into(), raw_type: "String".into(), logical_type: LogicalType::String, nullable: false },
            ColumnMeta { name: "parts".into(), raw_type: "UInt64".into(), logical_type: LogicalType::Unsigned, nullable: false },
            ColumnMeta { name: "rows".into(), raw_type: "UInt64".into(), logical_type: LogicalType::Unsigned, nullable: false },
            ColumnMeta { name: "marks".into(), raw_type: "UInt64".into(), logical_type: LogicalType::Unsigned, nullable: false },
        ];
        let rows = vec![vec![
            Some("analytics".into()),
            Some("events".into()),
            Some("12".into()),
            Some("50000".into()),
            Some("8".into()),
        ]];
        let est = parse_clickhouse_estimate(&cols, &rows).unwrap();
        assert_eq!(est.parts, 12);
        assert_eq!(est.marks, 8);
        assert_eq!(est.rows, 50000);
        assert_eq!(est.tables, vec!["analytics.events"]);

        let plan = "ReadFromMergeTree (analytics.events)\n  Indexes:\n    PrimaryKey\n      Granules: 8/120\n";
        let (warnings, positives) = analyze_clickhouse_plan_badges(plan, Some(&est));
        assert!(warnings.is_empty());
        assert!(positives.iter().any(|b| b.label.contains("PrimaryKey") && b.label.contains("8/120")));
    }
}
