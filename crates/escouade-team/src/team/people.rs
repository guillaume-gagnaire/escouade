//! The members of the team as the page « Équipe » shows them (TU-2, `docs/TEAM-UX.md` § 5): each person and machine
//! of the signed journal (`docs/TEAM-SERVER.md` §3.7), their role, their name, and their devices with their type and
//! their last passage.
//!
//! - **The role and the devices** come from the verified group alone ([`Team::members`]): the server cannot add one.
//! - **The name** is the one a device of the member wrote, encrypted, in a project of the team ([`Team::set_name`]);
//!   none before they wrote one.
//! - **The type** of a device (a desktop, a phone, a server) is a field of that same object, written by the device
//!   itself ([`Team::set_device_type`]). A device that said it is a machine in server mode, or a machine of the team
//!   (the role of service), is a server even before it wrote the field.
//! - **The last passage** is the one metadata of the server here: the day each device last opened a session
//!   ([`Team::last_seen`]), never the hour.

use std::collections::BTreeMap;

use escouade_team_crypto::ops::Value;
use escouade_team_crypto::{DeviceId, MemberId, ObjectId, ProjectId, Role};

use super::claims::PERSON;
use super::Team;
use crate::Error;

/// The field of a device's object that says its type.
const TYPE_FIELD: &str = "device";

/// What a device of the team is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceType {
    /// The app on a computer.
    Desktop,
    /// The app on a phone.
    Phone,
    /// A machine in server mode (`escouade-server`).
    Server,
}

impl DeviceType {
    pub fn name(self) -> &'static str {
        match self {
            DeviceType::Desktop => "desktop",
            DeviceType::Phone => "phone",
            DeviceType::Server => "server",
        }
    }

    pub fn parse(s: &str) -> Option<DeviceType> {
        match s {
            "desktop" => Some(DeviceType::Desktop),
            "phone" => Some(DeviceType::Phone),
            "server" => Some(DeviceType::Server),
            _ => None,
        }
    }
}

/// A device of a member, as the journal and the projects say it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersonDevice {
    pub device: DeviceId,
    /// None while the device has not said it in any project of this device.
    pub kind: Option<DeviceType>,
}

/// A member of the signed journal: a person, or a machine of the team.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Person {
    pub member: MemberId,
    pub role: Role,
    pub name: Option<String>,
    pub devices: Vec<PersonDevice>,
}

impl Team {
    /// Says in the project what this device is (TU-2). Its name must be written first ([`Team::set_name`]). True when
    /// it was written.
    pub fn set_device_type(&mut self, project: ProjectId, kind: DeviceType) -> Result<bool, Error> {
        let object = ObjectId(self.device_id().0);
        let Some(current) = self.replica(&project)?.object(&object)? else {
            return Ok(false);
        };
        if current.fields.get(TYPE_FIELD).and_then(Value::as_str) == Some(kind.name()) {
            return Ok(false);
        }
        self.set_field(
            project,
            object,
            TYPE_FIELD,
            Value::String(kind.name().to_string()),
        )?;
        Ok(true)
    }

    /// What the devices of the project said they are: their own field, else « a machine in server mode ».
    pub fn device_types(
        &mut self,
        project: ProjectId,
    ) -> Result<BTreeMap<DeviceId, DeviceType>, Error> {
        Ok(self
            .replica(&project)?
            .objects(Some(PERSON))?
            .into_iter()
            .filter_map(|o| {
                let said = o
                    .fields
                    .get(TYPE_FIELD)
                    .and_then(Value::as_str)
                    .and_then(DeviceType::parse);
                let machine = o.fields.get("machine").and_then(Value::as_bool) == Some(true);
                let kind = said.or(machine.then_some(DeviceType::Server))?;
                Some((DeviceId(o.id.0), kind))
            })
            .collect())
    }

    /// The members of the verified journal, people first then machines, each with their name and their devices'
    /// types as the projects of this device say them. Nothing of the server.
    pub fn people(&mut self) -> Result<Vec<Person>, Error> {
        let members = self.members()?;
        let mut names: BTreeMap<DeviceId, String> = BTreeMap::new();
        let mut kinds: BTreeMap<DeviceId, DeviceType> = BTreeMap::new();
        for p in self.projects() {
            if let Ok(n) = self.names(p) {
                for (d, name) in n {
                    names.entry(d).or_insert(name);
                }
            }
            if let Ok(k) = self.device_types(p) {
                for (d, kind) in k {
                    kinds.entry(d).or_insert(kind);
                }
            }
        }
        let mut out: Vec<Person> = members
            .into_iter()
            .map(|(member, role, devices)| {
                let machine = role == Role::Service;
                Person {
                    member,
                    role,
                    name: devices.iter().find_map(|d| names.get(d).cloned()),
                    devices: devices
                        .into_iter()
                        .map(|device| PersonDevice {
                            device,
                            kind: kinds
                                .get(&device)
                                .copied()
                                .or(machine.then_some(DeviceType::Server)),
                        })
                        .collect(),
                }
            })
            .collect();
        out.sort_by_key(|p| !p.role.is_person());
        Ok(out)
    }

    /// The day each device of the team last opened a session, as the server keeps it (seconds since the epoch, at
    /// midnight UTC). A device the server never saw since it kept it is absent.
    pub async fn last_seen(&self) -> Result<BTreeMap<DeviceId, i64>, Error> {
        let devices = self.client.devices().await?;
        Ok(devices
            .into_iter()
            .filter_map(|d| {
                let id: [u8; 16] = d.id.as_slice().try_into().ok()?;
                Some((DeviceId(id), d.seen?))
            })
            .collect())
    }
}
