//! Gen 9 damage formula, integer-only, mirroring Showdown's
//! `calculate` (used by the heuristic agent).
//!
//! Showdown: `floor(floor(floor(floor((2*level+10) * power * atk/def / 50) + 2) * modifiers) * random / 100)`,
//! where modifiers fold in STAB, type effectiveness, critical hit,
//! burn, and weather/terrain/other. This module implements the
//! non-weather part exactly and leaves weather/terrain multipliers
//! to the caller via `other`. Random is in 85..=100.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DamageInputs {
    pub level: u32,
    pub base_power: u32,
    pub atk: u32,
    pub def: u32,
    pub stab: u32,
    pub eff: u32,
    pub burn: bool,
    pub critical: bool,
    pub random: u32,
    pub other: u32,
}

/// Expected damage at the midpoint of the random roll (92.5 → 92).
/// Uses `random = 92` when the caller does not care about the roll.
pub fn expected_damage(inputs: &DamageInputs) -> u32 {
    let d = expected_damage_roll(inputs, 92);
    if inputs.burn { d / 2 } else { d }
}

/// Damage for an explicit random roll in 85..=100.
pub fn expected_damage_roll(inputs: &DamageInputs, random: u32) -> u32 {
    if inputs.base_power == 0 || inputs.def == 0 {
        return 0;
    }
    // Showdown's `level_factor = 2 * level / 5 + 2` (integer division),
    // then `level_factor * power * attack / defense / 50`, then +2.
    let level_factor = 2 * inputs.level / 5 + 2;
    let mut damage = level_factor * inputs.base_power * inputs.atk / inputs.def / 50 + 2;
    if inputs.stab > 100 {
        damage = damage * inputs.stab / 100;
    }
    if inputs.eff != 100 {
        damage = damage * inputs.eff / 100;
    }
    if inputs.critical {
        damage = damage * 3 / 2;
    }
    if inputs.other != 100 {
        damage = damage * inputs.other / 100;
    }
    damage * random / 100
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_known_calculation_shape() {
        // Level 100, 100 BP, 300 Atk vs 200 Def, STAB, neutral.
        let d = expected_damage(&DamageInputs {
            level: 100,
            base_power: 100,
            atk: 300,
            def: 200,
            stab: 150,
            eff: 100,
            burn: false,
            critical: false,
            random: 92,
            other: 100,
        });
        // level_factor = 2*100/5 + 2 = 42; 42*100*300/200 = 6300; /50 = 126;
        // +2 = 128; STAB *1.5 = 192; random 92/100 = 176
        assert_eq!(d, 176);
    }
}
