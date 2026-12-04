//! The scan report: totals, recommendations, text and JSON rendering.

use crate::inventory::{Item, Kind, Origin, Toggle};
use crate::rules::{Profile, ProjectTraits, Verdict, raw_verdict, recommend_profiled};
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    Tr,
}

impl Lang {
    /// Language from the process environment.
    pub fn from_env() -> Lang {
        let get = |k: &str| std::env::var(k).ok();
        select_lang(
            get("CONTEXTDIET_LANG").as_deref(),
            get("LC_ALL").as_deref(),
            get("LC_MESSAGES").as_deref(),
            get("LANG").as_deref(),
        )
    }
}

/// `CONTEXTDIET_LANG` (en|tr) wins; otherwise the first non-empty of
/// LC_ALL, LC_MESSAGES, LANG decides (Turkish when it starts with "tr").
pub fn select_lang(
    forced: Option<&str>,
    lc_all: Option<&str>,
    lc_messages: Option<&str>,
    lang: Option<&str>,
) -> Lang {
    match forced.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("tr") => return Lang::Tr,
        Some("en") => return Lang::En,
        _ => {}
    }
    let first = [lc_all, lc_messages, lang]
        .into_iter()
        .flatten()
        .find(|v| !v.is_empty());
    match first {
        Some(v) if v.to_ascii_lowercase().starts_with("tr") => Lang::Tr,
        _ => Lang::En,
    }
}

#[derive(Debug, Clone)]
pub struct KindTotal {
    pub kind: Kind,
    pub count: usize,
    pub tokens: u64,
}

#[derive(Debug, Clone)]
pub struct Rec {
    pub item: Item,
    pub verdict: Verdict,
    pub reason: &'static str,
}

#[derive(Debug, Clone)]
pub struct Report {
    /// Sum of `fixed_tokens` of enabled plugins, non-plugin skills and memory
    /// files. Plugin child skills are already inside their plugin.
    pub total_fixed: u64,
    pub by_kind: Vec<KindTotal>,
    /// Up to 5 counted items with the largest `fixed_tokens`.
    pub top: Vec<Item>,
    /// Enabled items with verdict `Disable`, largest first.
    pub recommendations: Vec<Rec>,
    /// Sum of `fixed_tokens` of `recommendations`.
    pub savings: u64,
    /// Enabled items that would be `Disable` but cannot be switched off here.
    pub cannot_disable: Vec<Rec>,
    pub unsure: usize,
    pub problems: Vec<String>,
    pub traits: ProjectTraits,
    /// (model, date) of the profile that decided the unsure items, if any.
    pub profile: Option<(String, String)>,
    pub has_mcp: bool,
    pub item_count: usize,
}

pub fn is_plugin_child_skill(i: &Item) -> bool {
    i.kind == Kind::Skill && matches!(i.origin, Origin::Plugin(_))
}

/// Enabled, counted items the rules alone cannot decide (profile ignored).
pub fn unsure_items<'a>(items: &'a [Item], traits: &ProjectTraits) -> Vec<&'a Item> {
    items
        .iter()
        .filter(|i| i.enabled && !is_plugin_child_skill(i))
        .filter(|i| recommend_profiled(i, traits, None).0 == Verdict::Unsure)
        .collect()
}

