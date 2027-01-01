//! What is typed into the settings of a plugin.
//!
//! A secret is in its field and in the draft the core makes of it, and in
//! nothing else: [`SettingText`] hides it from `Debug`, and is wiped when it
//! is dropped. Once the core has taken it, or dropped it, the field is emptied
//! and wiped here. The undo steps the toolkit keeps of a field go with it: each
//! time one is emptied it is another field for the toolkit, as that of a PIN.

use std::mem::{Discriminant, discriminant};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use lurq::core::{ElementRef, Signal};
use parties_plugin_api::manifest::SettingKind;
use zeroize::Zeroize as _;

use super::{ShellModel, set_if_changed};
use crate::model::{PartyAdmin, PartyId, PartyPlugins, PluginSettings, SettingRow};

/// The field of one setting.
#[derive(Clone)]
pub(crate) struct SettingPlace {
    /// Which of all the places there were.
    number: u64,
    key: String,
    /// What it is a field for: one of another kind is another field.
    kind: Discriminant<SettingKind>,
    is_secret: bool,
    /// What stands in it. A setting that is not typed has nothing here.
    pub text: Signal<String>,
    /// The number of the field, which no other has, and the field on show. Of
    /// a setting that is not typed it is its control.
    pub round: Signal<(u64, ElementRef)>,
}

impl PartialEq for SettingPlace {
    fn eq(&self, other: &Self) -> bool {
        self.number == other.number
    }
}

impl SettingPlace {
    /// The field on show.
    pub fn node(&self) -> ElementRef {
        self.round.with_untracked(|(_, node)| node.clone())
    }
}

/// The fields of the settings on show: no more than a plugin has settings.
#[derive(Clone, Default, PartialEq)]
struct Places {
    /// The plugin they are of, and its party.
    of: Option<(PartyId, String)>,
    of_settings: Vec<SettingPlace>,
}

impl Places {
    fn of(&self, key: &str) -> Option<&SettingPlace> {
        self.of_settings.iter().find(|place| place.key == key)
    }
}

pub(super) struct SettingFields {
    places: Signal<Places>,
    /// How many fields there were.
    last: AtomicU64,
}

fn is_of(settings: &PluginSettings) -> (PartyId, String) {
    (settings.party, settings.plugin.clone())
}

impl SettingFields {
    pub(super) fn new(plugins: &PartyPlugins) -> Self {
        let fields = Self {
            places: Signal::new(Places::default()),
            last: AtomicU64::new(0),
        };
        fields.follow(plugins, None);
        fields
    }

    fn next(&self) -> (u64, ElementRef) {
        let number = self.last.fetch_add(1, Ordering::Relaxed);
        (number, ElementRef::new())
    }

    fn begin(&self, row: &SettingRow) -> SettingPlace {
        let round = self.next();
        SettingPlace {
            number: round.0,
            key: row.key.clone(),
            kind: discriminant(&row.kind),
            is_secret: row.text.is_secret(),
            text: Signal::new(typed(row).to_owned()),
            round: Signal::new(round),
        }
    }

    /// Wipes the field of a secret, and what the toolkit could take it back
    /// from.
    fn wipe(&self, place: &SettingPlace) {
        place.text.update(|text| text.zeroize());
        place.round.set(self.next());
    }

    /// Follows the settings on show. What was typed since `base` was taken
    /// stays, as in [`ShellModel::apply_over`]; without one every field shows
    /// what the settings say.
    pub(super) fn follow(&self, plugins: &PartyPlugins, base: Option<&PartyPlugins>) {
        let now = plugins.settings();
        let before = self.places.get_untracked();
        let of = now.map(is_of);
        let is_same = of == before.of;
        let base = base
            .and_then(PartyPlugins::settings)
            .filter(|base| Some(is_of(base)) == of);
        let rows = now.map_or(&[][..], |settings| &settings.rows);
        let goes_on = |row: &SettingRow| {
            let place = before.of(&row.key).filter(|_| is_same)?;
            (place.kind == discriminant(&row.kind)).then_some(place)
        };
        let mut places = Places {
            of,
            of_settings: Vec::with_capacity(rows.len()),
        };
        for row in rows {
            let Some(place) = goes_on(row) else {
                places.of_settings.push(self.begin(row));
                continue;
            };
            self.write(place, row, base.and_then(|base| base.row(&row.key)));
            places.of_settings.push(place.clone());
        }
        let left = before.of_settings.iter().filter(|place| {
            let stays = places.of(&place.key).is_some_and(|now| now == *place);
            place.is_secret && !stays
        });
        for place in left {
            self.wipe(place);
        }
        set_if_changed(&self.places, places);
    }

