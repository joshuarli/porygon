pub(super) const SIZE: usize = 32;

pub(super) fn target(gate: &str) -> Result<Option<f64>,String> {
    match gate {
        "costs" => Ok(None),
        "35" | "50" | "55" | "60" | "70" => Ok(Some(gate.parse::<f64>().map_err(|_|"invalid target")?/100.)),
        _ => Err("expected costs or a milestone percentage".into()),
    }
}
