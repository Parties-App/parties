//! Which device a direction is wished to run on.

use parties_audio::device::{DeviceChoice, DeviceId, DeviceList};

use super::Wanted;
use crate::audio::DeviceState;

/// Which device a direction should run on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Wish {
    /// Whatever the system uses by default.
    #[default]
    Default,
    /// This device.
    Device(DeviceId),
    /// The device of this name: what the client database kept.
    Named(String),
}

impl Wanted {
    /// The device the sound is to go to now. A phone has no saved one: only
    /// the choice for the stay stands beside its default there.
    pub(in crate::audio) fn heard_on(&self) -> &Wish {
        const THE_DEFAULT: &Wish = &Wish::Default;
        let without_a_choice = if self.stay.is_on_a_phone() {
            THE_DEFAULT
        } else {
            &self.output
        };
        self.stay.wish().unwrap_or(without_a_choice)
    }
}

impl Wish {
    /// The device to open for this wish among the devices there are, and
    /// the name of the wished device when it is not among them.
    pub(in crate::audio) fn resolve(&self, list: &DeviceList) -> (DeviceChoice, Option<String>) {
        match self {
            Self::Default => (DeviceChoice::Default, None),
            Self::Device(id) if list.contains(id) => (DeviceChoice::Specific(id.clone()), None),
            Self::Device(id) => (DeviceChoice::Default, Some(id.0.clone())),
            Self::Named(name) => match list.devices.iter().find(|device| device.name == *name) {
                Some(device) => (DeviceChoice::Specific(device.id.clone()), None),
                None => (DeviceChoice::Default, Some(name.clone())),
            },
        }
    }

    /// The name the client database keeps for this wish.
    pub(in crate::audio) fn saved_name(&self, known: &DeviceState) -> Option<String> {
        match self {
            Self::Default => None,
            Self::Device(id) => Some(
                known
                    .devices
                    .iter()
                    .find(|device| device.id == *id)
                    .map_or_else(|| id.0.clone(), |device| device.name.clone()),
            ),
            Self::Named(name) => Some(name.clone()),
        }
    }

    /// The wish as the state shows it, before the devices are known.
    pub(in crate::audio) fn shown(&self) -> (DeviceChoice, Option<String>) {
        match self {
            Self::Default => (DeviceChoice::Default, None),
            Self::Device(id) => (DeviceChoice::Specific(id.clone()), None),
            Self::Named(name) => (DeviceChoice::Default, Some(name.clone())),
        }
    }
}

#[cfg(test)]
mod tests {
    use parties_audio::device::DeviceInfo;
    use parties_audio::device::call::CallDeviceKind;

    use super::*;

    fn list() -> DeviceList {
        DeviceList {
            devices: vec![
                DeviceInfo::new("a", "Desk microphone"),
                DeviceInfo::new("b", "Headset"),
            ],
            default: Some(DeviceId::new("a")),
        }
    }

    #[test]
    fn a_saved_device_is_asked_for_on_a_computer_and_not_on_a_phone() {
        let saved = Wish::Named("Headset".into());
        let mut wanted = Wanted {
            output: saved.clone(),
            ..Wanted::default()
        };
        let mut list = list();
        wanted.stay.listed(&list);
        assert_eq!(*wanted.heard_on(), saved);
        for (device, kind) in list
            .devices
            .iter_mut()
            .zip([CallDeviceKind::Earpiece, CallDeviceKind::Bluetooth])
        {
            device.kind = Some(kind);
        }
        wanted.stay.listed(&list);
        assert_eq!(*wanted.heard_on(), Wish::Default);
        // Also while the phone lists nothing for a moment.
        wanted.stay.listed(&DeviceList::default());
        assert_eq!(*wanted.heard_on(), Wish::Default);
    }

    #[test]
    fn a_wish_resolves_against_the_devices_there_are() {
        let list = list();
        assert_eq!(Wish::Default.resolve(&list), (DeviceChoice::Default, None));
        let headset = DeviceChoice::Specific(DeviceId::new("b"));
        assert_eq!(
            Wish::Device(DeviceId::new("b")).resolve(&list),
            (headset.clone(), None)
        );
        assert_eq!(
            Wish::Named("Headset".into()).resolve(&list),
            (headset, None)
        );
        // A device that is not there: the default, and its name.
        assert_eq!(
            Wish::Device(DeviceId::new("z")).resolve(&list),
            (DeviceChoice::Default, Some("z".into()))
        );
        assert_eq!(
            Wish::Named("Studio".into()).resolve(&list),
            (DeviceChoice::Default, Some("Studio".into()))
        );
    }
}