    /// Writes into the field of a setting what its row says, unless it says
    /// what the field held `before`.
    fn write(&self, place: &SettingPlace, row: &SettingRow, before: Option<&SettingRow>) {
        let is_closed = before.is_some_and(|before| before.is_replaced && !row.is_replaced);
        let is_kept = before.is_some_and(|before| before.text == row.text);
        if is_kept && !is_closed {
            return;
        }
        if place.is_secret && row.text.is_empty() {
            if is_closed || place.text.with_untracked(|text| !text.is_empty()) {
                self.wipe(place);
            }
            return;
        }
        if place.text.with_untracked(|text| text != typed(row)) {
            place.text.set(typed(row).to_owned());
        }
    }

    /// `admin` with what the fields hold.
    pub(super) fn write_to(&self, mut admin: PartyAdmin) -> PartyAdmin {
        let Some(settings) = admin.plugins.settings() else {
            return admin;
        };
        let places = self.places.get_untracked();
        let is_theirs = Some(is_of(settings)) == places.of;
        let differs = |row: &SettingRow| {
            let place = places
                .of(&row.key)
                .filter(|_| is_theirs && row.is_typed())?;
            place
                .text
                .with_untracked(|text| text != &*row.text)
                .then_some(place)
        };
        if !settings.rows.iter().any(|row| differs(row).is_some()) {
            return admin;
        }
        let rows = settings.rows.iter().map(|row| match differs(row) {
            Some(place) => place
                .text
                .with_untracked(|text| row.clone().with_text(text)),
            None => row.clone(),
        });
        let rows = rows.collect();
        let chosen = Arc::make_mut(&mut admin.plugins).chosen.as_mut();
        if let Some(settings) = chosen.and_then(|chosen| chosen.settings.as_mut()) {
            settings.rows = rows;
        }
        admin
    }
}

/// What stands in the field of a setting that is typed.
fn typed(row: &SettingRow) -> &str {
    if row.is_typed() { &row.text } else { "" }
}

impl ShellModel {
    /// The settings on show without their rows: what is about all of them.
    pub(crate) fn settings_frame(&self) -> Option<PluginSettings> {
        self.inner.signals.party_admin.with(|admin| {
            let settings = admin.plugins.settings()?;
            Some(PluginSettings {
                party: settings.party,
                plugin: settings.plugin.clone(),
                name: settings.name.clone(),
                rows: Vec::new(),
                waiting: settings.waiting,
                rests: settings.rests,
                saving: settings.saving,
                focus: settings.focus.clone(),
                choosing: settings.choosing.clone(),
            })
        })
    }

    /// The settings on show, with what their fields hold right now.
    pub(crate) fn settings_now(&self) -> Option<PluginSettings> {
        let party_admin = &self.inner.signals.party_admin;
        let settings = party_admin.with(|admin| admin.plugins.settings().cloned())?;
        let rows = settings.rows.iter().map(|row| self.with_typed(row.clone()));
        Some(PluginSettings {
            rows: rows.collect(),
            ..settings.clone()
        })
    }

    /// The setting with this key, with what its field holds right now.
    pub(crate) fn setting_row(&self, key: &str) -> Option<SettingRow> {
        let party_admin = &self.inner.signals.party_admin;
        let row = party_admin.with(|admin| admin.plugins.settings()?.row(key).cloned());
        row.map(|row| self.with_typed(row))
    }

    fn with_typed(&self, row: SettingRow) -> SettingRow {
        let place = row.is_typed().then(|| self.setting_place(&row.key));
        match place.flatten() {
            Some(place) => place.text.with(|text| {
                if *text == *row.text {
                    row
                } else {
                    row.with_text(text)
                }
            }),
            None => row,
        }
    }

    /// The field of the setting with this key.
    pub(crate) fn setting_place(&self, key: &str) -> Option<SettingPlace> {
        let places = &self.inner.setting_fields.places;
        places.with(|places| places.of(key).cloned())
    }

    /// The control of the setting whose list of choices is open.
    pub(super) fn setting_with_list(&self) -> Option<ElementRef> {
        let party_admin = &self.inner.signals.party_admin;
        let key = party_admin.with_untracked(|admin| admin.plugins.settings()?.choosing.clone())?;
        let places = &self.inner.setting_fields.places;
        places.with_untracked(|places| places.of(&key).map(SettingPlace::node))
    }
}
