use std::collections::BTreeMap;

use anyhow::Result;
use hb_cliutil::FlagSet;

use crate::{Command, new_flags, parse};

pub fn register(m: &mut BTreeMap<&'static str, Command>) {
    m.insert("ball-sam3", Command { help: "Ball mit SAM 3.1 suchen (Apple Silicon; ball_sam3.csv)", run });
}

/// detect_flags adds --detect-url, --detect-model and --detect-batch (Go: detectFlags).
pub fn detect_flags(fs: &mut FlagSet) {
    let def = std::env::var("HB_DETECT_URL").unwrap_or_default();
    fs.string(
        "detect-url",
        &def,
        "SAM 3.1 über einen ai-connector auf diesem Rechner statt hb-sam3: \"local\" (der laufende, mit seinem Token) oder z. B. http://127.0.0.1:8499; $HB_DETECT_URL",
    );
    fs.string("detect-model", hb_detectapi::DEFAULT_MODEL, "Modell des ai-connector (Art detect)");
    fs.int("detect-batch", hb_detectapi::BATCH, "Frames je Job des ai-connector");
}

/// use_detect makes the ball search use that ai-connector's detect model instead of the
/// hb-sam3 helper when a URL is given.
pub fn use_detect(fs: &FlagSet, cfg: &mut hb_possession::BallConfig) -> Result<()> {
    let u = fs.get_string("detect-url");
    if u.is_empty() {
        return Ok(());
    }
    let mut c = hb_detectapi::Client::new(&u, &fs.get_string("detect-model"))?;
    c.batch = fs.get_int("detect-batch");
    cfg.detect = Some(Box::new(move |q, f| c.detect(q, f)));
    Ok(())
}

fn run(args: &[String]) -> Result<()> {
    let mut fs = new_flags("ball-sam3");
    let mut cfg = hb_possession::default_ball_config();
    fs.int("step", cfg.step, "jeden n-ten Frame prüfen");
    fs.float("threshold", cfg.threshold, "Mindestsicherheit eines Fundes");
    fs.bool("scenes", false, "nur die Szenen von `hb report` (braucht --detect-url)");
    detect_flags(&mut fs);
    parse(&mut fs, args, 0, "")?;
    cfg.step = fs.get_int("step");
    cfg.threshold = fs.get_float("threshold");
    use_detect(&fs, &mut cfg)?;
    if fs.get_bool("scenes") {
        cfg.spans = hb_report::scene_spans(&fs.get_string("run"))?;
    }
    hb_possession::run_ball(&fs.get_string("run"), &cfg)
}
