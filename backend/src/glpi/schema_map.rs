//! The schema map: GLPI's main menu, and the tables behind each entry.
//!
//! Built from two sources, both read-only:
//!
//!   * the DATABASE, for what exists - every table, column and index, read
//!     from `information_schema` of the database `GLPI_DB_URL` names. Only
//!     the catalogue is read, never a row of GLPI's data, so the entity and
//!     profile rules that direct SQL steps around (docs/claude/db-access.md)
//!     have nothing here to step around.
//!   * GLPI's own SOURCE, for what the tables mean - the menu
//!     (`Html::getMenuInfos`), class-to-table naming (`DbUtils`), and the
//!     `*_types` lists in `src/autoload/CFG_GLPI.php` that say which item
//!     types each `itemtype`/`items_id` table accepts. None of that is in
//!     the database: GLPI declares no foreign keys, so a link between two
//!     tables exists only as a naming rule in PHP.
//!
//! The source is found where nginx serves it from - the `root` of the
//! running master's config, minus `/public` - so a GLPI upgrade is picked up
//! by the next regeneration without anyone editing a path.
//!
//! Regenerating rebuilds the map in memory. It writes nothing anywhere,
//! which is why it has no `GLPI_INV_*` flag.
//!
//! Ported from the Python that produced the first version of this page
//! (2026-12-03); the parsing is deliberately the same regex-over-source
//! approach, so it reads a release the way GLPI's own naming rules do
//! rather than running PHP.
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use anyhow::{anyhow, Context, Result};
use mysql_async::prelude::*;
use regex::Regex;
use serde::Serialize;
use tokio::sync::Mutex;

use super::refused::Db;

/// One column: name, type, nullable (1/0), default.
type Col = (String, String, u8, Option<String>);
/// One index: name, unique (1/0), columns in order.
type Idx = (String, u8, Vec<String>);

#[derive(Debug, Clone, Serialize)]
pub struct Table {
    pub t: String,
    pub c: Vec<Col>,
    pub i: Vec<Idx>,
    /// Outgoing links: (column, target table), by GLPI's foreign-key rule.
    pub o: Vec<(String, String)>,
    /// Polymorphic columns: (items_id column, the itemtype column naming its table).
    pub p: Vec<(String, String)>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Item {
    pub cls: String,
    pub name: String,
    pub tables: Vec<String>,
    pub sub: Vec<String>,
    pub note: Option<String>,
    pub group: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Section {
    pub key: String,
    pub title: String,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SchemaMap {
    pub generated_at: String,
    pub glpi_root: String,
    pub glpi_version: Option<String>,
    pub database: String,
    pub tables: Vec<Table>,
    pub menu: Vec<Section>,
    /// Item type -> tables that hold rows for it via itemtype, each with the
    /// CFG_GLPI list that allows it.
    pub attach: BTreeMap<String, Vec<(String, String)>>,
    /// Table -> what GLPI's source says about the class behind it.
    pub info: BTreeMap<String, TableInfo>,
    /// Table -> column -> how GLPI's own screens show it, from the search
    /// options its classes declare.
    pub labels: BTreeMap<String, BTreeMap<String, ColumnLabel>>,
}

/// A column as GLPI's search engine presents it: one search option.
#[derive(Debug, Clone, Serialize)]
pub struct ColumnLabel {
    /// The label GLPI shows, in English.
    pub label: String,
    /// The search option's id - the number GLPI uses in search URLs and
    /// the API's criteria.
    pub id: Option<u32>,
    /// GLPI's own datatype for it (dropdown, bool, datetime, text, ...).
    pub datatype: Option<String>,
    /// The class whose rawSearchOptions declares it.
    pub cls: String,
    /// For a link column: the table and field GLPI displays through it.
    pub via: Option<String>,
}

/// The class behind a table, as far as GLPI's source describes it.
#[derive(Debug, Clone, Serialize)]
pub struct TableInfo {
    pub cls: String,
    /// getTypeName's plural, the name GLPI's own screens use.
    pub name: Option<String>,
    /// What kind of record this is, from the class's ancestors.
    pub kind: &'static str,
    /// The class's doc comment, when it says more than "X class".
    pub doc: Option<String>,
    /// CommonDBChild: the parent item type, or "itemtype" when any.
    pub itemtype: Option<String>,
    /// CommonDBRelation: the two sides.
    pub itemtype_1: Option<String>,
    pub itemtype_2: Option<String>,
    /// Source file, relative to the GLPI root.
    pub file: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Summary {
    pub generated_at: String,
    pub glpi_version: Option<String>,
    pub database: String,
    pub tables: usize,
    pub links: usize,
    pub menu_entries: usize,
}

impl SchemaMap {
    pub fn summary(&self) -> Summary {
        Summary {
            generated_at: self.generated_at.clone(),
            glpi_version: self.glpi_version.clone(),
            database: self.database.clone(),
            tables: self.tables.len(),
            links: self.tables.iter().map(|t| t.o.len()).sum(),
            menu_entries: self.menu.iter().map(|s| s.items.len()).sum(),
        }
    }
}

/// The last map built, shared by every request. A Mutex rather than an
/// RwLock: it is held across the build, so two regenerations arriving
/// together run once and the second returns the first one's result.
fn cache() -> &'static Mutex<Option<Arc<SchemaMap>>> {
    static C: OnceLock<Mutex<Option<Arc<SchemaMap>>>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(None))
}

/// The cached map, building it on first use.
pub async fn get(db: &Db) -> Result<Arc<SchemaMap>> {
    let mut slot = cache().lock().await;
    if let Some(m) = slot.as_ref() {
        return Ok(m.clone());
    }
    let m = Arc::new(build(db).await?);
    *slot = Some(m.clone());
    Ok(m)
}

/// Rebuild from the current database and GLPI source, replacing the cache
/// only on success - a failed regeneration leaves the last good map in place.
pub async fn regenerate(db: &Db) -> Result<Arc<SchemaMap>> {
    let mut slot = cache().lock().await;
    let m = Arc::new(build(db).await?);
    *slot = Some(m.clone());
    Ok(m)
}

async fn build(db: &Db) -> Result<SchemaMap> {
    let root = glpi_root()?;
    let (database, mut tables) = read_catalogue(db).await?;
    let names: BTreeSet<String> = tables.iter().map(|t| t.t.clone()).collect();
    link_tables(&mut tables, &names);

    let root2 = root.clone();
    let names2 = names.clone();
    let cols: BTreeMap<String, BTreeSet<String>> = tables
        .iter()
        .map(|t| (t.t.clone(), t.c.iter().map(|c| c.0.clone()).collect()))
        .collect();
    let (menu, attach, version, info, labels) =
        tokio::task::spawn_blocking(move || -> Result<_> {
            let src = Source::index(&root2)?;
            let menu = src.menu(&names2)?;
            let attach = src.attach(&names2)?;
            let info = src.table_info(&names2);
            let labels = src.column_labels(&info, &cols);
            Ok((menu, attach, src.version(), info, labels))
        })
        .await
        .context("schema map worker")??;

    Ok(SchemaMap {
        generated_at: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
        glpi_root: root.display().to_string(),
        glpi_version: version,
        database,
        tables,
        menu,
        attach,
        info,
        labels,
    })
}

// ------------------------------------------------------------- the database

async fn read_catalogue(db: &Db) -> Result<(String, Vec<Table>)> {
    let mut conn = db.pool.get_conn().await.context("connecting to MariaDB")?;
    let database: String = "SELECT DATABASE()"
        .first::<Option<String>, _>(&mut conn)
        .await
        .context("reading DATABASE()")?
        .flatten()
        .ok_or_else(|| anyhow!("GLPI_DB_URL names no database"))?;

    let cols: Vec<(String, String, String, String, Option<String>)> = conn
        .query(
            "SELECT TABLE_NAME, COLUMN_NAME, COLUMN_TYPE, IS_NULLABLE, COLUMN_DEFAULT \
             FROM information_schema.COLUMNS WHERE TABLE_SCHEMA = DATABASE() \
             ORDER BY TABLE_NAME, ORDINAL_POSITION",
        )
        .await
        .context("reading information_schema.COLUMNS")?;

    let idx: Vec<(String, String, i64, String)> = conn
        .query(
            "SELECT TABLE_NAME, INDEX_NAME, MIN(NON_UNIQUE), \
             GROUP_CONCAT(COLUMN_NAME ORDER BY SEQ_IN_INDEX) \
             FROM information_schema.STATISTICS WHERE TABLE_SCHEMA = DATABASE() \
             GROUP BY TABLE_NAME, INDEX_NAME \
             ORDER BY TABLE_NAME, INDEX_NAME <> 'PRIMARY', INDEX_NAME",
        )
        .await
        .context("reading information_schema.STATISTICS")?;

    let mut by: BTreeMap<String, Table> = BTreeMap::new();
    for (t, c, ty, nul, def) in cols {
        by.entry(t.clone())
            .or_insert_with(|| Table {
                t,
                c: vec![],
                i: vec![],
                o: vec![],
                p: vec![],
            })
            .c
            .push((c, ty, u8::from(nul == "YES"), def));
    }
    for (t, name, non_unique, cs) in idx {
        if let Some(tb) = by.get_mut(&t) {
            tb.i.push((
                name,
                u8::from(non_unique == 0),
                cs.split(',').map(str::to_string).collect(),
            ));
        }
    }
    Ok((database, by.into_values().collect()))
}

/// DbUtils::getTableNameForForeignKeyField, in GLPI 12.0.1:
/// a field ending `_id`, or carrying `_id_` (users_id_tech), names
/// `glpi_` + everything before the first `_id`.
fn fk_target(field: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"._id(_.+)?$").unwrap());
    if field.len() < 2 || !field[1..].contains("_id") || !re.is_match(field) {
        return None;
    }
    let f = field.strip_prefix('_').unwrap_or(field);
    let stem = &f[..f.find("_id")?];
    Some(format!("glpi_{stem}"))
}

