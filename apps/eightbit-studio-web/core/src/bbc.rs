//! The browser rebuilds current BBC source before admitting a guest.

use eightbit_acorn_core::original_session::{
    DebugBreakpoint, DebugSnapshot, DebugSource, Frame, Request, basic_breakpoint,
};
use eightbit_acorn_core::{basic, dfs, original_session::Session};
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::wasm_bindgen;

use crate::project::{self, Kind, Snapshot};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Source {
    schema_version: u32,
    target: String,
    source: Option<String>,
    project: Option<Snapshot>,
    source_sha256: String,
    ssd_sha256: String,
    revision: Option<String>,
    debug: Option<Breakpoint>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Breakpoint {
    Default {},
    Source { source_line: usize },
    Address { address: u16 },
}

#[derive(Serialize)]
struct DebugFrame {
    #[serde(flatten)]
    display: Frame,
    debug: Option<DebugSnapshot>,
}

/// A disposable BBC guest owned by one browser worker.
#[wasm_bindgen]
pub struct BbcOriginalRuntime {
    session: Session,
    debugging: bool,
}

#[wasm_bindgen]
impl BbcOriginalRuntime {
    /// Admit only a current source build and mount its exact standard SSD.
    #[wasm_bindgen(js_name = fromSource)]
    pub fn from_source(session_id: u32, encoded: &str) -> Result<BbcOriginalRuntime, String> {
        if encoded.len() > 4 * 1024 * 1024 {
            return Err("BBCRUN1000: Source launch exceeds its limit".into());
        }
        let source: Source =
            serde_json::from_str(encoded).map_err(|_| "BBCRUN1000: Invalid BBC source launch")?;
        if source.schema_version != 1 || source.target != "bbc-model-b" {
            return Err("BBCRUN1000: BBC source identity changed; build again".into());
        }
        let (text, kind, project_path) = match (&source.project, &source.source) {
            (Some(project), None) if project.target == source.target => {
                let path = project::validate(project)?;
                if source.revision.as_deref() != Some(project::revision(project)?.as_str()) {
                    return Err("BBCRUN1000: BBC project changed; build again".into());
                }
                (project.source.as_str(), project.kind, Some(path))
            }
            (None, Some(text)) if source.revision.is_none() && source.debug.is_none() => {
                (text.as_str(), Kind::Basic, None)
            }
            _ => return Err("BBCRUN1000: Invalid BBC project launch".into()),
        };
        if text.len() > eightbit_source::MAX_SOURCE
            || eightbit_source::digest(text.as_bytes()) != source.source_sha256
        {
            return Err("BBCRUN1000: BBC source identity changed; build again".into());
        }
        let session = match kind {
            Kind::Basic => {
                let programme = basic::compile(text).map_err(|e| e.to_string())?;
                let disc = dfs::package(&programme, false).map_err(|e| e.to_string())?;
                match source.debug {
                    None => Session::from_ssd(session_id, disc, &source.ssd_sha256, || false),
                    Some(breakpoint @ (Breakpoint::Default {} | Breakpoint::Source { .. })) => {
                        let breakpoint = match breakpoint {
                            Breakpoint::Source { source_line } => {
                                DebugBreakpoint::SourceLine(source_line)
                            }
                            _ => basic_breakpoint(text, None).map_err(|e| e.to_string())?,
                        };
                        Session::from_debug_ssd(
                            session_id,
                            disc,
                            &source.ssd_sha256,
                            DebugSource::Basic {
                                source: text,
                                revision: source
                                    .revision
                                    .as_deref()
                                    .ok_or("BBCRUN1000: BBC BASIC build identity is missing")?,
                            },
                            breakpoint,
                            || false,
                        )
                    }
                    Some(Breakpoint::Address { .. }) => {
                        return Err("BBCRUN1000: Choose a numbered BBC BASIC source line".into());
                    }
                }
            }
            Kind::Assembly => {
                let profile = crate::machines::profile("bbc-model-b")?;
                let assemble = profile
                    .original_assembler
                    .ok_or("BBCRUN1000: Original BBC assembler is unavailable")?;
                let path = project_path
                    .as_deref()
                    .ok_or("BBCRUN1000: BBC assembly source path is missing")?;
                let revision = source
                    .revision
                    .as_deref()
                    .ok_or("BBCRUN1000: BBC assembly build identity is missing")?;
                let built =
                    assemble(profile.target, text, path, revision).map_err(|e| e.to_string())?;
                match source.debug {
                    None => {
                        Session::from_ssd(session_id, built.media, &source.ssd_sha256, || false)
                    }
                    Some(breakpoint) => Session::from_debug_ssd(
                        session_id,
                        built.media,
                        &source.ssd_sha256,
                        DebugSource::Assembly {
                            source: text,
                            map: &built.map,
                        },
                        match breakpoint {
                            Breakpoint::Default {} => {
                                DebugBreakpoint::Address(eightbit_acorn_core::ORIGIN)
                            }
                            Breakpoint::Source { source_line } => {
                                DebugBreakpoint::SourceLine(source_line)
                            }
                            Breakpoint::Address { address } => DebugBreakpoint::Address(address),
                        },
                        || false,
                    ),
                }
            }
        }
        .map_err(|e| e.to_string())?;
        Ok(Self {
            session,
            debugging: source.debug.is_some(),
        })
    }

    /// Apply one identity-bound command to the worker's guest.
    pub fn command(&mut self, request: &str) -> Result<String, String> {
        if !self.debugging {
            return self.session.request(request).map_err(|e| e.to_string());
        }
        if request.len() > 4096 {
            return Err("BBCRUN1000: BBC command exceeds its limit".into());
        }
        let request: Request =
            serde_json::from_str(request).map_err(|_| "BBCRUN1000: Invalid BBC command")?;
        let display = self.session.command(request).map_err(|e| e.to_string())?;
        serde_json::to_string(&DebugFrame {
            display,
            debug: self.session.debug_state(),
        })
        .map_err(|_| "BBCRUN1000: Cannot encode BBC debugger frame".into())
    }

    /// Apply an identity-bound debug command to this same guest.
    #[wasm_bindgen(js_name = debugCommand)]
    pub fn debug_command(&mut self, request: &str) -> Result<String, String> {
        self.session
            .debug_request(request)
            .map_err(|e| e.to_string())
    }

    /// Apply one explicit catalogue, working-copy or export request.
    #[wasm_bindgen(js_name = mediaCommand)]
    pub fn media_command(&mut self, request: &str) -> Result<String, String> {
        self.session
            .media_request(request)
            .map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADVANCE: &str =
        r#"{"schemaVersion":1,"sessionId":7,"command":{"operation":"advance","cycles":160000}}"#;

    fn inspection(session: &mut BbcOriginalRuntime) -> serde_json::Value {
        for _ in 0..24 {
            let frame: serde_json::Value =
                serde_json::from_str(&session.command(ADVANCE).unwrap()).unwrap();
            if frame["debug"]["state"] == "stopped" {
                return frame["debug"].clone();
            }
        }
        panic!("BBC debugger did not reach an expected stop");
    }

    fn debug_step(
        session: &mut BbcOriginalRuntime,
        revision: &serde_json::Value,
        stop_id: &serde_json::Value,
    ) -> serde_json::Value {
        let command = serde_json::json!({
            "schemaVersion": 1, "sessionId": 7, "revision": revision,
            "command": { "operation": "step", "stopId": stop_id },
        });
        serde_json::from_str(&session.debug_command(&command.to_string()).unwrap()).unwrap()
    }

    #[test]
    fn current_bbc_source_and_ssd_are_required_for_launch() {
        let source = "10 PRINT \"BROWSER BBC\"\n";
        let disk = dfs::package(&basic::compile(source).unwrap(), false).unwrap();
        let mut input = serde_json::json!({
            "schemaVersion": 1,
            "target": "bbc-model-b",
            "source": source,
            "sourceSha256": eightbit_source::digest(source.as_bytes()),
            "ssdSha256": eightbit_source::digest(&disk),
        });
        let mut session = BbcOriginalRuntime::from_source(7, &input.to_string()).unwrap();
        let advance = r#"{"schemaVersion":1,"sessionId":7,"command":{"operation":"advance","cycles":160000}}"#;
        for _ in 0..15 {
            session.command(advance).unwrap();
        }
        let state = r#"{"schemaVersion":1,"sessionId":7,"command":{"operation":"state"}}"#;
        let frame: serde_json::Value =
            serde_json::from_str(&session.command(state).unwrap()).unwrap();
        assert!(frame["text"].as_str().unwrap().contains("BROWSER BBC"));
        for field in ["sourceSha256", "ssdSha256", "target"] {
            let valid = input[field].take();
            input[field] = serde_json::json!("bad");
            assert!(BbcOriginalRuntime::from_source(8, &input.to_string()).is_err());
            input[field] = valid;
        }
    }

    #[test]
    fn bbc_assembly_project_exports_a_rebuilt_ssd_and_executes_on_the_original_board() {
        let source = ".org $1900\nlda #88\njsr $ffee\njsr $ffe7\nrts\n";
        let project = crate::project::create_for(
            "Browser assembly".into(),
            Kind::Assembly,
            source.into(),
            "bbc-model-b".into(),
        )
        .unwrap();
        let project = project::import(&project::export(&project).unwrap()).unwrap();
        assert_eq!(project.kind, Kind::Assembly);
        assert_eq!(project.source, source);
        let built = crate::machines::build_original_assembly(&project).unwrap();
        let bytes: Vec<u8> = serde_json::from_value(built["cassette"].clone()).unwrap();
        let catalogue = dfs::catalogue(&bytes).unwrap();
        let programme = dfs::extract(&bytes, &catalogue.sha256, 0).unwrap();
        assert_eq!(
            programme,
            [0xa9, 88, 0x20, 0xee, 0xff, 0x20, 0xe7, 0xff, 0x60]
        );
        assert_eq!(
            built["sourceMap"]["instructions"].as_array().unwrap().len(),
            4
        );
        assert_eq!(built["sourceMap"]["origin"], 0x1900);
        let mut input = serde_json::json!({
            "schemaVersion": 1, "target": "bbc-model-b", "project": project,
            "revision": built["assembly"]["buildId"],
            "sourceSha256": built["summary"]["sourceSha256"], "ssdSha256": catalogue.sha256,
        });
        let mut session = BbcOriginalRuntime::from_source(7, &input.to_string()).unwrap();
        for _ in 0..12 {
            session.command(ADVANCE).unwrap();
        }
        let text = session.session.frame().text;
        assert!(text.lines().any(|line| line.trim() == "X"));
        for field in ["ssdSha256", "revision"] {
            let good = input[field].take();
            input[field] = serde_json::json!("0".repeat(64));
            assert!(BbcOriginalRuntime::from_source(7, &input.to_string()).is_err());
            input[field] = good;
        }
        input["debug"] = serde_json::json!({ "kind": "default" });
        let mut session = BbcOriginalRuntime::from_source(7, &input.to_string()).unwrap();
        let stop = inspection(&mut session);
        assert_eq!(stop["revision"], input["revision"]);
        assert_eq!(stop["registers"]["pc"], 0x1900);
        assert_eq!(stop["sourceLine"], 2);
        let stepped = debug_step(&mut session, &input["revision"], &stop["stopId"]);
        assert_eq!(stepped["registers"]["a"], 88);
        assert_eq!(stepped["sourceLine"], 3);
        let stale = serde_json::json!({
            "schemaVersion": 1, "sessionId": 7, "revision": input["revision"],
            "command": { "operation": "continue", "stopId": stop["stopId"] },
        });
        assert!(session.debug_command(&stale.to_string()).is_err());
    }

    #[test]
    fn bbc_basic_debug_maps_editor_rows_and_steps_the_current_programme() {
        let source = "10 PRINT \"FIRST\"\n\n20 PRINT \"SECOND\"\n30 PRINT \"THIRD\"\n";
        let project = project::create_for(
            "Basic debugging".into(),
            Kind::Basic,
            source.into(),
            "bbc-model-b".into(),
        )
        .unwrap();
        let revision = project::revision(&project).unwrap();
        let built = crate::machines::build("bbc-model-b", source).unwrap();
        let mut input = serde_json::json!({
            "schemaVersion": 1, "target": "bbc-model-b", "project": project, "revision": revision,
            "sourceSha256": built["summary"]["sourceSha256"], "ssdSha256": built["summary"]["cassetteSha256"],
            "debug": { "kind": "source", "sourceLine": 3 },
        });
        let mut session = BbcOriginalRuntime::from_source(7, &input.to_string()).unwrap();
        let stop = inspection(&mut session);
        assert_eq!(stop["sourceLine"], 3);
        assert_eq!(stop["basicLine"], 20);
        debug_step(&mut session, &input["revision"], &stop["stopId"]);
        let stop = inspection(&mut session);
        assert_eq!(stop["sourceLine"], 4);
        assert_eq!(stop["basicLine"], 30);
        input["debug"] = serde_json::json!({ "kind": "default" });
        let mut automatic = BbcOriginalRuntime::from_source(7, &input.to_string()).unwrap();
        let stop = inspection(&mut automatic);
        assert_eq!(stop["sourceLine"], 1);
        assert_eq!(stop["basicLine"], 10);
    }
}
