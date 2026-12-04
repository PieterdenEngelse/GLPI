//! The report builder's SQL: a graphical choice of tables, columns,
//! conditions, grouping and sort, turned into one read-only SELECT.
//!
//! Generated here rather than in the browser so that nothing the page sends
//! reaches the SQL text unchecked: every table and column must exist in the
//! live catalogue (the schema map), every join must follow a real link
//! (GLPI's foreign-key naming rule, the same one the schema map draws), every
//! identifier is backtick-quoted and every value is a quoted, escaped
//! literal. The result still goes through `sql_reports::check` and the
//! read-only preview like hand-written SQL - the builder is a way to write a
//! query, not a way around the rules.
use std::collections::HashMap;

use serde::Deserialize;

use super::schema_map::{SchemaMap, Table};

#[derive(Debug, Clone, Deserialize)]
pub struct Spec {
    /// The starting table, alias `t0`.
    pub base: String,
    /// Further tables, aliases `t1`, `t2`... in this order.
    #[serde(default)]
    pub joins: Vec<Join>,
    pub columns: Vec<Pick>,
    #[serde(default)]
    pub filters: Vec<Filter>,
    /// AND (true) or OR (false) between the filters.
    #[serde(default = "yes")]
    pub match_all: bool,
    /// Leave out rows in the trash / templates, on every included table that
    /// has the column.
    #[serde(default = "yes")]
    pub exclude_deleted: bool,
    #[serde(default = "yes")]
    pub exclude_templates: bool,
    #[serde(default)]
    pub sort: Vec<Sort>,
    #[serde(default)]
    pub limit: Option<u32>,
}

fn yes() -> bool {
    true
}

