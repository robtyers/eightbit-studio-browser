//! Explicit disc management. Normal frame and keyboard requests carry no disc bytes.

use super::{Session, dfs, invalid};
use eightbit_source_core::Result;
use serde::{Deserialize, Serialize};

const MAX_MEDIA_REQUEST: usize = dfs::IMAGE_SIZE * 4 + 1024;

#[derive(Deserialize)]
#[serde(tag = "operation", deny_unknown_fields)]
pub enum MediaCommand {
    #[serde(rename = "bbc-disc-catalogue")]
    Catalogue {},
    #[serde(rename = "bbc-disc-copy")]
    Copy { sha256: String },
    #[serde(rename = "bbc-disc-mount")]
    Mount { bytes: Vec<u8> },
    #[serde(rename = "bbc-disc-extract")]
    Extract { sha256: String, index: u8 },
    #[serde(rename = "bbc-disc-export")]
    Export { sha256: String },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct MediaRequest {
    schema_version: u32,
    session_id: u32,
    command: MediaCommand,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaReply {
    schema_version: u32,
    session_id: u32,
    #[serde(flatten)]
    pub data: MediaData,
}

#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum MediaData {
    Catalogue {
        catalogue: dfs::Catalogue,
        working: bool,
    },
    Download {
        filename: String,
        bytes: Vec<u8>,
    },
}

impl Session {
    /// Dispatch one bounded browser disc command to the exact session owner.
    pub fn media_request(&mut self, encoded: &str) -> Result<String> {
        if encoded.len() > MAX_MEDIA_REQUEST {
            return Err(invalid("BBC disc request exceeds its limit"));
        }
        let request: MediaRequest =
            serde_json::from_str(encoded).map_err(|_| invalid("Invalid BBC disc command"))?;
        if request.schema_version != 1 {
            return Err(invalid("Invalid BBC disc request version"));
        }
        serde_json::to_string(&self.media_command(request.session_id, request.command)?)
            .map_err(|_| invalid("Cannot encode BBC disc contents"))
    }

    /// Apply one explicit media operation. A working copy never retains a host path.
    pub fn media_command(&mut self, session_id: u32, command: MediaCommand) -> Result<MediaReply> {
        if session_id != self.id {
            return Err(invalid("BBC disc session changed"));
        }
        self.require_running()?;
        if self.debugger.is_some()
            && !matches!(
                command,
                MediaCommand::Catalogue {} | MediaCommand::Extract { .. }
            )
        {
            return Err(invalid(
                "BBC debug sessions use the exact read-only build disc",
            ));
        }
        let (image, working) = self.machine.disc_snapshot()?;
        let data = match command {
            MediaCommand::Catalogue {} => MediaData::Catalogue {
                catalogue: dfs::catalogue(image)?,
                working,
            },
            MediaCommand::Copy { sha256 } => {
                let catalogue = dfs::catalogue(image)?;
                if catalogue.sha256 != sha256 {
                    return Err(invalid("BBC disc changed. Refresh the catalogue"));
                }
                if !working {
                    self.machine.enable_disc_writes()?;
                }
                MediaData::Catalogue {
                    catalogue,
                    working: true,
                }
            }
            MediaCommand::Mount { bytes } => {
                let catalogue = dfs::catalogue(&bytes)?;
                self.machine.mount_working_disc(bytes)?;
                // Ordinary Break clears open file channels. Shift is reserved
                // for a separately authorised Reset or Run of the mounted disc.
                if let Err(failure) = self.boot(false, || false) {
                    self.status = super::Status::Failed;
                    return Err(failure);
                }
                MediaData::Catalogue {
                    catalogue,
                    working: true,
                }
            }
            MediaCommand::Extract { sha256, index } => MediaData::Download {
                filename: format!("bbc-file-{:02}.bin", u16::from(index) + 1),
                bytes: dfs::extract(image, &sha256, index)?.to_vec(),
            },
            MediaCommand::Export { sha256 } => {
                if !working || dfs::catalogue(image)?.sha256 != sha256 {
                    return Err(invalid(
                        "Refresh the current BBC working disc before export",
                    ));
                }
                MediaData::Download {
                    filename: "bbc-working.ssd".into(),
                    bytes: image.to_vec(),
                }
            }
        };
        Ok(MediaReply {
            schema_version: 1,
            session_id,
            data,
        })
    }
}
