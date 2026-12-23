//! Argument parsing of the `hb` command line: a port of Go's `flag.FlagSet` (same syntax,
//! error messages and usage output) plus the helpers of internal/cliutil.

use std::collections::BTreeMap;
use std::fmt;
use std::io::Write;

pub use hb_gocompat::quote;
use hb_gocompat::format_g;

/// Returned when -h/-help was given (Go's flag.ErrHelp).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrHelp;

impl fmt::Display for ErrHelp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("flag: help requested")
    }
}
impl std::error::Error for ErrHelp {}

/// A flag parse error (message as Go prints it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlagError(pub String);

impl fmt::Display for FlagError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for FlagError {}

#[derive(Debug, Clone, PartialEq)]
enum Value {
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    OptFloat(Option<f64>),
    Floats(Vec<f64>),
    Ints(Vec<i64>),
    Strings(Vec<String>),
}

impl Value {
    fn type_name(&self) -> &'static str {
        match self {
            Value::Bool(_) => "",
            Value::Int(_) => "int",
            Value::Float(_) => "float",
            Value::Str(_) => "string",
            _ => "value",
        }
    }
    /// Go's Value.String()
    fn repr(&self) -> String {
        match self {
            Value::Bool(b) => b.to_string(),
            Value::Int(i) => i.to_string(),
            Value::Float(f) => format_g(*f),
            Value::Str(s) => s.clone(),
            Value::OptFloat(o) => o.map(format_g).unwrap_or_default(),
            Value::Floats(v) => v.iter().map(|x| format_g(*x)).collect::<Vec<_>>().join(","),
            Value::Ints(v) => v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(","),
            Value::Strings(v) => v.join(","),
        }
    }
    fn zero_repr(&self) -> String {
        match self {
            Value::Bool(_) => "false".into(),
            Value::Int(_) | Value::Float(_) => "0".into(),
            _ => String::new(),
        }
    }
    fn set(&mut self, s: &str) -> Result<(), String> {
        match self {
            Value::Bool(b) => *b = parse_bool(s).ok_or_else(|| "parse error".to_string())?,
            Value::Int(i) => *i = parse_int(s)?,
            Value::Float(f) => *f = parse_float(s).ok_or_else(|| "parse error".to_string())?,
            Value::Str(v) => *v = s.to_string(),
            Value::OptFloat(o) => *o = Some(parse_float(s).ok_or_else(|| format!("keine Zahl: {}", quote(s)))?),
            Value::Floats(v) => v.push(parse_float(s).ok_or_else(|| format!("keine Zahl: {}", quote(s)))?),
            Value::Ints(v) => v.push(
                s.parse::<i64>().map_err(|_| format!("keine ganze Zahl: {}", quote(s)))?,
            ),
            Value::Strings(v) => v.push(s.to_string()),
        }
        Ok(())
    }
}

fn parse_bool(s: &str) -> Option<bool> {
    match s {
        "1" | "t" | "T" | "TRUE" | "true" | "True" => Some(true),
        "0" | "f" | "F" | "FALSE" | "false" | "False" => Some(false),
        _ => None,
    }
}

/// strconv.ParseFloat (decimal forms, inf, nan; underscores not supported).
pub fn parse_float(s: &str) -> Option<f64> {
    let l = s.to_ascii_lowercase();
    let body = l.trim_start_matches(['+', '-']);
    if body == "inf" || body == "infinity" || body == "nan" {
        return l.parse().ok();
    }
    if body.starts_with("0x") || body.contains('_') || body.is_empty() {
        return None;
    }
    if !body.chars().all(|c| c.is_ascii_digit() || matches!(c, '.' | 'e' | '+' | '-')) {
        return None;
    }
    s.parse().ok()
}

