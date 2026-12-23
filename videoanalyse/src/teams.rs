//! „Farbgruppen zuordnen“: the role of every jersey colour group, in the viewer (replaces
//! editing `teams.json` by hand). `hb teams` measures the groups and proposes a role per group
//! (field teams by people on the court, goalkeepers by the goal area, referees, noise); the user
//! confirms or picks another role, swaps home and guest if needed, and „Fertig“ writes the roles
//! into `teams.json` and continues the analysis.
//!
//! Wrong examples (a referee among the players) are marked by click and moved to another group,
//! a new group or sorted out: the person's colour becomes an extra centre of the target group,
//! so everyone looking alike moves too. Groups can be merged (`group_of` in teams.json). Changes
//! are collected on screen only (the images move at once, „Rückgängig“ steps back); „Anwenden und
//! neu messen“ writes teams.json and runs `hb teams`, „Fertig“ saves without measuring.
//!
//! Files: `teams.json` (read, `roles` written), `teams_proposal.json` and `teams_samples/`
//! (read; written by `hb teams`).

use crate::hb::{Job, Tail};
use crate::theme::{self, ACCENT, INK, LINE, MUTED, PAPER, REVIEW, WHITE};
use egui::{Color32, ColorImage, RichText, Sense, Stroke, TextureHandle, pos2, vec2};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Roles of teams.json, with label and chip colour.
const ROLES: [(&str, &str); 6] = [
    ("heim", "Heim"),
    ("gast", "Gast"),
    ("tw_heim", "TW Heim"),
    ("tw_gast", "TW Gast"),
    ("schiri", "Schiri"),
    ("verwerfen", "Verwerfen"),
];

fn role_label(r: &str) -> &str {
    ROLES.iter().find(|x| x.0 == r).map(|x| x.1).unwrap_or("–")
}

fn swapped(r: &str) -> &str {
    match r {
        "heim" => "gast",
        "gast" => "heim",
        "tw_heim" => "tw_gast",
        "tw_gast" => "tw_heim",
        x => x,
    }
}

#[derive(Deserialize, Clone, Default)]
struct Group {
    group: usize,
    role: String,
    reason: String,
    sure: bool,
    share: f64,
    per_frame: f64,
    #[serde(default)]
    centres: Vec<usize>,
    #[serde(default)]
    samples: Vec<Sample>,
    /// formed on screen, not yet measured
    #[serde(skip)]
    fresh: bool,
}

#[derive(Deserialize, Clone, Default)]
struct Sample {
    file: String,
    feature: Vec<f64>,
    #[serde(default)]
    edge: bool,
    /// the person's look (Re-ID embedding, base64); kept with the role in teams.json
    #[serde(default)]
    emb: String,
    /// moved here on screen, not yet measured
    #[serde(skip)]
    moved: bool,
}

/// Where marked examples go.
#[derive(Clone, Copy)]
enum Target {
    Group(usize),
    /// a new colour with this role
    NewAs(&'static str),
}

/// Jersey and shorts colour.
type Pair = ([u8; 3], [u8; 3]);

/// Colours picked by the user per role (display only, so not in teams.json: changing them
/// must not make the analysis stale).
const COLORS_FILE: &str = "teams_colors.json";
const KEYS: [&str; 2] = ["trikot", "hose"];

/// Role cards, in this order; "" = not yet assigned („Noch offen“).
const CARD_ROLES: [&str; 7] = ["", "heim", "gast", "tw_heim", "tw_gast", "schiri", "verwerfen"];

#[derive(Deserialize, Default, Clone)]
struct Proposal {
    #[serde(default)]
    home: String,
    #[serde(default)]
    guest: String,
    #[serde(default)]
    side_from: String,
    groups: Vec<Group>,
}

pub struct Teams {
    pub dir: PathBuf,
    hb: PathBuf,
    pub title: String,
    /// teams.json as read (centres kept when the roles are written)
    model: Value,
    prop: Option<Proposal>,
    /// chosen role per group ("" = open)
    roles: Vec<String>,
    /// chosen role per centre of teams.json: survives new measurements and new group numbers
    centre_roles: Vec<String>,
    /// marked examples (group, index in its samples)
    marked: HashSet<(usize, usize)>,
    /// state before each change not yet applied, for „Rückgängig“
    history: Vec<Snapshot>,
    /// changes collected on screen since teams.json was last written
    pending: usize,
    /// „‹ Spiele“ with changes not applied: ask what to do
    leave_ask: bool,
    /// „Gruppen neu bilden“: ask before throwing everything away
    reset_ask: bool,
    tex: HashMap<String, Option<TextureHandle>>,
    /// pixels of the example images (for the sampled colours and the pipette)
    pix: HashMap<String, Option<image::RgbImage>>,
    /// jersey and shorts colour per role, sampled from its images (cleared on every change)
    looks: HashMap<String, Option<Pair>>,
    /// colours the user picked per role (teams_colors.json: {"heim": {"trikot": [r,g,b], …}});
    /// only for showing – not an input of the analysis
    colors: Value,
    /// pipette on: (role, 0 = Trikot / 1 = Hose)
    pipette: Option<(String, usize)>,
    /// pipette: the example shown enlarged to pick in
    pipette_big: Option<String>,
    /// colours marked whole with „Gleiche Farbe dazu“: moving them changes their role
    whole: HashSet<usize>,
    job: Option<Job>,
    tail: Tail,
    msg: String,
    msg_err: bool,
    started: bool,
    /// Some(true): roles written („Fertig“), Some(false): closed without
    pub result: Option<bool>,
}

/// What „Rückgängig“ restores.
#[derive(Clone)]
struct Snapshot {
    model: Value,
    colors: Value,
    centre_roles: Vec<String>,
    prop: Option<Proposal>,
    roles: Vec<String>,
}

fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

fn group_of(model: &Value) -> Vec<usize> {
    let n = model["centers"].as_array().map_or(0, |a| a.len());
    match model["group_of"].as_array() {
        Some(a) if a.len() == n => a.iter().map(|g| g.as_u64().unwrap_or(0) as usize).collect(),
        _ => (0..n).collect(),
    }
}

/// Appends the look of one person to teams.json (`appearance`), unless it has none.
fn add_exemplar(model: &mut Value, centre: usize, emb: &str, hand: bool) {
    if emb.is_empty() || !model.is_object() {
        return;
    }
    if !model["appearance"].is_array() {
        model["appearance"] = Value::Array(vec![]);
    }
    if let Some(a) = model["appearance"].as_array_mut() {
        if a.iter()
            .any(|e| e["emb"].as_str() == Some(emb) && e["center"].as_u64() == Some(centre as u64))
        {
            return;
        }
        let mut e = serde_json::json!({"center": centre, "emb": emb});
        if hand {
            e["hand"] = Value::Bool(true);
        }
        a.push(e);
    }
}

fn group_count(model: &Value) -> usize {
    group_of(model).iter().map(|g| g + 1).max().unwrap_or(0)
}

fn load_proposal(dir: &Path, groups: usize) -> Option<Proposal> {
    let s = std::fs::read_to_string(dir.join("teams_proposal.json")).ok()?;
    let p: Proposal = serde_json::from_str(&s).ok()?;
    (p.groups.len() == groups && groups > 0).then_some(p)
}

impl Teams {
    pub fn new(hb: PathBuf, dir: PathBuf, title: String) -> Result<Teams, String> {
        let path = dir.join("teams.json");
        let (model, centre_roles) = match std::fs::read_to_string(&path) {
            Ok(s) => {
                let v: Value = serde_json::from_str(&s).map_err(|e| format!("{}: {e}", path.display()))?;
                let roles: Vec<String> = v["roles"]
                    .as_array()
                    .map(|a| a.iter().map(|r| r.as_str().unwrap_or("").to_string()).collect())
                    .unwrap_or_default();
                (v, roles)
            }
            Err(_) => (Value::Null, vec![]),
        };
        let colors = std::fs::read_to_string(dir.join(COLORS_FILE))
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .filter(Value::is_object)
            .unwrap_or_else(|| serde_json::json!({}));
        let mut t = Teams {
            dir,
            hb,
            title,
            model,
            prop: None,
            roles: vec![],
            centre_roles,
            marked: HashSet::new(),
            history: vec![],
            pending: 0,
            leave_ask: false,
            reset_ask: false,
            tex: HashMap::new(),
            pix: HashMap::new(),
            looks: HashMap::new(),
            colors,
            pipette: None,
            pipette_big: None,
            whole: HashSet::new(),
            job: None,
            tail: Tail::new(3),
            msg: String::new(),
            msg_err: false,
            started: false,
            result: None,
        };
        t.take_proposal();
        Ok(t)
    }