fn link_tables(tables: &mut [Table], names: &BTreeSet<String>) {
    for t in tables.iter_mut() {
        let cols: BTreeSet<String> = t.c.iter().map(|c| c.0.clone()).collect();
        for (c, ..) in &t.c {
            // items_id, items_id_xxx paired with itemtype / itemtype_xxx: the
            // target table is a value, not a name, so no line can be drawn.
            // Only with the itemtype column present - glpi_events has an
            // items_id whose type is in a column named `type`.
            if let Some(rest) = c.strip_prefix("items_id") {
                if cols.contains(&format!("itemtype{rest}")) {
                    t.p.push((c.clone(), format!("itemtype{rest}")));
                    continue;
                }
            }
            if let Some(target) = fk_target(c) {
                if names.contains(&target) {
                    t.o.push((c.clone(), target));
                }
            }
        }
    }
}

// --------------------------------------------------------- the GLPI source

/// Where GLPI is installed: the running nginx's `root`, minus `/public`,
/// checked by looking for the file the menu is read from.
fn glpi_root() -> Result<PathBuf> {
    let (_, _, conf, _, _) = super::nginx::process_facts();
    let conf = conf.ok_or_else(|| anyhow!("no running nginx master to find GLPI's root from"))?;
    let text = std::fs::read_to_string(&conf).with_context(|| format!("reading {conf}"))?;
    for line in text.lines() {
        let l = line.trim();
        let Some(rest) = l.strip_prefix("root ") else {
            continue;
        };
        let p = rest.trim().trim_end_matches(';').trim().trim_matches('"');
        let base = Path::new(p.strip_suffix("/public").unwrap_or(p));
        if base.join("src/Html.php").is_file() {
            return Ok(base.to_path_buf());
        }
    }
    Err(anyhow!(
        "no root in {conf} leads to a GLPI install (looked for src/Html.php)"
    ))
}

struct Class {
    parent: Option<String>,
    table_override: Option<String>,
    is_abstract: bool,
    file: PathBuf,
}

struct Source {
    root: PathBuf,
    classes: HashMap<String, Class>,
}

fn re(s: &str) -> Regex {
    Regex::new(s).expect("static regex")
}

fn uses_of(src: &str) -> HashMap<String, String> {
    let r = re(r"(?m)^use\s+([\w\\]+)(?:\s+as\s+(\w+))?;");
    r.captures_iter(src)
        .map(|m| {
            let fq = m[1].to_string();
            let alias = m
                .get(2)
                .map(|a| a.as_str().to_string())
                .unwrap_or_else(|| fq.rsplit('\\').next().unwrap_or(&fq).to_string());
            (alias, fq)
        })
        .collect()
}

