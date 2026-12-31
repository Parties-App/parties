//! What a plugin asks for as those who show it have it: the one place where a
//! manifest becomes [`PluginAbility`], for the server that lists a plugin and
//! for the client that reads its file.

use parties_proto::v2::{PluginAbility, PluginAbilityKind, PluginReach, PluginTransport};

use super::{Asked, Capability, Manifest};
use crate::limits::DEFAULT_DISK_MB;
use crate::network::{NetworkRule, Target, Transport};

const MIB: u64 = 1024 * 1024;

impl Manifest {
    /// All it asks for: the capabilities, more files than a plugin may keep
    /// without asking, and the places in the network.
    #[must_use]
    pub fn asked(&self) -> Vec<Asked> {
        let plain = Capability::ALL
            .into_iter()
            .filter(|&capability| self.capabilities.has(capability))
            .map(Asked::For);
        let disk_mb = self.limits.disk_mb;
        let disk = (disk_mb > DEFAULT_DISK_MB).then_some(Asked::Disk(disk_mb));
        let network = self.capabilities.network.iter().cloned();
        plain
            .chain(disk)
            .chain(network.map(Asked::Network))
            .collect()
    }

    /// The same with what it means, none of it approved.
    #[must_use]
    pub fn abilities(&self) -> Vec<PluginAbility> {
        let asked = self.asked();
        asked.iter().map(|asked| self.ability(asked)).collect()
    }

    fn ability(&self, asked: &Asked) -> PluginAbility {
        let ability = |kind: PluginAbilityKind| PluginAbility {
            kind: kind.into(),
            capability: asked.to_string(),
            ..PluginAbility::default()
        };
        match asked {
            Asked::For(Capability::Commands) => {
                let commands = self.face.commands.iter();
                PluginAbility {
                    commands: commands.map(|command| command.name.clone()).collect(),
                    ..ability(PluginAbilityKind::Commands)
                }
            }
            Asked::For(Capability::VoicePlay) => ability(PluginAbilityKind::VoicePlay),
            Asked::For(Capability::VoiceListen) => ability(PluginAbilityKind::VoiceListen),
            Asked::For(Capability::ChatPost) => ability(PluginAbilityKind::ChatPost),
            Asked::For(Capability::ChatRead) => ability(PluginAbilityKind::ChatRead),
            Asked::Disk(mebibytes) => PluginAbility {
                disk: u64::from(*mebibytes) * MIB,
                ..ability(PluginAbilityKind::Disk)
            },
            Asked::Network(rule) => PluginAbility {
                network: Some(reach(rule)),
                ..ability(PluginAbilityKind::Network)
            },
        }
    }
}

fn reach(rule: &NetworkRule) -> PluginReach {
    let (transport, target, port) = match rule {
        NetworkRule::Http(target) => (PluginTransport::Http, target, None),
        NetworkRule::Socket {
            transport: Transport::Tcp,
            target,
            port,
        } => (PluginTransport::Tcp, target, *port),
        NetworkRule::Socket {
            transport: Transport::Udp,
            target,
            port,
        } => (PluginTransport::Udp, target, *port),
    };
    let (host, below) = match target {
        Target::Every => (String::new(), false),
        Target::Below(parent) => (parent.clone(), true),
        Target::One(host) => (host.to_string(), false),
    };
    PluginReach {
        transport: transport.into(),
        host,
        below,
        port: port.map_or(0, u32::from),
    }
}