pub fn build(
    items: &[Item],
    traits: &ProjectTraits,
    problems: Vec<String>,
    profile: Option<&Profile>,
) -> Report {
    let counted: Vec<&Item> = items
        .iter()
        .filter(|i| i.enabled && !is_plugin_child_skill(i))
        .collect();
    let total_fixed = counted.iter().map(|i| i.fixed_tokens).sum();
    let by_kind = [Kind::Plugin, Kind::Skill, Kind::McpServer, Kind::MemoryFile]
        .into_iter()
        .map(|kind| {
            let of: Vec<_> = counted.iter().filter(|i| i.kind == kind).collect();
            KindTotal {
                kind,
                count: of.len(),
                tokens: of.iter().map(|i| i.fixed_tokens).sum(),
            }
        })
        .collect();
    let mut top: Vec<Item> = counted
        .iter()
        .filter(|i| i.fixed_tokens > 0)
        .map(|i| (*i).clone())
        .collect();
    top.sort_by(|a, b| b.fixed_tokens.cmp(&a.fixed_tokens).then(a.id.cmp(&b.id)));
    top.truncate(5);

    let mut recommendations = Vec::new();
    let mut cannot_disable = Vec::new();
    let mut unsure = 0;
    for i in &counted {
        let (verdict, reason) = recommend_profiled(i, traits, profile);
        match verdict {
            Verdict::Disable => recommendations.push(Rec {
                item: (*i).clone(),
                verdict,
                reason,
            }),
            Verdict::Unsure => unsure += 1,
            Verdict::Keep => {}
        }
        // Plugin-provided servers are carried by their plugin's verdict.
        let child = matches!(i.origin, Origin::Plugin(_)) && i.toggle == Toggle::None;
        if !child && raw_verdict(i, traits).0 == Verdict::Disable && verdict != Verdict::Disable {
            cannot_disable.push(Rec {
                item: (*i).clone(),
                verdict: Verdict::Disable,
                reason: raw_verdict(i, traits).1,
            });
        }
    }
    let by_size = |a: &Rec, b: &Rec| {
        b.item
            .fixed_tokens
            .cmp(&a.item.fixed_tokens)
            .then(a.item.id.cmp(&b.item.id))
    };
    recommendations.sort_by(by_size);
    cannot_disable.sort_by(by_size);
    let savings = recommendations.iter().map(|r| r.item.fixed_tokens).sum();
    Report {
        total_fixed,
        by_kind,
        top,
        recommendations,
        savings,
        cannot_disable,
        unsure,
        problems,
        traits: traits.clone(),
        profile: profile.map(|p| (p.model.clone(), p.date.clone())),
        has_mcp: items.iter().any(|i| i.kind == Kind::McpServer),
        item_count: items.len(),
    }
}

pub fn kind_key(k: Kind) -> &'static str {
    match k {
        Kind::Skill => "skill",
        Kind::Plugin => "plugin",
        Kind::McpServer => "mcp",
        Kind::MemoryFile => "memory",
    }
}

fn toggle_key(t: Toggle) -> &'static str {
    match t {
        Toggle::PluginSetting => "plugin_setting",
        Toggle::SkillOverride => "skill_override",
        Toggle::McpSetting => "mcp_setting",
        Toggle::None => "none",
    }
}

fn verdict_key(v: Verdict) -> &'static str {
    match v {
        Verdict::Keep => "keep",
        Verdict::Disable => "disable",
        Verdict::Unsure => "unsure",
    }
}

fn rec_json(r: &Rec) -> Value {
    json!({
        "id": r.item.id,
        "name": r.item.name,
        "kind": kind_key(r.item.kind),
        "verdict": verdict_key(r.verdict),
        "reason": r.reason,
        "fixed_tokens": r.item.fixed_tokens,
        "toggle": toggle_key(r.item.toggle),
    })
}

/// Stable machine-readable form; field names are documented in docs/NOTES.md.
pub fn render_json(r: &Report) -> String {
    let mut by_kind = serde_json::Map::new();
    for k in &r.by_kind {
        by_kind.insert(
            kind_key(k.kind).to_string(),
            json!({"count": k.count, "tokens": k.tokens}),
        );
    }
    let top: Vec<Value> = r
        .top
        .iter()
        .map(|i| {
            json!({
                "id": i.id,
                "name": i.name,
                "kind": kind_key(i.kind),
                "fixed_tokens": i.fixed_tokens,
            })
        })
        .collect();
    let v = json!({
        "total_fixed": r.total_fixed,
        "savings": r.savings,
        "by_kind": by_kind,
        "top": top,
        "recommendations": r.recommendations.iter().map(rec_json).collect::<Vec<_>>(),
        "cannot_disable": r.cannot_disable.iter().map(rec_json).collect::<Vec<_>>(),
        "unsure": r.unsure,
        "problems": r.problems,
        "traits": {
            "languages": r.traits.languages,
            "markers": r.traits.markers,
        },
        "profile": r.profile.as_ref().map(|(m, d)| json!({"model": m, "date": d})),
    });
    serde_json::to_string_pretty(&v).expect("report serializes")
}

struct Text {
    header: &'static str,
    nothing: &'static str,
    fixed: &'static str,
    by_kind: &'static str,
    top: &'static str,
    recs: &'static str,
    no_recs: &'static str,
    unsure: &'static str,
    cannot: &'static str,
    problems: &'static str,
    mcp_note: &'static str,
    no_saving: &'static str,
    savings: &'static str,
    profile: &'static str,
    hint: &'static str,
    tokens: &'static str,
}

