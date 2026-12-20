//! Gen 9 single-hit estimate for fixed power and ordinary STAB.
//! Excludes items, weather, terrain, special effects and stat inference.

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
}

/// Mean over all sixteen equally likely damage rolls.
pub fn expected_damage(inputs: &DamageInputs) -> f64 {
    (85..=100).map(|roll| expected_damage_roll(inputs, roll) as f64).sum::<f64>() / 16.0
}

/// Damage for a roll in 85..=100. STAB and effectiveness are percentages.
pub fn expected_damage_roll(inputs: &DamageInputs, random: u32) -> u32 {
    if inputs.base_power == 0 || inputs.def == 0 || inputs.eff == 0 {
        return 0;
    }
    let factor = 2 * inputs.level / 5 + 2;
    let mut damage = factor * inputs.base_power * inputs.atk / inputs.def / 50 + 2;
    if inputs.critical {
        damage = damage * 3 / 2;
    }
    damage = damage * random / 100;
    damage = damage * inputs.stab / 100;
    damage = damage * inputs.eff / 100;
    if inputs.burn {
        damage /= 2;
    }
    damage.max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smogon_gen9_chart_and_rolls() {
        use pikapro::data::Type;
        let rows: Vec<Vec<u32>> = include_str!("calc-gen9.txt").lines()
            .map(|s| s.split_whitespace().map(|x| x.parse().unwrap()).collect()).collect();
        assert_eq!(rows.len(), Type::COUNT + 24);
        for attack in Type::ALL {
            let row = &rows[attack as usize];
            for first in Type::ALL {
                let eff = attack.against(first);
                assert_eq!(eff.apply(100), row[first as usize]);
                for second in Type::ALL.into_iter().filter(|&t| t != first) {
                    assert_eq!(eff.combine(attack.against(second)).apply(100),
                        row[first as usize] * row[second as usize] / 100);
                }
            }
        }
        for row in &rows[Type::COUNT..] {
            assert_eq!(row.len(), 24);
            let input = DamageInputs {
                level: row[0], base_power: row[1], atk: row[2], def: row[3],
                stab: row[4], eff: row[5], burn: row[6] != 0, critical: row[7] != 0,
            };
            for (i, &expected) in row[8..].iter().enumerate() {
                assert_eq!(expected_damage_roll(&input, 85 + i as u32), expected, "{input:?}");
            }
            assert_eq!(expected_damage(&input), row[8..].iter().sum::<u32>() as f64 / 16.0);
        }
    }
}
