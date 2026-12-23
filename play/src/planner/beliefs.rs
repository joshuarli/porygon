//! Compares the sets the planner imagines for the foe with the real ones on taped self-play. It checks
//! nothing. Only this test sees the real sets.

use std::collections::HashMap;
use std::env;
use std::ops::AddAssign;
use std::sync::Mutex;
use std::vec;

use pikapro::BattleRng;
use pikapro::Choice;
use pikapro::Format;
use pikapro::LegalActions;
use pikapro::Request;
use pikapro_rl::policy::Policy;
use pikapro_teams::Mode;
use pikapro_teams::TeamGenerator;
use pikapro_view::ItemState;
use pikapro_view::MonView;
use pikapro_view::PlayerView;

use super::learn;
use super::world::FOE;
use super::world::Fighter;
use super::world::MINE;
use super::world::Prior;
use super::world::World;

const DRAWS: usize = 100;
const PARTS: [&str; 5] = ["ability", "item", "Tera type", "hidden move", "whole set"];

/// How often what was imagined with some chance was so.
#[derive(Clone, Copy, Default)]
struct Bin {
    claims: f64,
    chance: f64,
    real: f64,
}

#[derive(Clone, Default)]
struct Tally {
    asked: f64,
    /// The mean chance given to the truth, and how often it was imagined at all.
    truth: f64,
    covered: f64,
    bins: [Bin; 10],
}

impl Tally {
    fn note(&mut self, chance: f64) {
        self.asked += 1.0;
        self.truth += chance;
        self.covered += f64::from(u8::from(chance > 0.0));
    }

    fn claim(&mut self, chance: f64, real: bool) {
        let bin = &mut self.bins[((chance * 10.0) as usize).min(9)];
        bin.claims += 1.0;
        bin.chance += chance;
        bin.real += f64::from(u8::from(real));
    }

    /// Counts every value that was imagined as a claim, and the truth as the answer.
    fn compare<T: PartialEq + Copy>(&mut self, imagined: &[T], truth: T) {
        let share = |value: T| imagined.iter().filter(|other| **other == value).count() as f64 / imagined.len() as f64;
        self.note(share(truth));
        for (at, &value) in imagined.iter().enumerate() {
            if !imagined[..at].contains(&value) {
                self.claim(share(value), value == truth);
            }
        }
    }
}

impl AddAssign for Tally {
    fn add_assign(&mut self, other: Self) {
        self.asked += other.asked;
        self.truth += other.truth;
        self.covered += other.covered;
        for (into, from) in self.bins.iter_mut().zip(other.bins) {
            into.claims += from.claims;
            into.chance += from.chance;
            into.real += from.real;
        }
    }
}

fn same_moves(one: &Fighter, two: &Fighter) -> bool {
    one.moves.len() == two.moves.len() && one.moves.iter().all(|id| two.moves.contains(id))
}

/// What one side imagines at a decision, and its own team as it really is.
#[derive(Debug)]
struct Sight {
    imagined: Vec<World>,
    foes: Vec<MonView>,
    /// With each Pokémon's place in the other side's `foes`, once it has been shown.
    own: Vec<(Option<usize>, Fighter)>,
}

/// Makes the choices of a tape again and imagines the foe's sets before every move.
#[derive(Debug)]
struct Guesser<'a> {
    prior: &'a Prior,
    tape: Mutex<vec::IntoIter<u16>>,
    seen: Mutex<HashMap<u16, Sight>>,
}

impl Policy for Guesser<'_> {
    fn choose(&self, view: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Choice {
        if matches!(legal.request(), Request::Move) {
            let imagined: Vec<World> = (0..DRAWS).map(|_| World::imagine(view, self.prior, true, rng)).collect();
            let places = view.own.mons.iter().map(|mon| view.own_row(mon.id).map(usize::from));
            let sight = Sight {
                foes: view.foe_side().mons.iter().copied().collect(),
                own: places.zip(imagined[0].squads[MINE].fighters.iter().copied()).collect(),
                imagined,
            };
            self.seen.lock().unwrap().insert(view.public.turn, sight);
        }
        legal.joint()[usize::from(self.tape.lock().unwrap().next().unwrap())]
    }
}

