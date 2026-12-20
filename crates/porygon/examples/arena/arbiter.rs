use pikapro::{BattleRng, Choice, LegalActions, Request};
use pikapro_view::PlayerView;
use porygon::agent::Agent;
use porygon::contract::Fnv1a;
use porygon::exchange::Exchange;
use porygon::student::Student;

pub struct Arbiter {
    base: Student,
    alternative: Exchange,
    judge: Student,
    name: String,
}

impl Arbiter {
    pub fn decode(text: &str) -> Result<Self, String> {
        let base = Student::decode(include_str!("../../tests/fixtures/student32.txt"))?;
        let alternative = Exchange::decode(include_str!("../../tests/fixtures/exchange48.txt"))?;
        let judge = Student::decode(text)?;
        let mut hash = Fnv1a::new();
        hash.write(include_bytes!("arbiter.rs"));
        for policy in [&base as &dyn Agent, &alternative, &judge] {
            hash.write(policy.name().as_bytes());
        }
        let name = format!("arbiter-{}", porygon::shard::hex(&hash.digest()));
        Ok(Self { base, alternative, judge, name })
    }
}

impl Agent for Arbiter {
    fn name(&self) -> &str { &self.name }

    fn decide(&self, view: &PlayerView<'_>, legal: &LegalActions, rng: &mut BattleRng) -> Option<Choice> {
        let before = rng.clone();
        let base = self.base.decide(view, legal, rng)?;
        if matches!(legal.request(), Request::Move)
            && let Some(other) = self.alternative.decide(view, legal, &mut before.clone())
            && other != base
            && self.judge.decide(view, legal, &mut before.clone()) == Some(other)
        {
            return Some(other);
        }
        Some(base)
    }
}