/// A LEFT JOIN along one link.
///
/// `out`: `from.column` holds the id of a row in `table` (Computer ->
/// its Location). `in`: `table.column` holds the id of a row in `from`
/// (Location -> the Computers in it).
#[derive(Debug, Clone, Deserialize)]
pub struct Join {
    pub table: String,
    pub from: String,
    pub column: String,
    pub direction: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Pick {
    pub alias: String,
    pub column: String,
    /// none, count, count_distinct, sum, avg, min, max
    #[serde(default)]
    pub agg: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Filter {
    pub alias: String,
    pub column: String,
    pub op: String,
    #[serde(default)]
    pub value: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Sort {
    /// 1-based position in `columns`.
    pub position: usize,
    #[serde(default)]
    pub desc: bool,
}

fn q(id: &str) -> String {
    format!("`{}`", id.replace('`', "``"))
}

/// A string literal MariaDB reads back exactly: quote and backslash escaped.
fn lit(v: &str) -> String {
    format!("'{}'", v.replace('\\', "\\\\").replace('\'', "''"))
}

/// A LIKE pattern literal with the user's % and _ taken literally.
fn like(prefix: &str, v: &str, suffix: &str) -> String {
    let v = v
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("'{prefix}{}{suffix}'", v.replace('\'', "''"))
}

/// A number stays a number (so `= 5` compares numerically); anything else is
/// a quoted string.
fn value(v: &str) -> String {
    let t = v.trim();
    let numeric = !t.is_empty()
        && t.len() < 30
        && t.chars()
            .all(|c| c.is_ascii_digit() || c == '.' || c == '-')
        && t.parse::<f64>().is_ok();
    if numeric {
        t.to_string()
    } else {
        lit(v)
    }
}

pub fn build(map: &SchemaMap, spec: &Spec) -> Result<String, String> {
    let tables: HashMap<&str, &Table> = map.tables.iter().map(|t| (t.t.as_str(), t)).collect();
    let has = |t: &Table, c: &str| t.c.iter().any(|x| x.0 == c);
    let table = |name: &str| -> Result<&Table, String> {
        tables
            .get(name)
            .copied()
            .ok_or_else(|| format!("There is no table {name}."))
    };

    if spec.joins.len() > 8 {
        return Err("At most 8 related tables.".into());
    }
    // alias -> table
    let mut aliases: Vec<(String, &Table)> = vec![("t0".into(), table(&spec.base)?)];
    let mut from = format!("FROM {} t0", q(&spec.base));
    for (n, j) in spec.joins.iter().enumerate() {
        let alias = format!("t{}", n + 1);
        let target = table(&j.table)?;
        let Some((_, src)) = aliases.iter().find(|(a, _)| *a == j.from) else {
            return Err(format!(
                "A related table is joined to {}, which is not in the report.",
                j.from
            ));
        };
        let on = match j.direction.as_str() {
            "out" => {
                if !src.o.iter().any(|(c, t)| *c == j.column && *t == j.table) {
                    return Err(format!(
                        "{}.{} does not link to {}.",
                        src.t, j.column, j.table
                    ));
                }
                format!("{alias}.`id` = {}.{}", j.from, q(&j.column))
            }
            "in" => {
                if !target.o.iter().any(|(c, t)| *c == j.column && *t == src.t) {
                    return Err(format!(
                        "{}.{} does not link to {}.",
                        j.table, j.column, src.t
                    ));
                }
                format!("{alias}.{} = {}.`id`", q(&j.column), j.from)
            }
            _ => return Err("A join direction must be \"out\" or \"in\".".into()),
        };
        // Trash/template exclusion of a joined table goes in ON, not WHERE:
        // in WHERE it would drop the rows the LEFT JOIN exists to keep.
        let mut on = on;
        if spec.exclude_deleted && has(target, "is_deleted") {
            on.push_str(&format!(" AND {alias}.`is_deleted` = 0"));
        }
        if spec.exclude_templates && has(target, "is_template") {
            on.push_str(&format!(" AND {alias}.`is_template` = 0"));
        }
        from.push_str(&format!("\nLEFT JOIN {} {alias} ON {on}", q(&j.table)));
        aliases.push((alias, target));
    }
    let col = |alias: &str, column: &str| -> Result<String, String> {
        let Some((_, t)) = aliases.iter().find(|(a, _)| a == alias) else {
            return Err(format!("{alias} is not a table in the report."));
        };
        if !has(t, column) {
            return Err(format!("{} has no column {column}.", t.t));
        }
        Ok(format!("{alias}.{}", q(column)))
    };

    if spec.columns.is_empty() {
        return Err("Pick at least one column.".into());
    }
    if spec.columns.len() > 40 {
        return Err("At most 40 columns.".into());
    }
    let mut select = vec![];
    let mut group = vec![];
    let mut any_agg = false;
    for p in &spec.columns {
        let c = col(&p.alias, &p.column)?;
        let expr = match p.agg.as_deref().unwrap_or("none") {
            "none" | "" => {
                group.push(c.clone());
                c
            }
            "count" => format!("COUNT({c})"),
            "count_distinct" => format!("COUNT(DISTINCT {c})"),
            "sum" => format!("SUM({c})"),
            "avg" => format!("AVG({c})"),
            "min" => format!("MIN({c})"),
            "max" => format!("MAX({c})"),
            other => return Err(format!("Unknown aggregate \"{other}\".")),
        };
        if p.agg
            .as_deref()
            .is_some_and(|a| a != "none" && !a.is_empty())
        {
            any_agg = true;
        }
        let label = p.label.as_deref().map(str::trim).filter(|l| !l.is_empty());
        select.push(match label {
            Some(l) => format!("{expr} AS {}", q(&l.chars().take(64).collect::<String>())),
            None => expr,
        });
    }

    let mut wher: Vec<String> = vec![];
    let base = aliases[0].1;
    if spec.exclude_deleted && has(base, "is_deleted") {
        wher.push("t0.`is_deleted` = 0".into());
    }
    if spec.exclude_templates && has(base, "is_template") {
        wher.push("t0.`is_template` = 0".into());
    }
    if spec.filters.len() > 20 {
        return Err("At most 20 conditions.".into());
    }
    let mut conds = vec![];
    for f in &spec.filters {
        let c = col(&f.alias, &f.column)?;
        let v = f.value.as_deref().unwrap_or("");
        let need = |what: &str| -> Result<(), String> {
            if v.trim().is_empty() {
                Err(format!("The condition on {} needs {what}.", f.column))
            } else {
                Ok(())
            }
        };
        conds.push(match f.op.as_str() {
            "eq" | "ne" | "lt" | "gt" | "le" | "ge" => {
                need("a value")?;
                let op = match f.op.as_str() {
                    "eq" => "=",
                    "ne" => "<>",
                    "lt" => "<",
                    "gt" => ">",
                    "le" => "<=",
                    _ => ">=",
                };
                format!("{c} {op} {}", value(v))
            }
            "contains" => {
                need("text")?;
                format!("{c} LIKE {}", like("%", v, "%"))
            }
            "starts" => {
                need("text")?;
                format!("{c} LIKE {}", like("", v, "%"))
            }
            "ends" => {
                need("text")?;
                format!("{c} LIKE {}", like("%", v, ""))
            }
            "in" => {
                need("a list")?;
                let items: Vec<String> = v
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(value)
                    .collect();
                format!("{c} IN ({})", items.join(", "))
            }
            // "Empty" covers both ways a value can be absent in GLPI: NULL,
            // '' for text, and 0 for a link column.
            "empty" | "not_empty" => {
                // By type: in MariaDB 'abc' = 0 is TRUE (the string casts to
                // 0), so comparing text with 0 would call every word empty.
                let ty = aliases
                    .iter()
                    .find(|(a, _)| *a == f.alias)
                    .and_then(|(_, t)| t.c.iter().find(|x| x.0 == f.column))
                    .map(|x| x.1.to_lowercase())
                    .unwrap_or_default();
                let blank = if ty.contains("char") || ty.contains("text") {
                    format!("{c} = ''")
                } else if ty.contains("int")
                    || ty.contains("decimal")
                    || ty.contains("float")
                    || ty.contains("double")
                {
                    format!("{c} = 0")
                } else {
                    String::new()
                };
                let empty = if blank.is_empty() {
                    format!("{c} IS NULL")
                } else {
                    format!("({c} IS NULL OR {blank})")
                };
                if f.op == "empty" {
                    empty
                } else {
                    format!("NOT {empty}")
                }
            }
            other => return Err(format!("Unknown condition \"{other}\".")),
        });
    }
    if !conds.is_empty() {
        let joined = conds.join(if spec.match_all { " AND " } else { " OR " });
        wher.push(if conds.len() > 1 {
            format!("({joined})")
        } else {
            joined
        });
    }

    let mut sql = format!("SELECT {}\n{from}", select.join(",\n       "));
    if !wher.is_empty() {
        sql.push_str(&format!("\nWHERE {}", wher.join("\n  AND ")));
    }
    if any_agg && !group.is_empty() {
        sql.push_str(&format!("\nGROUP BY {}", group.join(", ")));
    }
    if !spec.sort.is_empty() {
        let mut parts = vec![];
        for s in &spec.sort {
            if s.position == 0 || s.position > spec.columns.len() {
                return Err("A sort refers to a column that is not in the report.".into());
            }
            parts.push(format!(
                "{}{}",
                s.position,
                if s.desc { " DESC" } else { "" }
            ));
        }
        sql.push_str(&format!("\nORDER BY {}", parts.join(", ")));
    }
    if let Some(n) = spec.limit.filter(|n| *n > 0) {
        sql.push_str(&format!("\nLIMIT {}", n.min(5000)));
    }
    Ok(sql)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glpi::schema_map::{SchemaMap, Table};
    use std::collections::BTreeMap;

    fn map() -> SchemaMap {
        let col = |n: &str| (n.to_string(), "int".to_string(), 0u8, None);
        SchemaMap {
            generated_at: String::new(),
            glpi_root: String::new(),
            glpi_version: None,
            database: "glpi".into(),
            tables: vec![
                Table {
                    t: "glpi_computers".into(),
                    c: ["id", "name", "locations_id", "is_deleted", "is_template"]
                        .map(col)
                        .to_vec(),
                    i: vec![],
                    o: vec![("locations_id".into(), "glpi_locations".into())],
                    p: vec![],
                },
                Table {
                    t: "glpi_locations".into(),
                    c: ["id", "completename"].map(col).to_vec(),
                    i: vec![],
                    o: vec![],
                    p: vec![],
                },
            ],
            menu: vec![],
            attach: BTreeMap::new(),
            info: BTreeMap::new(),
            labels: BTreeMap::new(),
        }
    }

    fn spec(json: &str) -> Spec {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn count_per_location() {
        let sql = build(
            &map(),
            &spec(
                r#"{"base":"glpi_locations",
                   "joins":[{"table":"glpi_computers","from":"t0","column":"locations_id","direction":"in"}],
                   "columns":[{"alias":"t0","column":"completename","label":"Location"},
                              {"alias":"t1","column":"id","agg":"count","label":"Computers"}],
                   "sort":[{"position":2,"desc":true}],"limit":10}"#,
            ),
        )
        .unwrap();
        assert_eq!(
            sql,
            "SELECT t0.`completename` AS `Location`,\n       COUNT(t1.`id`) AS `Computers`\n\
             FROM `glpi_locations` t0\n\
             LEFT JOIN `glpi_computers` t1 ON t1.`locations_id` = t0.`id` AND t1.`is_deleted` = 0 AND t1.`is_template` = 0\n\
             GROUP BY t0.`completename`\nORDER BY 2 DESC\nLIMIT 10"
        );
    }

    #[test]
    fn values_are_escaped_and_identifiers_checked() {
        let sql = build(
            &map(),
            &spec(r#"{"base":"glpi_computers","columns":[{"alias":"t0","column":"name"}],
                     "filters":[{"alias":"t0","column":"name","op":"contains","value":"a'b%_\\"}]}"#),
        )
        .unwrap();
        assert!(sql.contains(r"LIKE '%a''b\%\_\\%'"), "{sql}");
        assert!(sql.contains("t0.`is_deleted` = 0"));
        for bad in [
            r#"{"base":"glpi_nope","columns":[{"alias":"t0","column":"id"}]}"#,
            r#"{"base":"glpi_computers","columns":[{"alias":"t0","column":"id; DROP"}]}"#,
            r#"{"base":"glpi_computers","columns":[{"alias":"t9","column":"id"}]}"#,
            r#"{"base":"glpi_computers","joins":[{"table":"glpi_locations","from":"t0","column":"name","direction":"out"}],"columns":[{"alias":"t0","column":"id"}]}"#,
            r#"{"base":"glpi_computers","columns":[]}"#,
            r#"{"base":"glpi_computers","columns":[{"alias":"t0","column":"id","agg":"sleep"}]}"#,
        ] {
            assert!(build(&map(), &spec(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn empty_depends_on_the_column_type() {
        let mut m = map();
        m.tables[0]
            .c
            .push(("serial".into(), "varchar(255)".into(), 1, None));
        let sql = |col: &str| {
            build(
                &m,
                &spec(&format!(
                    r#"{{"base":"glpi_computers","exclude_deleted":false,"exclude_templates":false,
                "columns":[{{"alias":"t0","column":"id"}}],
                "filters":[{{"alias":"t0","column":"{col}","op":"empty"}}]}}"#
                )),
            )
            .unwrap()
        };
        assert!(
            sql("serial").ends_with("WHERE (t0.`serial` IS NULL OR t0.`serial` = '')"),
            "{}",
            sql("serial")
        );
        assert!(sql("locations_id")
            .ends_with("WHERE (t0.`locations_id` IS NULL OR t0.`locations_id` = 0)"));
    }

    #[test]
    fn numbers_stay_numbers() {
        assert_eq!(value("5"), "5");
        assert_eq!(value("-1.5"), "-1.5");
        assert_eq!(value("5 OR 1=1"), "'5 OR 1=1'");
        assert_eq!(value("1e3"), "'1e3'");
    }
}