/// strconv.ParseInt(s, 0, 64)
fn parse_int(s: &str) -> Result<i64, String> {
    let (neg, body) = match s.as_bytes().first() {
        Some(b'-') => (true, &s[1..]),
        Some(b'+') => (false, &s[1..]),
        _ => (false, s),
    };
    let lower = body.to_ascii_lowercase();
    let (radix, digits) = if let Some(d) = lower.strip_prefix("0x") {
        (16, d.to_string())
    } else if let Some(d) = lower.strip_prefix("0b") {
        (2, d.to_string())
    } else if let Some(d) = lower.strip_prefix("0o") {
        (8, d.to_string())
    } else if lower.len() > 1 && lower.starts_with('0') {
        (8, lower[1..].to_string())
    } else {
        (10, lower.clone())
    };
    let digits = if radix != 10 { digits.replace('_', "") } else { digits };
    if digits.is_empty() {
        return Err("parse error".into());
    }
    match i128::from_str_radix(&digits, radix) {
        Ok(v) => {
            let v = if neg { -v } else { v };
            i64::try_from(v).map_err(|_| "value out of range".into())
        }
        Err(_) => Err("parse error".into()),
    }
}

struct Flag {
    usage: String,
    value: Value,
    def: String,
}

/// Go-compatible flag set (ContinueOnError).
pub struct FlagSet {
    name: String,
    flags: BTreeMap<String, Flag>,
    actual: Vec<String>,
    args: Vec<String>,
    /// Where errors and usage go (stderr by default; None = discard).
    pub output: Option<Box<dyn Write>>,
}