    /// No `hb` step running (scripted screenshots wait for this).
    pub fn idle(&self) -> bool {
        self.started && self.job.is_none()
    }

    /// Reads the proposal; roles chosen (or saved) for all centres of a group win over the
    /// proposed one.
    fn take_proposal(&mut self) {
        let Some(p) = load_proposal(&self.dir, group_count(&self.model)) else {
            return;
        };
        self.roles = p
            .groups
            .iter()
            .map(|g| {
                let rs: Vec<&str> = g
                    .centres
                    .iter()
                    .map(|&c| self.centre_roles.get(c).map_or("", String::as_str))
                    .collect();
                match rs.first() {
                    Some(r) if !r.is_empty() && rs.iter().all(|x| x == r) => r.to_string(),
                    _ => g.role.clone(),
                }
            })
            .collect();
        self.marked.clear();
        self.looks.clear();
        self.prop = Some(p);
    }

    /// Sets the role of a group (and of its centres).
    fn set_role(&mut self, g: usize, role: &str) {
        if let Some(r) = self.roles.get_mut(g) {
            *r = role.to_string();
        }
        self.looks.clear();
        let gof = group_of(&self.model);
        self.centre_roles.resize(gof.len(), String::new());
        for (c, &cg) in gof.iter().enumerate() {
            if cg == g {
                self.centre_roles[c] = role.to_string();
            }
        }
    }

    /// After a change on screen: compact group numbers (a merged group leaves a gap) in teams.json,
    /// the cards and the roles; nothing is written or measured.
    fn changed(&mut self) {
        let gof = group_of(&self.model);
        let mut ids: Vec<usize> = gof.clone();
        ids.sort_unstable();
        ids.dedup();
        let new_gof: Vec<usize> = gof.iter().map(|g| ids.binary_search(g).unwrap_or(0)).collect();
        self.model["group_of"] = Value::from(new_gof);
        self.centre_roles.resize(gof.len(), String::new());
        self.roles = ids
            .iter()
            .map(|&g| self.roles.get(g).cloned().unwrap_or_default())
            .collect();
        if let Some(p) = self.prop.as_mut() {
            p.groups.retain(|g| ids.binary_search(&g.group).is_ok());
            for g in &mut p.groups {
                g.group = ids.binary_search(&g.group).unwrap_or(0);
            }
            p.groups.sort_by_key(|g| g.group);
        }
        // roles in the file only as far as they were saved: the analysis must not go on before „Fertig“
        let n = gof.len();
        let mut file: Vec<String> = self.model["roles"]
            .as_array()
            .map(|a| a.iter().map(|r| r.as_str().unwrap_or("").to_string()).collect())
            .unwrap_or_default();
        file.resize(n, String::new());
        self.model["roles"] = Value::from(file);
        self.marked.clear();
        self.looks.clear();
        self.pending += 1;
    }

    /// Writes the collected changes to teams.json and measures again.
    fn apply(&mut self, ctx: &egui::Context) {
        if let Err(e) = self.write_model() {
            self.msg = e;
            self.msg_err = true;
            return;
        }
        self.pending = 0;
        self.history.clear();
        self.start(ctx);
    }

    fn write_model(&self) -> Result<(), String> {
        let cpath = self.dir.join(COLORS_FILE);
        if self.colors.as_object().is_some_and(|o| !o.is_empty()) {
            let s = serde_json::to_string_pretty(&self.colors).map_err(|e| e.to_string())?;
            std::fs::write(&cpath, s + "\n").map_err(|e| format!("{}: {e}", cpath.display()))?;
        } else {
            let _ = std::fs::remove_file(&cpath);
        }
        let path = self.dir.join("teams.json");
        serde_json::to_string_pretty(&self.model)
            .map_err(|e| e.to_string())
            .and_then(|s| std::fs::write(&path, s + "\n").map_err(|e| e.to_string()))
            .map_err(|e| format!("{}: {e}", path.display()))
    }

    fn remember(&mut self) {
        self.history.push(Snapshot {
            model: self.model.clone(),
            colors: self.colors.clone(),
            centre_roles: self.centre_roles.clone(),
            prop: self.prop.clone(),
            roles: self.roles.clone(),
        });
    }

    /// Moves the marked examples: each becomes a centre of the target group (on screen at once,
    /// written with „Anwenden“ or „Fertig“).
    fn move_marked(&mut self, target: Target) {
        let Some(p) = self.prop.as_ref() else { return };
        let groups = group_count(&self.model);
        let (tid, role) = match target {
            Target::Group(h) => (h, self.roles.get(h).cloned().unwrap_or_default()),
            Target::NewAs(r) => (groups, r.to_string()),
        };
        let mut marked: Vec<(usize, usize)> = self.marked.iter().copied().filter(|m| m.0 != tid).collect();
        marked.sort_unstable();
        let moved: Vec<Sample> = marked
            .iter()
            .filter_map(|&(g, s)| p.groups.get(g).and_then(|x| x.samples.get(s)).cloned())
            .filter(|s| s.feature.len() == 5)
            .collect();
        if moved.is_empty() {
            self.marked.clear();
            return;
        }
        self.remember();
        let mut gof = group_of(&self.model);
        self.centre_roles.resize(gof.len(), String::new());
        let file_role = match target {
            Target::Group(h) => gof
                .iter()
                .position(|&g| g == h)
                .and_then(|c| self.model["roles"][c].as_str().map(str::to_string))
                .unwrap_or_default(),
            _ => String::new(),
        };
        let mut new_centres = vec![];
        for smp in &moved {
            let f = &smp.feature;
            // the same person moved again: re-hang its centre instead of adding a twin ...
            let same = self.model["centers"].as_array().and_then(|cs| {
                cs.iter().rposition(|c| {
                    c.as_array().is_some_and(|c| {
                        c.len() == f.len()
                            && c.iter()
                                .zip(f)
                                .all(|(a, b)| (a.as_f64().unwrap_or(f64::NAN) - b).abs() < 0.01)
                    })
                })
            });
            // ... unless that would empty its group (then a new centre, which wins the tie)
            let same = same.filter(|&c| gof.iter().filter(|&&g| g == gof[c]).count() > 1);
            if let Some(c) = same {
                gof[c] = tid;
                self.centre_roles[c] = role.clone();
                new_centres.push(c);
                continue;
            }
            if let Some(cs) = self.model["centers"].as_array_mut() {
                cs.push(Value::from(f.clone()));
            }
            if let Some(rs) = self.model["roles"].as_array_mut() {
                rs.push(Value::from(file_role.clone()));
            }
            new_centres.push(gof.len());
            gof.push(tid);
            self.centre_roles.push(role.clone());
        }
        self.model["group_of"] = Value::from(gof);
        // the look of each moved person stays with its centre (hand = chosen by the user)
        for (smp, &c) in moved.iter().zip(&new_centres) {
            add_exemplar(&mut self.model, c, &smp.emb, true);
        }
        // the cards: the images leave their groups and join the target
        let Some(p) = self.prop.as_mut() else { return };
        for &(g, s) in marked.iter().rev() {
            if let Some(grp) = p.groups.get_mut(g)
                && s < grp.samples.len()
            {
                grp.samples.remove(s);
            }
        }
        let moved: Vec<Sample> = moved.into_iter().map(|s| Sample { moved: true, ..s }).collect();
        if tid == groups {
            p.groups.push(Group {
                group: tid,
                role: role.clone(),
                reason: "neu zusammengestellt – noch nicht gemessen".into(),
                centres: new_centres,
                samples: moved,
                fresh: true,
                ..Group::default()
            });
            self.roles.push(role);
        } else if let Some(grp) = p.groups.get_mut(tid) {
            grp.samples.extend(moved);
        }
        self.changed();
    }