const EN: Text = Text {
    header: "ContextDiet scan",
    nothing: "Nothing found: no skills, plugins, MCP servers or memory files are installed, so there is nothing to trim.",
    fixed: "Fixed load on every turn",
    by_kind: "By kind",
    top: "Top 5 by size",
    recs: "Recommended to disable",
    no_recs: "Nothing to disable for this project.",
    unsure: "Not sure about",
    cannot: "Items that cannot be disabled in this project",
    problems: "Problems",
    mcp_note: "Note: MCP tool definitions are not measured: Claude Code usually loads them on demand through tool search, and their size is unknown without running the server.",
    no_saving: "no measured saving",
    savings: "Total savings",
    profile: "Unsure items: profile decided by {model} on {date}",
    hint: "Run `/contextdiet apply` to apply the recommendations.",
    tokens: "tokens",
};

const TR: Text = Text {
    header: "ContextDiet taraması",
    nothing: "Hiçbir şey bulunamadı: kurulu beceri, eklenti, MCP sunucusu veya bellek dosyası yok, yani kırpılacak bir şey de yok.",
    fixed: "Her turda yüklenen sabit yük",
    by_kind: "Türe göre dağılım",
    top: "En büyük 5 öğe",
    recs: "Kapatılması önerilenler",
    no_recs: "Bu proje için kapatılacak bir şey yok.",
    unsure: "Emin olunamayanlar",
    cannot: "Bu projede kapatılamayan öğeler",
    problems: "Sorunlar",
    mcp_note: "Not: MCP araç tanımları ölçülmez: Claude Code bunları genellikle araç araması üzerinden ihtiyaç anında yükler ve boyutları sunucu çalıştırılmadan bilinemez.",
    no_saving: "ölçülmüş tasarruf yok",
    savings: "Toplam tasarruf",
    profile: "Emin olunamayanlar: profili {model} belirledi, tarih {date}",
    hint: "Önerileri uygulamak için `/contextdiet apply` komutunu çalıştırın.",
    tokens: "jeton",
};

fn kind_label(k: Kind, lang: Lang) -> &'static str {
    match (lang, k) {
        (Lang::En, Kind::Skill) => "Skills",
        (Lang::En, Kind::Plugin) => "Plugins",
        (Lang::En, Kind::McpServer) => "MCP servers",
        (Lang::En, Kind::MemoryFile) => "Memory files",
        (Lang::Tr, Kind::Skill) => "Beceriler",
        (Lang::Tr, Kind::Plugin) => "Eklentiler",
        (Lang::Tr, Kind::McpServer) => "MCP sunucuları",
        (Lang::Tr, Kind::MemoryFile) => "Bellek dosyaları",
    }
}

pub fn kind_singular(k: Kind, lang: Lang) -> &'static str {
    match (lang, k) {
        (Lang::En, Kind::Skill) => "skill",
        (Lang::En, Kind::Plugin) => "plugin",
        (Lang::En, Kind::McpServer) => "MCP server",
        (Lang::En, Kind::MemoryFile) => "memory file",
        (Lang::Tr, Kind::Skill) => "beceri",
        (Lang::Tr, Kind::Plugin) => "eklenti",
        (Lang::Tr, Kind::McpServer) => "MCP sunucusu",
        (Lang::Tr, Kind::MemoryFile) => "bellek dosyası",
    }
}

fn reason_text(key: &str, lang: Lang) -> String {
    match key.strip_prefix("needs-") {
        Some(fam) => match lang {
            Lang::En => format!("is about {fam}, which this project does not use"),
            Lang::Tr => format!("{fam} ile ilgili, bu proje ise {fam} kullanmıyor"),
        },
        None => match (key, lang) {
            ("profile-keep", Lang::En) => "kept by the project profile".into(),
            ("profile-keep", Lang::Tr) => "proje profili tarafından korunuyor".into(),
            ("profile-off", Lang::En) => "switched off by the project profile".into(),
            ("profile-off", Lang::Tr) => "proje profili tarafından kapatılıyor".into(),
            _ => key.to_string(),
        },
    }
}

fn tok(n: u64, t: &Text) -> String {
    format!("≈{n} {}", t.tokens)
}