fn namespace_of(src: &str) -> Option<String> {
    re(r"(?m)^namespace\s+([\w\\]+);")
        .captures(src)
        .map(|m| m[1].to_string())
}

/// The body of `function name`, by brace matching from its first `{`.
fn fn_body<'a>(src: &'a str, name: &str) -> Option<&'a str> {
    let i = src.find(&format!("function {name}("))?;
    let j = i + src[i..].find('{')?;
    let mut depth = 0i32;
    for (k, ch) in src[j..].char_indices() {
        match ch {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&src[j..j + k]);
                }
            }
            _ => {}
        }
    }
    None
}

/// The doc comment directly above `class Name`, minus tags, the licence
/// header, and the "Name class" lines that say nothing.
fn class_doc(src: &str, name: &str) -> Option<String> {
    let decl = re(&format!(
        r"(?m)^(?:abstract\s+|final\s+|readonly\s+)*class\s+{name}\b"
    ));
    let at = decl.find(src)?.start();
    let before = &src[..at];
    let end = before.rfind("*/")?;
    // Only attributes and whitespace may sit between the comment and the class.
    if before[end + 2..]
        .lines()
        .any(|l| !l.trim().is_empty() && !l.trim().starts_with("#["))
    {
        return None;
    }
    let start = before[..end].rfind("/**")?;
    let trivial = re(r"(?i)^\w+\s+class\.?$");
    let text: Vec<String> = before[start + 3..end]
        .lines()
        .map(|l| l.trim().trim_start_matches('*').trim().to_string())
        .take_while(|l| !l.starts_with('@'))
        .filter(|l| !l.is_empty() && !l.starts_with("---") && !trivial.is_match(l))
        .collect();
    if text.is_empty()
        || text
            .iter()
            .any(|l| l.contains("Gestionnaire Libre") || l.contains("LICENSE"))
    {
        return None;
    }
    Some(text.join(" "))
}

/// DbUtils::getPlural, rules in GLPI's order; the first that matches wins.
fn plural(s: &str) -> String {
    static RULES: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    let rules = RULES.get_or_init(|| {
        [
            ("pdus$", "pdus"),
            ("pdu$", "pdus"),
            ("criterias$", "criterias"),
            ("ch$", "ches"),
            ("ches$", "ches"),
            ("sh$", "shes"),
            ("shes$", "shes"),
            ("sses$", "sses"),
            ("ss$", "sses"),
            ("uses$", "uses"),
            ("us$", "uses"),
            ("([^aeiou])y$", "${1}ies"),
            ("([^aeiou])ies$", "${1}ies"),
            ("([aeiou]{2})ses$", "${1}ses"),
            ("([aeiou]{2})s$", "${1}ses"),
            ("x$", "xes"),
            ("([^s])$", "${1}s"),
        ]
        .into_iter()
        .map(|(a, b)| (Regex::new(a).unwrap(), b))
        .collect()
    });
    for (r, to) in rules {
        if r.is_match(s) {
            return r.replace(s, *to).into_owned();
        }
    }
    s.to_string()
}

/// DbUtils::getExpectedTableNameForClass, for core (non-plugin) classes.
fn expected_table(fq: &str) -> String {
    let mut t = fq.to_lowercase();
    if let Some(rest) = t.strip_prefix("glpi\\") {
        t = rest.to_string();
    }
    let t = t.replace('\\', "_");
    let parts: Vec<String> = t.split('_').map(plural).collect();
    format!("glpi_{}", parts.join("_"))
}

