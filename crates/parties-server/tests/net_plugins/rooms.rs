//! Who comes into the voice channels of a plugin that runs, and leaves them,
//! also when their client is gone.

use super::runs::{orders, turned_on, until, until_logged};
use super::*;

fn events(log: &[v2::PluginLogLine], room: u64) -> Vec<String> {
    let mut heard = log.iter().rev();
    let heard = heard.find_map(|line| line.text.strip_prefix("heard: "));
    let words = heard.expect("what it heard").split(' ');
    let here = |word: &&str| word.contains(&format!("-{room}-"));
    words.filter(here).map(str::to_owned).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plugin_knows_who_is_in_its_room_from_its_first_question_on() {
    let dir = TempDir::new("plugin-rooms");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let mut members = Vec::new();
    for seed in [2, 3, 4] {
        let code = wire::code(&owner.create_code().await);
        members.push(sign_in(&server, seed, Some(code)).await.expect("a member"));
    }
    let [mut bob, mut cleo, mut dan] = members.try_into().ok().expect("three of them");
    let room = owner.channel("General");
    let request = v2::CreateChannel {
        kind: v2::ChannelKind::Voice.into(),
        name: "Elsewhere".to_owned(),
        ..Default::default()
    };
    let created = owner.ok(Body::CreateChannel(request)).await;
    let Some(Payload::CreateChannel(created)) = created else {
        panic!("a channel");
    };
    let elsewhere = created.channel.expect("a channel").id;

    bob.join_voice(room).await;
    turned_on(&mut owner, MUSIC, "hush", "").await;
    owner
        .ok(Body::SetPluginChannels(v2::SetPluginChannels {
            plugin_id: MUSIC.to_owned(),
            channel_ids: vec![room],
        }))
        .await;
    let question = format!("party in-voice {room}");
    owner.ok(orders(&question)).await;
    until(&mut owner, MUSIC, PluginState::Running).await;
    until_logged(&mut owner, MUSIC, &format!("{question}: User 2")).await;

    // He was there before it ran: it heard of him in the answer only.
    let (id_of_bob, id_of_cleo, id_of_dan) = (bob.me(), cleo.me(), dan.me());
    cleo.join_voice(room).await;
    dan.join_voice(elsewhere).await;
    dan.join_voice(room).await;
    owner
        .ok(Body::MoveMember(v2::MoveMember {
            user_id: id_of_cleo,
            channel_id: elsewhere,
            session_id: 0,
        }))
        .await;
    owner
        .ok(Body::KickMember(v2::KickMember { user_id: id_of_dan }))
        .await;
    drop(bob);

    let expected = [
        format!("joined-{room}-{id_of_cleo}"),
        format!("joined-{room}-{id_of_dan}"),
        format!("left-{room}-{id_of_cleo}"),
        format!("left-{room}-{id_of_dan}"),
        format!("left-{room}-{id_of_bob}"),
    ];
    let begin = Instant::now();
    let mut asked = 0;
    loop {
        asked += 1;
        let mark = format!("say look-{asked}");
        owner.ok(orders(&format!("heard;{mark}"))).await;
        let log = until_logged(&mut owner, MUSIC, &mark).await;
        let heard = events(&log, room);
        if heard.len() == expected.len() {
            assert_eq!(heard, expected);
            break;
        }
        assert!(expected.starts_with(&heard), "{heard:?}");
        assert!(
            begin.elapsed() < LONG,
            "it never heard of {:?}",
            expected.last()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    owner.ok(orders(&question)).await;
    let empty = format!("{question}: ");
    let begin = Instant::now();
    loop {
        let log = until_logged(&mut owner, MUSIC, &question).await;
        if log
            .iter()
            .any(|line| line.text == empty || line.text == empty.trim_end())
        {
            break;
        }
        assert!(begin.elapsed() < LONG, "somebody is still there: {log:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    soon(server.server.shutdown()).await.expect("stopped");
}
