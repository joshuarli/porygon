use pikapro::{Battle, BattleEvent, BattleOptions, Choice, Format, Progress, Request, Seed, SideId, SlotAction};
use pikapro_view::OwnOverlay;
use porygon::{Runner, Teams, agents::{Heuristic,Random}, contract::{Stream,stream_seed},
              engine::replay_choice, play_verified, teams::OPPONENT_MASK};

#[derive(Debug,Default)]
struct Samples {
    decisions: usize,
    previews: usize,
    replacements: usize,
    waiting: usize,
    discarded: usize,
    resolved: usize,
    reverse: usize,
    draws: usize,
}

fn check_seat(a:&Battle,b:&Battle,side:SideId) {
    assert_eq!(a.request(side),b.request(side));
    let request = a.request_data(side);
    assert_eq!(request,b.request_data(side));
    let own = OwnOverlay::from_request(&request);
    let menu = |battle| pikapro::legal::shown_actions(battle,side,&own.revealed());
    let [first,second] = [menu(a),menu(b)];
    assert_eq!(first.request(),second.request());
    assert_eq!(first.team_len(),second.team_len());
    assert_eq!(first.slot(0),second.slot(0));
}

fn same(a:&Battle,b:&Battle) {
    assert!(a.state()==b.state(),"battle state changed");
    assert_eq!(a.events(),b.events());
    assert_eq!(a.result(),b.result());
    for side in SideId::BOTH { check_seat(a,b,side); }
}

fn commit(battle:&mut Battle,side:SideId,choice:Choice) -> Progress {
    assert!(battle.legal_actions(side).is_legal(&choice));
    battle.submit(side,choice).unwrap()
}

fn qualify(source:&Teams,first:u64,count:u64) -> Samples {
    let mut samples = Samples::default();
    for seed in first..first+count {
        let teams = [seed,seed^OPPONENT_MASK].map(|n| source.generate(stream_seed(n,Stream::Teams)).unwrap());
        let tape = play_verified(&Runner::new([&Random,&Heuristic]),teams.clone(),seed).unwrap();
        let start = || Battle::new(Format::gen9_ou(),teams.clone(),
            BattleOptions::new(Seed::fast(stream_seed(seed,Stream::Battle))).with_rng_trace()).unwrap();
        let mut reference = start();
        let mut restored = start();
        let mut reversed = None;
        for (index,decision) in tape.decisions.iter().enumerate() {
            let side = decision.side;
            let foe = side.foe();
            let choice = replay_choice(&reference,side,&decision.choice).unwrap();
            let snapshot = restored.clone();
            same(&reference,&snapshot);
            samples.decisions += 1;
            match snapshot.request(side) {
                Request::TeamPreview { .. } => samples.previews += 1,
                Request::ForceSwitch { .. } => samples.replacements += 1,
                Request::Move => {}
                Request::Wait => panic!("unexpected choice"),
            }
            let invalid = match snapshot.request(side) {
                Request::TeamPreview { .. } => Choice::team(&[0,0,1,2,3,4]),
                _ => Choice::single(SlotAction::Switch(6)),
            };
            assert!(!snapshot.legal_actions(side).is_legal(&invalid));
            assert!(restored.submit(side,invalid).is_err());
            same(&restored,&reference);
            let alternative = snapshot.legal_actions(side).joint().into_iter().find(|&c| c!=choice);
            if let Some(other) = alternative {
                samples.discarded += 1;
                if commit(&mut restored,side,other)==Progress::Waiting {
                    check_seat(&snapshot,&restored,foe);
                    assert_eq!(snapshot.events(),restored.events());
                    let peer = &tape.decisions[index+1];
                    assert_eq!((peer.side,peer.request),(foe,decision.request));
                    let partner = replay_choice(&restored,foe,&peer.choice).unwrap();
                    assert_eq!(commit(&mut restored,foe,partner),Progress::Resolved);
                }
                if restored.events().iter().any(|e| matches!(e,BattleEvent::Rng { .. })) {
                    samples.resolved += 1;
                }
                same(&reference,&snapshot);
            }
            restored = snapshot;
            let progress = commit(&mut reference,side,choice);
            if progress==Progress::Waiting {
                assert!(reversed.is_none());
                let peer = &tape.decisions[index+1];
                assert_eq!((peer.side,peer.request),(foe,decision.request));
                let mut branch = restored.clone();
                let partner = replay_choice(&branch,foe,&peer.choice).unwrap();
                assert_eq!(commit(&mut branch,foe,partner),Progress::Waiting);
                check_seat(&restored,&branch,side);
                check_seat(&restored,&reference,foe);
                assert_eq!(branch.events(),restored.events());
                assert_eq!(commit(&mut branch,side,choice),Progress::Resolved);
                reversed = Some(branch);
            }
            assert_eq!(commit(&mut restored,side,choice),progress);
            same(&reference,&restored);
            if progress==Progress::Waiting {
                samples.waiting += 1;
            } else {
                if let Some(branch) = reversed.take() {
                    same(&branch,&reference);
                    samples.reverse += 1;
                }
                samples.draws += restored.events().iter().filter(|e| matches!(e,BattleEvent::Rng { .. })).count();
                restored.drain_events().for_each(drop);
                reference.drain_events().for_each(drop);
            }
        }
        let result = restored.result().unwrap();
        assert_eq!((result.winner,result.turns,result.reason),(tape.winner,tape.turns,tape.reason));
    }
    assert_eq!(samples.reverse,samples.waiting);
    assert_eq!(samples.previews,2*count as usize);
    assert!(samples.replacements>0 && samples.waiting>count as usize);
    assert!(samples.discarded>0 && samples.resolved>0 && samples.draws>0);
    samples
}

#[test]
fn restore_after_discarding_alternatives_at_every_commitment() {
    for (name,source) in [("sets",Teams::gen9ou_sets()),("uniform",Teams::gen9ou_uniform())] {
        let samples = qualify(&source.unwrap(),5300,64);
        println!("{name} {samples:?}");
    }
}