impl Source {
    fn index(root: &Path) -> Result<Self> {
        let class_re = re(
            r"(?m)^((?:abstract\s+|final\s+|readonly\s+)*)class\s+(\w+)(?:\s+extends\s+([\w\\]+))?",
        );
        let override_re =
            re(r#"static\s+(?:\$table|function\s+getTable)[^;{]*[={][^;]*?['"](glpi_\w+)['"]"#);
        let mut classes = HashMap::new();
        let mut stack = vec![root.join("src")];
        while let Some(dir) = stack.pop() {
            for e in
                std::fs::read_dir(&dir).with_context(|| format!("reading {}", dir.display()))?
            {
                let p = e?.path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                if p.extension().and_then(|x| x.to_str()) != Some("php") {
                    continue;
                }
                let Ok(src) = std::fs::read_to_string(&p) else {
                    continue;
                };
                let ns = namespace_of(&src);
                let uses = uses_of(&src);
                let ov = override_re.captures(&src).map(|m| m[1].to_string());
                for m in class_re.captures_iter(&src) {
                    let fq = match &ns {
                        Some(n) => format!("{n}\\{}", &m[2]),
                        None => m[2].to_string(),
                    };
                    let parent = m.get(3).map(|p| {
                        let p = p.as_str().trim_start_matches('\\');
                        if p.contains('\\') {
                            p.to_string()
                        } else if let Some(u) = uses.get(p) {
                            u.clone()
                        } else {
                            match &ns {
                                Some(n) => format!("{n}\\{p}"),
                                None => p.to_string(),
                            }
                        }
                    });
                    classes.insert(
                        fq,
                        Class {
                            parent,
                            table_override: ov.clone(),
                            is_abstract: m[1].contains("abstract"),
                            file: p.clone(),
                        },
                    );
                }
            }
        }
        Ok(Self {
            root: root.to_path_buf(),
            classes,
        })
    }

    /// For each table, the class that owns it: one whose own expected name
    /// is the table, preferring a concrete class. Rule subclasses all map to
    /// glpi_rules through an override, and Rule itself is the one to describe.
    fn table_info(&self, names: &BTreeSet<String>) -> BTreeMap<String, TableInfo> {
        let mut owners: BTreeMap<String, Vec<&String>> = BTreeMap::new();
        for k in self.classes.keys() {
            let t = self.table_of(k);
            if names.contains(&t) {
                owners.entry(t).or_default().push(k);
            }
        }
        let mut out = BTreeMap::new();
        for (t, mut cands) in owners {
            cands.sort_by_key(|k| {
                (
                    expected_table(k) != t,
                    self.classes[*k].is_abstract,
                    k.len(),
                    (*k).clone(),
                )
            });
            let fq = cands[0].clone();
            let anc: Vec<String> = self
                .ancestors(&fq)
                .iter()
                .map(|a| a.rsplit('\\').next().unwrap_or(a).to_string())
                .collect();
            let has = |n: &str| anc.iter().any(|a| a == n);
            let kind = if has("CommonDevice") {
                "component model"
            } else if has("CommonTreeDropdown") {
                "tree dropdown"
            } else if has("CommonDropdown") {
                "dropdown"
            } else if has("Item_Devices") {
                "installed component"
            } else if has("CommonITILObject") {
                "ITIL object"
            } else if has("CommonITILTask") {
                "ITIL task"
            } else if has("CommonITILActor") {
                "ITIL actor"
            } else if has("CommonDBRelation") {
                "relation"
            } else if has("CommonDBChild") {
                "child"
            } else if has("CommonDBTM") {
                "item"
            } else {
                "other"
            };
            let src = self.src(&fq);
            let stat = |prop: &str| -> Option<String> {
                let r = re(&format!(
                    r#"static\s+(?:\??string\s+)?\${prop}\s*=\s*(?:'([^']+)'|"([^"]+)"|(\w+)::class)"#
                ));
                std::iter::once(fq.clone())
                    .chain(self.ancestors(&fq))
                    .find_map(|k| {
                        let s = if k == fq { src.clone() } else { self.src(&k) };
                        r.captures(&s).map(|m| {
                            m.get(1)
                                .or(m.get(2))
                                .or(m.get(3))
                                .unwrap()
                                .as_str()
                                .to_string()
                        })
                    })
            };
            out.insert(
                t,
                TableInfo {
                    name: self.own_type_name(&fq),
                    kind,
                    doc: class_doc(&src, fq.rsplit('\\').next().unwrap_or(&fq)),
                    itemtype: stat("itemtype"),
                    itemtype_1: stat("itemtype_1"),
                    itemtype_2: stat("itemtype_2"),
                    file: self.classes[&fq]
                        .file
                        .strip_prefix(&self.root)
                        .unwrap_or(&self.classes[&fq].file)
                        .display()
                        .to_string(),
                    cls: fq,
                },
            );
        }
        let orphans: Vec<String> = names
            .iter()
            .filter(|t| !out.contains_key(*t) && !t.starts_with("glpi_plugin_"))
            .cloned()
            .collect();
        for (t, files) in self.files_naming(&orphans) {
            out.insert(
                t,
                TableInfo {
                    cls: String::new(),
                    name: None,
                    kind: "no class",
                    doc: None,
                    itemtype: None,
                    itemtype_1: None,
                    itemtype_2: None,
                    file: files.join(", "),
                },
            );
        }
        out
    }

    fn version(&self) -> Option<String> {
        let s = std::fs::read_to_string(self.root.join("src/autoload/constants.php")).ok()?;
        re(r"define\('GLPI_VERSION',\s*'([^']+)'\)")
            .captures(&s)
            .map(|m| m[1].to_string())
    }

    fn src(&self, fq: &str) -> String {
        self.classes
            .get(fq)
            .and_then(|c| std::fs::read_to_string(&c.file).ok())
            .unwrap_or_default()
    }

    fn ancestors(&self, fq: &str) -> Vec<String> {
        let mut out = vec![];
        let mut k = self.classes.get(fq).and_then(|c| c.parent.clone());
        while let Some(p) = k {
            if out.contains(&p) {
                break;
            }
            k = self.classes.get(&p).and_then(|c| c.parent.clone());
            out.push(p);
        }
        out
    }

    fn table_of(&self, fq: &str) -> String {
        let mut k = Some(fq.to_string());
        while let Some(c) = k {
            match self.classes.get(&c) {
                Some(cl) if cl.table_override.is_some() => {
                    return cl.table_override.clone().unwrap()
                }
                Some(cl) => k = cl.parent.clone(),
                None => break,
            }
        }
        expected_table(fq)
    }

    fn type_name(&self, fq: &str) -> Option<String> {
        let plural_re = re(r"_n\(\s*'([^']+)'\s*,\s*'([^']+)'");
        let single_re = re(r"__\(\s*'([^']+)'\s*\)");
        for k in std::iter::once(fq.to_string()).chain(self.ancestors(fq)) {
            let s = self.src(&k);
            if let Some(b) = fn_body(&s, "getTypeName") {
                if let Some(m) = plural_re.captures(b) {
                    return Some(m[2].to_string());
                }
                if let Some(m) = single_re.captures(b) {
                    return Some(m[1].to_string());
                }
            }
        }
        None
    }

    /// getTypeName, from the class or a non-generic ancestor only. A Common*
    /// parent names the family, not the table ("General" for every ITIL
    /// actor), and a %s name is a template, not a name.
    /// getTypeName's singular - what `Foo::getTypeName(1)` returns.
    fn singular_name(&self, fq: &str) -> Option<String> {
        let plural_re = re(r"_n\(\s*'([^']+)'\s*,\s*'([^']+)'");
        let single_re = re(r"__\(\s*'([^']+)'\s*\)");
        for k in std::iter::once(fq.to_string()).chain(self.ancestors(fq)) {
            let s = self.src(&k);
            if let Some(b) = fn_body(&s, "getTypeName") {
                return plural_re
                    .captures(b)
                    .map(|m| m[1].to_string())
                    .or_else(|| single_re.captures(b).map(|m| m[1].to_string()))
                    .filter(|n| !n.contains('%'));
            }
        }
        None
    }

    /// Resolve a class name written in `src` (a short name, an alias, or a
    /// fully qualified one) to its key in the index.
    fn resolve(&self, name: &str, src: &str) -> String {
        let name = name.trim_start_matches('\\');
        if name.contains('\\') {
            return name.to_string();
        }
        if let Some(u) = uses_of(src).get(name) {
            return u.clone();
        }
        if let Some(ns) = namespace_of(src) {
            let q = format!("{ns}\\{name}");
            if self.classes.contains_key(&q) {
                return q;
            }
        }
        name.to_string()
    }

    /// Every column GLPI's search engine labels, per table.
    ///
    /// Read from `rawSearchOptions()` of the table's class and its ancestors
    /// (the shared Name, Comments, Last update...), and from the
    /// `rawSearchOptionsToAdd()` blocks those pull in. An option on the
    /// class's own table labels that column; an option on ANOTHER table with
    /// no joinparams is shown through a link column - `linkfield`, or the
    /// foreign key of that table - which is how `computertypes_id` comes to
    /// be "Type". Options with joinparams reach their table some other way
    /// and are skipped rather than guessed at. The class's own options are
    /// read first and win.
    fn column_labels(
        &self,
        info: &BTreeMap<String, TableInfo>,
        cols: &BTreeMap<String, BTreeSet<String>>,
    ) -> BTreeMap<String, BTreeMap<String, ColumnLabel>> {
        let block_start = re(r"\$tab\[\]\s*=\s*\[");
        let add_call = re(r"([\\\w]+)::rawSearchOptionsToAdd\(");
        let helper_call = re(r"\$this->(getSearchOptions\w*)\(");
        let key = |b: &str, k: &str| -> Option<String> {
            re(&format!(r#"'{k}'\s*=>\s*(.+?),?\s*(?:\n|$)"#))
                .captures(b)
                .map(|m| m[1].trim().trim_end_matches(',').trim().to_string())
        };
        let lit = re(r#"^['"]([^'"]+)['"]$"#);
        let gettable = re(r"^(\$this|static|self|\$this::class|[\\\w]+)(?:->|::)getTable\(\)$");
        let for_type = re(r"^getTableForItemType\(\s*([\\\w]+)::class\s*\)$");
        let n_re = re(r#"^_n\(\s*'([^']+)'"#);
        let nx_re = re(r#"^_nx\(\s*'[^']*'\s*,\s*'([^']+)'"#);
        let x_re = re(r#"^_x\(\s*'[^']*'\s*,\s*'([^']+)'"#);
        let u_re = re(r#"^__s?\(\s*['"]([^'"]+)['"]"#);
        let tn_re = re(r"^(\$this|[\\\w]+)(?:::|->)getTypeName\(");

        let mut out: BTreeMap<String, BTreeMap<String, ColumnLabel>> = BTreeMap::new();
        for (t, inf) in info {
            if inf.cls.is_empty() {
                continue;
            }
            let Some(tcols) = cols.get(t) else { continue };
            let mut labels: BTreeMap<String, ColumnLabel> = BTreeMap::new();
            // (class whose source this is, the table `self` means there, body)
            let mut bodies: Vec<(String, String, String)> = vec![];
            for k in std::iter::once(inf.cls.clone()).chain(self.ancestors(&inf.cls)) {
                let src = self.src(&k);
                let Some(b) = fn_body(&src, "rawSearchOptions") else {
                    continue;
                };
                bodies.push((k.clone(), t.clone(), b.to_string()));
                for m in helper_call.captures_iter(b) {
                    let chain = std::iter::once(inf.cls.clone()).chain(self.ancestors(&inf.cls));
                    if let Some((hk, hb)) = chain
                        .map(|c| (c.clone(), self.src(&c)))
                        .find_map(|(c, s)| fn_body(&s, &m[1]).map(|hb| (c, hb.to_string())))
                    {
                        bodies.push((hk, t.clone(), hb));
                    }
                }
                for m in add_call.captures_iter(b) {
                    let cfq = self.resolve(&m[1], &src);
                    let csrc = self.src(&cfq);
                    if let Some(cb) = fn_body(&csrc, "rawSearchOptionsToAdd") {
                        bodies.push((cfq.clone(), self.table_of(&cfq), cb.to_string()));
                    }
                }
            }
            for (k, self_table, b) in bodies {
                let src = self.src(&k);
                for m in block_start.find_iter(&b) {
                    // The option array: from its '[' to the matching ']'.
                    let open = m.end() - 1;
                    let mut depth = 0i32;
                    let mut end = None;
                    for (i, ch) in b[open..].char_indices() {
                        match ch {
                            '[' => depth += 1,
                            ']' => {
                                depth -= 1;
                                if depth == 0 {
                                    end = Some(open + i);
                                    break;
                                }
                            }
                            _ => {}
                        }
                    }
                    let Some(end) = end else { continue };
                    let blk = &b[open..=end];
                    if blk.contains("'joinparams'") {
                        continue;
                    }
                    let (Some(te), Some(fe), Some(ne)) =
                        (key(blk, "table"), key(blk, "field"), key(blk, "name"))
                    else {
                        continue;
                    };
                    let opt_table = if let Some(m) = lit.captures(&te) {
                        m[1].to_string()
                    } else if let Some(m) = gettable.captures(&te) {
                        match &m[1] {
                            // The table `$this` means in that body: `t` for
                            // the class and its ancestors (an inherited
                            // option runs on the descendant), the added
                            // class's own table for a rawSearchOptionsToAdd.
                            "$this" | "static" | "self" | "$this::class" => self_table.clone(),
                            c => self.table_of(&self.resolve(c, &src)),
                        }
                    } else if let Some(m) = for_type.captures(&te) {
                        self.table_of(&self.resolve(&m[1], &src))
                    } else {
                        continue;
                    };
                    let Some(field) = lit.captures(&fe).map(|m| m[1].to_string()) else {
                        continue;
                    };
                    let label = n_re
                        .captures(&ne)
                        .or_else(|| nx_re.captures(&ne))
                        .map(|m| m[1].to_string())
                        .or_else(|| x_re.captures(&ne).map(|m| m[1].to_string()))
                        .or_else(|| u_re.captures(&ne).map(|m| m[1].to_string()))
                        .or_else(|| {
                            tn_re.captures(&ne).and_then(|m| {
                                // self / static / $this: the class the option is written in.
                                let c = match &m[1] {
                                    "self" | "static" | "$this" => k.clone(),
                                    c => self.resolve(c, &src),
                                };
                                self.singular_name(&c)
                            })
                        });
                    let Some(label) = label else { continue };
                    let (col, via) = if opt_table == *t {
                        (field.clone(), None)
                    } else {
                        let lf = key(blk, "linkfield")
                            .and_then(|v| lit.captures(&v).map(|m| m[1].to_string()));
                        let fk = lf.unwrap_or_else(|| {
                            format!("{}_id", opt_table.trim_start_matches("glpi_"))
                        });
                        (fk, Some(format!("{opt_table}.{field}")))
                    };
                    if !tcols.contains(&col) {
                        continue;
                    }
                    // First option wins, except that a link column prefers the
                    // option showing the linked row's name ("Location") over
                    // one showing another of its fields ("Address").
                    let shows_name = |v: &Option<String>| {
                        v.as_deref()
                            .is_some_and(|v| v.ends_with(".name") || v.ends_with(".completename"))
                    };
                    if let Some(prev) = labels.get(&col) {
                        if prev.via.is_none() || shows_name(&prev.via) || !shows_name(&via) {
                            continue;
                        }
                    }
                    labels.insert(
                        col,
                        ColumnLabel {
                            label,
                            id: key(blk, "id").and_then(|v| {
                                lit.captures(&v)
                                    .and_then(|m| m[1].parse().ok())
                                    .or_else(|| v.parse().ok())
                            }),
                            datatype: key(blk, "datatype")
                                .and_then(|v| lit.captures(&v).map(|m| m[1].to_string())),
                            cls: k.clone(),
                            via,
                        },
                    );
                }
            }
            if !labels.is_empty() {
                out.insert(t.clone(), labels);
            }
        }
        out
    }

    fn own_type_name(&self, fq: &str) -> Option<String> {
        let mut chain = vec![fq.to_string()];
        chain.extend(
            self.ancestors(fq)
                .into_iter()
                .take_while(|a| !a.rsplit('\\').next().unwrap_or(a).starts_with("Common")),
        );
        let plural_re = re(r"_n\(\s*'([^']+)'\s*,\s*'([^']+)'");
        let single_re = re(r"__\(\s*'([^']+)'\s*\)");
        for k in chain {
            let s = self.src(&k);
            if let Some(b) = fn_body(&s, "getTypeName") {
                let m = plural_re
                    .captures(b)
                    .map(|m| m[2].to_string())
                    .or_else(|| single_re.captures(b).map(|m| m[1].to_string()));
                return m.filter(|n| !n.contains('%'));
            }
        }
        None
    }

    /// Source files that name a table literally, for tables no class owns.
    fn files_naming(&self, tables: &[String]) -> BTreeMap<String, Vec<String>> {
        let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let files: BTreeSet<&PathBuf> = self.classes.values().map(|c| &c.file).collect();
        for f in files {
            let Ok(s) = std::fs::read_to_string(f) else {
                continue;
            };
            for t in tables {
                if s.contains(&format!("'{t}'")) || s.contains(&format!("\"{t}\"")) {
                    let rel = f
                        .strip_prefix(&self.root)
                        .unwrap_or(f)
                        .display()
                        .to_string();
                    out.entry(t.clone()).or_default().push(rel);
                }
            }
        }
        out
    }

    /// Tables of the classes a type's OWN getMenuContent links to. Inherited
    /// ones are generic (every dropdown offers the same few) and are skipped.
    fn menu_tables(&self, fq: &str, names: &BTreeSet<String>) -> Vec<String> {
        let s = self.src(fq);
        let Some(b) = fn_body(&s, "getMenuContent") else {
            return vec![];
        };
        let uses = uses_of(&s);
        let ns = namespace_of(&s);
        let r = re(r"\b([A-Z]\w+)::(?:class|get\w*URL|getTypeName|getIcon)");
        let mut out = BTreeSet::new();
        for m in r.captures_iter(b) {
            let n = &m[1];
            if ["Session", "Html", "Toolbox", "Plugin"].contains(&n) {
                continue;
            }
            let cfq = uses.get(n).cloned().unwrap_or_else(|| match &ns {
                Some(x) if self.classes.contains_key(&format!("{x}\\{n}")) => format!("{x}\\{n}"),
                _ => n.to_string(),
            });
            let t = self.table_of(&cfq);
            if names.contains(&t) {
                out.insert(t);
            }
        }
        out.into_iter().collect()
    }

    fn menu(&self, names: &BTreeSet<String>) -> Result<Vec<Section>> {
        let html = std::fs::read_to_string(self.root.join("src/Html.php"))
            .context("reading src/Html.php")?;
        let start = html
            .find("public static function getMenuInfos")
            .ok_or_else(|| anyhow!("getMenuInfos not found in Html.php"))?;
        let end = html[start..]
            .find("public static function generateMenuSession")
            .map_or(html.len(), |e| start + e);
        let body = &html[start..end];
        let uses = uses_of(&html);
        let sec_re = re(
            r"(?s)'(\w+)'\s*=>\s*\[\s*'title'\s*=>\s*(?:_n\('[^']+',\s*'([^']+)'|__\('([^']+)'\))(.*?)'icon'",
        );
        let types_re = re(r"(?s)'types'\s*=>\s*(?:array_merge\(\s*)?\[(.*?)\]");
        let name_re = re(r"'(\w+)'|(\w+)::class");

        let mut sections = vec![];
        for m in sec_re.captures_iter(body) {
            let key = m[1].to_string();
            let title = m
                .get(2)
                .or(m.get(3))
                .map(|x| x.as_str().to_string())
                .unwrap_or_default();
            let Some(tm) = types_re.captures(&m[4]) else {
                continue;
            };
            let mut items = vec![];
            for n in name_re.captures_iter(&tm[1]) {
                let n = n.get(1).or(n.get(2)).unwrap().as_str();
                let fq = uses.get(n).cloned().unwrap_or_else(|| n.to_string());
                items.push(self.item(n, &fq, names));
            }
            if !items.is_empty() {
                sections.push(Section { key, title, items });
            }
        }
        if sections.is_empty() {
            return Err(anyhow!(
                "no menu sections found in Html::getMenuInfos - has its shape changed?"
            ));
        }
        Ok(regroup(sections))
    }

    fn item(&self, cls: &str, fq: &str, names: &BTreeSet<String>) -> Item {
        if cls == "CommonDropdown" || cls == "CommonDevice" {
            let tables: BTreeSet<String> = self
                .classes
                .iter()
                .filter(|(k, c)| {
                    let anc = self.ancestors(k);
                    // A component class is also a dropdown class; it belongs
                    // under Components only.
                    !c.is_abstract
                        && anc.iter().any(|a| a == fq)
                        && (cls == "CommonDevice" || !anc.iter().any(|a| a == "CommonDevice"))
                })
                .map(|(k, _)| self.table_of(k))
                .filter(|t| names.contains(t))
                .collect();
            let what = if cls == "CommonDropdown" {
                "Every dropdown list"
            } else {
                "Every component type"
            };
            return Item {
                cls: cls.into(),
                name: if cls == "CommonDropdown" {
                    "Dropdowns".into()
                } else {
                    "Components".into()
                },
                note: Some(format!(
                    "{what} ({} tables), found as the classes that extend {cls}.",
                    tables.len()
                )),
                tables: tables.into_iter().collect(),
                sub: vec![],
                group: true,
            };
        }
        let (manual_tables, note): (Option<&[&str]>, Option<&str>) = match cls {
            "ServiceCatalog" => (Some(&["glpi_forms_forms", "glpi_forms_categories"]), Some("No table of its own: it lists forms, grouped by form category.")),
            "Planning" => (Some(&["glpi_planningexternalevents", "glpi_planningexternaleventtemplates", "glpi_planningeventcategories", "glpi_planningrecalls"]), Some("No table of its own: it draws tasks from other tables, plus its own external events.")),
            "Stat" => (Some(&[]), Some("No table of its own: statistics are computed from tickets, problems and changes.")),
            "Report" => (Some(&[]), Some("No table of its own: each report is a query over other tables.")),
            "Impact" => (Some(&["glpi_impactrelations", "glpi_impactitems", "glpi_impactcompounds", "glpi_impactcontexts"]), Some("No class table: the impact graph lives in its four tables.")),
            "LogViewer" => (Some(&[]), Some("No table for the log files themselves, which it reads from disk; its menu also leads to the event log.")),
            "Inventory" => (Some(&["glpi_agents", "glpi_refusedequipments", "glpi_lockedfields", "glpi_snmpcredentials"]), Some("No table of its own: the Inventory menu leads to agents, refused equipment, locked fields and SNMP credentials.")),
            "SecurityConfig" | "DataAndPrivacyConfig" => (Some(&["glpi_configs"]), Some("Stored as rows in glpi_configs (getTable returns Config's table).")),
            "Auth" => (Some(&["glpi_authldaps", "glpi_authmails"]), Some("No table of its own: it leads to LDAP directories and mail servers.")),
            _ => (None, None),
        };
        let name = match cls {
            "ServiceCatalog" => Some("Service catalog".to_string()),
            "Config" => Some("General".into()),
            "SecurityConfig" => Some("Security".into()),
            "DataAndPrivacyConfig" => Some("Data and Privacy".into()),
            "Auth" => Some("Authentication".into()),
            "LogViewer" => Some("Logs".into()),
            _ => None,
        }
        .or_else(|| self.type_name(fq))
        .unwrap_or_else(|| cls.to_string());
        let tables: Vec<String> = match manual_tables {
            Some(m) => m
                .iter()
                .map(|s| s.to_string())
                .filter(|t| names.contains(t))
                .collect(),
            None => {
                let t = self.table_of(fq);
                if names.contains(&t) {
                    vec![t]
                } else {
                    vec![]
                }
            }
        };
        let sub = self
            .menu_tables(fq, names)
            .into_iter()
            .filter(|t| !tables.contains(t))
            .collect();
        Item {
            cls: cls.into(),
            name,
            tables,
            sub,
            note: note.map(str::to_string),
            group: false,
        }
    }

    /// The `*_types` lists in CFG_GLPI.php, mapped to the tables they govern.
    fn attach(&self, names: &BTreeSet<String>) -> Result<BTreeMap<String, Vec<(String, String)>>> {
        let src = std::fs::read_to_string(self.root.join("src/autoload/CFG_GLPI.php"))
            .context("reading CFG_GLPI.php")?;
        let stmt = re(r"(?ms)\$CFG_GLPI\['(\w+_types)'\]\s*=\s*(.*?);\s*$");
        let alias = re(r"^\s*\$CFG_GLPI\['(\w+)'\]\s*$");
        let cls_re = re(r"(\w+)::class|'([A-Z]\w+|\*)'");
        let plus = re(r"\s\+\s");
        // In file order, so a later assignment replaces an earlier one, as in PHP.
        let mut lists: HashMap<String, Vec<String>> = HashMap::new();
        for m in stmt.captures_iter(&src) {
            let mut vals: Vec<String> = vec![];
            for part in plus.split(&m[2]) {
                if let Some(a) = alias.captures(part) {
                    vals.extend(lists.get(&a[1]).cloned().unwrap_or_default());
                    continue;
                }
                for c in cls_re.captures_iter(part) {
                    vals.push(c.get(1).or(c.get(2)).unwrap().as_str().to_string());
                }
            }
            let mut seen = BTreeSet::new();
            vals.retain(|v| seen.insert(v.clone()));
            lists.insert(m[1].to_string(), vals);
        }
        let mut map: Vec<(String, Vec<String>)> = [
            ("disk_types", vec!["glpi_items_disks"]),
            ("operatingsystem_types", vec!["glpi_items_operatingsystems"]),
            (
                "software_types",
                vec!["glpi_items_softwareversions", "glpi_items_softwarelicenses"],
            ),
            (
                "remote_management_types",
                vec!["glpi_items_remotemanagements"],
            ),
            ("networkport_types", vec!["glpi_networkports"]),
            ("infocom_types", vec!["glpi_infocoms"]),
            ("document_types", vec!["glpi_documents_items"]),
            ("contract_types", vec!["glpi_contracts_items"]),
            (
                "ticket_types",
                vec![
                    "glpi_items_tickets",
                    "glpi_changes_items",
                    "glpi_items_problems",
                ],
            ),
            ("kb_types", vec!["glpi_knowbaseitems_items"]),
            ("certificate_types", vec!["glpi_certificates_items"]),
            ("domain_types", vec!["glpi_domains_items"]),
            ("appliance_types", vec!["glpi_appliances_items"]),
            ("cluster_types", vec!["glpi_items_clusters"]),
            ("rackable_types", vec!["glpi_items_racks"]),
            ("reservation_types", vec!["glpi_reservationitems"]),
            ("databaseinstance_types", vec!["glpi_databaseinstances"]),
            ("agent_types", vec!["glpi_agents"]),
            ("process_types", vec!["glpi_items_processes"]),
            ("environment_types", vec!["glpi_items_environments"]),
            ("line_types", vec!["glpi_items_lines"]),
            ("socket_types", vec!["glpi_sockets"]),
            ("project_asset_types", vec!["glpi_items_projects"]),
            ("link_types", vec!["glpi_links_itemtypes"]),
            ("itemantivirus_types", vec!["glpi_itemantiviruses"]),
            (
                "itemvirtualmachines_types",
                vec!["glpi_itemvirtualmachines"],
            ),
            (
                "peripheralhost_types",
                vec!["glpi_assets_assets_peripheralassets"],
            ),
            (
                "directconnect_types",
                vec!["glpi_assets_assets_peripheralassets"],
            ),
            ("linkgroup_types", vec!["glpi_groups_items"]),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.into_iter().map(str::to_string).collect()))
        .collect();
        // itemdevice<x>_types -> glpi_items_device<x>s, whichever plural exists.
        let dev = re(r"^itemdevice(\w+)_types$");
        let mut keys: Vec<&String> = lists.keys().collect();
        keys.sort();
        for k in keys {
            if let Some(m) = dev.captures(k) {
                let b = &m[1];
                if b == "s" {
                    continue;
                }
                let cands = [
                    format!("glpi_items_device{b}s"),
                    format!("glpi_items_device{b}es"),
                    format!("glpi_items_device{b}ies"),
                    format!("glpi_items_device{}ies", &b[..b.len() - 1]),
                ];
                if let Some(t) = cands.into_iter().find(|c| names.contains(c)) {
                    map.push((k.clone(), vec![t]));
                }
            }
        }
        let mut out: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
        for (list, tbs) in map {
            for t in tbs.iter().filter(|t| names.contains(*t)) {
                for cls in lists.get(&list).cloned().unwrap_or_default() {
                    out.entry(cls).or_default().push((t.clone(), list.clone()));
                }
            }
        }
        Ok(out)
    }
}

/// GLPI's Assistance section split into Tickets, Problems, Changes,
/// Recurrent and Services, with Service levels moved there from Setup - the
/// grouping asked for on 2026-12-03. Anything new GLPI adds to Assistance
/// stays under Tickets rather than vanishing.
fn regroup(mut sections: Vec<Section>) -> Vec<Section> {
    let Some(hi) = sections.iter().position(|s| s.key == "helpdesk") else {
        return sections;
    };
    let help = sections.remove(hi);
    let take = |items: &mut Vec<Item>, cls: &[&str]| -> Vec<Item> {
        let (yes, no): (Vec<Item>, Vec<Item>) = std::mem::take(items)
            .into_iter()
            .partition(|i| cls.contains(&i.cls.as_str()));
        *items = no;
        yes
    };
    let mut rest = help.items;
    let problems = take(&mut rest, &["Problem"]);
    let changes = take(&mut rest, &["Change"]);
    let recurrent = take(&mut rest, &["TicketRecurrent", "RecurrentChange"]);
    let mut services = take(&mut rest, &["ServiceCatalog"]);
    if let Some(setup) = sections.iter_mut().find(|s| s.key == "config") {
        services.extend(take(&mut setup.items, &["SLM"]));
    }
    let new = [
        ("helpdesk", "Tickets", rest),
        ("problems", "Problems", problems),
        ("changes", "Changes", changes),
        ("recurrent", "Recurrent", recurrent),
        ("services", "Services", services),
    ];
    for (n, (key, title, items)) in new
        .into_iter()
        .filter(|(_, _, i)| !i.is_empty())
        .enumerate()
    {
        sections.insert(
            hi + n,
            Section {
                key: key.into(),
                title: title.into(),
                items,
            },
        );
    }
    sections
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn foreign_keys_follow_glpis_rule() {
        assert_eq!(
            fk_target("computertypes_id").as_deref(),
            Some("glpi_computertypes")
        );
        assert_eq!(fk_target("users_id_tech").as_deref(), Some("glpi_users"));
        assert_eq!(
            fk_target("_users_id_requester").as_deref(),
            Some("glpi_users")
        );
        assert_eq!(fk_target("id"), None);
        assert_eq!(fk_target("is_deleted"), None);
    }

    #[test]
    fn table_names_follow_glpis_plural_rules() {
        assert_eq!(expected_table("Computer"), "glpi_computers");
        assert_eq!(expected_table("SoftwareLicense"), "glpi_softwarelicenses");
        assert_eq!(expected_table("Glpi\\Form\\Form"), "glpi_forms_forms");
        assert_eq!(expected_table("PDU"), "glpi_pdus");
        assert_eq!(expected_table("Entity"), "glpi_entities");
        assert_eq!(expected_table("SavedSearch"), "glpi_savedsearches");
        assert_eq!(expected_table("FieldUnicity"), "glpi_fieldunicities");
    }

    #[test]
    fn polymorphic_columns_are_marked_not_linked() {
        let mut t = vec![Table {
            t: "glpi_items_disks".into(),
            c: vec![
                ("itemtype".into(), "varchar(255)".into(), 1, None),
                ("items_id".into(), "int".into(), 0, None),
                ("entities_id".into(), "int".into(), 0, None),
            ],
            i: vec![],
            o: vec![],
            p: vec![],
        }];
        let names: BTreeSet<String> = ["glpi_items_disks", "glpi_entities"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        link_tables(&mut t, &names);
        assert_eq!(
            t[0].o,
            vec![("entities_id".to_string(), "glpi_entities".to_string())]
        );
        assert_eq!(
            t[0].p,
            vec![("items_id".to_string(), "itemtype".to_string())]
        );
    }

    #[test]
    fn items_id_without_itemtype_is_not_polymorphic() {
        let mut t = vec![Table {
            t: "glpi_events".into(),
            c: vec![
                ("items_id".into(), "int".into(), 0, None),
                ("type".into(), "varchar(255)".into(), 0, None),
            ],
            i: vec![],
            o: vec![],
            p: vec![],
        }];
        link_tables(&mut t, &BTreeSet::new());
        assert!(t[0].p.is_empty());
    }
}