    /// Moves the marked images to a role: into its largest colour, or a new colour for it.
    fn move_to_role(&mut self, role: &'static str) {
        let roles = self.roles.clone();
        self.marked.retain(|m| roles.get(m.0).map(String::as_str) != Some(role));
        // colours marked whole („Gleiche Farbe dazu“) change their role, no new centres
        let whole: Vec<usize> = self
            .prop
            .as_ref()
            .map(|p| {
                p.groups
                    .iter()
                    .filter(|g| {
                        self.whole.contains(&g.group)
                            && !g.samples.is_empty()
                            && (0..g.samples.len()).all(|i| self.marked.contains(&(g.group, i)))
                    })
                    .map(|g| g.group)
                    .collect()
            })
            .unwrap_or_default();
        self.whole.clear();
        if !whole.is_empty() {
            self.remember();
            for &g in &whole {
                self.set_role(g, role);
            }
            self.marked.retain(|m| !whole.contains(&m.0));
            if self.marked.is_empty() {
                return;
            }
        }
        let target = self
            .prop
            .as_ref()
            .and_then(|p| {
                p.groups
                    .iter()
                    .filter(|g| roles.get(g.group).map(String::as_str) == Some(role))
                    .max_by(|a, b| a.share.total_cmp(&b.share))
                    .map(|g| Target::Group(g.group))
            })
            .unwrap_or(Target::NewAs(role));
        self.move_marked(target);
    }

    /// Throws the groups away (teams.json, proposal) and forms them anew with `hb teams`.
    fn reset_groups(&mut self, ctx: &egui::Context) {
        for f in ["teams.json", "teams_proposal.json"] {
            let _ = std::fs::remove_file(self.dir.join(f));
        }
        self.model = Value::Null;
        self.prop = None;
        self.roles.clear();
        self.centre_roles.clear();
        self.marked.clear();
        self.history.clear();
        self.pending = 0;
        self.start(ctx);
    }

    fn undo(&mut self) {
        let Some(snap) = self.history.pop() else { return };
        self.model = snap.model;
        self.colors = snap.colors;
        self.looks.clear();
        self.centre_roles = snap.centre_roles;
        self.prop = snap.prop;
        self.roles = snap.roles;
        self.marked.clear();
        self.pending = self.pending.saturating_sub(1);
    }

    fn start(&mut self, ctx: &egui::Context) {
        let args = vec!["teams".into(), "--run".into(), self.dir.to_string_lossy().into_owned()];
        match Job::start(&self.hb, &args, ctx.clone()) {
            Ok(j) => {
                self.job = Some(j);
                self.msg = "Farbgruppen werden gemessen und Beispielbilder ausgeschnitten …".into();
                self.msg_err = false;
            }
            Err(e) => {
                self.msg = e;
                self.msg_err = true;
            }
        }
    }

    fn tick(&mut self, ctx: &egui::Context) {
        if !self.started {
            self.started = true;
            if self.prop.is_none() {
                self.start(ctx);
            }
        }
        let Some(job) = self.job.as_mut() else { return };
        for l in job.rx.try_iter().collect::<Vec<_>>() {
            self.tail.push(l);
        }
        match job.poll() {
            None => ctx.request_repaint_after(std::time::Duration::from_millis(200)),
            Some(res) => {
                std::thread::sleep(std::time::Duration::from_millis(30));
                for l in job.rx.try_iter().collect::<Vec<_>>() {
                    self.tail.push(l);
                }
                self.job = None;
                self.tex.clear();
                self.pix.clear();
                self.looks.clear();
                // hb teams may have formed the groups just now
                if let Ok(s) = std::fs::read_to_string(self.dir.join("teams.json"))
                    && let Ok(v) = serde_json::from_str::<Value>(&s)
                {
                    self.model = v;
                }
                self.take_proposal();
                match (res, &self.prop) {
                    (Ok(()), Some(_)) => self.msg.clear(),
                    (Ok(()), None) => {
                        self.msg = "hb teams hat keine Vorschläge geschrieben".into();
                        self.msg_err = true;
                    }
                    (Err(e), _) => {
                        let last = self.tail.lines.back().cloned().unwrap_or_default();
                        self.msg = format!("hb teams {e}: {last}");
                        self.msg_err = true;
                    }
                }
                ctx.request_repaint();
            }
        }
    }

    fn texture(&mut self, ctx: &egui::Context, rel: &str) -> Option<TextureHandle> {
        if let Some(t) = self.tex.get(rel) {
            return t.clone();
        }
        let img = image::open(self.dir.join(rel)).ok();
        self.pix.insert(rel.to_string(), img.as_ref().map(|i| i.to_rgb8()));
        let t = img.map(|img| {
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let ci = ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            ctx.load_texture(rel.to_string(), ci, egui::TextureOptions::LINEAR)
        });
        self.tex.insert(rel.to_string(), t.clone());
        t
    }

    fn proposed(&self, g: usize) -> &str {
        self.prop.as_ref().map_or("", |p| p.groups[g].role.as_str())
    }

    fn missing(&self) -> Vec<&'static str> {
        let mut out = vec![];
        if self.roles.iter().any(|r| r.is_empty()) {
            out.push("nicht jede Gruppe hat eine Rolle");
        }
        if !self.roles.iter().any(|r| r == "heim") {
            out.push("keine Gruppe ist Heim");
        }
        if !self.roles.iter().any(|r| r == "gast") {
            out.push("keine Gruppe ist Gast");
        }
        out
    }

    fn save(&mut self) {
        if !self.model.is_object() {
            self.msg = "teams.json fehlt".into();
            self.msg_err = true;
            return;
        }
        let per_centre: Vec<String> = group_of(&self.model)
            .iter()
            .map(|&g| self.roles.get(g).cloned().unwrap_or_default())
            .collect();
        self.model["roles"] = Value::from(per_centre);
        self.keep_card_looks();
        match self.write_model() {
            Ok(()) => self.result = Some(true),
            Err(e) => {
                self.msg = e;
                self.msg_err = true;
            }
        }
    }

