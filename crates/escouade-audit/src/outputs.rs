//! The outputs of an emitter that writes to several at once (`docs/TEAM-AUDIT.md` §4.4): the audit machine (AU-5) takes
//! the options of the server (`--audit-file`, `--audit-stdout`, `--audit-syslog`, `--audit-syslog-ca`, `--audit-cef`),
//! each output with its buffer on the disk (`<dir>/<file|stdout|syslog>/`), one chain for them all, taken up where the
//! furthest kept it. Blocking: the caller runs it on a thread of its own.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::event::{Fact, Nothing};
use crate::outbox::{EmitError, Limits, Outbox};
use crate::record::{Chain, Draft, Emitter, Sealed, Source, Team};
use crate::sink::{Lines, RotatingFile, Sink, DEFAULT_FILE_BYTES};
use crate::syslog::{self, Format, Syslog, Target};
use crate::words::{Id, Time};

/// Where the audit goes; nothing by default.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct OutputConfig {
    /// JSON lines in this file, turned by size and by day (`<dir>/<name>.jsonl`, then `<name>-<day>.<n>.jsonl`).
    pub file: Option<PathBuf>,
    /// JSON lines on the standard output.
    pub stdout: bool,
    /// syslog RFC 5424, `tls://host:port` (RFC 5425) or `tcp://host:port`.
    pub syslog: Option<String>,
    /// The PEM file of the certificates syslog's TLS trusts; the system's without it.
    pub syslog_ca: Option<PathBuf>,
    /// The record in CEF in syslog's message, rather than its JSON.
    pub cef: bool,
}

impl OutputConfig {
    pub fn is_on(&self) -> bool {
        self.file.is_some() || self.stdout || self.syslog.is_some()
    }

    /// What is wrong with it, before anything is opened: a syslog address that is not `tls://` or `tcp://`, a
    /// certificate without syslog, CEF without syslog.
    pub fn check(&self) -> Result<(), String> {
        if let Some(url) = &self.syslog {
            Target::parse(url)?;
        } else if self.syslog_ca.is_some() {
            return Err("a certificate for syslog goes with a syslog address".to_owned());
        } else if self.cef {
            return Err("CEF goes in syslog: give a syslog address".to_owned());
        }
        Ok(())
    }
}

struct Output {
    name: &'static str,
    outbox: Outbox,
    sink: Box<dyn Sink + Send>,
    retry_at: Option<Instant>,
    backoff: Duration,
}

/// An emitter and its outputs.
pub struct Outputs {
    emitter: Emitter,
    outputs: Vec<Output>,
}

fn hostname() -> String {
    std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .ok()
        .filter(|h| !h.is_empty())
        .unwrap_or_else(|| "-".to_owned())
}

/// The longest an output that does not answer waits before it is tried again.
const MAX_BACKOFF: Duration = Duration::from_secs(60);

/// Who signs what goes to the outputs: its key, its device's id, its source and its team.
pub struct Signer {
    pub key: ed25519_dalek::SigningKey,
    pub device: Id,
    pub source: Source,
    pub team: Team,
}

impl Outputs {
    /// The outputs of `config`, their buffers in `dir`, signed by `signer` (the chain taken up at the furthest an output
    /// kept). `version` goes in CEF's header.
    pub fn open(
        config: &OutputConfig,
        dir: &Path,
        signer: Signer,
        version: &str,
        limits: Limits,
    ) -> io::Result<Outputs> {
        let Signer {
            key,
            device,
            source,
            team,
        } = signer;
        config
            .check()
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let mut outputs = Vec::new();
        let mut add = |name: &'static str, sink: Box<dyn Sink + Send>| -> io::Result<()> {
            outputs.push(Output {
                name,
                outbox: Outbox::open(dir.join(name), limits)?,
                sink,
                retry_at: None,
                backoff: Duration::from_secs(1),
            });
            Ok(())
        };
        if let Some(file) = &config.file {
            let parent = file
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
            let stem = file
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.strip_suffix(".jsonl").unwrap_or(n).to_owned())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| "audit".to_owned());
            add(
                "file",
                Box::new(RotatingFile::new(parent, &stem, DEFAULT_FILE_BYTES)),
            )?;
        }
        if config.stdout {
            add("stdout", Box::new(Lines::new(io::stdout())))?;
        }
        if let Some(url) = &config.syslog {
            let target =
                Target::parse(url).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
            let roots = match &config.syslog_ca {
                Some(ca) => Some(syslog::roots(Some(&std::fs::read(ca)?))?),
                None => None,
            };
            let format = Format {
                hostname: hostname(),
                cef: config.cef,
                version: version.to_owned(),
            };
            add("syslog", Box::new(Syslog::new(target, format, roots)?))?;
        }
        let mut chain = Chain::default();
        for o in &outputs {
            let c = o.outbox.chain()?;
            if c.seq > chain.seq {
                chain = c;
            }
        }
        Ok(Outputs {
            emitter: Emitter::new(key, device, source, team, chain),
            outputs,
        })
    }

    pub fn emitter(&self) -> &Emitter {
        &self.emitter
    }

    /// Where the chain stands: its number, its last fingerprint, the position of each stream read.
    pub fn chain(&self) -> &Chain {
        self.emitter.chain()
    }

    /// Seals `draft` (as `source`), keeps it in every output's buffer; nothing is sent ([`Outputs::send`]).
    pub fn push(&mut self, source: Source, team: Team, draft: Draft) -> Result<Sealed, EmitError> {
        let sealed = self.emitter.seal_from(source, team, draft, Time::now())?;
        for o in &mut self.outputs {
            o.outbox.push(&sealed, self.emitter.chain())?;
        }
        Ok(sealed)
    }

    /// Sends what waits to each output that answers (or is due again; all of them when `force`); one that does not
    /// answer waits on the disk, trimmed to its limits, what fell said by an `audit.dropped` in every output. Answers
    /// the outputs that did not answer, with why.
    pub fn send(&mut self, team: &Team, force: bool) -> Vec<(&'static str, String)> {
        let now = Instant::now();
        let mut failed = Vec::new();
        let mut dropped = Vec::new();
        for o in &mut self.outputs {
            if !force && o.retry_at.is_some_and(|t| t > now) {
                continue;
            }
            match o.outbox.drain(o.sink.as_mut()) {
                Ok(_) => {
                    o.retry_at = None;
                    o.backoff = Duration::from_secs(1);
                }
                Err(e) => {
                    failed.push((o.name, e.to_string()));
                    o.retry_at = Some(now + o.backoff);
                    o.backoff = (o.backoff * 2).min(MAX_BACKOFF);
                    if let Ok(Some(d)) = o.outbox.trim(Time::now()) {
                        dropped.push(d);
                    }
                }
            }
        }
        for d in dropped {
            let draft = Draft {
                fact: Fact::AuditDropped {
                    actor: Default::default(),
                    target: Nothing {},
                    detail: d,
                },
                at: Time::now(),
                anchor: None,
            };
            let source = Source::Machine;
            if let Ok(sealed) = self
                .emitter
                .seal_from(source, team.clone(), draft, Time::now())
            {
                for o in &mut self.outputs {
                    let _ = o.outbox.push(&sealed, self.emitter.chain());
                }
            }
        }
        failed
    }

    /// The events written to the buffers and not sent yet, the most of an output.
    pub fn waiting(&self) -> usize {
        self.outputs
            .iter()
            .filter_map(|o| o.outbox.waiting().ok())
            .max()
            .unwrap_or(0)
    }
}
