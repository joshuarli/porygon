use pikapro_data::{Dex,champions,gen9,legality::{self,Legality}};
use std::io::{self,Write};

fn check(dex: &Dex, data: &Legality) {
    assert_eq!(dex.name,data.name);
    assert_eq!(dex.species.len(),data.species.len());
    assert_eq!(dex.moves.len(),data.moves.len());
    assert_eq!(dex.items.len(),data.items.len());
    let mut learned = 0;
    for (i,species) in dex.species.iter().enumerate() {
        assert_eq!(dex.species_by_name(species.name).unwrap().index(),i);
        let row = &data.species[i];
        if let Some(set) = row.learnset {
            let mut words = 0;
            for entry in set.iter() {
                assert!(entry.move_.index()<dex.moves.len());
                words += 2+entry.sources.len();
                learned += 1;
            }
            assert_eq!(words,set.0.len());
        }
    }
    for (i,m) in dex.moves.iter().enumerate() {
        assert_eq!(dex.move_by_name(m.name).unwrap().index(),i);
        assert!(data.moves[i].id.index()<dex.moves.len());
    }
    for (i,a) in dex.abilities.iter().enumerate() {
        assert_eq!(dex.ability_by_name(a.name).unwrap().index(),i);
    }
    for (i,x) in dex.items.iter().enumerate() {
        assert_eq!(dex.item_by_name(x.name).unwrap().index(),i);
    }
    eprintln!("{} species={} moves={} items={} abilities={} learnset_entries={learned}",
              dex.name,dex.species.len(),dex.moves.len(),dex.items.len(),dex.abilities.len());
}

fn main() -> io::Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    for (dex,data) in [(&gen9::DEX,&legality::gen9::LEGALITY),(&champions::DEX,&legality::champions::LEGALITY)] {
        check(dex,data);
        writeln!(out,"{dex:?}\n{data:?}")?;
    }
    out.flush()
}