fn compare(sight: &Sight, real: &Sight, into: &mut [Tally; 5]) {
    for (row, fighter) in &real.own {
        let Some(row) = *row else { continue };
        let shown = &sight.foes[row];
        if !fighter.standing() || shown.species != fighter.species {
            continue;
        }
        let imagined: Vec<Fighter> = sight.imagined.iter().map(|world| world.squads[FOE].fighters[row]).collect();
        let ability = |one: &Fighter| one.ability.index();
        let item = |one: &Fighter| one.item.map_or(usize::MAX, |item| item.index());
        let tera = |one: &Fighter| one.tera_type as usize;
        let hidden = [shown.base_ability.known().is_none(), matches!(shown.item, ItemState::Unknown), shown.tera_type.is_none()];
        for (at, part) in [ability, item, tera].into_iter().enumerate().filter(|(at, _)| hidden[*at]) {
            into[at].compare(&imagined.iter().map(part).collect::<Vec<_>>(), part(fighter));
        }
        let mut claimed = Vec::new();
        for &id in imagined.iter().flat_map(|one| one.moves.iter()).chain(fighter.moves.iter()) {
            if claimed.contains(&id) || shown.moves.iter().any(|shown| shown.id == id) {
                continue;
            }
            claimed.push(id);
            let chance = imagined.iter().filter(|one| one.moves.contains(&id)).count() as f64 / DRAWS as f64;
            let real = fighter.moves.contains(&id);
            into[3].claim(chance, real);
            if real {
                into[3].note(chance);
            }
        }
        let whole = |one: &&Fighter| {
            same_moves(one, fighter) && [ability, item, tera].iter().all(|part| part(one) == part(fighter))
        };
        into[4].note(imagined.iter().filter(whole).count() as f64 / DRAWS as f64);
    }
}

fn game(line: &str, format: &Format, generator: &TeamGenerator, prior: &Prior) -> [Tally; 5] {
    let mut parts = line.split(" |");
    let game: u64 = parts.next().unwrap().split(' ').next().unwrap().parse().unwrap();
    let teams = [2 * game, 2 * game + 1].map(|seed| generator.team(seed).unwrap());
    let seats = [0, 1].map(|_| {
        let tape: Vec<u16> = parts.next().unwrap().split_whitespace().map(|n| n.parse().unwrap()).collect();
        Guesser { prior, tape: Mutex::new(tape.into_iter()), seen: Mutex::default() }
    });
    let [one, two] = &seats;
    learn::play(format, game, &teams, [one, two]);
    let [one, two] = seats.map(|seat| seat.seen.into_inner().unwrap());
    let mut found: [Tally; 5] = Default::default();
    for (turn, one) in &one {
        let Some(two) = two.get(turn) else { continue };
        compare(one, two, &mut found);
        compare(two, one, &mut found);
    }
    found
}

#[test]
#[ignore = "compares imagined sets with real ones, not a check"]
fn beliefs() {
    let format = learn::format();
    let generator = TeamGenerator::new(&format, Mode::Sets).unwrap();
    let prior = Prior::new(format.dex, learn::generator(&format));
    let text = std::fs::read_to_string(learn::dir().join(env::var("PLAY_LEARN_TAPES").unwrap())).unwrap();
    let lines: Vec<&str> = text.lines().take(learn::number("PLAY_LEARN_GAMES", 500) as usize).collect();
    let mut total: [Tally; 5] = Default::default();
    for found in learn::spread(0, lines.len() as u64, |at| game(lines[at as usize], &format, &generator, &prior)) {
        for (into, from) in total.iter_mut().zip(found) {
            *into += from;
        }
    }
    println!("{} battles, {DRAWS} imagined sets for each Pokémon the foe has shown, at every turn", lines.len());
    for (name, tally) in PARTS.iter().zip(&total) {
        println!("{name}: {} asked, truth imagined in {:.4}, with a mean chance of {:.4}", tally.asked, tally.covered / tally.asked, tally.truth / tally.asked);
        for bin in tally.bins.iter().filter(|bin| bin.claims > 0.0) {
            println!("    imagined {:.3}  real {:.3}  of {}", bin.chance / bin.claims, bin.real / bin.claims, bin.claims);
        }
    }
}