pub fn render_text(r: &Report, lang: Lang) -> String {
    let t = match lang {
        Lang::En => &EN,
        Lang::Tr => &TR,
    };
    let mut o = String::new();
    o.push_str(&format!("{}\n", t.header));
    if r.item_count == 0 && r.problems.is_empty() {
        o.push_str(&format!("{}\n", t.nothing));
        return o;
    }
    o.push_str(&format!("{}: {}\n", t.fixed, tok(r.total_fixed, t)));

    o.push_str(&format!("\n{}\n", t.by_kind));
    for k in &r.by_kind {
        o.push_str(&format!(
            "  {}: {} ({})\n",
            kind_label(k.kind, lang),
            k.count,
            tok(k.tokens, t)
        ));
    }

    o.push_str(&format!("\n{}\n", t.top));
    for (n, i) in r.top.iter().enumerate() {
        o.push_str(&format!(
            "  {}. {} ({}) {}\n",
            n + 1,
            i.name,
            kind_singular(i.kind, lang),
            tok(i.fixed_tokens, t)
        ));
    }

    o.push_str(&format!("\n{}\n", t.recs));
    if r.recommendations.is_empty() {
        o.push_str(&format!("  {}\n", t.no_recs));
    }
    for rec in &r.recommendations {
        o.push_str(&format!(
            "  - {} ({}): {} [{}]\n",
            rec.item.name,
            kind_singular(rec.item.kind, lang),
            reason_text(rec.reason, lang),
            if rec.item.fixed_tokens == 0 {
                t.no_saving.to_string()
            } else {
                tok(rec.item.fixed_tokens, t)
            }
        ));
    }
    if r.unsure > 0 {
        o.push_str(&format!("  {}: {}\n", t.unsure, r.unsure));
    }

    if !r.cannot_disable.is_empty() {
        o.push_str(&format!("\n{}\n", t.cannot));
        for rec in &r.cannot_disable {
            o.push_str(&format!(
                "  - {} ({}): {} [{}]\n",
                rec.item.name,
                kind_singular(rec.item.kind, lang),
                reason_text(rec.reason, lang),
                tok(rec.item.fixed_tokens, t)
            ));
        }
    }

    if !r.problems.is_empty() {
        o.push_str(&format!("\n{}\n", t.problems));
        for p in &r.problems {
            o.push_str(&format!("  - {p}\n"));
        }
    }

    o.push('\n');
    if let Some((model, date)) = &r.profile {
        o.push_str(&format!(
            "{}\n",
            t.profile.replace("{model}", model).replace("{date}", date)
        ));
    }
    if r.has_mcp {
        o.push_str(&format!("{}\n", t.mcp_note));
    }
    o.push_str(&format!("{}: {}.", t.savings, tok(r.savings, t)));
    if !r.recommendations.is_empty() {
        o.push_str(&format!(" {}", t.hint));
    }
    o.push('\n');
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forced_language_wins() {
        assert_eq!(select_lang(Some("tr"), Some("en_US"), None, None), Lang::Tr);
        assert_eq!(select_lang(Some("EN"), Some("tr_TR"), None, None), Lang::En);
    }

    #[test]
    fn locale_order_and_prefix() {
        assert_eq!(select_lang(None, Some("tr_TR.UTF-8"), None, None), Lang::Tr);
        assert_eq!(
            select_lang(None, None, Some("tr_TR"), Some("en_US")),
            Lang::Tr
        );
        assert_eq!(select_lang(None, None, None, Some("tr")), Lang::Tr);
        // First non-empty variable decides, as in POSIX.
        assert_eq!(select_lang(None, Some("C"), None, Some("tr_TR")), Lang::En);
        assert_eq!(select_lang(None, Some(""), None, Some("tr_TR")), Lang::Tr);
    }

    #[test]
    fn default_and_invalid_forced_fall_back() {
        assert_eq!(select_lang(None, None, None, None), Lang::En);
        assert_eq!(select_lang(Some("de"), None, None, Some("tr_TR")), Lang::Tr);
        assert_eq!(select_lang(None, None, None, Some("en_US.UTF-8")), Lang::En);
    }

    #[test]
    fn zero_token_recommendation_is_marked_and_kept_out_of_top() {
        let mut php = Item {
            id: "mcp:php-docs".into(),
            kind: Kind::McpServer,
            name: "php-docs".into(),
            origin: Origin::User,
            enabled: true,
            fixed_tokens: 0,
            deferred: false,
            toggle: Toggle::McpSetting,
            locked: false,
            children: Vec::new(),
            description: String::new(),
        };
        php.toggle = Toggle::McpSetting;
        let traits = ProjectTraits {
            languages: ["rust".to_string()].into_iter().collect(),
            markers: Default::default(),
        };
        let r = build(&[php], &traits, Vec::new(), None);
        assert_eq!(r.recommendations.len(), 1);
        assert!(r.top.is_empty());
        assert_eq!(r.savings, 0);
        let out = render_text(&r, Lang::En);
        assert!(out.contains("php-docs (MCP server): "), "{out}");
        assert!(out.contains("[no measured saving]"), "{out}");
        assert!(!out.contains("[≈0 tokens]"), "{out}");
    }
}
