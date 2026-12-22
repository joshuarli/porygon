use pikapro::SideId;
use porygon::Outcome;

#[derive(Default)]
pub(super) struct Cost {
    pub(super) native_ns: u128,
    pub(super) rival_us: u128,
}

impl Cost {
    pub(super) fn record(&mut self, line: &str, seed: u64, side: SideId, outcome: Outcome) -> Result<(), String> {
        let row: Vec<_> = line.split('\t').collect();
        let [key, seat, winner, native, rival] = row.as_slice() else { return Err("bad CPU row".into()); };
        if *key != seed.to_string() || *seat != format!("{side:?}") || *winner != outcome.as_str() {
            return Err("CPU receipt mismatch".into());
        }
        let parse = |s: &str| s.parse::<u64>().ok().filter(|&n| n > 0).ok_or("invalid CPU cost");
        self.native_ns += u128::from(parse(native)?);
        self.rival_us += u128::from(parse(rival)?);
        Ok(())
    }

    pub(super) fn matched(&self) -> bool {
        self.rival_us != 0 && (950*self.rival_us..=1050*self.rival_us).contains(&self.native_ns)
    }
}
