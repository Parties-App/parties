//! What the detail of the page of the plugins looks like: its signs, its
//! lines and its notices.

mod common;

use common::{Harness, audit, close};
use lurq::{
    layout::quad::{Quad, QuadContent},
    svg::SvgData,
};
use parties_ui::{
    components::icon::Icon,
    fixtures::{
        Pictures,
        party_plugins::{
            POKER, edit, glass_no_plugins, glass_plugin_remove, glass_plugins, glass_plugins_new,
            glass_plugins_stopped_for_good, glass_plugins_with_its_word,
            glass_plugins_without_room,
        },
    },
    model::{AbilitySign, PluginAbility, PluginDetail, ShellState},
    theme::{LightId, Tokens},
};

fn with(change: impl FnOnce(&mut PluginDetail)) -> ShellState {
    let mut state = glass_plugins(&Pictures::none(), POKER);
    edit(&mut state, |page| {
        change(page.chosen.as_mut().expect("a plugin"));
    });
    state
}

/// What is painted in the element.
fn painted(shell: &mut Harness, id: &str) -> Vec<Quad> {
    let (x, y, width, height) = shell.bounds(id);
    let inside =
        |quad: &Quad| (x..x + width).contains(&quad.x) && (y..y + height).contains(&quad.y);
    let quads = shell.quads().into_iter();
    quads.filter(inside).collect()
}

/// The signs drawn in the element, of those the page has.
fn signs(shell: &mut Harness, id: &str) -> Vec<Icon> {
    const ALL: [Icon; 9] = [
        Icon::Globe,
        Icon::Speaker,
        Icon::Chat,
        Icon::Watching,
        Icon::Ear,
        Icon::Folder,
        Icon::Warning,
        Icon::Trash,
        Icon::Hash,
    ];
    let quads = painted(shell, id);
    let drawings = quads.iter().filter_map(|quad| match &quad.content {
        QuadContent::Svg { data } => Some(data),
        _ => None,
    });
    // The id of a drawing is made of its source and its colour.
    let which = |data: &SvgData| {
        let color = data.fill_override().expect("a sign has a colour");
        let is_it = |icon: &Icon| SvgData::from_str(icon.svg()).with_fill(color).id() == data.id();
        ALL.into_iter().find(is_it)
    };
    drawings.filter_map(which).collect()
}

#[test]
fn every_ability_has_the_sign_of_the_design() {
    let table = [
        (AbilitySign::Internet, Icon::Globe),
        (AbilitySign::Play, Icon::Speaker),
        (AbilitySign::Commands, Icon::Chat),
        (AbilitySign::Write, Icon::Chat),
        (AbilitySign::Read, Icon::Watching),
        (AbilitySign::Hear, Icon::Ear),
        (AbilitySign::Files, Icon::Folder),
        (AbilitySign::Unknown, Icon::Warning),
    ];
    let abilities = table.map(|(sign, _)| PluginAbility {
        sign,
        what: "What".to_owned(),
        means: "Means".to_owned(),
        is_new: false,
    });
    let state = with(|plugin| plugin.abilities = Some(abilities.to_vec()));
    let mut shell = Harness::with(state);
    for (place, (sign, icon)) in table.into_iter().enumerate() {
        let drawn = signs(&mut shell, &format!("plugin-may-{place}"));
        assert_eq!(drawn, [icon], "{sign:?}");
    }
}

/// The dialog asks in words; the button that opens it has the sign as well.
#[test]
fn remove_has_its_sign_on_the_page_and_none_in_the_dialog() {
    let mut shell = Harness::with(glass_plugin_remove(&Pictures::none()));
    assert_eq!(signs(&mut shell, "plugin-remove"), [Icon::Trash]);
    assert_eq!(signs(&mut shell, "prompt-accept"), []);
}

#[test]
fn what_it_is_and_its_version_stand_on_two_lines() {
    let mut shell = Harness::with(with(|_| ()));
    let summary = shell.text("plugin-summary");
    assert_eq!(summary, "For 2 to 9 people, with play chips.");
    let version = shell.text("plugin-version");
    assert_eq!(version, "Version 1.0.0, made by Parties.");
    let under_the_name = |shell: &mut Harness, id: &str| {
        let name = shell.bounds("plugin-title");
        shell.bounds(id).1 - name.1 - name.3
    };
    let gap = under_the_name(&mut shell, "plugin-summary");
    let first = shell.bounds("plugin-summary");
    let second = shell.bounds("plugin-version");
    assert!(close(first.0, second.0) && second.1 >= first.1 + first.3);

    // One that says nothing of itself has the version alone, in that place.
    let mut shell = Harness::with(with(|plugin| plugin.summary.clear()));
    assert!(!shell.exists("plugin-summary"));
    assert!(close(under_the_name(&mut shell, "plugin-version"), gap));
}

#[test]
fn a_warning_is_tinted_as_a_danger_is() {
    let none = Pictures::none();
    let tokens = Tokens::for_light(LightId::Night);
    let looks = [
        (glass_plugins_without_room(&none), tokens.notice_warning),
        (glass_plugins_new(&none), tokens.notice_warning),
        (glass_plugins_with_its_word(&none), tokens.notice_warning),
        (glass_plugins_stopped_for_good(&none), tokens.control_danger),
    ];
    for (state, surface) in looks {
        let mut shell = Harness::with(state);
        let bounds = shell.bounds("plugin-notice-0");
        let fills: Vec<_> = painted(&mut shell, "plugin-notice-0")
            .into_iter()
            .filter(|quad| (quad.x, quad.y, quad.width, quad.height) == bounds)
            .filter_map(|quad| match quad.content {
                QuadContent::Rect { color, .. } => Some(color),
                _ => None,
            })
            .collect();
        assert!(fills.contains(&surface.fill), "{fills:?}");
    }
}

#[test]
fn without_a_plugin_the_detail_is_there_and_says_nothing() {
    let mut shell = Harness::with(glass_no_plugins(&Pictures::none()));
    assert!(shell.exists("plugin-detail"));
    let nodes = audit::nodes(&shell.tree);
    let in_it = (0..nodes.len()).filter(|at| audit::is_in(&nodes, *at, "plugin-detail"));
    let said: Vec<_> = in_it.filter_map(|at| nodes[at].text.clone()).collect();
    assert_eq!(said, Vec::<String>::new());
}