    /// The looks of the images on the cards (as confirmed with „Fertig“) as exemplars of their
    /// group's first centre; the hand-moved ones stay as they are.
    fn keep_card_looks(&mut self) {
        let gof = group_of(&self.model);
        if let Some(a) = self.model["appearance"].as_array_mut() {
            a.retain(|e| e["hand"].as_bool() == Some(true));
        }
        let Some(p) = self.prop.as_ref() else { return };
        let mut add = vec![];
        for g in &p.groups {
            let Some(c) = gof.iter().position(|&x| x == g.group) else {
                continue;
            };
            for smp in g.samples.iter().filter(|s| !s.moved) {
                add.push((c, smp.emb.clone()));
            }
        }
        for (c, emb) in add {
            add_exemplar(&mut self.model, c, &emb, false);
        }
    }

    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.tick(&ctx);
        self.pipette_view(&ctx);
        if self.leave_ask {
            egui::Modal::new(egui::Id::unique("teams_leave")).show(&ctx, |ui| {
                ui.set_width(420.0);
                ui.label(
                    RichText::new("ÄNDERUNGEN SPEICHERN?")
                        .font(theme::display(20.0))
                        .color(INK),
                );
                ui.label(format!(
                    "{} Änderung(en) an den Farbgruppen sind noch nicht gespeichert.",
                    self.pending
                ));
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.add(egui::Button::new(RichText::new("Speichern").strong())).clicked() {
                        match self.write_model() {
                            Ok(()) => self.result = Some(false),
                            Err(e) => {
                                self.msg = e;
                                self.msg_err = true;
                            }
                        }
                        self.leave_ask = false;
                    }
                    if ui.button("Verwerfen").clicked() {
                        self.result = Some(false);
                        self.leave_ask = false;
                    }
                    if ui.button("Abbrechen").clicked() {
                        self.leave_ask = false;
                    }
                });
            });
        }
        self.reset_dialog(&ctx);
        egui::Panel::top("teams_header")
            .exact_size(48.0)
            .frame(egui::Frame::NONE.fill(INK).inner_margin(egui::Margin::symmetric(16, 0)))
            .show(ui, |ui| self.header(ui));
        egui::Panel::right("teams_side")
            .exact_size(340.0)
            .frame(
                egui::Frame::NONE
                    .fill(WHITE)
                    .inner_margin(egui::Margin::symmetric(16, 12)),
            )
            .show(ui, |ui| self.side(ui));
        egui::CentralPanel::no_frame().show(ui, |ui| {
            ui.painter().rect_filled(ui.max_rect(), 0.0, PAPER);
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(16, 12))
                .show(ui, |ui| self.cards(ui, &ctx));
        });
    }

    fn reset_dialog(&mut self, ctx: &egui::Context) {
        if !self.reset_ask {
            return;
        }
        egui::Modal::new(egui::Id::unique("teams_reset")).show(ctx, |ui| {
            ui.set_width(440.0);
            ui.label(
                RichText::new("GRUPPEN NEU BILDEN?")
                    .font(theme::display(20.0))
                    .color(INK),
            );
            ui.add(
                egui::Label::new(
                    "Alle Farbgruppen, zusammengefasste und verschobene Bilder und die gewählten Rollen gehen \
                     verloren. Die VideoAnalyse bildet die Gruppen danach von vorn, wie beim ersten Mal.",
                )
                .wrap(),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui
                    .add(egui::Button::new(RichText::new("Neu bilden").strong()))
                    .clicked()
                {
                    self.reset_ask = false;
                    self.reset_groups(ui.ctx());
                }
                if ui.button("Abbrechen").clicked() {
                    self.reset_ask = false;
                }
            });
        });
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_centered(|ui| {
            ui.label(
                RichText::new("TEAMWERK-VIDEOANALYSE")
                    .font(theme::display(22.0))
                    .color(WHITE),
            );
            ui.add_space(16.0);
            if ui.button("‹ Spiele").clicked() {
                if self.pending > 0 {
                    self.leave_ask = true;
                } else {
                    self.result = Some(false);
                }
            }
            ui.add_space(8.0);
            ui.label(
                RichText::new("Farbgruppen zuordnen")
                    .size(14.0)
                    .color(Color32::from_gray(170)),
            );
            ui.label(RichText::new(&self.title).size(14.0).color(WHITE).strong());
        });
    }

    fn side(&mut self, ui: &mut egui::Ui) {
        ui.set_max_width(ui.available_width());
        ui.label(RichText::new("FARBGRUPPEN").font(theme::display(20.0)).color(INK));
        ui.add_space(4.0);
        if self.job.is_some() {
            ui.add(egui::Label::new(RichText::new(&self.msg).color(INK)).wrap());
            if let Some(f) = self.progress() {
                ui.add(egui::ProgressBar::new(f).fill(ACCENT).show_percentage());
            }
            return;
        }
        if self.prop.is_none() {
            ui.add(egui::Label::new(RichText::new(&self.msg).color(REVIEW)).wrap());
            if ui.button("Erneut versuchen").clicked() {
                self.start(ui.ctx());
            }
            return;
        }
        ui.label(
            RichText::new(
                "Die VideoAnalyse hat die Personen nach Trikot und Hose sortiert und je Rolle eine Karte \
                 gefüllt. Bilder, die nicht passen, anklicken und oben die richtige Rolle wählen – \
                 z. B. alle Schiris einsammeln. „Gleiche Farbe dazu“ nimmt alle Bilder derselben Farbe \
                 mit.\n\nTrikot- und Hosenfarbe sind aus den Bildern abgetastet; stimmt eine nicht, \
                 auf das Farbfeld klicken und im Bild auf die richtige Stelle (Pipette).\n\nGemessen \
                 wird erst mit „Anwenden und neu messen“; dann wandern ähnlich Aussehende mit. Rot \
                 unterstrichen: Grenzfälle, die am ehesten woanders hingehören.",
            )
            .color(INK),
        );
        ui.add_space(10.0);

        // the two teams with their colours
        let (home, guest, from) = self
            .prop
            .as_ref()
            .map(|p| (p.home.clone(), p.guest.clone(), p.side_from.clone()))
            .unwrap_or_default();
        for (role, name) in [("heim", home), ("gast", guest)] {
            let has = self.roles.iter().any(|r| r == role);
            let cols: Vec<[u8; 3]> = if has {
                let (t, h, _) = self.role_colours(role);
                vec![t, h]
            } else {
                vec![]
            };
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(64.0, 22.0), Sense::hover());
                theme::chip(
                    ui.painter(),
                    pos2(r.left() + 4.0, r.center().y),
                    role_label(role),
                    theme::display(15.0),
                    INK,
                    WHITE,
                );
                swatches(ui, &cols, 18.0);
                let n = if name.is_empty() { "–".to_string() } else { name };
                ui.add(egui::Label::new(RichText::new(n).color(INK).strong()).truncate());
            });
        }
        let unsure = self.prop.as_ref().is_some_and(|p| {
            p.groups
                .iter()
                .any(|g| (g.role == "heim" || g.role == "gast") && !g.sure)
        });
        ui.add_space(4.0);
        if !from.is_empty() {
            ui.label(
                RichText::new(format!("Heim/Gast nach den Trikotfarben in „{from}“"))
                    .size(12.0)
                    .color(MUTED),
            );
        } else if unsure {
            ui.label(
                RichText::new("Welche Farbe Heim ist, kann die VideoAnalyse beim ersten Spiel einer Mannschaft nicht wissen – bitte prüfen.")
                    .size(12.0)
                    .color(REVIEW),
            );
        }
        if ui
            .button("Heim und Gast tauschen")
            .on_hover_text("tauscht Heim und Gast, die Torhüter mit")
            .clicked()
        {
            for g in 0..self.roles.len() {
                let r = swapped(&self.roles[g]).to_string();
                self.set_role(g, &r);
            }
        }
        ui.add_space(12.0);
        let differs = (0..self.roles.len())
            .filter(|&g| self.roles[g] != self.proposed(g))
            .count();
        if differs > 0 {
            ui.label(
                RichText::new(format!("{differs} Gruppe(n) abweichend vom Vorschlag"))
                    .size(12.0)
                    .color(MUTED),
            );
            if ui.button("Alle Vorschläge übernehmen").clicked() {
                for g in 0..self.roles.len() {
                    let r = self.proposed(g).to_string();
                    self.set_role(g, &r);
                }
            }
        }
        if !self.history.is_empty()
            && ui
                .button("Rückgängig")
                .on_hover_text("nimmt das letzte Verschieben oder Zusammenfassen zurück")
                .clicked()
        {
            self.undo();
            return;
        }
        if self.pending > 0 {
            if ui
                .add(egui::Button::new(RichText::new("Anwenden und neu messen").strong()))
                .on_hover_text("schreibt die Änderungen in teams.json und misst alle Gruppen neu (hb teams)")
                .clicked()
            {
                self.apply(ui.ctx());
            }
        } else if ui
            .button("Neu messen")
            .on_hover_text("misst die Gruppen erneut (hb teams); gewählte Rollen bleiben")
            .clicked()
        {
            self.start(ui.ctx());
        }
        if ui
            .button("Gruppen neu bilden …")
            .on_hover_text("alle Gruppen, Verschiebungen und Rollen verwerfen und die Farbgruppen von vorn bilden")
            .clicked()
        {
            self.reset_ask = true;
        }
        ui.add_space(12.0);
        let missing = self.missing();
        for m in &missing {
            ui.colored_label(REVIEW, *m);
        }
        if !self.msg.is_empty() {
            ui.colored_label(if self.msg_err { REVIEW } else { INK }, &self.msg);
        }
        let done = egui::Button::new(RichText::new("Fertig").font(theme::display(18.0)).color(INK))
            .fill(ACCENT)
            .min_size(vec2(140.0, 34.0));
        let resp = ui.add_enabled(missing.is_empty(), done);
        if resp
            .on_hover_text("schreibt die Rollen in teams.json und setzt die Analyse fort")
            .clicked()
        {
            self.save();
        }
    }

    /// Progress of `hb teams` (from its lines "Beispielbilder i/n").
    fn progress(&self) -> Option<f32> {
        let l = self
            .tail
            .lines
            .iter()
            .rev()
            .find(|l| l.starts_with("Beispielbilder "))?;
        let (i, n) = l.trim_start_matches("Beispielbilder ").split_once('/')?;
        let (i, n): (f32, f32) = (i.trim().parse().ok()?, n.trim().parse().ok()?);
        (n > 0.0).then_some(i / n)
    }

    /// While `hb teams` runs: what happens, with progress, in the middle of the screen.
    fn waiting(&self, ui: &mut egui::Ui) {
        let area = ui.max_rect();
        let card = egui::Rect::from_center_size(area.center(), vec2(area.width().min(520.0), 190.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(card), |ui| {
            egui::Frame::NONE
                .fill(WHITE)
                .stroke(Stroke::new(1.0, LINE))
                .corner_radius(6.0)
                .inner_margin(egui::Margin::symmetric(20, 16))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("VORSCHLÄGE WERDEN BERECHNET").font(theme::display(20.0)).color(INK));
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(
                                "Die VideoAnalyse misst jede Trikotfarbe (wie viele gleichzeitig im Feld, wie oft im \
                                 Torraum) und schneidet Beispielbilder aus dem Video. Das dauert meist unter einer Minute.",
                            )
                            .color(MUTED),
                        )
                        .wrap(),
                    );
                    ui.add_space(8.0);
                    match self.progress() {
                        Some(f) => {
                            ui.add(
                                egui::ProgressBar::new(f)
                                    .fill(ACCENT)
                                    .desired_width(ui.available_width())
                                    .show_percentage(),
                            );
                        }
                        None => {
                            ui.spinner();
                        }
                    }
                    if let Some(l) = self.tail.lines.back() {
                        ui.add(egui::Label::new(RichText::new(l).size(11.0).color(MUTED)).truncate());
                    }
                });
        });
    }

    fn cards(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.job.is_some() && self.prop.is_none() {
            self.waiting(ui);
            return;
        }
        if self.job.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Wird neu gemessen …").color(INK).strong());
            });
            ui.disable();
        } else if let Some((role, which)) = self.pipette.clone() {
            egui::Frame::NONE
                .fill(INK)
                .corner_radius(6.0)
                .inner_margin(egui::Margin::symmetric(14, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "PIPETTE · {} {}",
                                ["TRIKOT", "HOSE"][which],
                                role_label(&role).to_uppercase()
                            ))
                            .font(theme::display(17.0))
                            .color(WHITE),
                        );
                        ui.label(
                            RichText::new(
                                "ein Bild anklicken – es öffnet sich groß, dort auf die richtige Farbe klicken",
                            )
                            .color(WHITE),
                        );
                        if ui.button("Abbrechen").clicked() {
                            self.pipette = None;
                            self.pipette_big = None;
                        }
                    });
                });
            ui.add_space(8.0);
        } else if !self.marked.is_empty() {
            self.move_bar(ui);
        } else if self.pending > 0 {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} Änderung(en) gesammelt – Anteile und Vorschläge zeigen noch den alten Stand.",
                        self.pending
                    ))
                    .color(INK),
                );
                if ui.button("Anwenden und neu messen").clicked() {
                    self.apply(ctx);
                }
            });
            ui.add_space(6.0);
        } else {
            ui.label(
                RichText::new(
                    "Bilder anklicken, die nicht in ihre Rolle passen – dann oben die richtige Rolle wählen.",
                )
                .color(MUTED),
            );
            ui.add_space(6.0);
        }
        let Some(p) = self.prop.as_ref() else { return };
        let groups = p.groups.clone();
        let (home, guest) = (p.home.clone(), p.guest.clone());
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for role in CARD_ROLES {
                let mut mine: Vec<&Group> = groups
                    .iter()
                    .filter(|g| self.roles.get(g.group).map_or("", String::as_str) == role)
                    .collect();
                if role.is_empty() && mine.is_empty() {
                    continue;
                }
                mine.sort_by(|a, b| b.fresh.cmp(&a.fresh).then(b.share.total_cmp(&a.share)));
                let team = match role {
                    "heim" | "tw_heim" => home.as_str(),
                    "gast" | "tw_gast" => guest.as_str(),
                    _ => "",
                };
                self.role_card(ui, ctx, role, &mine, team);
                ui.add_space(8.0);
            }
        });
    }

    /// Bar above the cards while images are marked: the role they belong to.
    fn move_bar(&mut self, ui: &mut egui::Ui) {
        let mut go: Option<&'static str> = None;
        let mut mark_whole = false;
        egui::Frame::NONE
            .fill(INK)
            .corner_radius(6.0)
            .inner_margin(egui::Margin::symmetric(14, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("{} BILD(ER) GEHÖREN ZU", self.marked.len()))
                            .font(theme::display(17.0))
                            .color(WHITE),
                    );
                    ui.add_space(8.0);
                    for (role, label) in ROLES {
                        let label = if role == "verwerfen" { "Aussortieren" } else { label };
                        if role_chip(ui, label, false, false)
                            .on_hover_text("diese Bilder (und beim Messen ähnlich Aussehende) dieser Rolle geben")
                            .clicked()
                        {
                            go = Some(role);
                        }
                    }
                    ui.add_space(8.0);
                    if ui
                        .button("Gleiche Farbe dazu")
                        .on_hover_text(
                            "alle Bilder derselben Farbe markieren – dann wechselt die ganze Farbe die Rolle",
                        )
                        .clicked()
                    {
                        mark_whole = true;
                    }
                    if ui.button("Markierung aufheben").clicked() {
                        self.marked.clear();
                        self.whole.clear();
                    }
                });
            });
        ui.add_space(8.0);
        if mark_whole && let Some(p) = self.prop.as_ref() {
            let gs: HashSet<usize> = self.marked.iter().map(|m| m.0).collect();
            for g in p.groups.iter().filter(|g| gs.contains(&g.group)) {
                for i in 0..g.samples.len() {
                    self.marked.insert((g.group, i));
                }
                self.whole.insert(g.group);
            }
        }
        if let Some(r) = go {
            self.move_to_role(r);
        }
    }

    /// One role: its colours (jersey and shorts) and all its images.
    fn role_card(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, role: &str, mine: &[&Group], team: &str) {
        let open = role.is_empty();
        egui::Frame::NONE
            .fill(WHITE)
            .stroke(Stroke::new(if open { 2.0 } else { 1.0 }, if open { REVIEW } else { LINE }))
            .corner_radius(6.0)
            .inner_margin(egui::Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                // header
                ui.horizontal(|ui| {
                    let title = if open {
                        "NOCH OFFEN".to_string()
                    } else if role == "verwerfen" {
                        "AUSSORTIERT".to_string()
                    } else {
                        role_label(role).to_uppercase()
                    };
                    let (r, _) = ui.allocate_exact_size(vec2(130.0, 28.0), Sense::hover());
                    theme::chip(
                        ui.painter(),
                        pos2(r.left() + 4.0, r.center().y),
                        &title,
                        theme::display(19.0),
                        if open { REVIEW } else { INK },
                        WHITE,
                    );
                    if !team.is_empty() {
                        ui.label(RichText::new(team).color(INK).strong());
                    }
                    let share: f64 = mine.iter().map(|g| g.share).sum();
                    if !mine.is_empty() {
                        ui.label(RichText::new(format!("{:.0} % der Personen", 100.0 * share)).color(MUTED));
                    }
                });
                if open {
                    ui.label(RichText::new("Diesen Farben fehlt noch eine Rolle.").color(REVIEW));
                }
                if !mine.is_empty() && role != "verwerfen" {
                    self.role_colour_line(ui, role, mine);
                }
                if mine.is_empty() {
                    ui.label(
                        RichText::new(match role {
                            "verwerfen" => "Hierher kommen Zuschauer, Bank und Fehlerkennungen: Bilder markieren, dann „Aussortieren“.",
                            _ => "Noch keine Bilder: passende Bilder markieren und oben diese Rolle wählen.",
                        })
                        .color(MUTED),
                    );
                    return;
                }
                ui.add_space(4.0);
                // all images: first the spread ones, then the borderline ones
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                    for edge in [false, true] {
                        for g in mine {
                            for (i, smp) in g.samples.iter().enumerate() {
                                if smp.edge == edge {
                                    self.tile(ui, ctx, g.group, i, smp);
                                }
                            }
                        }
                    }
                });
            });
    }

    /// Jersey and shorts colour of a role, sampled from the pixels of its examples (chest and
    /// shorts area of the spread ones; borderline cases only if there are no others).
    fn sampled(&mut self, role: &str) -> Option<Pair> {
        if let Some(v) = self.looks.get(role) {
            return *v;
        }
        let files: Vec<String> = self.prop.as_ref().map_or(vec![], |p| {
            let mine = || {
                p.groups
                    .iter()
                    .filter(|g| self.roles.get(g.group).map_or("", String::as_str) == role)
                    .flat_map(|g| g.samples.iter())
            };
            let spread: Vec<String> = mine().filter(|s| !s.edge).map(|s| s.file.clone()).collect();
            if spread.is_empty() {
                mine().map(|s| s.file.clone()).collect()
            } else {
                spread
            }
        });
        let (mut chest, mut shorts) = ([vec![], vec![], vec![]], [vec![], vec![], vec![]]);
        for f in &files {
            if !self.pix.contains_key(f) {
                let img = image::open(self.dir.join(f)).ok().map(|i| i.to_rgb8());
                self.pix.insert(f.clone(), img);
            }
            if let Some(Some(img)) = self.pix.get(f) {
                collect_rows(img, 0.22, 0.42, 4, &mut chest);
                collect_rows(img, 0.57, 0.66, 3, &mut shorts);
            }
        }
        let v = median_rgb(&mut chest).zip(median_rgb(&mut shorts));
        self.looks.insert(role.to_string(), v);
        v
    }

    /// The colours shown for a role: picked by the user, else sampled; and whether picked.
    fn role_colours(&mut self, role: &str) -> ([u8; 3], [u8; 3], [bool; 2]) {
        let (t, h) = self.sampled(role).unwrap_or(([200; 3], [200; 3]));
        let pick = |k: &str| json_rgb(&self.colors[role][k]);
        let (pt, ph) = (pick(KEYS[0]), pick(KEYS[1]));
        (pt.unwrap_or(t), ph.unwrap_or(h), [pt.is_some(), ph.is_some()])
    }

    /// Pipette: the colour at (fx, fy) (share of the image) of an example becomes the role's
    /// jersey or shorts colour (median of 5×5 pixels).
    fn pick(&mut self, file: &str, fx: f32, fy: f32) {
        let Some(c) = self.colour_at(file, fx, fy) else { return };
        let Some((role, which)) = self.pipette.take() else {
            return;
        };
        self.pipette_big = None;
        self.remember();
        if !self.colors[&role].is_object() {
            self.colors[&role] = serde_json::json!({});
        }
        self.colors[&role][KEYS[which]] = serde_json::json!(c);
        self.pending += 1;
    }

    /// The colour at (fx, fy) (share of the image) of an example: median of the
    /// `PICK_PX`×`PICK_PX` pixels around it.
    fn colour_at(&self, file: &str, fx: f32, fy: f32) -> Option<[u8; 3]> {
        let Some(Some(img)) = self.pix.get(file) else {
            return None;
        };
        let (w, h) = img.dimensions();
        let (cx, cy) = ((fx * w as f32) as i64, (fy * h as f32) as i64);
        let r = PICK_PX / 2;
        let mut px = [vec![], vec![], vec![]];
        for y in cy - r..=cy + r {
            for x in cx - r..=cx + r {
                if x >= 0 && y >= 0 && (x as u32) < w && (y as u32) < h {
                    let p = img.get_pixel(x as u32, y as u32).0;
                    for k in 0..3 {
                        px[k].push(p[k]);
                    }
                }
            }
        }
        median_rgb(&mut px)
    }

    /// Pipette: the chosen example enlarged; the crosshair shows the measured pixels and
    /// their colour, a click takes it.
    fn pipette_view(&mut self, ctx: &egui::Context) {
        let (Some(file), Some((role, which))) = (self.pipette_big.clone(), self.pipette.clone()) else {
            self.pipette_big = None;
            return;
        };
        let Some(tex) = self.texture(ctx, &file) else {
            self.pipette_big = None;
            return;
        };
        let [tw, th] = tex.size();
        let screen = ctx.content_rect().size();
        // as large as fits, but at most 12× (beyond that only single pixels grow)
        let scale = ((screen.y * 0.7) / th.max(1) as f32)
            .min((screen.x * 0.8) / tw.max(1) as f32)
            .clamp(1.0, 12.0);
        let size = vec2(tw as f32 * scale, th as f32 * scale);
        let mut close = false;
        let mut picked = None;
        let modal = egui::Modal::new(egui::Id::unique("teams_pipette")).show(ctx, |ui| {
            ui.label(
                RichText::new(format!(
                    "PIPETTE · {} {}",
                    ["TRIKOT", "HOSE"][which],
                    role_label(&role).to_uppercase()
                ))
                .font(theme::display(20.0))
                .color(INK),
            );
            ui.label(RichText::new("Auf die Stelle mit der richtigen Farbe klicken.").color(MUTED));
            ui.add_space(6.0);
            let (r, resp) = ui.allocate_exact_size(size, Sense::click());
            let p = ui.painter_at(r);
            p.image(
                tex.id(),
                r,
                egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
            let resp = resp.on_hover_cursor(egui::CursorIcon::Crosshair);
            let mut under = None;
            if let Some(pos) = resp.hover_pos() {
                let f = (pos - r.min) / r.size();
                // the measured square, snapped to the image pixels
                let (px, py) = ((f.x * tw as f32).floor(), (f.y * th as f32).floor());
                let half = (PICK_PX / 2) as f32;
                let sq = egui::Rect::from_min_max(
                    r.min + vec2((px - half) * scale, (py - half) * scale),
                    r.min + vec2((px + half + 1.0) * scale, (py + half + 1.0) * scale),
                );
                p.rect_stroke(sq, 0.0, Stroke::new(2.0, Color32::BLACK), egui::StrokeKind::Outside);
                p.rect_stroke(sq, 0.0, Stroke::new(1.0, WHITE), egui::StrokeKind::Inside);
                under = self.colour_at(&file, f.x, f.y);
                if resp.clicked() {
                    picked = Some(f);
                }
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let (sw, _) = ui.allocate_exact_size(vec2(36.0, 22.0), Sense::hover());
                match under {
                    Some(c) => {
                        ui.painter().rect_filled(sw, 3.0, Color32::from_rgb(c[0], c[1], c[2]));
                        ui.painter()
                            .rect_stroke(sw, 3.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
                        ui.label(RichText::new(colour_name(c)).color(INK));
                    }
                    None => {
                        ui.painter()
                            .rect_stroke(sw, 3.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
                        ui.label(RichText::new("Maus über das Bild").color(MUTED));
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Abbrechen").clicked() {
                        close = true;
                    }
                    if ui.button("Anderes Bild").clicked() {
                        self.pipette_big = None;
                    }
                });
            });
        });
        if let Some(f) = picked {
            self.pick(&file, f.x, f.y);
        } else if close || modal.should_close() {
            self.pipette = None;
            self.pipette_big = None;
        }
    }

    /// Back to the sampled colour.
    fn unpick(&mut self, role: &str, which: usize) {
        self.remember();
        if let Some(o) = self.colors.get_mut(role).and_then(Value::as_object_mut) {
            o.remove(KEYS[which]);
            if o.is_empty() {
                self.colors.as_object_mut().map(|m| m.remove(role));
            }
        }
        self.pending += 1;
    }

    /// The colours of a role: jersey and shorts (click: pipette), how many, the proposal.
    fn role_colour_line(&mut self, ui: &mut egui::Ui, role: &str, mine: &[&Group]) {
        let (t, h, picked) = self.role_colours(role);
        ui.horizontal(|ui| {
            for (which, what, col) in [(0, "Trikot", t), (1, "Hose", h)] {
                let active = self.pipette.as_ref().is_some_and(|(r, w)| r == role && *w == which);
                let (r, resp) = ui.allocate_exact_size(vec2(26.0, 18.0), Sense::click());
                ui.painter().rect_filled(r, 3.0, rgb(col));
                let ring = if active {
                    Stroke::new(3.0, ACCENT)
                } else {
                    Stroke::new(1.0, LINE)
                };
                ui.painter().rect_stroke(r, 3.0, ring, egui::StrokeKind::Inside);
                let resp = resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(format!(
                        "{} – klicken, dann im Bild auf die richtige Farbe zeigen (Pipette)",
                        if picked[which] {
                            "von dir gewählt"
                        } else {
                            "aus den Bildern abgetastet"
                        }
                    ));
                if resp.clicked() {
                    self.pipette = if active { None } else { Some((role.to_string(), which)) };
                }
                ui.label(
                    RichText::new(format!("{what} {}", colour_name(col)))
                        .color(INK)
                        .strong(),
                );
                if picked[which]
                    && ui
                        .small_button("abtasten")
                        .on_hover_text("wieder die Farbe aus den Bildern nehmen")
                        .clicked()
                {
                    self.unpick(role, which);
                }
            }
            let measured: Vec<&&Group> = mine.iter().filter(|g| !g.fresh).collect();
            let per_frame: f64 = measured.iter().map(|g| g.per_frame).sum();
            if !measured.is_empty() {
                ui.label(
                    RichText::new(format!("{per_frame:.1} gleichzeitig im Feld").replace('.', ","))
                        .size(12.0)
                        .color(MUTED),
                );
            }
            let reasons: Vec<String> = measured
                .iter()
                .map(|g| format!("{}: {}", role_label(&g.role), g.reason))
                .collect();
            let (txt, col) = if mine.iter().any(|g| g.fresh) {
                ("von dir zusammengestellt, noch nicht gemessen".to_string(), MUTED)
            } else if measured.iter().any(|g| g.role != role) {
                ("von dir geändert".to_string(), INK)
            } else if measured.iter().any(|g| !g.sure) {
                ("? bitte prüfen".to_string(), REVIEW)
            } else {
                ("wie Vorschlag".to_string(), ACCENT.gamma_multiply(0.8))
            };
            let l = ui.label(RichText::new(txt).size(12.0).color(col).strong());
            if !reasons.is_empty() {
                l.on_hover_text(reasons.join("\n"));
            }
        });
    }

    /// An example image: click marks it, hovering shows it large.
    fn tile(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, group: usize, i: usize, s: &Sample) {
        let tex = self.texture(ctx, &s.file);
        let w = tex.as_ref().map_or(36.0, |t| {
            let [tw, th] = t.size();
            (72.0 * tw as f32 / th.max(1) as f32).clamp(24.0, 72.0)
        });
        let (r, resp) = ui.allocate_exact_size(vec2(w, 72.0), Sense::click());
        let mark = self.marked.contains(&(group, i));
        let p = ui.painter();
        match &tex {
            Some(t) => {
                p.image(
                    t.id(),
                    r,
                    egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            None => {
                p.rect_filled(r, 2.0, LINE);
            }
        }
        if s.moved {
            p.line_segment(
                [r.left_bottom() + vec2(0.0, 2.0), r.right_bottom() + vec2(0.0, 2.0)],
                Stroke::new(3.0, ACCENT),
            );
        } else if s.edge {
            p.line_segment(
                [r.left_bottom() + vec2(0.0, 2.0), r.right_bottom() + vec2(0.0, 2.0)],
                Stroke::new(2.0, REVIEW.gamma_multiply(0.7)),
            );
        }
        if mark {
            p.rect_stroke(r, 2.0, Stroke::new(3.0, ACCENT), egui::StrokeKind::Inside);
            p.circle_filled(r.right_top() + vec2(-8.0, 8.0), 7.0, ACCENT);
            p.text(
                r.right_top() + vec2(-8.0, 8.0),
                egui::Align2::CENTER_CENTER,
                "✔",
                egui::FontId::proportional(10.0),
                INK,
            );
        } else if resp.hovered() {
            p.rect_stroke(r, 2.0, Stroke::new(1.5, INK), egui::StrokeKind::Inside);
        }
        if self.pipette.is_some() {
            let resp = resp.on_hover_cursor(egui::CursorIcon::Crosshair);
            if resp.clicked() {
                self.pipette_big = Some(s.file.clone());
            }
            return;
        }
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let resp = match &tex {
            Some(t) => resp.on_hover_ui(|ui| {
                ui.add(egui::Image::new(t).max_height(288.0));
                let what = if s.moved {
                    "von dir hierher gelegt"
                } else if s.edge {
                    "Grenzfall: passt fast genauso gut zu einer anderen Farbe"
                } else {
                    "Beispiel"
                };
                ui.label(RichText::new(what).size(11.0).color(MUTED));
                ui.label(
                    RichText::new(if mark {
                        "Klick: Markierung weg"
                    } else {
                        "Klick: markieren"
                    })
                    .size(11.0)
                    .color(MUTED),
                );
            }),
            None => resp,
        };
        if resp.clicked() {
            if mark {
                self.marked.remove(&(group, i));
            } else {
                self.marked.insert((group, i));
            }
        }
    }
}

/// sRGB to OpenCV 8 bit Lab (as `teams.RGBToLab` in hb).
fn rgb_to_lab(c: [u8; 3]) -> [f64; 3] {
    let lin = |v: u8| {
        let x = v as f64 / 255.0;
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };
    let (r, g, b) = (lin(c[0]), lin(c[1]), lin(c[2]));
    let x = (0.412453 * r + 0.357580 * g + 0.180423 * b) / 0.950456;
    let y = 0.212671 * r + 0.715160 * g + 0.072169 * b;
    let z = (0.019334 * r + 0.119193 * g + 0.950227 * b) / 1.088754;
    let f = |t: f64| {
        if t > 0.008856 {
            t.cbrt()
        } else {
            7.787 * t + 16.0 / 116.0
        }
    };
    let l = 116.0 * f(y) - 16.0;
    [
        l * 255.0 / 100.0,
        500.0 * (f(x) - f(y)) + 128.0,
        200.0 * (f(y) - f(z)) + 128.0,
    ]
}

/// German name of a jersey colour (as `teams.ColorName` in hb).
fn colour_name(c: [u8; 3]) -> String {
    let lab = rgb_to_lab(c);
    let (l, a, b) = (lab[0] * 100.0 / 255.0, lab[1] - 128.0, lab[2] - 128.0);
    if a.hypot(b) < 10.0 {
        return match l {
            l if l < 40.0 => "schwarz",
            l if l < 55.0 => "dunkelgrau",
            l if l < 72.0 => "grau",
            _ => "weiß",
        }
        .into();
    }
    let mut h = b.atan2(a).to_degrees();
    if h < 0.0 {
        h += 360.0;
    }
    let name = match h {
        h if !(45.0..345.0).contains(&h) => "rot",
        h if h < 85.0 => "orange",
        h if h < 105.0 => "gelb",
        h if h < 165.0 => "grün",
        h if h < 215.0 => "türkis",
        h if h < 305.0 => "blau",
        h if h < 320.0 => "lila",
        _ => "pink",
    };
    if (name == "orange" || name == "gelb") && l < 45.0 {
        "braun".into()
    } else if l < 35.0 {
        format!("dunkel{name}")
    } else {
        name.into()
    }
}

/// Median per channel.
/// The pipette measures the median of this many pixels squared.
const PICK_PX: i64 = 5;

fn median_rgb(px: &mut [Vec<u8>; 3]) -> Option<[u8; 3]> {
    if px[0].is_empty() {
        return None;
    }
    let mut out = [0u8; 3];
    for (o, ch) in out.iter_mut().zip(px.iter_mut()) {
        let mid = ch.len() / 2;
        *o = *ch.select_nth_unstable(mid).1;
    }
    Some(out)
}

/// Pixels of rows y0..y1 (share of the height) of an example, without the outer 1/`margin` of
/// the width on each side (as hb samples the colours).
fn collect_rows(img: &image::RgbImage, y0: f32, y1: f32, margin: u32, out: &mut [Vec<u8>; 3]) {
    let (w, h) = img.dimensions();
    let (x0, x1) = (w / margin, w - w / margin);
    for y in (h as f32 * y0) as u32..((h as f32 * y1) as u32).min(h) {
        for x in x0..x1 {
            let p = img.get_pixel(x, y).0;
            for k in 0..3 {
                out[k].push(p[k]);
            }
        }
    }
}

fn json_rgb(v: &Value) -> Option<[u8; 3]> {
    let a = v.as_array()?;
    (a.len() == 3).then(|| [0, 1, 2].map(|i| a[i].as_u64().unwrap_or(0).min(255) as u8))
}

fn swatches(ui: &mut egui::Ui, cols: &[[u8; 3]], size: f32) {
    ui.spacing_mut().item_spacing.x = 2.0;
    if cols.is_empty() {
        let (r, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
        ui.painter()
            .rect_stroke(r, 3.0, Stroke::new(1.0, REVIEW), egui::StrokeKind::Inside);
    }
    for c in cols {
        let (r, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
        ui.painter().rect_filled(r, 3.0, rgb(*c));
        ui.painter()
            .rect_stroke(r, 3.0, Stroke::new(1.0, LINE), egui::StrokeKind::Inside);
    }
    ui.spacing_mut().item_spacing.x = 8.0;
}

/// A skewed role chip (TeamWERK matchday look): chosen = accent, proposal = outlined.
fn role_chip(ui: &mut egui::Ui, label: &str, sel: bool, proposed: bool) -> egui::Response {
    let font = theme::display(15.0);
    let g = ui.painter().layout_no_wrap(label.to_owned(), font.clone(), INK);
    let size = g.size() + vec2(22.0, 8.0);
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    let hover = resp.hovered();
    let (fill, fg) = match (sel, hover) {
        (true, _) => (ACCENT, INK),
        (false, true) => (LINE, INK),
        (false, false) => (PAPER, MUTED),
    };
    let p = ui.painter();
    p.add(theme::skewed(r.shrink2(vec2(4.0, 0.0)), fill));
    if proposed && !sel {
        // outline of the proposal
        let d = r.height() * theme::SKEW * 0.5;
        let r2 = r.shrink2(vec2(4.0, 0.0));
        let pts = vec![
            pos2(r2.left() + d, r2.top()),
            pos2(r2.right() + d, r2.top()),
            pos2(r2.right() - d, r2.bottom()),
            pos2(r2.left() - d, r2.bottom()),
        ];
        p.add(egui::Shape::closed_line(pts, Stroke::new(1.5, ACCENT)));
    }
    p.galley(r.center() - g.size() / 2.0, g, fg);
    if hover {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup(name: &str) -> Teams {
        let dir = std::env::temp_dir().join(format!("spielwerk-teams-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("teams.json"),
            r#"{"format_version":1,"centers":[[90,119,184,62,81],[25,128,131,64,65],[69,128,108,65,64]],"roles":["","",""]}"#,
        )
        .unwrap();
        let g = |i: usize, role: &str, feat: &str| {
            format!(
                r#"{{"group":{i},"role":"{role}","reason":"","sure":true,"color":"x","torso_rgb":[0,0,0],
                "shorts_rgb":[0,0,0],"share":0.3,"per_frame":3,"goal_share":0,"centres":[{i}],
                "samples":[{{"file":"a.jpg","feature":{feat},"emb":"e{i}a"}},
                {{"file":"b.jpg","feature":{feat2},"edge":true,"emb":"e{i}b"}}]}}"#,
                feat2 = feat.replacen('[', "[1", 1)
            )
        };
        let prop = format!(
            r#"{{"home":"H","guest":"G","groups":[{},{},{}]}}"#,
            g(0, "heim", "[70,128,110,65,64]"),
            g(1, "gast", "[25,128,131,64,65]"),
            g(2, "schiri", "[69,128,108,65,64]")
        );
        std::fs::write(dir.join("teams_proposal.json"), prop).unwrap();
        // no hb: the re-measure fails quietly, the files are what counts here
        Teams::new(PathBuf::from("/nonexistent/hb"), dir, "t".into()).unwrap()
    }

    fn file(t: &Teams) -> Value {
        serde_json::from_str(&std::fs::read_to_string(t.dir.join("teams.json")).unwrap()).unwrap()
    }

    fn gof(t: &Teams) -> Value {
        t.model["group_of"].clone()
    }

    #[test]
    fn moves_are_collected_on_screen_and_written_on_apply() {
        let ctx = egui::Context::default();
        let mut t = setup("move");
        let before = std::fs::read_to_string(t.dir.join("teams.json")).unwrap();
        assert_eq!(t.roles, vec!["heim", "gast", "schiri"]);
        // collect: one image of heim and one of gast are goalkeepers: a new colour for TW Heim
        t.marked.insert((0, 1));
        t.marked.insert((1, 1));
        t.move_to_role("tw_heim");
        assert_eq!(gof(&t), serde_json::json!([0, 1, 2, 3, 3]));
        let p = t.prop.as_ref().unwrap();
        assert_eq!(p.groups.len(), 4);
        assert!(p.groups[3].fresh && p.groups[3].samples.len() == 2 && p.groups[3].samples[0].moved);
        assert_eq!((p.groups[0].samples.len(), p.groups[1].samples.len()), (1, 1));
        assert_eq!(t.roles, vec!["heim", "gast", "schiri", "tw_heim"]);
        // nothing written, nothing measured
        assert_eq!(std::fs::read_to_string(t.dir.join("teams.json")).unwrap(), before);
        assert!(t.job.is_none());
        // more goalkeepers: into the existing TW Heim colour; one already there stays
        t.marked.insert((0, 0));
        t.marked.insert((3, 0));
        t.move_to_role("tw_heim");
        assert_eq!(t.prop.as_ref().unwrap().groups[3].samples.len(), 3);
        assert_eq!(&t.centre_roles[3..], &["tw_heim", "tw_heim", "tw_heim"]);
        // the same person again, to schiri: its centre moves, no twin
        t.marked.insert((3, 0));
        t.move_to_role("schiri");
        assert_eq!(t.model["centers"].as_array().unwrap().len(), 6);
        // undo steps back on screen
        t.undo();
        assert_eq!(t.prop.as_ref().unwrap().groups[3].samples.len(), 3);
        assert_eq!(t.pending, 2);
        // apply writes teams.json (roles only with „Fertig“)
        t.apply(&ctx);
        let f = file(&t);
        assert_eq!(f["group_of"], serde_json::json!([0, 1, 2, 3, 3, 3]));
        assert_eq!(f["roles"].as_array().unwrap().len(), 6);
        assert_eq!(t.pending, 0);
        // Fertig: roles per centre from the colours
        t.save();
        assert_eq!(file(&t)["roles"][5], "tw_heim");
        // the looks: moved people by hand at their centre, the rest of the cards at the group's
        let looks: Vec<(u64, String, bool)> = file(&t)["appearance"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| {
                (
                    e["center"].as_u64().unwrap(),
                    e["emb"].as_str().unwrap().to_string(),
                    e["hand"].as_bool().unwrap_or(false),
                )
            })
            .collect();
        assert!(looks.contains(&(3, "e0b".into(), true)), "{looks:?}");
        assert!(looks.contains(&(5, "e0a".into(), true)), "{looks:?}");
        assert!(looks.contains(&(2, "e2a".into(), false)), "{looks:?}");
        // „Fertig“ again: the card looks are replaced, not doubled
        let n = looks.len();
        t.save();
        assert_eq!(file(&t)["appearance"].as_array().unwrap().len(), n);
    }

    #[test]
    fn sort_out_makes_a_new_colour_once() {
        let mut t = setup("sortout");
        t.marked.insert((1, 0));
        t.move_to_role("verwerfen");
        assert_eq!(t.roles[3], "verwerfen");
        t.marked.insert((0, 0));
        t.move_to_role("verwerfen");
        assert_eq!(t.roles.len(), 4);
        assert_eq!(gof(&t), serde_json::json!([0, 1, 2, 3, 3]));
        // a whole colour to another role
        t.set_role(1, "verwerfen");
        assert_eq!(t.centre_roles[1], "verwerfen");
    }

    #[test]
    fn colour_names_as_hb() {
        assert_eq!(colour_name([20, 20, 22]), "schwarz");
        assert_eq!(colour_name([240, 240, 240]), "weiß");
        assert_eq!(colour_name([230, 210, 40]), "gelb");
        assert_eq!(colour_name([30, 40, 110]), "dunkelblau");
        assert_eq!(colour_name([200, 30, 30]), "rot");
    }

    #[test]
    fn pipette_and_whole_colour() {
        let mut t = setup("pipette");
        let teams_before = std::fs::read_to_string(t.dir.join("teams.json")).unwrap();
        // an example image with a red chest
        let img = image::RgbImage::from_pixel(40, 100, image::Rgb([200, 30, 30]));
        t.pix.insert("a.jpg".into(), Some(img));
        t.pipette = Some(("heim".into(), 0));
        t.pipette_big = Some("a.jpg".into());
        assert_eq!(t.colour_at("a.jpg", 0.5, 0.3), Some([200, 30, 30]));
        t.pick("a.jpg", 0.5, 0.3);
        assert!(t.pipette.is_none() && t.pipette_big.is_none());
        assert_eq!(t.role_colours("heim").0, [200, 30, 30]);
        assert!(t.role_colours("heim").2[0] && !t.role_colours("heim").2[1]);
        t.apply(&egui::Context::default());
        let c: Value = serde_json::from_str(&std::fs::read_to_string(t.dir.join(COLORS_FILE)).unwrap()).unwrap();
        assert_eq!(c["heim"]["trikot"], serde_json::json!([200, 30, 30]));
        // display only: teams.json (the input of the analysis) unchanged
        assert_eq!(file(&t), serde_json::from_str::<Value>(&teams_before).unwrap());
        // back to the sampled colour
        t.unpick("heim", 0);
        assert!(!t.role_colours("heim").2[0]);
        // the whole schiri colour is guest: its role changes, no new centre
        t.marked.insert((2, 0));
        t.marked.insert((2, 1));
        t.whole.insert(2);
        t.move_to_role("gast");
        assert_eq!(t.roles[2], "gast");
        assert_eq!(t.model["centers"].as_array().unwrap().len(), 3);
        assert!(t.marked.is_empty());
    }
}