impl FlagSet {
    pub fn new(name: impl Into<String>) -> Self {
        FlagSet {
            name: name.into(),
            flags: BTreeMap::new(),
            actual: Vec::new(),
            args: Vec::new(),
            output: Some(Box::new(std::io::stderr())),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Discards errors and usage output (like fs.SetOutput(io.Discard)).
    pub fn quiet(&mut self) {
        self.output = None;
    }

    fn add(&mut self, name: &str, usage: &str, value: Value) {
        if self.flags.contains_key(name) {
            panic!("{} flag redefined: {}", self.name, name);
        }
        let def = value.repr();
        self.flags.insert(name.to_string(), Flag { usage: usage.to_string(), value, def });
    }

    pub fn bool(&mut self, name: &str, def: bool, usage: &str) {
        self.add(name, usage, Value::Bool(def));
    }
    pub fn int(&mut self, name: &str, def: i64, usage: &str) {
        self.add(name, usage, Value::Int(def));
    }
    pub fn float(&mut self, name: &str, def: f64, usage: &str) {
        self.add(name, usage, Value::Float(def));
    }
    pub fn string(&mut self, name: &str, def: &str, usage: &str) {
        self.add(name, usage, Value::Str(def.to_string()));
    }
    /// Optional float (cliutil.OptFloat).
    pub fn opt_float(&mut self, name: &str, usage: &str) {
        self.add(name, usage, Value::OptFloat(None));
    }
    /// Repeatable float (cliutil.Floats).
    pub fn floats(&mut self, name: &str, usage: &str) {
        self.add(name, usage, Value::Floats(Vec::new()));
    }
    /// Repeatable int (cliutil.Ints).
    pub fn ints(&mut self, name: &str, usage: &str) {
        self.add(name, usage, Value::Ints(Vec::new()));
    }

    /// Repeatable string (cliutil.Strings).
    pub fn strings(&mut self, name: &str, usage: &str) {
        self.add(name, usage, Value::Strings(Vec::new()));
    }

    fn get(&self, name: &str) -> &Value {
        &self.flags.get(name).unwrap_or_else(|| panic!("unknown flag {name}")).value
    }

    pub fn get_bool(&self, name: &str) -> bool {
        match self.get(name) {
            Value::Bool(b) => *b,
            v => panic!("flag {name} is {v:?}"),
        }
    }
    pub fn get_int(&self, name: &str) -> i64 {
        match self.get(name) {
            Value::Int(i) => *i,
            v => panic!("flag {name} is {v:?}"),
        }
    }
    pub fn get_float(&self, name: &str) -> f64 {
        match self.get(name) {
            Value::Float(f) => *f,
            v => panic!("flag {name} is {v:?}"),
        }
    }
    pub fn get_string(&self, name: &str) -> String {
        match self.get(name) {
            Value::Str(s) => s.clone(),
            v => panic!("flag {name} is {v:?}"),
        }
    }
    pub fn get_opt_float(&self, name: &str) -> Option<f64> {
        match self.get(name) {
            Value::OptFloat(o) => *o,
            v => panic!("flag {name} is {v:?}"),
        }
    }
    pub fn get_floats(&self, name: &str) -> Vec<f64> {
        match self.get(name) {
            Value::Floats(o) => o.clone(),
            v => panic!("flag {name} is {v:?}"),
        }
    }
    pub fn get_strings(&self, name: &str) -> Vec<String> {
        match self.get(name) {
            Value::Strings(o) => o.clone(),
            v => panic!("flag {name} is {v:?}"),
        }
    }
    pub fn get_ints(&self, name: &str) -> Vec<i64> {
        match self.get(name) {
            Value::Ints(o) => o.clone(),
            v => panic!("flag {name} is {v:?}"),
        }
    }

    /// Reports whether the flag was set on the command line (fs.Visit).
    pub fn was_set(&self, name: &str) -> bool {
        self.actual.iter().any(|n| n == name)
    }

    /// Remaining arguments after parsing.
    pub fn args(&self) -> &[String] {
        &self.args
    }

    /// Go's PrintDefaults output.
    pub fn defaults_text(&self) -> String {
        let mut out = String::new();
        for (name, f) in &self.flags {
            let mut b = format!("  -{name}");
            let (tname, usage) = unquote_usage(f);
            if !tname.is_empty() {
                b.push(' ');
                b.push_str(&tname);
            }
            if b.len() <= 4 {
                b.push('\t');
            } else {
                b.push_str("\n    \t");
            }
            b.push_str(&usage.replace('\n', "\n    \t"));
            if f.def != f.value.zero_repr() {
                if matches!(f.value, Value::Str(_)) {
                    b.push_str(&format!(" (default {})", quote(&f.def)));
                } else {
                    b.push_str(&format!(" (default {})", f.def));
                }
            }
            out.push_str(&b);
            out.push('\n');
        }
        out
    }

    /// Go's default usage text.
    pub fn usage_text(&self) -> String {
        let head = if self.name.is_empty() { "Usage:\n".to_string() } else { format!("Usage of {}:\n", self.name) };
        head + &self.defaults_text()
    }

    fn print(&mut self, s: &str) {
        if let Some(o) = self.output.as_mut() {
            let _ = o.write_all(s.as_bytes());
        }
    }

    fn failf(&mut self, msg: String) -> anyhow::Error {
        let u = self.usage_text();
        self.print(&format!("{msg}\n"));
        self.print(&u);
        anyhow::Error::new(FlagError(msg))
    }

    /// Parses flags up to the first non-flag argument (Go's FlagSet.Parse).
    pub fn parse(&mut self, arguments: &[String]) -> anyhow::Result<()> {
        self.args = arguments.to_vec();
        loop {
            if self.args.is_empty() {
                return Ok(());
            }
            let s = self.args[0].clone();
            if s.len() < 2 || !s.starts_with('-') {
                return Ok(());
            }
            let mut num_minuses = 1;
            if s.as_bytes()[1] == b'-' {
                num_minuses += 1;
                if s.len() == 2 {
                    self.args.remove(0);
                    return Ok(());
                }
            }
            let mut name = s[num_minuses..].to_string();
            if name.is_empty() || name.starts_with('-') || name.starts_with('=') {
                return Err(self.failf(format!("bad flag syntax: {s}")));
            }
            self.args.remove(0);
            let mut has_value = false;
            let mut value = String::new();
            if let Some(i) = name[1..].find('=').map(|i| i + 1) {
                value = name[i + 1..].to_string();
                has_value = true;
                name.truncate(i);
            }
            if !self.flags.contains_key(&name) {
                if name == "help" || name == "h" {
                    let u = self.usage_text();
                    self.print(&u);
                    return Err(anyhow::Error::new(ErrHelp));
                }
                return Err(self.failf(format!("flag provided but not defined: -{name}")));
            }
            let is_bool = matches!(self.flags[&name].value, Value::Bool(_));
            if is_bool {
                let v = if has_value { value.clone() } else { "true".into() };
                let r = self.flags.get_mut(&name).unwrap().value.set(&v);
                if let Err(e) = r {
                    let msg = if has_value {
                        format!("invalid boolean value {} for -{name}: {e}", quote(&value))
                    } else {
                        format!("invalid boolean flag {name}: {e}")
                    };
                    return Err(self.failf(msg));
                }
            } else {
                if !has_value && !self.args.is_empty() {
                    has_value = true;
                    value = self.args.remove(0);
                }
                if !has_value {
                    return Err(self.failf(format!("flag needs an argument: -{name}")));
                }
                let r = self.flags.get_mut(&name).unwrap().value.set(&value);
                if let Err(e) = r {
                    return Err(self.failf(format!("invalid value {} for flag -{name}: {e}", quote(&value))));
                }
            }
            if !self.actual.contains(&name) {
                self.actual.push(name);
            }
        }
    }
}

fn unquote_usage(f: &Flag) -> (String, String) {
    let usage = &f.usage;
    if let Some(i) = usage.find('`') {
        if let Some(j) = usage[i + 1..].find('`').map(|j| j + i + 1) {
            let name = usage[i + 1..j].to_string();
            let u = format!("{}{}{}", &usage[..i], name, &usage[j + 1..]);
            return (name, u);
        }
    }
    (f.value.type_name().to_string(), usage.clone())
}

/// Parses flags that may appear before, between or after positional arguments (like
/// Python's argparse) and returns the positional arguments.
pub fn parse_interspersed(fs: &mut FlagSet, args: &[String]) -> anyhow::Result<Vec<String>> {
    let mut pos = Vec::new();
    let mut args = args.to_vec();
    loop {
        fs.parse(&args)?;
        let rest = fs.args().to_vec();
        if rest.is_empty() {
            return Ok(pos);
        }
        if rest[0] == "--" {
            pos.extend_from_slice(&rest[1..]);
            return Ok(pos);
        }
        pos.push(rest[0].clone());
        args = rest[1..].to_vec();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn parse_interspersed_like_go() {
        let mut fs = FlagSet::new("keyframes");
        fs.quiet();
        fs.string("run", "", "");
        fs.opt_float("start", "");
        fs.floats("at", "");
        let pos = parse_interspersed(
            &mut fs,
            &s(&["--start", "0", "video name.mp4", "--run", "runs/x", "--at", "1.5", "--at", "65"]),
        )
        .unwrap();
        assert_eq!(pos, vec!["video name.mp4"]);
        assert_eq!(fs.get_string("run"), "runs/x");
        assert_eq!(fs.get_opt_float("start"), Some(0.0));
        assert_eq!(fs.get_floats("at"), vec![1.5, 65.0]);

        let mut fs2 = FlagSet::new("solve");
        fs2.quiet();
        fs2.opt_float("end", "");
        let e = parse_interspersed(&mut fs2, &s(&["--end", "x"])).unwrap_err();
        assert_eq!(e.to_string(), "invalid value \"x\" for flag -end: keine Zahl: \"x\"");
        assert_eq!(fs2.get_opt_float("end"), None);
    }

    #[test]
    fn usage_like_go() {
        let mut fs = FlagSet::new("hb x");
        fs.string("run", "", "Run-Verzeichnis");
        fs.float("step", 0.2, "Abstand in `Sekunden`");
        fs.bool("v", false, "laut");
        fs.int("n", 3, "Anzahl");
        fs.string("mode", "auto", "Modus");
        assert_eq!(
            fs.usage_text(),
            "Usage of hb x:\n  -mode string\n    \tModus (default \"auto\")\n  -n int\n    \tAnzahl (default 3)\n  -run string\n    \tRun-Verzeichnis\n  -step Sekunden\n    \tAbstand in Sekunden (default 0.2)\n  -v\tlaut\n"
        );
    }

    #[test]
    fn errors_like_go() {
        let mut fs = FlagSet::new("x");
        fs.quiet();
        fs.int("n", 0, "");
        fs.bool("b", false, "");
        assert_eq!(fs.parse(&s(&["-q"])).unwrap_err().to_string(), "flag provided but not defined: -q");
        assert_eq!(fs.parse(&s(&["-n"])).unwrap_err().to_string(), "flag needs an argument: -n");
        assert_eq!(fs.parse(&s(&["-n", "x"])).unwrap_err().to_string(), "invalid value \"x\" for flag -n: parse error");
        fs.parse(&s(&["-b", "-n=0x10", "rest"])).unwrap();
        assert!(fs.get_bool("b"));
        assert_eq!(fs.get_int("n"), 16);
        assert_eq!(fs.args(), &s(&["rest"])[..]);
        assert!(fs.parse(&s(&["-h"])).unwrap_err().downcast_ref::<ErrHelp>().is_some());
    }
}
