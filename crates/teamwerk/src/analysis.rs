//! The analysis of a game stored at its video in TeamWERK (change teamwerk-analyse):
//! GET/PUT /api/videos/{id}/analysis and GET …/analysis/file.

use serde::{Deserialize, Serialize};

use crate::api::{nd, save_body};
use crate::client::{Cancel, Client, Response, status_error};
use crate::error::{Error, Result, Sentinel};

/// What TeamWERK knows about the analysis at a video.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AnalysisMeta {
    #[serde(default, deserialize_with = "nd")]
    pub video_id: i64,
    #[serde(default, deserialize_with = "nd")]
    pub size_bytes: i64,
    #[serde(default, deserialize_with = "nd")]
    pub unpacked_bytes: i64,
    #[serde(default, deserialize_with = "nd")]
    pub format_version: i64,
    #[serde(default, deserialize_with = "nd")]
    pub spielwerk_version: String,
    #[serde(default, deserialize_with = "nd")]
    pub sha256: String,
    #[serde(default, deserialize_with = "nd")]
    pub uploaded_by_name: String,
    /// "2026-12-17T20:03:11Z" (UTC)
    #[serde(default, deserialize_with = "nd")]
    pub uploaded_at: String,
    #[serde(default, deserialize_with = "nd")]
    pub can_delete: bool,
}

/// The German text of an error code of the analysis routes.
fn code_text(code: &str) -> Option<&'static str> {
    Some(match code {
        "video_not_ready" => "das Video ist in TeamWERK noch nicht fertig verarbeitet",
        "upload_in_progress" => "für dieses Video wird gerade schon eine Analyse abgelegt",
        "too_large" => "das Archiv ist größer als TeamWERK annimmt (100 MB)",
        "too_large_unpacked" => "die Analyse ist entpackt größer als TeamWERK annimmt (400 MB)",
        "invalid_archive" => "TeamWERK kann das Archiv nicht lesen",
        "invalid_entry" => "das Archiv enthält eine Datei, die TeamWERK nicht annimmt",
        "invalid_manifest" => "manifest.json im Archiv ist ungültig",
        "unsupported_format" => "TeamWERK kennt dieses Analyse-Format nicht (VideoAnalyse oder TeamWERK aktualisieren)",
        "video_mismatch" => "die Analyse passt nicht zur Länge des Videos in TeamWERK",
        "names_not_allowed" => "das Archiv enthält Namen; TeamWERK nimmt es nicht an",
        _ => return None,
    })
}

/// status_error with the texts of the analysis codes; 403 and 404 as for the videos.
fn analysis_error(op: &str, mut resp: Response) -> Error {
    if resp.status == 404 {
        return Error::sentinel(Sentinel::NotFound).wrap(op);
    }
    if resp.status == 403 {
        return status_error(op, resp);
    }
    let mut b = Vec::new();
    let _ = std::io::Read::read_to_end(&mut std::io::Read::take(resp.body(), 4096), &mut b);
    let code = serde_json::from_slice::<serde_json::Value>(&b)
        .ok()
        .and_then(|v| v["error"].as_str().map(|s| s.to_string()))
        .unwrap_or_default();
    match code_text(&code) {
        Some(t) => Error::new(format!("{op}: {t}")),
        None if !code.is_empty() => Error::new(format!("{op}: Server antwortet {} ({code})", resp.status)),
        None => Error::new(format!("{op}: Server antwortet {}", resp.status)),
    }
}

impl Client {
    /// The analysis at a video; None if there is none (or the video is not visible).
    pub fn analysis_meta(&self, video_id: i64, cancel: Cancel) -> Result<Option<AnalysisMeta>> {
        match self.get_json::<AnalysisMeta>("Analyse abfragen", &format!("/api/videos/{video_id}/analysis"), cancel) {
            Ok(m) => Ok(Some(m)),
            Err(e) if e.is(Sentinel::NotFound) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Stores the archive at the video (replacing an older analysis); progress gets the bytes
    /// sent.
    pub fn upload_analysis(
        &self,
        video_id: i64,
        archive: &str,
        progress: &mut dyn FnMut(i64),
        cancel: Cancel,
    ) -> Result<AnalysisMeta> {
        let op = "Analyse ablegen";
        let path = format!("/api/videos/{video_id}/analysis");
        let mut resp = match self.put_file(&path, Some(archive), "application/zip", progress, cancel) {
            Ok(r) => r,
            // TeamWERK answers a refusal (no right, video not ready, busy) before it reads the
            // body and closes the connection; the client only sees the broken transfer. Asked
            // again without a body, it gives the reason.
            Err(e) if !crate::client::canceled(cancel) && e.msg.starts_with("Server nicht erreichbar") => {
                match self.put_file(&path, None, "application/zip", &mut |_| {}, cancel) {
                    Ok(r) if matches!(r.status, 403 | 404 | 409 | 413) => return Err(analysis_error(op, r)),
                    _ => return Err(e),
                }
            }
            Err(e) => return Err(e),
        };
        if resp.status != 200 && resp.status != 201 {
            return Err(analysis_error(op, resp));
        }
        crate::client::decode_first::<AnalysisMeta>(resp.body())
            .map_err(|e| Error::new(format!("{op}: unerwartete Antwort des Servers: {e}")))
    }

    /// Loads the archive of the video into dst (via dst.part).
    pub fn download_analysis(
        &self,
        video_id: i64,
        dst: &str,
        progress: &mut dyn FnMut(i64),
        cancel: Cancel,
    ) -> Result<()> {
        let op = "Analyse laden";
        let mut resp = self.get(&format!("/api/videos/{video_id}/analysis/file"), cancel)?;
        if resp.status != 200 {
            return Err(analysis_error(op, resp));
        }
        save_body(&mut resp, dst, progress, cancel)?.map_err(|e| Error::new(format!("{op} abgebrochen: {e}")))
    }
}
